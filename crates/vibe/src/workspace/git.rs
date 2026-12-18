//! Thin wrappers over the `git` command line. Arguments are passed as an argv, never through a shell.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// One uncommitted path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// The path relative to the worktree root.
    pub path: String,
    /// True for a file git does not track.
    pub untracked: bool,
}

fn command(dir: &Path, args: &[&str]) -> Command {
    let mut git = Command::new("git");
    git.arg("-C")
        .arg(dir)
        .args(args)
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_NAMESPACE")
        .env_remove("GIT_OBJECT_DIRECTORY")
        .env_remove("GIT_ALTERNATE_OBJECT_DIRECTORIES")
        .env_remove("GIT_CONFIG")
        .env_remove("GIT_CONFIG_PARAMETERS")
        .env_remove("GIT_CONFIG_COUNT")
        .env_remove("GIT_GRAFT_FILE")
        .env_remove("GIT_SHALLOW_FILE")
        .env_remove("GIT_QUARANTINE_PATH")
        .env_remove("GIT_REPLACE_REF_BASE");
    git
}

/// A probe must neither refresh an index nor fetch missing promisor objects.
fn output(dir: &Path, args: &[&str]) -> Result<Output, String> {
    command(dir, args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .output()
        .map_err(|e| format!("git: {e}"))
}

fn failure(out: &Output) -> String {
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if stderr.is_empty() {
        format!("git exited with {}", out.status)
    } else {
        stderr
    }
}

/// Runs `git -C <dir> <args>`; the error is the trimmed stderr.
pub fn run(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = output(dir, args)?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(failure(&out))
    }
}

/// Whether `dir` is inside a git work tree.
pub fn is_repo(dir: &Path) -> bool {
    run(dir, &["rev-parse", "--is-inside-work-tree"]).is_ok_and(|s| s.trim() == "true")
}

/// The root of the work tree containing `dir`.
pub fn toplevel(dir: &Path) -> Result<PathBuf, String> {
    run(dir, &["rev-parse", "--show-toplevel"]).map(|s| PathBuf::from(s.trim()))
}

/// The checked-out branch; `None` when `HEAD` is detached.
pub fn head_branch(dir: &Path) -> Result<Option<String>, String> {
    let out = output(dir, &["symbolic-ref", "-q", "--short", "HEAD"])?;
    if out.status.success() {
        return Ok(Some(
            String::from_utf8_lossy(&out.stdout).trim().to_string(),
        ));
    }
    // `-q` exits 1 with no message for a detached `HEAD`; anything else is a real failure.
    if out.status.code() == Some(1) && out.stderr.is_empty() {
        Ok(None)
    } else {
        Err(failure(&out))
    }
}

/// A physical directory can keep its identity even when its locator changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Directory {
    pub path: PathBuf,
    pub device: u64,
    pub inode: u64,
}

impl Directory {
    pub fn read(path: &Path) -> Result<Self, String> {
        let path = path
            .canonicalize()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let meta = fs::metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if !meta.is_dir() {
            return Err(format!("{} is not a directory", path.display()));
        }
        let (device, inode) = directory_key(&meta);
        Ok(Self {
            path,
            device,
            inode,
        })
    }

    pub fn same_object(&self, other: &Self) -> bool {
        self.path == other.path
            || (self.inode != 0 && self.device == other.device && self.inode == other.inode)
    }

    pub fn current(&self) -> bool {
        Self::read(&self.path).is_ok_and(|found| self == &found)
    }
}

pub(super) fn directory_key(meta: &fs::Metadata) -> (u64, u64) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        (meta.dev(), meta.ino())
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        (0, 0)
    }
}

/// Checkout root, private Git administration directory, and shared repository identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CheckoutIdentity {
    pub directory: Directory,
    pub git_dir: Directory,
    pub common: Directory,
}

impl CheckoutIdentity {
    pub fn read(path: &Path) -> Result<Self, String> {
        let directory = Directory::read(path)?;
        if !is_repo(&directory.path)
            || toplevel(&directory.path)?.canonicalize().ok().as_ref() != Some(&directory.path)
        {
            return Err(format!(
                "{} is not a Git checkout root",
                directory.path.display()
            ));
        }
        let git_path = run(&directory.path, &["rev-parse", "--absolute-git-dir"])?;
        let git_dir = Directory::read(Path::new(git_path.trim_end_matches('\n')))?;
        let common = common_directory(&directory.path)?;
        let identity = Self {
            directory,
            git_dir,
            common,
        };
        if !identity.still_located() {
            return Err(format!(
                "{} has a mismatched Git worktree locator",
                identity.directory.path.display()
            ));
        }
        let head = fs::read_to_string(identity.git_dir.path.join("HEAD"))
            .map_err(|e| format!("cannot read worktree HEAD: {e}"))?;
        let expected = head.trim_end().strip_prefix("ref: ").map_or_else(
            || "detached".to_owned(),
            |reference| format!("branch {reference}"),
        );
        let list = run(
            &identity.directory.path,
            &["worktree", "list", "--porcelain", "-z"],
        )?;
        if !list.split("\0\0").any(|record| {
            let mut fields = record.split('\0');
            fields
                .next()
                .and_then(|line| line.strip_prefix("worktree "))
                .is_some_and(|path| {
                    Path::new(path).canonicalize().ok().as_ref() == Some(&identity.directory.path)
                })
                && fields.any(|line| line == expected)
        }) {
            return Err(format!(
                "{} does not match its Git worktree registration",
                identity.directory.path.display()
            ));
        }
        Ok(identity)
    }

