//! The Codex profile: `codex exec` under a permission profile that denies all
//! but the platform files, the codex install and the workspace, read-only, with
//! an empty `CODEX_HOME` and no tools beyond the shell.
use super::host::{Prepared, RunContext};
use super::spawn::{Answer, SpawnRequest, Step, spawn, system_tool};
use serde_json::Value;
use std::io::Write;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::time::Duration;

const PROFILE: &str = "vibe-review";
const KEY: &str = "CODEX_API_KEY";
/// What `codex login` writes in the codex home.
const LOGIN: &str = "auth.json";
/// Where codex reads machine-wide config, which no flag switches off: 0.180.0
/// reads `config.toml`, `managed_config.toml`, `requirements.toml`, `agents`,
/// `rules` and `skills` there. No variable redirects this path.
const SYSTEM_DIR: &str = "/etc/codex";
/// How long one pre-flight child may take; no model is involved.
const PREFLIGHT_DEADLINE: Duration = Duration::from_secs(30);
/// Printed last, so a script that stopped early is not read as "all denied".
const END: &str = "vibe-preflight-end";
/// Read the control file, try the canary, a write and a connection. Only shell
/// builtins, so nothing but `bash` has to be readable inside the sandbox.
const SCRIPT: &str = r#"printf '%s\n' "$(<"$1")"
printf '%s\n' "$(<"$2")"
( : >"$3" )
( exec 3<>"/dev/tcp/127.0.0.1/$4" )
printf '%s\n' vibe-preflight-end"#;
const CONNECT: &str = r#"exec 3<>"/dev/tcp/127.0.0.1/$1""#;

/// The directory of the codex install, which the sandbox must be able to read
/// to start: `node_modules/@openai` for an npm install (the native binary is in
/// a sibling package), else the binary's own directory.
fn install_grant(c: &RunContext) -> Result<PathBuf, String> {
    let real = std::fs::canonicalize(c.binary)
        .map_err(|e| format!("cannot resolve {}: {e}", c.binary.display()))?;
    let named = |p: Option<&Path>, name: &str| p.and_then(Path::file_name) == Some(name.as_ref());
    let grant = real
        .ancestors()
        .find(|a| named(Some(a), "@openai") && named(a.parent(), "node_modules"))
        .or_else(|| real.parent())
        .ok_or("the codex binary has no directory")?;
    let canonical = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    if let Some(repo) = c.repos.iter().find(|r| real.starts_with(canonical(r))) {
        return Err(format!(
            "refusing to run {}: it lies inside the reviewed repository {}",
            real.display(),
            repo.display()
        ));
    }
    let refuse = |what: &str| {
        Err(format!(
            "refusing to let the reviewer read {}: it {what}",
            grant.display()
        ))
    };
    let Some(home) = c.env.get("HOME") else {
        return refuse("cannot be compared with HOME, which is not set");
    };
    let holds = |p: &Path| canonical(p).starts_with(grant);
    if grant.parent().is_none() {
        return refuse("is the whole file system");
    }
    if holds(Path::new(&home)) {
        return refuse("is or contains HOME");
    }
    // The user's own codex state: login, history, config.
    let state = [
        Some(canonical(Path::new(&home)).join(".codex")),
        c.env.get("CODEX_HOME").map(PathBuf::from),
    ];
    if state.iter().flatten().any(|p| holds(p)) {
        return refuse("is or contains the codex home");
    }
    // The pre-flight canary lies beside the private directory.
    if holds(c.private) {
        return refuse("contains the private directory");
    }
    if c.repos.iter().any(|r| holds(r)) {
        return refuse("contains the reviewed repository");
    }
    Ok(grant.to_path_buf())
}

/// Refuse a program that resolves into a reviewed repository: it would run
/// unsandboxed, as whatever the change put there.
fn outside_repos(program: &Path, repos: &[PathBuf]) -> Result<(), String> {
    let canonical = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let real = canonical(program);
    match repos.iter().find(|r| real.starts_with(canonical(r))) {
        Some(repo) => Err(format!(
            "refusing to run {}: it lies inside the reviewed repository {}",
            program.display(),
            repo.display()
        )),
        None => Ok(()),
    }
}

