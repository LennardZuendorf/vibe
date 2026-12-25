#![allow(clippy::unwrap_used, clippy::expect_used)]
//! `vibe task start`, end to end through the real binary: real git repositories, a scratch
//! store and a scratch workspaces root.
mod common;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::git::{commit_all, git, init_repo};
use common::{Out, output, spawn_guarded};
use serde_json::Value;
use vibe_core::testscratch::scratch;

const ID: &str = "login-fix";

fn real_flow_dir() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::canonicalize(root.join(".agents/flow")).unwrap()
}

fn copy_tree(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for item in fs::read_dir(src).unwrap() {
        let item = item.unwrap();
        let (from, to) = (item.path(), dst.join(item.file_name()));
        if from.is_dir() {
            copy_tree(&from, &to);
        } else {
            fs::copy(&from, &to).unwrap();
        }
    }
}

/// Commits the flow data `FlowPaths` needs into `repo/.agents/skills/vibe`.
fn add_flow_data(repo: &Path) {
    let src = real_flow_dir();
    let dst = repo.join(".agents/skills/vibe");
    fs::create_dir_all(&dst).unwrap();
    for file in ["state-machine.json", "SKILL.md"] {
        fs::copy(src.join(file), dst.join(file)).unwrap();
    }
    copy_tree(&src.join("content"), &dst.join("content"));
    commit_all(repo, "add flow data");
}

struct Fx {
    base: PathBuf,
    /// Keeps the reservation alive; the owner above `base` would otherwise drop at the end
    /// of `new`, deleting the directory the fixture then uses (#175's trap).
    _owner: vibe_core::testscratch::Scratch,
}

impl Fx {
    fn new(name: &str) -> Fx {
        let owner = scratch("vibe", name);
        let base = fs::canonicalize(&*owner).unwrap();
        fs::create_dir_all(base.join("cwd")).unwrap();
        Fx {
            base,
            _owner: owner,
        }
    }

    fn ws_root(&self) -> PathBuf {
        self.base.join("ws")
    }

    fn ws(&self, id: &str) -> PathBuf {
        self.ws_root().join(id)
    }

    fn store(&self) -> PathBuf {
        self.base.join("store")
    }

    /// A directory that is not inside any git repository.
    fn plain_dir(&self) -> PathBuf {
        self.base.join("cwd")
    }

    fn command(&self, cwd: &Path) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_vibe"));
        cmd.current_dir(cwd)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", &self.base)
            .env("VIBE_STORE", self.store())
            .env("VIBE_WORKSPACES", self.ws_root())
            .env("LC_ALL", "C")
            .env("TZ", "UTC")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "test")
            .env("GIT_AUTHOR_EMAIL", "t@t")
            .env("GIT_COMMITTER_NAME", "test")
            .env("GIT_COMMITTER_EMAIL", "t@t");
        cmd
    }

    fn vibe(&self, cwd: &Path, args: &[&str]) -> Out {
        let mut cmd = self.command(cwd);
        cmd.args(args);
        let o = output(&mut cmd).unwrap();
        Out {
            code: o.status.code().unwrap_or(-1),
            stdout: o.stdout,
            stderr: String::from_utf8_lossy(&o.stderr).into_owned(),
        }
    }

    /// A git repository `<base>/main/<dir>` with one commit, registered as vibe-spec project `name`.
    fn registered(&self, dir: &str, name: &str, flow: bool) -> PathBuf {
        let main = self.unregistered(dir);
        if flow {
            add_flow_data(&main);
        }
        let out = self.vibe(
            &main,
            &[
                "spec",
                "project",
                "init",
                "--mode",
                "repo-first",
                "--name",
                name,
            ],
        );
        assert_eq!(out.code, 0, "project init: {}", out.stderr);
        main
    }

    fn unregistered(&self, dir: &str) -> PathBuf {
        let main = self.base.join("main").join(dir);
        init_repo(&main);
        main
    }

    fn project_id(&self, name: &str) -> String {
        let out = self.vibe(&self.plain_dir(), &["spec", "project", "list"]);
        assert_eq!(out.code, 0, "{}", out.stderr);
        let value: Value = serde_json::from_slice(&out.stdout).unwrap();
        value["projects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == name)
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string()
    }

    fn registry_bytes(&self) -> Option<Vec<u8>> {
        fs::read(self.store().join("workspaces.json")).ok()
    }

    fn registry(&self) -> Value {
        serde_json::from_slice(&self.registry_bytes().expect("registry written")).unwrap()
    }

    fn entry(&self, id: &str) -> Value {
        self.registry()["workspaces"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == id)
            .unwrap_or_else(|| panic!("no entry {id}"))
            .clone()
    }
}