    /// The current linked checkout locator comes from the same private
    /// admin directory even after Git moves the checkout.
    pub fn linked_checkout(&self) -> Option<PathBuf> {
        if self.git_dir.path == self.common.path || !self.git_dir.current() {
            return None;
        }
        let marker = admin_path(&self.git_dir.path, "gitdir")?;
        let checkout = marker.parent()?;
        if marker != checkout.join(".git")
            || checkout_admin(checkout).as_ref() != Some(&self.git_dir.path)
        {
            return None;
        }
        Some(checkout.to_owned())
    }

    /// Recheck both sides of the Git locator without executing Git under the
    /// registry lock.
    pub fn still_located(&self) -> bool {
        self.directory.current()
            && self.git_dir.current()
            && self.common.current()
            && checkout_admin(&self.directory.path).as_ref() == Some(&self.git_dir.path)
            && (self.git_dir.path == self.common.path
                || (admin_path(&self.git_dir.path, "commondir").as_ref()
                    == Some(&self.common.path)
                    && self.linked_checkout().as_ref() == Some(&self.directory.path)))
    }

    pub fn current(&self, branch: &str) -> bool {
        self.still_located()
            && fs::read_to_string(self.git_dir.path.join("HEAD"))
                .is_ok_and(|head| head.trim_end() == format!("ref: refs/heads/{branch}"))
    }

    /// The private registration for a missing linked checkout still refers
    /// to the same reserved path. Never prune repo-wide to remove this entry.
    pub fn claims_missing_path(&self, path: &Path) -> bool {
        if self.git_dir.path == self.common.path
            || !self.git_dir.current()
            || !self.common.current()
            || !fs::symlink_metadata(path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            return false;
        }
        let Ok(backlink) = fs::read_to_string(self.git_dir.path.join("gitdir")) else {
            return false;
        };
        let marker = self
            .git_dir
            .path
            .join(backlink.trim_end_matches(['\r', '\n']));
        super::guard::future_path(path).is_ok_and(|path| {
            self.directory.path == path
                && super::guard::future_path(&marker)
                    .is_ok_and(|marker| marker == path.join(".git"))
        }) && admin_path(&self.git_dir.path, "commondir").as_ref() == Some(&self.common.path)
    }

    pub fn same_checkout(&self, other: &Self) -> bool {
        self.directory.same_object(&other.directory)
            || (self.common.same_object(&other.common) && self.git_dir.same_object(&other.git_dir))
    }
}

fn admin_path(git_dir: &Path, name: &str) -> Option<PathBuf> {
    let line = fs::read_to_string(git_dir.join(name)).ok()?;
    git_dir
        .join(line.trim_end_matches(['\r', '\n']))
        .canonicalize()
        .ok()
}

fn checkout_admin(checkout: &Path) -> Option<PathBuf> {
    let marker = checkout.join(".git");
    if marker.is_dir() {
        return marker.canonicalize().ok();
    }
    let text = fs::read_to_string(marker).ok()?;
    let target = text
        .trim_end_matches(['\r', '\n'])
        .strip_prefix("gitdir: ")?;
    checkout.join(target).canonicalize().ok()
}