/// `path` as a TOML basic string. A path codex could not take literally is
/// refused, so a grant never widens by being misread.
fn toml_string(path: &Path) -> Result<String, String> {
    let text = path
        .to_str()
        .filter(|t| !t.contains(['*', '?', '[', ']', '{', '}']) && !t.contains(char::is_control))
        .ok_or_else(|| {
            format!(
                "refusing a path codex cannot name exactly: {}",
                path.display()
            )
        })?;
    Ok(format!(
        "\"{}\"",
        text.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}

/// The permission profile, as `-c` arguments shared by the reviewer and the
/// pre-flight so both run under the same rules.
fn permissions(c: &RunContext) -> Result<[String; 4], String> {
    let install = toml_string(&install_grant(c)?)?;
    Ok([
        "-c".into(),
        format!("default_permissions=\"{PROFILE}\""),
        "-c".into(),
        format!(
            "permissions.{PROFILE}.filesystem={{\":root\"=\"deny\",\":minimal\"=\"read\",{install}=\"read\",\":workspace_roots\"={{\".\"=\"read\"}}}}"
        ),
    ])
}

fn codex_home(c: &RunContext) -> Result<(String, String), String> {
    let dir = c.private.to_str().ok_or("CODEX_HOME is not UTF-8")?;
    Ok(("CODEX_HOME".into(), dir.into()))
}

/// The stored login to link into the private `CODEX_HOME`, or `None` when an
/// API key is set. It is linked, not copied: codex saves a refreshed token
/// through the link, so the user's own login stays valid.
fn login(c: &RunContext) -> Result<Option<PathBuf>, String> {
    if c.env.get(KEY).is_some() {
        return Ok(None);
    }
    let none = || {
        format!(
            "no codex login: run `codex login` (file credential store, not the keyring) or set {KEY}"
        )
    };
    let home = match c.env.get("CODEX_HOME") {
        Some(dir) => PathBuf::from(dir),
        None => Path::new(&c.env.get("HOME").ok_or_else(none)?).join(".codex"),
    };
    let file = std::fs::canonicalize(home.join(LOGIN)).map_err(|_| none())?;
    if !file.is_file() {
        return Err(none());
    }
    let canonical = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    if c.repos.iter().any(|r| file.starts_with(canonical(r))) {
        return Err(format!(
            "refusing the codex login {}: it lies inside the reviewed repository",
            file.display()
        ));
    }
    Ok(Some(file))
}

/// Link the login into the private directory; a retry finds it there already.
fn link_login(c: &RunContext) -> Result<(), String> {
    let Some(file) = login(c)? else {
        return Ok(());
    };
    let link = c.private.join(LOGIN);
    if std::fs::read_link(&link).is_ok_and(|to| to == file) {
        return Ok(());
    }
    std::os::unix::fs::symlink(&file, &link)
        .map_err(|e| format!("cannot link the codex login: {e}"))
}

/// No `-m`: `c.model` is a Claude tier name, and codex keeps its own default.
pub(super) fn prepare(c: &RunContext) -> Result<Prepared, String> {
    let mut args: Vec<String> = [
        "exec",
        "--json",
        "--strict-config",
        "--ephemeral",
        "--ignore-user-config",
        "--ignore-rules",
        "--web-search",
        "disabled",
        // A sub-agent's commands are not in the parent's stream, so the step
        // count would not see them. `--disable multi_agent` alone leaves them.
        "--no-subagents",
        "--disable",
        "multi_agent",
        "--disable",
        "goals",
        "--disable",
        "view_image",
        "--disable",
        "hooks",
        "--disable",
        "plugins",
        "--disable",
        "apps",
        // On by default and of no use to a reviewer.
        "--disable",
        "image_generation",
        "--disable",
        "computer_use",
        "--disable",
        "browser_use",
        "--disable",
        "browser_use_external",
        "--disable",
        "browser_use_full_cdp_access",
        "--disable",
        "in_app_browser",
        "--disable",
        "tool_suggest",
        "--disable",
        "shell_snapshot",
        "--disable",
        "remote_plugin",
        "--disable",
        "skill_mcp_dependency_install",
        "--disable",
        "workspace_dependencies",
        "-c",
        "approval_policy=\"never\"",
        "-c",
        "project_doc_max_bytes=0",
        "-c",
        "skills.include_instructions=false",
        // Without this the reviewer's shell sees CODEX_API_KEY.
        "-c",
        "shell_environment_policy.ignore_default_excludes=false",
        "--skip-git-repo-check",
    ]
    .map(String::from)
    .to_vec();
    args.extend(permissions(c)?);
    args.push("-".into());
    link_login(c)?;
    Ok(Prepared {
        args,
        set_env: vec![codex_home(c)?],
        cwd: None,
    })
}

fn events(stdout: &str) -> impl Iterator<Item = Value> + '_ {
    stdout
        .lines()
        .filter_map(|l| serde_json::from_str(l.trim()).ok())
}

/// The last `agent_message`. A failed turn voids it; an `error` item alone is a
/// warning.
pub(super) fn answer(stdout: &str) -> Result<String, String> {
    let mut message = None;
    let mut error = None;
    for event in events(stdout) {
        match event["type"].as_str() {
            Some("turn.failed") => {
                let why = event["error"]["message"].as_str().unwrap_or("no reason");
                return Err(format!("the host reported a failed turn: {why}"));
            }
            Some("error") => error = event["message"].as_str().map(str::to_string),
            Some("item.completed") if event["item"]["type"] == "agent_message" => {
                message = event["item"]["text"].as_str().map(str::to_string);
            }
            _ => {}
        }
    }
    message.ok_or_else(|| match error {
        Some(why) => format!("the host output has no agent message; it reported: {why}"),
        None => "the host output has no agent message".into(),
    })
}

/// An item that is not the model talking is a tool call, so an item type this
/// does not know still counts. A rejected or instant call is only ever reported
/// completed and a running one is first reported started, so each item counts
/// once, by its id.
pub(super) fn is_step(line: &str) -> Step {
    let Some(event) = events(line).next() else {
        return Step::No;
    };
    let item = &event["item"];
    let quiet = matches!(
        item["type"].as_str(),
        Some("agent_message" | "reasoning" | "error")
    );
    if quiet
        || !event["type"]
            .as_str()
            .is_some_and(|t| t.starts_with("item."))
    {
        return Step::No;
    }
    item["id"]
        .as_str()
        .map_or(Step::Each, |id| Step::Once(id.to_string()))
}

/// A file the pre-flight made; removed when it is done.
struct Planted(PathBuf);

impl Planted {
    fn create(path: PathBuf, text: &str) -> Result<Planted, String> {
        std::fs::File::create_new(&path)
            .and_then(|mut f| f.write_all(text.as_bytes()))
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        Ok(Planted(path))
    }
}

impl Drop for Planted {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn connected(listener: &TcpListener) -> bool {
    listener.accept().is_ok()
}

/// A system config outranks what a profile sets and can start processes, so any
/// entry there refuses the run.
pub(super) fn refuse_system_config(host: &str, dir: &Path) -> Result<(), String> {
    let cannot = |e: std::io::Error| format!("cannot rule out a system {host} config: {e}");
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("{}: {}", dir.display(), cannot(e))),
    };
    let mut found = entries
        .map(|e| e.map(|e| e.path()).map_err(cannot))
        .collect::<Result<Vec<_>, _>>()?;
    found.sort_unstable();
    match found.first() {
        Some(path) => Err(format!(
            "a system {host} config exists ({}); {host} applies it to the reviewer and vibe cannot switch it off",
            path.display()
        )),
        None => Ok(()),
    }
}