/// Every path under `dir` with its kind and bytes (or link target); `.git` files are skipped.
fn snapshot(dir: &Path) -> BTreeMap<String, String> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, String>) {
        for item in fs::read_dir(dir).unwrap() {
            let path = item.unwrap().path();
            let rel = path.strip_prefix(base).unwrap().display().to_string();
            let meta = fs::symlink_metadata(&path).unwrap();
            if path.file_name().is_some_and(|n| n == ".git") {
                continue;
            }
            if meta.file_type().is_symlink() {
                out.insert(
                    rel,
                    format!("link {}", fs::read_link(&path).unwrap().display()),
                );
            } else if meta.is_dir() {
                out.insert(rel, "dir".to_string());
                walk(base, &path, out);
            } else {
                let bytes = fs::read(&path).unwrap();
                out.insert(rel, format!("file {}", String::from_utf8_lossy(&bytes)));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

fn branch_of(worktree: &Path) -> String {
    git(worktree, &["rev-parse", "--abbrev-ref", "HEAD"])
        .trim()
        .to_string()
}

fn lines(text: &str) -> Vec<&str> {
    text.lines().collect()
}

#[test]
fn start_single_repo_creates_workspace_and_registry_ready() {
    let fx = Fx::new("ts-single");
    let main = fx.registered("api", "api", true);
    let out = fx.vibe(&main, &["task", "start", ID]);
    assert_eq!(out.code, 0, "{}", out.stderr);

    let ws = fx.ws(ID);
    let text = out.text();
    let shown = lines(&text);
    assert_eq!(
        shown.first().copied(),
        Some(format!("created {}", ws.display()).as_str())
    );
    assert_eq!(
        shown.last().copied(),
        Some(format!("next: cd {} && claude", ws.display()).as_str())
    );
    assert_eq!(branch_of(&ws.join("api")), format!("task/{ID}"));
    assert!(ws.join("AGENTS.md").is_file());
    assert!(ws.join(".vibe/run").is_dir());
    assert!(ws.join("api/.vibe/run").is_dir());
    assert!(!ws.join("brief.md").exists());

    let entry = fx.entry(ID);
    assert_eq!(entry["state"], "ready");
    assert_eq!(entry["branch"], format!("task/{ID}"));
    assert_eq!(entry["root"], ws.to_str().unwrap());
    let repos = entry["repos"].as_array().unwrap();
    assert_eq!(repos.len(), 1);
    assert_eq!(repos[0]["name"], "api");
    assert_eq!(repos[0]["project"], fx.project_id("api"));
    assert_eq!(repos[0]["base"], "main");
    assert_eq!(repos[0]["spec_mode"], "repo-first");
    assert_eq!(repos[0]["path"], ws.join("api").to_str().unwrap());
    assert_eq!(repos[0]["main_checkout"], main.to_str().unwrap());
}

#[test]
fn start_two_repos_share_branch_and_independent_histories() {
    let fx = Fx::new("ts-two");
    let api = fx.registered("api", "api", true);
    let web = fx.registered("web", "web", false);
    let out = fx.vibe(
        &fx.plain_dir(),
        &["task", "start", ID, "--repo", "api", "--repo", "web"],
    );
    assert_eq!(out.code, 0, "{}", out.stderr);

    let ws = fx.ws(ID);
    let branch = format!("task/{ID}");
    assert_eq!(branch_of(&ws.join("api")), branch);
    assert_eq!(branch_of(&ws.join("web")), branch);
    let names: Vec<String> = fx.entry(ID)["repos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(names, ["api", "web"], "primary first");
    // #157: the workspace no longer gets a flow link. Flow data is embedded in the binary
    // (R31), so `task start` seeds the workspace's own state instead of pointing at a repo's.
    assert!(
        fs::symlink_metadata(ws.join(".agents/flow")).is_err(),
        "no flow link is created any more"
    );
    assert!(
        fs::symlink_metadata(ws.join(".vibe/providers/flow.json")).is_ok(),
        "`flow init` ran: the workspace has its own flow provider"
    );

    let web_before = git(&web, &["rev-parse", &branch]);
    fs::write(ws.join("api/change.txt"), "x").unwrap();
    commit_all(&ws.join("api"), "api only");
    assert_ne!(
        git(&api, &["rev-parse", &branch]).trim(),
        git(&api, &["rev-parse", "main"]).trim(),
        "api's branch moved"
    );
    assert_eq!(git(&web, &["rev-parse", &branch]), web_before);
    assert_eq!(
        git(&ws.join("web"), &["rev-parse", "HEAD"]),
        git(&web, &["rev-parse", "main"])
    );
}

#[test]
fn start_with_brief_seeds_cursor_and_prints_next_line() {
    let fx = Fx::new("ts-brief");
    let main = fx.registered("api", "api", true);
    let out = fx.vibe(
        &main,
        &["task", "start", ID, "--brief", "Fix the login bug"],
    );
    assert_eq!(out.code, 0, "{}", out.stderr);

    let ws = fx.ws(ID);
    assert_eq!(
        fs::read_to_string(ws.join("brief.md")).unwrap(),
        "Fix the login bug\n"
    );
    let cursor = fs::read_to_string(ws.join(".vibe/run/flow/state.json")).unwrap();
    assert!(
        cursor.contains("design") && cursor.contains(ID),
        "cursor seeded at feature.design: {cursor}"
    );
    let text = out.text();
    assert_eq!(
        text.lines().last(),
        Some(format!("next: cd {} && claude", ws.display()).as_str())
    );
    let projection = fs::read_to_string(ws.join("AGENTS.md")).unwrap();
    assert!(projection.contains("Start from `brief.md`"));
    assert!(!projection.contains("Fix the login bug"));

    let file = fx.base.join("brief-in.md");
    fs::write(&file, "From a file\n").unwrap();
    let out = fx.vibe(
        &main,
        &[
            "task",
            "start",
            "from-file",
            "--brief-file",
            file.to_str().unwrap(),
        ],
    );
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        fs::read_to_string(fx.ws("from-file").join("brief.md")).unwrap(),
        "From a file\n"
    );
}

#[test]
fn brief_and_brief_file_together_exit_2() {
    let fx = Fx::new("ts-brief-both");
    let main = fx.registered("api", "api", true);
    let file = fx.base.join("b.md");
    fs::write(&file, "x\n").unwrap();
    let out = fx.vibe(
        &main,
        &[
            "task",
            "start",
            ID,
            "--brief",
            "a",
            "--brief-file",
            file.to_str().unwrap(),
        ],
    );
    assert_eq!(out.code, 2, "{}", out.stderr);
    assert!(!fx.ws(ID).exists());
    assert!(fx.registry_bytes().is_none());
}

#[test]
fn differing_brief_on_rerun_is_refused_and_changes_nothing() {
    let fx = Fx::new("ts-brief-differs");
    let main = fx.registered("api", "api", true);
    let first = fx.vibe(&main, &["task", "start", ID, "--brief", "one"]);
    assert_eq!(first.code, 0, "{}", first.stderr);
    let (tree, registry) = (snapshot(&fx.ws(ID)), fx.registry_bytes());
    let out = fx.vibe(&main, &["task", "start", ID, "--brief", "two"]);
    assert_eq!(out.code, 1);
    assert!(out.stderr.starts_with("vibe: ") && out.stderr.contains("brief differs"));
    assert_eq!(out.stderr.trim_end().lines().count(), 1, "{}", out.stderr);
    assert_eq!(snapshot(&fx.ws(ID)), tree);
    assert_eq!(fx.registry_bytes(), registry);
}

#[test]
fn rerun_identical_changes_nothing() {
    let fx = Fx::new("ts-rerun");
    let main = fx.registered("api", "api", true);
    let first = fx.vibe(&main, &["task", "start", ID, "--brief", "Fix it"]);
    assert_eq!(first.code, 0, "{}", first.stderr);
    let (tree, registry) = (snapshot(&fx.ws(ID)), fx.registry_bytes());
    let worktrees = git(&main, &["worktree", "list", "--porcelain"]);

    let again = fx.vibe(&main, &["task", "start", ID, "--brief", "Fix it"]);
    assert_eq!(again.code, 0, "{}", again.stderr);
    assert_eq!(
        snapshot(&fx.ws(ID)),
        tree,
        "workspace tree is byte-identical"
    );
    assert_eq!(fx.registry_bytes(), registry, "registry is byte-identical");
    assert_eq!(git(&main, &["worktree", "list", "--porcelain"]), worktrees);
    assert!(
        again
            .text()
            .lines()
            .last()
            .is_some_and(|l| l.starts_with("next: cd "))
    );
}

#[test]
fn rerun_with_extra_repo_adds_only_that_repo() {
    let fx = Fx::new("ts-extra");
    let api = fx.registered("api", "api", true);
    fx.registered("web", "web", false);
    let first = fx.vibe(&api, &["task", "start", ID, "--repo", "api"]);
    assert_eq!(first.code, 0, "{}", first.stderr);

    let ws = fx.ws(ID);
    fs::write(ws.join("api/local-note.txt"), "keep me").unwrap();
    let api_before = snapshot(&ws.join("api"));
    let created = fx.entry(ID)["created"].clone();
    assert!(!ws.join("web").exists());

    let out = fx.vibe(
        &api,
        &["task", "start", ID, "--repo", "api", "--repo", "web"],
    );
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(branch_of(&ws.join("web")), format!("task/{ID}"));
    assert_eq!(
        snapshot(&ws.join("api")),
        api_before,
        "existing repo untouched"
    );

    let entry = fx.entry(ID);
    assert_eq!(entry["state"], "ready");
    assert_eq!(entry["created"], created);
    let names: Vec<&str> = entry["repos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["api", "web"]);
    let agents = fs::read_to_string(ws.join("AGENTS.md")).unwrap();
    assert!(
        agents.contains("web"),
        "blocks re-rendered with the new repo"
    );
    assert!(ws.join("web/.vibe/run").is_dir());
}

#[test]
fn duplicate_id_different_request_refused() {
    let fx = Fx::new("ts-dup");
    let main = fx.registered("api", "api", true);
    let first = fx.vibe(&main, &["task", "start", ID]);
    assert_eq!(first.code, 0, "{}", first.stderr);
    let (tree, registry) = (snapshot(&fx.ws(ID)), fx.registry_bytes());

    for extra in [
        vec!["--branch", "other/branch"],
        vec!["--from", "HEAD~0", "--branch", "task/login-fix"],
    ] {
        let mut args = vec!["task", "start", ID];
        args.extend(extra.iter());
        let out = fx.vibe(&main, &args);
        assert_eq!(out.code, 1, "{args:?}: {}", out.stderr);
        assert!(out.stderr.starts_with("vibe: "), "{}", out.stderr);
        assert_eq!(out.stderr.trim_end().lines().count(), 1, "{}", out.stderr);
    }
    assert_eq!(snapshot(&fx.ws(ID)), tree);
    assert_eq!(fx.registry_bytes(), registry);
}

#[test]
fn partial_create_resumes() {
    let fx = Fx::new("ts-partial");
    let api = fx.registered("api", "api", true);
    let web = fx.registered("web", "web", false);
    let args = ["task", "start", ID, "--repo", "api", "--repo", "web"];
    let first = fx.vibe(&fx.plain_dir(), &args);
    assert_eq!(first.code, 0, "{}", first.stderr);

    // Leave the shape an interrupted start leaves: `creating`, and one worktree missing.
    let ws = fx.ws(ID);
    git(
        &web,
        &[
            "worktree",
            "remove",
            "--force",
            ws.join("web").to_str().unwrap(),
        ],
    );
    let path = fx.store().join("workspaces.json");
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"state\": \"ready\""));
    fs::write(
        &path,
        text.replace("\"state\": \"ready\"", "\"state\": \"creating\""),
    )
    .unwrap();
    assert!(!ws.join("web").exists());

    let again = fx.vibe(&fx.plain_dir(), &args);
    assert_eq!(again.code, 0, "{}", again.stderr);
    assert_eq!(branch_of(&ws.join("web")), format!("task/{ID}"));
    assert_eq!(branch_of(&ws.join("api")), format!("task/{ID}"));
    assert_eq!(fx.entry(ID)["state"], "ready");
    assert_eq!(
        git(&api, &["worktree", "list", "--porcelain"])
            .matches("worktree ")
            .count(),
        2,
        "api's worktree was not duplicated"
    );
}

#[test]
fn resume_accepts_a_checkout_folder_made_again() {
    let fx = Fx::new("ts-again");
    fx.registered("api", "api", true);
    let args = ["task", "start", ID, "--repo", "api"];
    let first = fx.vibe(&fx.plain_dir(), &args);
    assert_eq!(first.code, 0, "{}", first.stderr);

    // Same Git registration, new folder: both exist at once, so the inode must differ.
    let (checkout, copy) = (fx.ws(ID).join("api"), fx.ws(ID).join("copy"));
    fs::create_dir(&copy).unwrap();
    for entry in fs::read_dir(&checkout).unwrap() {
        let entry = entry.unwrap();
        fs::rename(entry.path(), copy.join(entry.file_name())).unwrap();
    }
    fs::remove_dir(&checkout).unwrap();
    fs::rename(&copy, &checkout).unwrap();

    let again = fx.vibe(&fx.plain_dir(), &args);
    assert_eq!(again.code, 0, "{}", again.stderr);
    assert_eq!(branch_of(&checkout), format!("task/{ID}"));
}

#[test]
fn duplicate_repo_folder_names_refused_before_any_worktree() {
    let fx = Fx::new("ts-dupname");
    let one = fx.registered("one", "same", false);
    let two = fx.registered("two", "same", false);
    let (id_one, id_two) = {
        let out = fx.vibe(&fx.plain_dir(), &["spec", "project", "list"]);
        let value: Value = serde_json::from_slice(&out.stdout).unwrap();
        let ids: Vec<String> = value["projects"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["id"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(ids.len(), 2, "{value}");
        (ids[0].clone(), ids[1].clone())
    };
    let out = fx.vibe(
        &fx.plain_dir(),
        &["task", "start", ID, "--repo", &id_one, "--repo", &id_two],
    );
    assert_eq!(out.code, 1, "{}", out.stderr);
    assert!(out.stderr.starts_with("vibe: "), "{}", out.stderr);
    assert_eq!(out.stderr.trim_end().lines().count(), 1, "{}", out.stderr);
    assert!(!fx.ws(ID).exists(), "no worktree or folder was created");
    assert!(fx.registry_bytes().is_none());
    for main in [&one, &two] {
        assert_eq!(
            git(main, &["worktree", "list", "--porcelain"])
                .matches("worktree ")
                .count(),
            1
        );
    }

    // A name that is ambiguous on its own is refused the same way.
    let out = fx.vibe(&fx.plain_dir(), &["task", "start", ID, "--repo", "same"]);
    assert_eq!(out.code, 1, "{}", out.stderr);
    assert!(!fx.ws(ID).exists());
}

#[test]
fn reserved_repo_folder_names_refused() {
    let fx = Fx::new("ts-reserved");
    for name in ["spec", ".vibe", ".agents"] {
        fx.registered(&format!("r{}", name.trim_start_matches('.')), name, false);
        let out = fx.vibe(&fx.plain_dir(), &["task", "start", ID, "--repo", name]);
        assert_eq!(out.code, 1, "{name}: {}", out.stderr);
        assert!(out.stderr.starts_with("vibe: "), "{}", out.stderr);
        assert_eq!(out.stderr.trim_end().lines().count(), 1, "{}", out.stderr);
        assert!(!fx.ws(ID).exists(), "{name}");
        assert!(fx.registry_bytes().is_none(), "{name}");
    }
}

#[test]
fn path_collision_is_refused_before_the_registry_is_written() {
    let fx = Fx::new("ts-collide");
    let main = fx.registered("api", "api", false);
    fs::create_dir_all(fx.ws(ID).join("api")).unwrap();
    fs::write(fx.ws(ID).join("api/precious.txt"), "mine").unwrap();
    let out = fx.vibe(&main, &["task", "start", ID]);
    assert_eq!(out.code, 1, "{}", out.stderr);
    assert!(out.stderr.starts_with("vibe: "), "{}", out.stderr);
    assert_eq!(out.stderr.trim_end().lines().count(), 1, "{}", out.stderr);
    assert_eq!(
        fs::read_to_string(fx.ws(ID).join("api/precious.txt")).unwrap(),
        "mine"
    );
    assert!(fx.registry_bytes().is_none());
}

#[test]
fn non_git_cwd_without_repo_exits_1_one_line() {
    let fx = Fx::new("ts-nogit");
    let out = fx.vibe(&fx.plain_dir(), &["task", "start", ID]);
    assert_eq!(out.code, 1, "{}", out.stderr);
    assert!(out.stderr.starts_with("vibe: "), "{}", out.stderr);
    assert_eq!(out.stderr.trim_end().lines().count(), 1, "{}", out.stderr);
    assert!(!fx.ws(ID).exists());
    assert!(fx.registry_bytes().is_none());
}

#[cfg(unix)]
#[test]
fn symlinked_store_reports_the_real_cause_not_unregistered() {
    let fx = Fx::new("ts-symstore");
    let real = fx.base.join("real-store");
    fs::create_dir_all(&real).unwrap();
    let link = fx.base.join("link-store");
    std::os::unix::fs::symlink(&real, &link).unwrap();

    let mut cmd = fx.command(&fx.unregistered("loose"));
    cmd.env("VIBE_STORE", &link).args(["task", "start", ID]);
    let o = output(&mut cmd).unwrap();
    let stderr = String::from_utf8_lossy(&o.stderr);
    let cause = "symlink in managed storage path";
    assert_eq!(o.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains(cause), "{stderr}");
    assert!(!stderr.contains("not registered"), "{stderr}");
    assert!(!fx.ws(ID).exists());
}

#[test]
fn unregistered_repo_exits_1_with_advice() {
    let fx = Fx::new("ts-unreg");
    let main = fx.unregistered("loose");
    let out = fx.vibe(&main, &["task", "start", ID]);
    assert_eq!(out.code, 1, "{}", out.stderr);
    assert!(
        out.stderr
            .contains("not registered: run vibe spec project init --mode repo-first"),
        "{}",
        out.stderr
    );
    assert!(out.stderr.contains("global-first"), "{}", out.stderr);
    assert_eq!(out.stderr.trim_end().lines().count(), 1, "{}", out.stderr);

    let named = fx.vibe(&main, &["task", "start", ID, "--repo", "nosuch"]);
    assert_eq!(named.code, 1, "{}", named.stderr);
    assert!(
        named
            .stderr
            .contains("not registered: run vibe spec project init --mode repo-first"),
        "{}",
        named.stderr
    );
    assert!(!fx.ws(ID).exists());
    assert!(fx.registry_bytes().is_none());
}

#[test]
fn detached_head_without_from_exits_2() {
    let fx = Fx::new("ts-detached");
    let main = fx.registered("api", "api", false);
    git(&main, &["checkout", "-q", "--detach"]);
    let out = fx.vibe(&main, &["task", "start", ID]);
    assert_eq!(out.code, 2, "{}", out.stderr);
    assert!(
        out.stderr.contains("detached HEAD in api") && out.stderr.contains("--from"),
        "{}",
        out.stderr
    );
    assert_eq!(out.stderr.trim_end().lines().count(), 1, "{}", out.stderr);
    assert!(!fx.ws(ID).exists());
    assert!(fx.registry_bytes().is_none());

    let ok = fx.vibe(&main, &["task", "start", ID, "--from", "main"]);
    assert_eq!(ok.code, 0, "{}", ok.stderr);
    assert_eq!(fx.entry(ID)["repos"][0]["base"], "main");
    assert_eq!(branch_of(&fx.ws(ID).join("api")), format!("task/{ID}"));
}

#[test]
fn unresolvable_from_is_refused() {
    let fx = Fx::new("ts-badfrom");
    let main = fx.registered("api", "api", false);
    let out = fx.vibe(&main, &["task", "start", ID, "--from", "no-such-ref"]);
    assert_eq!(out.code, 1, "{}", out.stderr);
    assert_eq!(out.stderr.trim_end().lines().count(), 1, "{}", out.stderr);
    assert!(!fx.ws(ID).exists());
    assert!(fx.registry_bytes().is_none());
}

#[test]
fn invalid_id_exits_2_and_writes_nothing() {
    let fx = Fx::new("ts-badid");
    let main = fx.registered("api", "api", false);
    let long = "a".repeat(64);
    for bad in ["..", "a/b", "Bad", "trailing-", long.as_str()] {
        let out = fx.vibe(&main, &["task", "start", bad]);
        assert_eq!(out.code, 2, "{bad:?}: {}", out.stderr);
        assert!(out.stderr.starts_with("vibe: "), "{}", out.stderr);
    }
    let out = fx.vibe(&main, &["task", "start", "--", "-x"]);
    assert_eq!(out.code, 2, "{}", out.stderr);
    assert!(!fx.ws_root().exists(), "no folder was created");
    assert!(fx.registry_bytes().is_none());
    assert_eq!(
        git(&main, &["worktree", "list", "--porcelain"])
            .matches("worktree ")
            .count(),
        1
    );
}

#[test]
fn concurrent_starts_same_id_one_wins() {
    let fx = Fx::new("ts-race");
    let main = fx.registered("api", "api", true);
    let spawn = || {
        let mut cmd = fx.command(&main);
        cmd.args(["task", "start", ID, "--brief", "race"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        spawn_guarded(&mut cmd).unwrap()
    };
    let (a, b) = (spawn(), spawn());
    let outs = [a.wait_with_output().unwrap(), b.wait_with_output().unwrap()];

    let created = outs
        .iter()
        .filter(|o| String::from_utf8_lossy(&o.stdout).starts_with("created "))
        .count();
    assert_eq!(created, 1, "exactly one creates: {outs:?}");
    for o in &outs {
        let code = o.status.code().unwrap_or(-1);
        let stderr = String::from_utf8_lossy(&o.stderr);
        assert!(
            code == 0 || (code == 1 && stderr.trim_end().lines().count() == 1),
            "the loser resumes or refuses cleanly: {code} {stderr}"
        );
    }
    let entry = fx.entry(ID);
    assert_eq!(entry["state"], "ready");
    assert_eq!(fx.registry()["workspaces"].as_array().unwrap().len(), 1);
    assert_eq!(entry["repos"].as_array().unwrap().len(), 1);
    let listing = git(&main, &["worktree", "list", "--porcelain"]);
    assert_eq!(
        listing
            .matches(fx.ws(ID).join("api").to_str().unwrap())
            .count(),
        1,
        "{listing}"
    );
    assert_eq!(branch_of(&fx.ws(ID).join("api")), format!("task/{ID}"));
}

// Task 2: the old verbs keep using the owned workspace lifecycle after registry upgrade.
#[test]
fn task_to_pr_owned_five_verbs_keep_legacy_behavior() {
    let fx = Fx::new("owned-after-register");
    let main = fx.registered("api", "api", true);
    for id in [
        "old-remove",
        "old-archive",
        "legacy-remove",
        "legacy-archive",
    ] {
        let out = fx.vibe(&main, &["task", "start", id]);
        assert_eq!(out.code, 0, "{}", out.stderr);
    }
    let mut legacy = fx.registry();
    assert_eq!(legacy["v"], 2);
    legacy["v"] = 1.into();
    for row in legacy["workspaces"].as_array_mut().unwrap() {
        let row = row.as_object_mut().unwrap();
        assert_eq!(row.remove("ownership").unwrap(), "owned");
        assert!(row.remove("root_identity").unwrap().is_object());
        assert_eq!(
            row.remove("identities").unwrap().as_array().unwrap().len(),
            1
        );
    }
    // Replay the shipped registry format as it actually existed.
    fs::write(fx.store().join("workspaces.json"), legacy.to_string()).unwrap();
    for args in [
        &["task", "list", "--json"][..],
        &["task", "status", "legacy-remove", "--json"],
        &["task", "remove", "legacy-remove"],
        &["task", "archive", "legacy-archive"],
    ] {
        let out = fx.vibe(&fx.plain_dir(), args);
        assert_eq!(out.code, 0, "{args:?}: {}", out.stderr);
    }
    assert_eq!(fx.registry()["v"], 1);
    let resumed = fx.vibe(
        &fx.plain_dir(),
        &["task", "start", "old-remove", "--repo", "api"],
    );
    assert_eq!(resumed.code, 0, "{}", resumed.stderr);
    assert_eq!(fx.registry()["v"], 2);
    for args in [
        &["task", "list", "--json"][..],
        &["task", "status", "old-remove", "--json"],
        &["task", "start", "old-remove", "--repo", "api"],
        &["task", "remove", "old-remove"],
        &["task", "archive", "old-archive"],
    ] {
        let out = fx.vibe(&fx.plain_dir(), args);
        assert_eq!(out.code, 0, "{args:?}: {}", out.stderr);
    }
    assert!(!fx.ws("old-remove").exists());
    assert!(!fx.ws("old-archive").exists());
    assert!(fx.registry()["workspaces"].as_array().unwrap().is_empty());
}

// #266: 0.9.0 could reserve an existing checkout with `task register`. Such a row must not
// stop any verb; it is named once per listing and dropped by the next registry write.
#[test]
fn a_leftover_register_row_is_ignored_and_dropped() {
    let fx = Fx::new("leftover-register");
    let main = fx.registered("api", "api", true);
    let out = fx.vibe(&fx.plain_dir(), &["task", "start", "kept", "--repo", "api"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let before = fx.registry();
    let mut left = before.clone();
    let dir = |path: &Path| serde_json::json!({"path": path, "device": 1, "inode": 1});
    left["workspaces"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "id": "login-fix", "root": main, "branch": "main",
            "created": "2026-12-21T10:00:00Z", "state": "ready", "ownership": "external",
            "repos": [{"name": "api", "project": "api", "base": "main", "path": main,
                "spec_mode": "global-first", "main_checkout": main}],
            "registration": {"v": 1, "reservation": "r1", "recipe": "feature",
                "feature": "login-fix", "outcome": "draft", "source": null,
                "checkout": {"directory": dir(&main), "git_dir": dir(&main.join(".git")),
                    "common": dir(&main.join(".git"))},
                "base_commit": "a".repeat(40), "base_ref": "refs/heads/main",
                "guided": {"run_id": "run-1", "released": false}},
            "delivery": [],
        }));
    fs::write(fx.store().join("workspaces.json"), left.to_string()).unwrap();
    for args in [
        &["task", "list", "--json"][..],
        &["task", "status", "kept", "--json"],
    ] {
        let out = fx.vibe(&fx.plain_dir(), args);
        assert_eq!(out.code, 0, "{args:?}: {}", out.stderr);
        assert_eq!(out.stderr.lines().count(), 1, "{}", out.stderr);
        assert!(out.stderr.contains("login-fix"), "{}", out.stderr);
        let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(doc["workspaces"].as_array().unwrap().len(), 1);
    }
    assert_eq!(fx.registry(), left, "reading changes nothing");
    let out = fx.vibe(&fx.plain_dir(), &["task", "remove", "kept"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(fx.registry()["workspaces"].as_array().unwrap().is_empty());
    assert!(main.is_dir());
    // The id is free again.
    let out = fx.vibe(
        &fx.plain_dir(),
        &["task", "start", "login-fix", "--repo", "api"],
    );
    assert_eq!(out.code, 0, "{}", out.stderr);
}

#[test]
fn a_new_workspace_keeps_its_plans_where_the_tools_read_them() {
    let fx = Fx::new("ts-plans-visible");
    fx.registered("api", "api", true);
    let args = ["task", "start", "x", "--repo", "api", "--brief", "b"];
    let out = fx.vibe(&fx.plain_dir(), &args);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let ws = fx.ws("x");
    let printed = fs::read_to_string(ws.join("AGENTS.md")).unwrap();
    for (dir, printed_name, name, text) in [
        (
            "specs",
            "YYYY-MM-DD-<topic>-design.md",
            "2026-12-25-x-design.md",
            "# X\n",
        ),
        (
            "plans",
            "YYYY-MM-DD-<feature>.md",
            "2026-12-25-x.md",
            "# X plan\n\n**Spec:** docs/superpowers/specs/2026-12-25-x-design.md\n\n### Task 1: a\n\n- [x] **Step 1: b**\n",
        ),
    ] {
        let folder = ws.join("docs/superpowers").join(dir);
        let path = format!("`{}/{printed_name}`", folder.display());
        assert!(printed.contains(&path), "{path}: {printed}");
        fs::write(folder.join(name), text).unwrap();
    }

    let out = fx.vibe(&ws, &["spec", "feature", "status", "--json"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    let row = doc["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["feature"] == "x")
        .unwrap_or_else(|| panic!("no feature x: {doc}"));
    assert_eq!(row["done"], 1, "{doc}");
    let out = fx.vibe(&ws, &["flow", "status"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(out.text().contains("artifact: present"), "{}", out.text());
}

#[test]
fn a_name_clash_stops_the_move_before_the_first_file() {
    let fx = Fx::new("ts-move-clash");
    fx.registered("api", "api", true);
    fx.registered("web", "web", false);
    let start = ["task", "start", ID, "--repo", "api"];
    assert_eq!(fx.vibe(&fx.plain_dir(), &start).code, 0);
    let ws = fx.ws(ID);
    let old = ws.join("spec/docs/superpowers/plans");
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("a.md"), "old a\n").unwrap();
    fs::write(old.join("b.md"), "old b\n").unwrap();
    fs::write(ws.join("docs/superpowers/plans/a.md"), "new a\n").unwrap();
    let before = (snapshot(&ws), fx.registry_bytes());

    // Also when the same call would add a repository: the refusal comes before the registry.
    for extra in [&[][..], &["--repo", "web"][..]] {
        let args = [&start[..], extra].concat();
        let out = fx.vibe(&fx.plain_dir(), &args);
        assert_eq!(out.code, 1, "{}", out.stderr);
        assert_eq!(out.stderr.trim_end().lines().count(), 1, "{}", out.stderr);
        assert!(
            out.stderr
                .contains(ws.join("docs/superpowers/plans/a.md").to_str().unwrap()),
            "{}",
            out.stderr
        );
        assert_eq!((snapshot(&ws), fx.registry_bytes()), before);
    }
}

#[test]
fn a_docs_repository_cannot_join_a_workspace_that_keeps_plans_there() {
    let fx = Fx::new("ts-docs-joins");
    fx.registered("api", "api", true);
    fx.registered("handbook", "docs", false);
    let start = ["task", "start", ID, "--repo", "api"];
    assert_eq!(fx.vibe(&fx.plain_dir(), &start).code, 0);
    let ws = fx.ws(ID);
    let before = (snapshot(&ws), fx.registry_bytes());

    let join = ["task", "start", ID, "--repo", "docs"];
    let out = fx.vibe(&fx.plain_dir(), &join);
    assert_eq!(out.code, 1);
    assert_eq!(
        out.stderr,
        "vibe: the workspace keeps its designs and plans in docs; a repository named docs cannot be added\n"
    );
    assert_eq!((snapshot(&ws), fx.registry_bytes()), before);
}

#[test]
fn a_docs_repository_can_join_a_workspace_that_keeps_plans_in_the_old_place() {
    let fx = Fx::new("ts-docs-joins-old");
    fx.registered("api", "api", true);
    let docs = fx.registered("handbook", "docs", false);
    fs::create_dir_all(docs.join("superpowers")).unwrap();
    fs::write(docs.join("superpowers/own.md"), "own\n").unwrap();
    commit_all(&docs, "own plans");
    let start = ["task", "start", ID, "--repo", "api"];
    assert_eq!(fx.vibe(&fx.plain_dir(), &start).code, 0);
    let ws = fx.ws(ID);
    let plan = ws.join("spec/docs/superpowers/plans/a.md");
    fs::create_dir_all(ws.join("spec/docs")).unwrap();
    fs::rename(
        ws.join("docs/superpowers"),
        ws.join("spec/docs/superpowers"),
    )
    .unwrap();
    fs::remove_dir(ws.join("docs")).unwrap();
    fs::write(&plan, "a\n").unwrap();

    // The re-run finds the repository's own `superpowers` folder and is not refused by it.
    for _ in 0..2 {
        let join = ["task", "start", ID, "--repo", "docs"];
        let out = fx.vibe(&fx.plain_dir(), &join);
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert_eq!(fs::read_to_string(&plan).unwrap(), "a\n");
        assert_eq!(git(&ws.join("docs"), &["status", "--porcelain"]), "");
    }
}

#[test]
fn a_start_that_moves_plans_says_so_once() {
    let fx = Fx::new("ts-move-says");
    fx.registered("api", "api", true);
    let start = ["task", "start", ID, "--repo", "api"];
    let first = fx.vibe(&fx.plain_dir(), &start);
    assert_eq!(first.code, 0, "{}", first.stderr);
    assert!(!first.text().contains("moved"), "{}", first.text());
    let quiet = fx.vibe(&fx.plain_dir(), &start).text();

    let old = fx.ws(ID).join("spec/docs/superpowers/plans");
    fs::create_dir_all(&old).unwrap();
    for name in ["a.md", "b.md", "c.md"] {
        fs::write(old.join(name), "x\n").unwrap();
    }
    let moving = fx.vibe(&fx.plain_dir(), &start);
    assert_eq!(moving.code, 0, "{}", moving.stderr);
    let line = "advice: moved 3 files from spec/docs/superpowers to docs/superpowers";
    assert!(lines(&moving.text()).contains(&line), "{}", moving.text());
    assert_eq!(fx.vibe(&fx.plain_dir(), &start).text(), quiet);
}

#[test]
fn finder_files_do_not_hold_the_move_back() {
    let fx = Fx::new("ts-move-finder");
    fx.registered("api", "api", true);
    let start = ["task", "start", ID, "--repo", "api"];
    assert_eq!(fx.vibe(&fx.plain_dir(), &start).code, 0);
    let ws = fx.ws(ID);
    let old = ws.join("spec/docs/superpowers/plans");
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("a.md"), "a\n").unwrap();
    for folder in [
        "spec/docs",
        "spec/docs/superpowers",
        "spec/docs/superpowers/plans",
    ] {
        fs::write(ws.join(folder).join(".DS_Store"), "old").unwrap();
    }
    fs::write(ws.join("docs/superpowers/plans/.DS_Store"), "new").unwrap();

    let out = fx.vibe(&fx.plain_dir(), &start);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(out.text().contains("moved 1 files"), "{}", out.text());
    assert!(ws.join("docs/superpowers/plans/a.md").is_file());
    assert!(!ws.join("spec/docs").exists(), "the old folders are gone");
}