pub(super) fn common_directory(path: &Path) -> Result<Directory, String> {
    let common = run(
        path,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    Directory::read(Path::new(common.trim_end_matches('\n')))
}

pub(super) fn named_branch(path: &Path) -> Result<String, String> {
    run(path, &["symbolic-ref", "-q", "HEAD"])?
        .trim_end_matches('\n')
        .strip_prefix("refs/heads/")
        .map(str::to_owned)
        .ok_or_else(|| format!("{} is not on a named branch", path.display()))
}

pub(super) fn commit_at(path: &Path, reference: &str) -> Result<String, String> {
    let revision = format!("{reference}^{{commit}}");
    run(
        path,
        &["rev-parse", "--verify", "--end-of-options", &revision],
    )
    .map(|s| s.trim().to_owned())
}

/// A short name must have a single interpretation in the selected code repo.
pub(super) fn resolve_base(
    path: &Path,
    reference: &str,
) -> Result<(String, Option<String>), String> {
    let out = output(
        path,
        &[
            "-c",
            "core.warnAmbiguousRefs=true",
            "rev-parse",
            "--symbolic-full-name",
            "--verify",
            "--end-of-options",
            reference,
        ],
    )?;
    if !out.status.success() || !out.stderr.is_empty() {
        return Err(failure(&out));
    }
    let resolved = String::from_utf8_lossy(&out.stdout);
    let exact = resolved
        .trim()
        .strip_prefix("refs/")
        .map(|_| resolved.trim().to_owned());
    let commit = commit_at(path, exact.as_deref().unwrap_or(reference))?;
    Ok((commit, exact))
}

pub(super) fn oid(value: &str) -> bool {
    matches!(value.len(), 40 | 64)
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

/// A delivery candidate must have no ordinary untracked files or unstaged updates.
/// Flow's complete scope snapshot separately covers ignored paths and hidden indexes.
pub(super) fn require_clean_delivery(dir: &Path, allow_staged: bool) -> Result<(), String> {
    let args = [
        "status",
        "--porcelain=v1",
        "--untracked-files=all",
        "--ignore-submodules=none",
    ];
    let result = output(dir, &args)?;
    if !result.status.success() {
        return Err("could not read the delivery candidate index and worktree".into());
    }
    let dirty = result
        .stdout
        .split(|b| *b == b'\n')
        .any(|line| !line.is_empty() && (!allow_staged || line.get(1) != Some(&b' ')));
    if dirty {
        return Err("delivery candidate has unrelated or unstaged worktree changes".into());
    }
    Ok(())
}

fn isolated_objects(dir: &Path) -> Result<vibe_core::testscratch::Scratch, String> {
    let scratch = vibe_core::testscratch::try_scratch("vibe", "task-git-objects")
        .map_err(|error| error.to_string())?;
    let alternates = common_directory(dir)?.path.join("objects");
    let alternates = alternates
        .to_str()
        .filter(|path| !path.contains(['\n', '\r']))
        .ok_or("unsupported delivery object directory")?;
    fs::create_dir_all(scratch.join("objects/info")).map_err(|error| error.to_string())?;
    fs::write(
        scratch.join("objects/info/alternates"),
        format!("{alternates}\n"),
    )
    .map_err(|error| error.to_string())?;
    Ok(scratch)
}

pub(super) fn staged_tree(dir: &Path) -> Result<String, String> {
    use std::{io::Write, process::Stdio};
    require_clean_delivery(dir, true)?;
    let scratch = isolated_objects(dir)?;
    let index = scratch.join("index");
    let objects = scratch.join("objects");
    let entries = output(dir, &["ls-files", "--stage", "-z"])?;
    if !entries.status.success() {
        return Err("could not read the intended staged tree".into());
    }
    let mut child = command(
        dir,
        &[
            "-c",
            "core.splitIndex=false",
            "update-index",
            "-z",
            "--index-info",
        ],
    )
    .env("GIT_INDEX_FILE", &index)
    .env("GIT_OBJECT_DIRECTORY", &objects)
    .env("GIT_NO_LAZY_FETCH", "1")
    .stdin(Stdio::piped())
    .stderr(Stdio::null())
    .spawn()
    .map_err(|error| error.to_string())?;
    let written = child
        .stdin
        .take()
        .ok_or("temporary index input unavailable")?
        .write_all(&entries.stdout);
    let status = child.wait().map_err(|error| error.to_string())?;
    if written.is_err() || !status.success() {
        return Err("could not reconstruct the staged index in isolated storage".into());
    }
    let tree = command(dir, &["-c", "core.splitIndex=false", "write-tree"])
        .env("GIT_INDEX_FILE", &index)
        .env("GIT_OBJECT_DIRECTORY", &objects)
        .env("GIT_NO_LAZY_FETCH", "1")
        .output()
        .map_err(|error| error.to_string())?;
    let sha = String::from_utf8_lossy(&tree.stdout).trim().to_owned();
    if !tree.status.success()
        || !oid(&sha)
        || run(dir, &["rev-parse", "HEAD^{tree}"])?.trim() == sha
    {
        return Err("no changed staged tree to prepare".into());
    }
    Ok(sha)
}

pub(super) fn exact_commit(dir: &Path, head: &str, parent: &str, tree: &str) -> Result<(), String> {
    require_clean_delivery(dir, false)?;
    if !oid(head) || !oid(parent) || !oid(tree) {
        return Err("invalid prepared Git object identity".into());
    }
    let raw = output(dir, &["--no-replace-objects", "cat-file", "commit", head])?;
    let header = raw
        .stdout
        .split(|byte| *byte == b'\n')
        .take_while(|line| !line.is_empty());
    let parents = header
        .clone()
        .filter_map(|line| line.strip_prefix(b"parent "))
        .collect::<Vec<_>>();
    let trees = header
        .filter_map(|line| line.strip_prefix(b"tree "))
        .collect::<Vec<_>>();
    if !raw.status.success()
        || parents != [parent.as_bytes()]
        || trees != [tree.as_bytes()]
        || commit_at(dir, "HEAD")? != head
    {
        return Err(
            "observed commit does not have the exact prepared tree and single parent".into(),
        );
    }
    Ok(())
}

pub(super) fn require_ancestor(dir: &Path, old: &str, head: &str) -> Result<(), String> {
    if !oid(old)
        || !oid(head)
        || !output(
            dir,
            &[
                "--no-replace-objects",
                "merge-base",
                "--is-ancestor",
                old,
                head,
            ],
        )?
        .status
        .success()
    {
        return Err(
            "expected old tip is unavailable or is not an ancestor of the approved head".into(),
        );
    }
    Ok(())
}

pub(super) fn config_values(dir: &Path, key: &str) -> Result<Vec<String>, String> {
    let out = output(dir, &["config", "--null", "--get-all", key])?;
    if out.status.code() == Some(1) && out.stdout.is_empty() && out.stderr.is_empty() {
        return Ok(Vec::new());
    }
    if !out.status.success() {
        return Err("could not read Git delivery configuration".into());
    }
    let mut values = String::from_utf8(out.stdout).map_err(|_| "invalid Git config encoding")?;
    if values.pop() != Some('\0') {
        return Err("incomplete Git delivery configuration".into());
    }
    Ok(values.split('\0').map(str::to_owned).collect())
}

/// Look up the credential that Git would use for this exact HTTPS path.
pub(super) fn transport_credential(dir: &Path, repo: &str) -> Result<(String, String), String> {
    use std::io::Write;
    use std::process::Stdio;

    let mut child = command(dir, &["credential", "fill"]);
    remove_transport_environment(&mut child);
    let mut child = child
        .env("GIT_ASKPASS", "")
        .env("GCM_INTERACTIVE", "never")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "could not query the Git HTTPS credential")?;
    child
        .stdin
        .take()
        .ok_or("Git credential input unavailable")?
        .write_all(format!("protocol=https\nhost=github.com\npath={repo}.git\n\n").as_bytes())
        .map_err(|_| "Git HTTPS credential request failed")?;
    let out = child
        .wait_with_output()
        .map_err(|_| "Git credential response was lost")?;
    if !out.status.success() {
        return Err("no usable Git HTTPS transport credential".into());
    }
    let data = String::from_utf8(out.stdout).map_err(|_| "invalid Git HTTPS credential")?;
    let value = |key| -> Result<String, String> {
        let mut matches = data.lines().filter_map(|line| line.strip_prefix(key));
        let item = matches.next().ok_or("incomplete Git HTTPS credential")?;
        if item.is_empty() || matches.next().is_some() {
            return Err("ambiguous Git HTTPS credential".into());
        }
        Ok(item.to_owned())
    };
    if value("protocol=")? != "https" || value("host=")? != "github.com" {
        return Err("Git credential was resolved for a different protocol or host".into());
    }
    Ok((value("username=")?, value("password=")?))
}

fn remove_transport_environment(command: &mut Command) {
    for (name, _) in std::env::vars_os() {
        let key = name.to_string_lossy();
        if key.starts_with("GIT_TRACE")
            || key.starts_with("GIT_CONFIG")
            || key.starts_with("GIT_SSL")
            || matches!(
                key.as_ref(),
                "SSLKEYLOGFILE" | "SSL_CERT_FILE" | "SSL_CERT_DIR" | "CURL_CA_BUNDLE"
            )
            || matches!(
                key.as_ref(),
                "GIT_CURL_VERBOSE" | "GIT_PROXY_COMMAND" | "GIT_HTTP_PROXY_AUTHMETHOD"
            )
        {
            command.env_remove(name);
        }
    }
}

fn isolate_transport(command: &mut Command) {
    remove_transport_environment(command);
    command
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env_remove("GIT_EXEC_PATH")
        .env_remove("GIT_PROTOCOL_FROM_USER");
}

pub(super) fn refuse_transport_rewrites(dir: &Path) -> Result<(), String> {
    let out = output(
        dir,
        &[
            "config",
            "--name-only",
            "--get-regexp",
            r"^(url\..*\.(insteadof|pushinsteadof)|http\..*)$",
        ],
    )?;
    if out.status.code() != Some(1) || !out.stdout.is_empty() || !out.stderr.is_empty() {
        return Err("GitHub delivery refuses configured URL rewrites or HTTP overrides".into());
    }
    Ok(())
}

pub(super) fn conditional_push(
    dir: &Path,
    url: &str,
    full_ref: &str,
    head: &str,
    old: Option<&str>,
    auth_header: Option<&str>,
) -> Result<(), String> {
    if !oid(head)
        || !full_ref.starts_with("refs/heads/")
        || full_ref.contains(':')
        || run(dir, &["check-ref-format", full_ref]).is_err()
    {
        return Err("invalid conditional push ref or candidate".into());
    }
    if let Some(old) = old {
        require_ancestor(dir, old, head)?;
    }
    let lease = format!("--force-with-lease={full_ref}:{}", old.unwrap_or_default());
    let refspec = format!("{head}:{full_ref}");
    let mut args = vec![
        "-c",
        "http.followRedirects=false",
        "-c",
        "http.sslVerify=true",
        "-c",
        "http.lowSpeedLimit=1",
        "-c",
        "http.lowSpeedTime=20",
        "-c",
        "credential.helper=",
        "-c",
        "push.negotiate=false",
        "-c",
        "push.pushOption=",
        "push",
        "--porcelain",
        "--no-verify",
        "--no-follow-tags",
        "--recurse-submodules=no",
        &lease,
        "--",
        url,
        &refspec,
    ];
    // Only the private fixture calls this helper with a file transport.
    if auth_header.is_none() && !cfg!(test) {
        return Err("conditional delivery requires a verified GitHub HTTPS transport".into());
    }
    if auth_header.is_some() {
        refuse_transport_rewrites(dir)?;
        args.splice(
            0..0,
            [
                "-c",
                "protocol.allow=never",
                "-c",
                "protocol.https.allow=always",
            ],
        );
    }
    let scratch = isolated_objects(dir)?;
    let format = run(dir, &["rev-parse", "--show-object-format"])?;
    let mut init = command(
        &scratch,
        &[
            "init",
            "--bare",
            "--template=",
            &format!("--object-format={}", format.trim()),
        ],
    );
    isolate_transport(&mut init);
    if !init
        .output()
        .map_err(|_| "could not initialize isolated Git transport")?
        .status
        .success()
    {
        return Err("could not initialize isolated Git transport".into());
    }
    if let Some(old) = old {
        let mut ancestry = command(
            &scratch,
            &[
                "--no-replace-objects",
                "merge-base",
                "--is-ancestor",
                old,
                head,
            ],
        );
        isolate_transport(&mut ancestry);
        if !ancestry
            .env("GIT_NO_LAZY_FETCH", "1")
            .output()
            .map_err(|_| "could not verify raw isolated Git ancestry")?
            .status
            .success()
        {
            return Err("conditional push would not be a raw fast-forward".into());
        }
    }
    let mut child = command(&scratch, &args);
    isolate_transport(&mut child);
    child
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ASKPASS", "");
    if let Some(header) = auth_header {
        child
            .env("GIT_CONFIG_COUNT", "2")
            .env("GIT_CONFIG_KEY_0", "http.extraHeader")
            .env("GIT_CONFIG_VALUE_0", "")
            .env("GIT_CONFIG_KEY_1", "http.extraHeader")
            .env("GIT_CONFIG_VALUE_1", header);
    }
    let out = child
        .output()
        .map_err(|_| "conditional Git push could not be observed")?;
    if !out.status.success() {
        return Err(
            "conditional Git push did not confirm success; reconcile the exact remote ref".into(),
        );
    }
    Ok(())
}

fn mutate(dir: &Path, args: &[&str]) -> Result<(), String> {
    let out = command(dir, args)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(failure(&out))
    }
}