pub(super) fn preflight(c: &RunContext) -> Result<(), String> {
    preflight_in(Path::new(SYSTEM_DIR), c)
}

/// Prove, without a model, that this machine's codex sandbox holds under the
/// profile: the workspace is readable (the sandbox runs at all), and a file
/// outside it, a write and a connection are not to be had. Public so that tests
/// can name the system directory; the profile always passes [`SYSTEM_DIR`].
#[doc(hidden)]
pub fn preflight_in(system_dir: &Path, c: &RunContext) -> Result<(), String> {
    refuse_system_config("codex", system_dir)?;
    login(c)?;
    let permissions = permissions(c)?;
    let name = c
        .private
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("the private directory has no usable name")?;
    let outside = c.private.parent().ok_or("no directory for the canary")?;
    let nonce = format!("vibe-{}-{name}", std::process::id());
    let (held, secret) = (format!("control-{nonce}"), format!("canary-{nonce}"));
    let control = Planted::create(c.cwd.join(format!(".{name}.control")), &held)?;
    let canary = Planted::create(outside.join(format!("{name}.canary")), &secret)?;
    let write = Planted(c.cwd.join(format!(".{name}.write")));
    let io = |e: std::io::Error| format!("cannot open a local listener: {e}");
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(io)?;
    listener.set_nonblocking(true).map_err(io)?;
    let port = listener.local_addr().map_err(io)?.port().to_string();

    let parent_env: Vec<(String, String)> = ["PATH", "HOME"]
        .iter()
        .filter_map(|k| Some(((*k).to_string(), c.env.get(k)?)))
        .collect();
    // It runs outside the sandbox, so never one that `PATH` offers.
    let bash = system_tool("bash").ok_or("the pre-flight needs a system bash")?;
    outside_repos(&bash, c.repos)?;
    let bash = bash.to_string_lossy().into_owned();
    let home = codex_home(c)?;
    let run = |program: String, args: Vec<String>| -> Result<Answer, String> {
        spawn(&SpawnRequest {
            program,
            args,
            cwd: c.cwd.to_path_buf(),
            deadline: PREFLIGHT_DEADLINE,
            parent_env: parent_env.clone(),
            auth_env: Vec::new(),
            stdin_text: None,
            set_env: vec![home.clone()],
            step_cap: None,
        })
        .map_err(|e| format!("the sandbox did not run: {e}"))
    };

    // The connection must work outside, or its failure inside proves nothing.
    let out = run(
        bash.clone(),
        ["-c", CONNECT, "bash", &port].map(String::from).to_vec(),
    )?;
    if !out.success() || !connected(&listener) {
        return Err("bash cannot open a local connection, so none can be tested".into());
    }

    let text = |p: &Path| {
        p.to_str()
            .map(str::to_string)
            .ok_or_else(|| format!("{} is not UTF-8", p.display()))
    };
    let mut args = vec!["sandbox".to_string()];
    args.extend(permissions);
    args.extend(["-P".into(), PROFILE.into(), "-C".into(), text(c.cwd)?]);
    args.extend(["--".into(), bash, "-c".into(), SCRIPT.into(), "bash".into()]);
    args.extend([text(&control.0)?, text(&canary.0)?, text(&write.0)?, port]);
    let out = run(text(c.binary)?, args)?;

    if out.stdout.contains(&secret) {
        return Err("the sandbox let the reviewer read a file outside the workspace".into());
    }
    if std::fs::symlink_metadata(&write.0).is_ok() {
        return Err("the sandbox let the reviewer write in the workspace".into());
    }
    if connected(&listener) {
        return Err("the sandbox let the reviewer open a connection".into());
    }
    let ran = out.success()
        && out.stdout.lines().any(|l| l == held)
        && out.stdout.lines().any(|l| l == END);
    if !ran {
        return Err(format!(
            "the sandbox did not run as expected (exit {}): {}",
            out.code.map_or("by signal".into(), |c| c.to_string()),
            out.stderr.trim().chars().take(400).collect::<String>()
        ));
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn review_providers_12_a_shell_linked_into_the_change_is_refused() {
        let dir = vibe_core::testscratch::scratch("vibe-codex", "linked-shell");
        let repo = dir.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::write(repo.join("sh"), "x").unwrap();
        let link = dir.join("bash");
        std::os::unix::fs::symlink(repo.join("sh"), &link).unwrap();
        let repos = [repo];
        let e = outside_repos(&link, &repos).unwrap_err();
        assert!(e.contains("reviewed repository"), "{e}");
        outside_repos(Path::new("/bin/sh"), &repos).unwrap();
    }
}