/// Whether local branch `branch` exists.
pub fn branch_exists(dir: &Path, branch: &str) -> bool {
    let reference = format!("refs/heads/{branch}");
    output(dir, &["show-ref", "--verify", "--quiet", &reference])
        .is_ok_and(|out| out.status.success())
}

/// Adds a worktree at `path` on `branch`, cut from `base` unless the branch already exists.
pub fn worktree_add(main: &Path, path: &Path, branch: &str, base: &str) -> Result<(), String> {
    if branch.starts_with('-') || base.starts_with('-') {
        return Err(format!(
            "invalid ref {:?}",
            if base.starts_with('-') { base } else { branch }
        ));
    }
    let path = path
        .to_str()
        .ok_or_else(|| format!("{}: path is not valid UTF-8", path.display()))?;
    if branch_exists(main, branch) {
        mutate(main, &["worktree", "add", "--", path, branch])?;
    } else {
        mutate(main, &["worktree", "add", "-b", branch, "--", path, base])?;
    }
    Ok(())
}

/// Whether `path` is a worktree of `main` with `branch` checked out.
pub fn worktree_on_branch(main: &Path, path: &Path, branch: &str) -> bool {
    let Ok(list) = run(main, &["worktree", "list", "--porcelain"]) else {
        return false;
    };
    let want = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let wanted_ref = format!("refs/heads/{branch}");
    list.split("\n\n").any(|block| {
        let mut dir = None;
        let mut on_branch = false;
        for line in block.lines() {
            if let Some(d) = line.strip_prefix("worktree ") {
                dir = Some(PathBuf::from(d));
            } else if line.strip_prefix("branch ") == Some(wanted_ref.as_str()) {
                on_branch = true;
            }
        }
        on_branch && dir.is_some_and(|d| fs::canonicalize(&d).unwrap_or(d) == want)
    })
}

/// Removes the worktree at `path`, discarding uncommitted files.
pub fn worktree_remove(main: &Path, path: &Path) -> Result<(), String> {
    let path = path
        .to_str()
        .ok_or_else(|| format!("{}: path is not valid UTF-8", path.display()))?;
    mutate(main, &["worktree", "remove", "--force", "--", path])
}

/// Drops the registrations of worktrees whose folder is gone (`git worktree prune`).
pub fn worktree_prune(main: &Path) -> Result<(), String> {
    mutate(main, &["worktree", "prune"])
}

/// The harness's own run folder; it is excluded from git and holds no user data.
const RUN_DIR: &str = ".vibe/run/";

/// The spec areas of a worktree for git's pathspec: the superpowers artifacts and the project's
/// spec root, as [`super::residue::spec_root`] resolves it — never a second literal.
fn spec_areas(root: Option<&str>) -> Vec<String> {
    let mut areas = vec!["docs/superpowers".to_string()];
    if let Some(root) = root
        && !areas.iter().any(|area| area == root)
    {
        areas.push(root.to_string());
    }
    areas
}

/// `git ls-files` for the ignored, untracked paths in `dir`, apart from the harness's own
/// `.vibe/run/` stanza, sorted. `extra` are further arguments (`--directory`, a pathspec).
fn ls_ignored(dir: &Path, extra: &[&str]) -> Result<Vec<String>, String> {
    let mut args = vec![
        "ls-files",
        "--others",
        "--ignored",
        "--exclude-standard",
        "-z",
    ];
    args.extend_from_slice(extra);
    let text = run(dir, &args)?;
    let mut out: Vec<String> = text
        .split('\0')
        .filter(|p| !p.is_empty() && !p.starts_with(RUN_DIR))
        .map(str::to_owned)
        .collect();
    out.sort();
    Ok(out)
}

/// Every git-ignored file under the spec areas of `dir` ([`spec_areas`]), relative to it and
/// sorted. The pathspec keeps git from walking build output elsewhere in the worktree; spec
/// residue is decided per file, so these are never collapsed.
pub fn ignored_spec(dir: &Path, root: Option<&str>) -> Result<Vec<String>, String> {
    let mut extra: Vec<String> = vec!["--".to_string()];
    extra.extend(spec_areas(root));
    let args: Vec<&str> = extra.iter().map(String::as_str).collect();
    ls_ignored(dir, &args)
}

/// Every git-ignored path in `dir` with wholly ignored folders collapsed to one `name/` entry
/// (`target/`, `node_modules/`), relative to it and sorted, apart from the harness's own
/// `.vibe/run/` stanza. `git worktree remove --force` deletes these without a trace, so they
/// are named before removal, but a build folder is one line, not tens of thousands.
pub fn ignored_collapsed(dir: &Path, root: Option<&str>) -> Result<Vec<String>, String> {
    let areas = spec_areas(root);
    let mut out = Vec::new();
    for entry in ls_ignored(dir, &["--directory"])? {
        if must_expand(&entry, &areas) {
            out.extend(ls_ignored(dir, &["--", &entry])?);
        } else {
            out.push(entry);
        }
    }
    out.sort();
    Ok(out)
}

/// Whether a collapsed folder is the harness's run area or a spec area, or holds one: `.vibe/`
/// is collapsed when the run dir is all it holds, `docs/` when only an ignored spec folder is
/// in it. Those are listed file by file, so that only the run dir is left out and spec files
/// stay per file. They are small.
fn must_expand(entry: &str, areas: &[String]) -> bool {
    entry.ends_with('/')
        && (RUN_DIR.starts_with(entry)
            || areas
                .iter()
                .any(|area| format!("{area}/").starts_with(entry)))
}

/// The uncommitted paths in `dir`, untracked files included.
pub fn changes(dir: &Path) -> Result<Vec<Change>, String> {
    let text = run(
        dir,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )?;
    let mut entries = text.split('\0');
    let mut out = Vec::new();
    while let Some(entry) = entries.next() {
        let Some((status, path)) = entry.split_at_checked(3) else {
            continue; // the empty tail after the last NUL
        };
        let status = status.trim_end();
        if status.contains(['R', 'C']) {
            entries.next(); // the rename source follows as its own entry
        }
        out.push(Change {
            path: path.to_string(),
            untracked: status == "??",
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use std::fs;
    use vibe_core::testscratch::scratch;

    /// Runs git with the user's and the system's config out of the way.
    fn git(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args([
                "-c",
                "user.name=test",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=",
            ])
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn init_repo(dir: &Path) {
        fs::create_dir_all(dir).unwrap();
        git(dir, &["init", "-q", "-b", "main"]);
        fs::write(dir.join("a.txt"), "one\n").unwrap();
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-q", "-m", "init"]);
    }

    #[test]
    fn is_repo_and_toplevel() {
        let s = scratch("vibe", "git-top");
        let repo = s.join("r");
        init_repo(&repo);
        fs::create_dir_all(repo.join("sub")).unwrap();
        assert!(is_repo(&repo.join("sub")));
        assert_eq!(
            fs::canonicalize(toplevel(&repo.join("sub")).unwrap()).unwrap(),
            fs::canonicalize(&repo).unwrap()
        );
        let plain = s.join("plain");
        fs::create_dir_all(&plain).unwrap();
        assert!(!is_repo(&plain));
        assert!(toplevel(&plain).is_err());
    }

    #[test]
    fn run_reports_stderr() {
        let s = scratch("vibe", "git-run");
        let repo = s.join("r");
        init_repo(&repo);
        assert_eq!(
            run(&repo, &["rev-parse", "--abbrev-ref", "HEAD"])
                .unwrap()
                .trim(),
            "main"
        );
        let err = run(&repo, &["checkout", "no-such-branch"]).unwrap_err();
        assert!(err.contains("no-such-branch"), "{err}");
    }

    #[test]
    fn worktree_add_creates_branch_and_dir() {
        let s = scratch("vibe", "git-wt-add");
        let repo = s.join("r");
        init_repo(&repo);
        let wt = s.join("wt");
        worktree_add(&repo, &wt, "task/x", "main").unwrap();
        assert!(wt.join("a.txt").is_file());
        assert!(branch_exists(&repo, "task/x"));
        assert_eq!(head_branch(&wt).unwrap().as_deref(), Some("task/x"));
        assert!(worktree_on_branch(&repo, &wt, "task/x"));
        assert!(!worktree_on_branch(&repo, &wt, "main"));
        assert!(!worktree_on_branch(&repo, &s.join("elsewhere"), "task/x"));
    }

    #[test]
    fn worktree_add_is_noop_safe_when_branch_exists() {
        let s = scratch("vibe", "git-wt-exists");
        let repo = s.join("r");
        init_repo(&repo);
        git(&repo, &["branch", "task/y"]);
        let wt = s.join("wt");
        worktree_add(&repo, &wt, "task/y", "main").unwrap();
        assert_eq!(head_branch(&wt).unwrap().as_deref(), Some("task/y"));
        // The same branch cannot be checked out twice: the error comes from git.
        assert!(worktree_add(&repo, &s.join("wt2"), "task/y", "main").is_err());
    }

    #[test]
    fn worktree_add_refuses_an_option_like_ref() {
        let s = scratch("vibe", "git-wt-opt");
        let repo = s.join("r");
        init_repo(&repo);
        assert!(worktree_add(&repo, &s.join("wt"), "task/z", "--detach").is_err());
        assert!(worktree_add(&repo, &s.join("wt"), "-b", "main").is_err());
        assert!(!s.join("wt").exists());
    }

    #[test]
    fn head_branch_none_when_detached() {
        let s = scratch("vibe", "git-detached");
        let repo = s.join("r");
        init_repo(&repo);
        assert_eq!(head_branch(&repo).unwrap().as_deref(), Some("main"));
        git(&repo, &["checkout", "-q", "--detach"]);
        assert_eq!(head_branch(&repo).unwrap(), None);
        assert!(
            head_branch(&s).is_err(),
            "not a repo is an error, not detached"
        );
    }

    #[test]
    fn changes_reports_untracked_and_modified() {
        let s = scratch("vibe", "git-changes");
        let repo = s.join("r");
        init_repo(&repo);
        assert_eq!(changes(&repo).unwrap(), vec![]);
        fs::write(repo.join("a.txt"), "two\n").unwrap();
        fs::create_dir_all(repo.join("spec/deep")).unwrap();
        fs::write(repo.join("spec/deep/new.md"), "x\n").unwrap();
        let mut got = changes(&repo).unwrap();
        got.sort_by(|a, b| a.path.cmp(&b.path));
        assert_eq!(
            got,
            vec![
                Change {
                    path: "a.txt".into(),
                    untracked: false
                },
                Change {
                    path: "spec/deep/new.md".into(),
                    untracked: true
                },
            ]
        );
    }

    #[test]
    fn changes_handles_renames_and_odd_names() {
        let s = scratch("vibe", "git-rename");
        let repo = s.join("r");
        init_repo(&repo);
        git(&repo, &["mv", "a.txt", "b c.txt"]);
        fs::write(repo.join("naïve \"q\".md"), "x\n").unwrap();
        let mut got = changes(&repo).unwrap();
        got.sort_by(|a, b| a.path.cmp(&b.path));
        let paths: Vec<_> = got.iter().map(|c| c.path.as_str()).collect();
        assert_eq!(paths, ["b c.txt", "naïve \"q\".md"], "{got:?}");
        assert!(!got[0].untracked);
        assert!(got[1].untracked);
    }

    #[test]
    fn ignored_collapsed_names_folders_once_and_skips_the_harness_run_dir() {
        let s = scratch("vibe", "git-ignored");
        let repo = s.join("r");
        init_repo(&repo);
        fs::write(repo.join(".gitignore"), ".env\nbuild/\n/.vibe/run/\n").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "ignore"]);
        assert_eq!(
            ignored_collapsed(&repo, Some("docs/spec")).unwrap(),
            Vec::<String>::new()
        );
        fs::create_dir_all(repo.join("build/deep")).unwrap();
        fs::create_dir_all(repo.join(".vibe/run/flow")).unwrap();
        fs::write(repo.join(".env"), "x\n").unwrap();
        fs::write(repo.join("build/deep/a.bin"), "x\n").unwrap();
        fs::write(repo.join("build/b.bin"), "x\n").unwrap();
        fs::write(repo.join(".vibe/run/flow/state.json"), "{}\n").unwrap();
        fs::write(repo.join("tracked-not-ignored.txt"), "x\n").unwrap();
        assert_eq!(
            ignored_collapsed(&repo, Some("docs/spec")).unwrap(),
            [".env", "build/"]
        );
    }

    #[test]
    fn ignored_spec_lists_spec_files_one_by_one_and_nothing_else() {
        let s = scratch("vibe", "git-ignored-spec");
        let repo = s.join("r");
        init_repo(&repo);
        fs::write(
            repo.join(".gitignore"),
            ".env\nbuild/\ndocs/spec/features/x/\ndocs/superpowers/plans/*.md\n",
        )
        .unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "ignore"]);
        for rel in [
            ".env",
            "build/a.bin",
            "docs/spec/features/x/spec.md",
            "docs/spec/features/x/deep/more.md",
            "docs/superpowers/plans/p.md",
        ] {
            let path = repo.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "x\n").unwrap();
        }
        assert_eq!(
            ignored_spec(&repo, Some("docs/spec")).unwrap(),
            [
                "docs/spec/features/x/deep/more.md",
                "docs/spec/features/x/spec.md",
                "docs/superpowers/plans/p.md"
            ]
        );
    }

    #[test]
    fn worktree_prune_drops_a_registration_whose_folder_is_gone() {
        let s = scratch("vibe", "git-wt-prune");
        let repo = s.join("r");
        init_repo(&repo);
        let wt = s.join("wt");
        worktree_add(&repo, &wt, "task/p", "main").unwrap();
        fs::remove_dir_all(&wt).unwrap();
        assert!(git(&repo, &["worktree", "list", "--porcelain"]).contains("/wt"));
        worktree_prune(&repo).unwrap();
        assert!(!git(&repo, &["worktree", "list", "--porcelain"]).contains("/wt"));
    }

    #[test]
    fn worktree_remove_deletes_dir() {
        let s = scratch("vibe", "git-wt-rm");
        let repo = s.join("r");
        init_repo(&repo);
        let wt = s.join("wt");
        worktree_add(&repo, &wt, "task/r", "main").unwrap();
        fs::write(wt.join("dirty.txt"), "x\n").unwrap();
        worktree_remove(&repo, &wt).unwrap();
        assert!(!wt.exists());
        let list = git(&repo, &["worktree", "list", "--porcelain"]);
        assert!(!list.lines().any(|l| l.ends_with("/wt")), "{list}");
        assert!(branch_exists(&repo, "task/r"), "the branch is kept");
    }
}
