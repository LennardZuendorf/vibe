#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Bootstrap of a task workspace: the root tree, the AGENTS.md blocks, the cursor seed and
//! the per-repo run directories, over real git scratch repositories.
mod common;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use common::git::{commit_all, git, init_repo};
use vibe::paths::Paths;
use vibe::workspace::bootstrap;
use vibe::workspace::registry::{Entry, Repo, State};
use vibe_core::dirs::Env;
use vibe_core::markers::{self, Style};
use vibe_core::testscratch::scratch;

const ID: &str = "login-fix";

/// The real flow data shipped by this repository, copied into a fixture repo.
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

/// Puts the data `FlowPaths` needs into `repo/.agents/skills/vibe` and commits it.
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

struct Fixture {
    base: PathBuf,
    env: Env,
    paths: Paths,
    root: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        let base = scratch("vibe", name).to_path_buf();
        let env = Env::new(
            [
                ("HOME".to_string(), base.display().to_string()),
                (
                    "VIBE_STORE".to_string(),
                    base.join("store").display().to_string(),
                ),
                (
                    "VIBE_WORKSPACES".to_string(),
                    base.join("ws").display().to_string(),
                ),
            ],
            false,
        );
        let paths = Paths::from_env(&env).unwrap();
        let root = base.join("ws").join(ID);
        fs::create_dir_all(&root).unwrap();
        Fixture {
            base,
            env,
            paths,
            root,
        }
    }

    /// A main checkout `<base>/main/<name>` plus its worktree `<root>/<name>` on the task branch.
    fn repo(&self, name: &str, flow: bool) -> Repo {
        let main = self.base.join("main").join(name);
        init_repo(&main);
        if flow {
            add_flow_data(&main);
        }
        let path = self.root.join(name);
        let branch = format!("task/{ID}");
        git(
            &main,
            &["worktree", "add", "-b", &branch, path.to_str().unwrap()],
        );
        Repo {
            name: name.to_string(),
            project: format!("p-{name}"),
            base: "main".to_string(),
            path,
            spec_mode: "repo-first".to_string(),
            main_checkout: main,
        }
    }

    fn entry(&self, repos: Vec<Repo>) -> Entry {
        Entry {
            id: ID.to_string(),
            root: self.root.clone(),
            branch: format!("task/{ID}"),
            created: "2026-11-29T10:00:00Z".to_string(),
            state: State::Creating,
            repos,
        }
    }

    fn run(&self, entry: &Entry, brief: Option<&str>) -> Result<Vec<String>, String> {
        bootstrap::run(&self.env, &self.paths, entry, brief)
    }
}

/// Every path under `dir` with its kind and bytes (or link target), for whole-tree comparison.
fn snapshot(dir: &Path) -> BTreeMap<String, String> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, String>) {
        for item in fs::read_dir(dir).unwrap() {
            let path = item.unwrap().path();
            let rel = path.strip_prefix(base).unwrap().display().to_string();
            let meta = fs::symlink_metadata(&path).unwrap();
            if meta.file_type().is_symlink() {
                out.insert(
                    rel,
                    format!("link {}", fs::read_link(&path).unwrap().display()),
                );
            } else if meta.is_dir() {
                out.insert(rel.clone(), "dir".to_string());
                // A worktree's git dir is not ours to compare.
                if path.file_name().is_some_and(|n| n == ".git") {
                    continue;
                }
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

fn exclude_file(repo: &Repo) -> PathBuf {
    let common = git(&repo.path, &["rev-parse", "--git-common-dir"]);
    let common = PathBuf::from(common.trim());
    let common = if common.is_absolute() {
        common
    } else {
        repo.path.join(common)
    };
    common.join("info/exclude")
}

fn agents_md(fx: &Fixture) -> String {
    fs::read_to_string(fx.root.join("AGENTS.md")).unwrap()
}

fn cursor(fx: &Fixture) -> PathBuf {
    fx.root.join(".vibe/run/flow/state.json")
}

fn flow_state_get(fx: &Fixture) -> String {
    let root = fx.root.to_str().unwrap();
    let (code, stdout, stderr) =
        vibe::flow::run_flow(&fx.root, &["--root", root, "state", "get"], &fx.env);
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&stderr));
    String::from_utf8_lossy(&stdout).into_owned()
}

#[test]
fn bootstrap_creates_expected_tree() {
    let fx = Fixture::new("bs-tree");
    let primary = fx.repo("api", true);
    let other = fx.repo("web", false);
    fs::create_dir_all(primary.path.join("docs/spec")).unwrap();
    fs::write(
        primary.path.join("docs/spec/lessons.md"),
        "# Lessons\n\n### Pin the api version\n\n**Rule:** Pin the api version.\n**Tags:** api, deps\n",
    )
    .unwrap();
    let entry = fx.entry(vec![primary.clone(), other.clone()]);
    let advice = fx.run(&entry, None).unwrap();

    let r = &fx.root;
    assert_eq!(
        fs::read_to_string(r.join(".vibe/spec.json")).unwrap(),
        "{\"root\":\"spec\"}\n"
    );
    for dir in ["specs", "plans"] {
        assert!(
            r.join("docs/superpowers")
                .join(dir)
                .join(".gitkeep")
                .is_file()
        );
    }
    assert!(
        r.join("spec").is_dir(),
        "spec.json names it as the spec root"
    );
    assert!(!r.join("spec/docs").exists());
    assert!(r.join(".vibe/run").is_dir());
    assert!(r.join(".vibe/providers/flow.json").is_file());
    // The flow runs on the binary's embedded data (R31): nothing links a repository's data in.
    assert!(
        fs::symlink_metadata(r.join(".agents")).is_err(),
        "a workspace root needs no .agents tree"
    );
    assert_eq!(
        fs::read_link(r.join("CLAUDE.md")).unwrap(),
        PathBuf::from("AGENTS.md")
    );
    assert!(!r.join("brief.md").exists());
    assert!(!cursor(&fx).exists(), "no brief, so the cursor stays idle");

    let text = agents_md(&fx);
    for owner in ["workspace", "lessons", "flow"] {
        assert!(
            markers::find(&text, Style::Html, owner).unwrap().is_some(),
            "missing block {owner}"
        );
    }
    assert!(text.contains("## What this is"));
    assert!(text.contains("Pin the api version"), "{text}");
    for fragment in ["05-workspace.md", "07-lessons.md", "20-flow.md"] {
        assert!(r.join(".vibe/run/agents-md").join(fragment).is_file());
    }

    for repo in [&primary, &other] {
        assert!(repo.path.join(".vibe/run").is_dir());
        fs::write(repo.path.join(".vibe/run/probe"), "x").unwrap();
        // Only this test's own untracked `docs/` fixture may show; nothing of bootstrap's.
        let status = git(&repo.path, &["status", "--porcelain"]);
        assert!(
            status.lines().all(|l| l == "?? docs/"),
            "{}: .vibe/run must be ignored and no tracked file touched: {status}",
            repo.name
        );
        let exclude = fs::read_to_string(exclude_file(repo)).unwrap();
        assert_eq!(exclude.lines().filter(|l| *l == "/.vibe/run/").count(), 1);
    }

    assert_eq!(
        advice,
        vec!["advice: no spec root in web — its lessons were skipped".to_string()]
    );
}

/// A `.vibe/spec.json` root that steps outside the repository — a layout `vibe-spec` supports
/// and reads — still feeds the repo's lessons into the task's AGENTS.md.
#[test]
fn a_configured_root_outside_the_repo_feeds_its_lessons() {
    let fx = Fixture::new("bs-spec-outside");
    let primary = fx.repo("api", true);
    // `../shared/spec` from the repo worktree, which is `<base>/ws/<id>/api`.
    let shared = fx.root.join("shared/spec");
    fs::create_dir_all(&shared).unwrap();
    fs::write(
        shared.join("lessons.md"),
        "# Lessons\n\n### Shared pin\n\n**Rule:** Pin the shared api version.\n**Tags:** api\n",
    )
    .unwrap();
    fs::create_dir_all(primary.path.join(".vibe")).unwrap();
    fs::write(
        primary.path.join(".vibe/spec.json"),
        "{\"root\":\"../shared/spec\"}\n",
    )
    .unwrap();
    let entry = fx.entry(vec![primary]);
    let advice = fx.run(&entry, None).unwrap();

    assert!(
        !advice.iter().any(|line| line.contains("no spec root")),
        "the spec root exists: {advice:?}"
    );
    let text = agents_md(&fx);
    assert!(text.contains("Pin the shared api version"), "{text}");
}

/// The legacy `.spec/` layout is a root `vibe-spec` still discovers, so its lessons count too. <!-- literal -->
#[test]
fn a_legacy_dot_spec_root_feeds_its_lessons() {
    let fx = Fixture::new("bs-spec-legacy");
    let primary = fx.repo("api", true);
    fs::create_dir_all(primary.path.join(".spec")).unwrap(); // literal
    fs::write(
        primary.path.join(".spec/lessons.md"), // literal
        "# Lessons\n\n### Legacy layout\n\n**Rule:** Keep the legacy layout's spec root.\n**Tags:** api\n",
    )
    .unwrap();
    let entry = fx.entry(vec![primary]);
    let advice = fx.run(&entry, None).unwrap();

    assert!(
        !advice.iter().any(|line| line.contains("no spec root")),
        "the legacy root exists: {advice:?}"
    );
    let text = agents_md(&fx);
    assert!(
        text.contains("Keep the legacy layout's spec root."),
        "{text}"
    );
}

/// A broken `.vibe/spec.json` is a stated error, never "no spec root": guessing is how a
/// task's AGENTS.md silently loses a repo's lessons.
#[test]
fn a_broken_spec_config_is_an_error_not_a_missing_root() {
    let fx = Fixture::new("bs-spec-broken");
    let primary = fx.repo("api", true);
    fs::create_dir_all(primary.path.join(".vibe")).unwrap();
    fs::write(primary.path.join(".vibe/spec.json"), "{ not json }\n").unwrap();
    let entry = fx.entry(vec![primary]);

    let err = fx.run(&entry, None).unwrap_err();
    assert!(err.contains(".vibe/spec.json"), "{err}");
    assert!(err.contains("not JSON"), "{err}");
}

#[test]
fn task_to_pr_workspace_projection_drops_implicit_grants() {
    // Task 1: the standing instructions identify the artifacts and preserve their ownership.
    let fx = Fixture::new("bs-task-to-pr");
    let primary = fx.repo("api", true);
    let sibling = fx.repo("web", false);
    let entry = fx.entry(vec![primary, sibling]);
    let prose = "# My workspace instructions\n\nKeep this paragraph.\n";
    let brief = "Private brief body.\n";
    let design = "# Private design body\n\nDesign details.\n";
    let plan = "# Private plan body\n\n- [ ] Plan detail.\n";
    let design_path = fx
        .root
        .join("docs/superpowers/specs/2026-12-14-login-design.md");
    let plan_path = fx.root.join("docs/superpowers/plans/2026-12-14-login.md");
    fs::create_dir_all(design_path.parent().unwrap()).unwrap();
    fs::create_dir_all(plan_path.parent().unwrap()).unwrap();
    fs::write(&design_path, design).unwrap();
    fs::write(&plan_path, plan).unwrap();
    fs::write(fx.root.join("AGENTS.md"), prose).unwrap();

    fx.run(&entry, Some(brief)).unwrap();
    let instructions = agents_md(&fx);
    assert!(instructions.starts_with(prose));
    let fragment = fs::read_to_string(fx.root.join(".vibe/run/agents-md/05-workspace.md")).unwrap();
    for projection in [&instructions, &fragment] {
        for removed in [
            "Commit, push and open pull requests",
            "nothing needs approving first",
            "edit its box",
            "Private brief body",
            "Private design body",
            "Private plan body",
        ] {
            assert!(
                !projection.contains(removed),
                "standing instructions include {removed}"
            );
        }
        assert!(projection.contains("Start from `brief.md`"));
        assert!(projection.contains(design_path.to_str().unwrap()));
        assert!(projection.contains(plan_path.parent().unwrap().to_str().unwrap()));
        assert!(projection.contains("task/login-fix"));
        assert!(projection.contains("| `api/` |") && projection.contains("| `web/` |"));
    }
    assert_eq!(
        fs::read(fx.root.join("brief.md")).unwrap(),
        brief.as_bytes()
    );
    assert_eq!(fs::read(&design_path).unwrap(), design.as_bytes());
    assert_eq!(fs::read(&plan_path).unwrap(), plan.as_bytes());
    let before = snapshot(&fx.root);
    fx.run(&entry, None).unwrap();
    assert_eq!(snapshot(&fx.root), before);
}

#[test]
fn second_run_is_byte_identical() {
    let fx = Fixture::new("bs-idem");
    let primary = fx.repo("api", true);
    let other = fx.repo("web", false);
    let entry = fx.entry(vec![primary.clone(), other.clone()]);
    let first_advice = fx.run(&entry, Some("Fix the login redirect.\n")).unwrap();
    let before = snapshot(&fx.root);
    let exclude_before = fs::read(exclude_file(&primary)).unwrap();

    let second_advice = fx.run(&entry, Some("Fix the login redirect.\n")).unwrap();
    assert_eq!(snapshot(&fx.root), before);
    assert_eq!(fs::read(exclude_file(&primary)).unwrap(), exclude_before);
    assert_eq!(first_advice, second_advice);

    // A resume without the brief argument keeps the stored brief and the same instructions.
    fx.run(&entry, None).unwrap();
    assert_eq!(snapshot(&fx.root), before);
}

#[test]
fn never_seeds_over_existing_cursor() {
    let fx = Fixture::new("bs-cursor");
    let primary = fx.repo("api", true);
    let entry = fx.entry(vec![primary]);
    fs::create_dir_all(cursor(&fx).parent().unwrap()).unwrap();
    let existing = "{\n  \"flow\": \"feature\",\n  \"phase\": \"plan\",\n  \"feature\": \"other\",\n  \"updated\": \"2026-01-01T00:00:00Z\"\n}\n";
    fs::write(cursor(&fx), existing).unwrap();

    fx.run(&entry, Some("Fix the login redirect.\n")).unwrap();
    assert_eq!(fs::read_to_string(cursor(&fx)).unwrap(), existing);
    assert!(fx.root.join("brief.md").is_file());
}

#[test]
fn resume_without_a_brief_does_not_seed_a_missing_cursor() {
    let fx = Fixture::new("bs-resume-nobrief");
    let primary = fx.repo("api", true);
    let entry = fx.entry(vec![primary]);
    fx.run(&entry, Some("Fix the login redirect.\n")).unwrap();
    assert!(cursor(&fx).is_file(), "the first run seeds the cursor");
    fs::remove_file(cursor(&fx)).unwrap();

    // brief.md is still there, but this run was given no brief: design 5.5 seeds only on a brief.
    fx.run(&entry, None).unwrap();
    assert!(fx.root.join("brief.md").is_file(), "the stored brief stays");
    assert!(
        !cursor(&fx).exists(),
        "a resume without --brief must not seed the cursor"
    );
}

#[test]
fn a_repository_without_flow_data_still_gets_the_workspace_flow() {
    // The layout `vibe install --local` sets up creates no `.agents/` at all (issue #157). The
    // flow must come from the binary's embedded data (R31) instead of skipping the flow half.
    let fx = Fixture::new("bs-noflow");
    let primary = fx.repo("api", false);
    let entry = fx.entry(vec![primary.clone()]);
    let advice = fx.run(&entry, Some("Fix the login redirect.\n")).unwrap();

    assert!(
        !advice.iter().any(|a| a.contains("flow")),
        "a repo with no flow data is not advice any more: {advice:?}"
    );
    assert!(fx.root.join(".vibe/providers/flow.json").is_file());
    assert!(
        cursor(&fx).is_file(),
        "the flow half ran and seeded the cursor"
    );
    let state = flow_state_get(&fx);
    assert!(state.contains("\"phase\": \"design\""), "{state}");
    assert!(state.contains(&format!("\"feature\": \"{ID}\"")), "{state}");
    assert!(
        fs::symlink_metadata(fx.root.join(".agents")).is_err(),
        "no repository data is linked into the root"
    );
    let text = agents_md(&fx);
    assert!(
        markers::find(&text, Style::Html, "flow").unwrap().is_some(),
        "the flow block is rendered from the embedded policy: {text}"
    );
    // The rest of the workspace is still provisioned.
    assert!(fx.root.join(".vibe/spec.json").is_file());
    assert!(fx.root.join("brief.md").is_file());
    assert!(primary.path.join(".vibe/run").is_dir());
}

#[test]
fn brief_seeds_feature_design_cursor() {
    let fx = Fixture::new("bs-brief");
    let primary = fx.repo("api", true);
    let entry = fx.entry(vec![primary]);
    fx.run(&entry, Some("Fix the login redirect.\n")).unwrap();

    assert_eq!(
        fs::read_to_string(fx.root.join("brief.md")).unwrap(),
        "Fix the login redirect.\n"
    );
    assert!(cursor(&fx).is_file());
    let state = flow_state_get(&fx);
    assert!(state.contains("\"phase\": \"design\""), "{state}");
    assert!(state.contains(&format!("\"feature\": \"{ID}\"")), "{state}");
    let projection = agents_md(&fx);
    assert!(projection.contains("Start from `brief.md`"));
    assert!(!projection.contains("Fix the login redirect."));
}

#[test]
fn differing_brief_is_refused() {
    let fx = Fixture::new("bs-differ");
    let primary = fx.repo("api", true);
    let entry = fx.entry(vec![primary]);
    fx.run(&entry, Some("First brief.\n")).unwrap();
    let before = snapshot(&fx.root);

    let err = fx.run(&entry, Some("A different brief.\n")).unwrap_err();
    assert_eq!(
        err,
        format!("brief differs — edit {}/brief.md", fx.root.display())
    );
    assert_eq!(snapshot(&fx.root), before, "a refused run changes nothing");
    // The same brief is a no-op, not an error.
    fx.run(&entry, Some("First brief.\n")).unwrap();
    assert_eq!(snapshot(&fx.root), before);
}

#[test]
fn refuses_a_claude_md_that_is_not_our_link() {
    let fx = Fixture::new("bs-claude-md");
    let primary = fx.repo("api", true);
    let entry = fx.entry(vec![primary]);
    fs::write(fx.root.join("CLAUDE.md"), "mine\n").unwrap();
    let err = fx.run(&entry, None).unwrap_err();
    assert!(err.contains("CLAUDE.md"), "{err}");
    assert_eq!(
        fs::read_to_string(fx.root.join("CLAUDE.md")).unwrap(),
        "mine\n"
    );
}

#[test]
fn a_planted_flow_link_is_left_alone() {
    // Bootstrap no longer owns `<root>/.agents`: a link someone put there is neither followed
    // nor replaced, and the flow still runs on the embedded data.
    let fx = Fixture::new("bs-flow-link");
    let primary = fx.repo("api", true);
    let entry = fx.entry(vec![primary]);
    fs::create_dir_all(fx.root.join(".agents")).unwrap();
    std::os::unix::fs::symlink("/elsewhere", fx.root.join(".agents/flow")).unwrap();
    fx.run(&entry, None).unwrap();
    assert_eq!(
        fs::read_link(fx.root.join(".agents/flow")).unwrap(),
        PathBuf::from("/elsewhere")
    );
    assert!(fx.root.join(".vibe/providers/flow.json").is_file());
}

#[test]
fn spec_project_show_resolves_inside_worktree() {
    let fx = Fixture::new("bs-spec-show");
    let primary = fx.repo("api", true);
    let entry = fx.entry(vec![primary.clone()]);
    fx.run(&entry, None).unwrap();

    let runtime = vibe_spec::Runtime {
        cwd: primary.main_checkout.clone(),
        env: [
            ("HOME", fx.base.to_str().unwrap()),
            ("VIBE_STORE", fx.base.join("store").to_str().unwrap()),
        ]
        .into_iter()
        .map(|(k, v)| (OsString::from(k), OsString::from(v)))
        .collect(),
    };
    let spec = |cwd: &Path, args: &[&str]| {
        let mut runtime = runtime.clone();
        runtime.cwd = cwd.to_path_buf();
        let mut argv = vec![OsString::from("vibe-spec")];
        argv.extend(args.iter().map(OsString::from));
        vibe_spec::run_cli(&argv, &runtime, &mut std::io::empty())
    };
    let init = spec(
        &primary.main_checkout,
        &[
            "project",
            "init",
            "--mode",
            "repo-first",
            "--name",
            "api-proj",
        ],
    );
    assert_eq!(init.exit, 0, "{}", String::from_utf8_lossy(&init.stderr));

    let main_show = spec(&primary.main_checkout, &["project", "show"]);
    assert_eq!(
        main_show.exit,
        0,
        "{}",
        String::from_utf8_lossy(&main_show.stderr)
    );
    let show = spec(&primary.path, &["project", "show"]);
    assert_eq!(show.exit, 0, "{}", String::from_utf8_lossy(&show.stderr));
    let text = String::from_utf8_lossy(&show.stdout);
    assert!(text.contains("api-proj"), "{text}");
    assert_eq!(
        show.stdout, main_show.stdout,
        "same project from a worktree"
    );
}

/// Puts the artifact folders where vibe made them before it kept them at the workspace root.
fn make_old_layout(root: &Path) -> PathBuf {
    let old = root.join("spec/docs/superpowers");
    fs::create_dir_all(old.parent().unwrap()).unwrap();
    fs::rename(root.join("docs/superpowers"), &old).unwrap();
    fs::remove_dir(root.join("docs")).unwrap();
    old
}

#[test]
fn starting_an_old_workspace_again_moves_its_plans() {
    let fx = Fixture::new("bs-move");
    let entry = fx.entry(vec![fx.repo("api", true)]);
    fx.run(&entry, None).unwrap();
    let old = make_old_layout(&fx.root);
    fs::write(old.join("specs/2026-12-14-login-design.md"), "# Design\n").unwrap();
    fs::write(old.join("plans/2026-12-14-login.md"), "- [x] a\r\n\u{e9}\n").unwrap();
    fs::create_dir_all(old.join("plans/deep")).unwrap();
    fs::write(old.join("plans/deep/.gitkeep"), "not empty\n").unwrap();
    std::os::unix::fs::symlink("2026-12-14-login.md", old.join("plans/latest.md")).unwrap();
    fs::write(fx.root.join("spec/product.md"), "# Product\n").unwrap();

    let moved = "moved 4 files from spec/docs/superpowers to docs/superpowers";
    let advice = fx.run(&entry, None).unwrap();
    assert_eq!(
        advice.iter().filter(|l| *l == moved).count(),
        1,
        "{advice:?}"
    );
    let new = fx.root.join("docs/superpowers");
    for (rel, text) in [
        ("specs/2026-12-14-login-design.md", "# Design\n"),
        ("plans/2026-12-14-login.md", "- [x] a\r\n\u{e9}\n"),
        ("plans/deep/.gitkeep", "not empty\n"),
    ] {
        assert_eq!(fs::read_to_string(new.join(rel)).unwrap(), text, "{rel}");
    }
    assert_eq!(
        fs::read_link(new.join("plans/latest.md")).unwrap(),
        Path::new("2026-12-14-login.md"),
        "a link moves as a link"
    );
    assert!(!fx.root.join("spec/docs").exists());
    assert_eq!(
        fs::read_to_string(fx.root.join("spec/product.md")).unwrap(),
        "# Product\n",
        "the spec root stays"
    );
    let text = agents_md(&fx);
    let design = new.join("specs/2026-12-14-login-design.md");
    assert!(
        text.contains(&format!("Current design: `{}`", design.display())),
        "{text}"
    );
    assert!(!text.contains("spec/docs/superpowers"), "{text}");

    let before = snapshot(&fx.root);
    let advice = fx.run(&entry, None).unwrap();
    assert!(!advice.iter().any(|l| l.contains("moved")), "{advice:?}");
    assert_eq!(snapshot(&fx.root), before, "a second run changes nothing");
}

#[test]
fn an_interrupted_move_finishes_on_the_next_run() {
    let fx = Fixture::new("bs-move-interrupted");
    let entry = fx.entry(vec![fx.repo("api", true)]);
    fx.run(&entry, None).unwrap();
    let old = make_old_layout(&fx.root);
    fs::write(old.join("plans/b.md"), "b\n").unwrap();
    let new = fx.root.join("docs/superpowers");
    fs::create_dir_all(new.join("plans")).unwrap();
    fs::write(new.join("plans/a.md"), "a\n").unwrap();

    fx.run(&entry, None).unwrap();
    assert_eq!(fs::read_to_string(new.join("plans/a.md")).unwrap(), "a\n");
    assert_eq!(fs::read_to_string(new.join("plans/b.md")).unwrap(), "b\n");
    assert!(!fx.root.join("spec/docs").exists());
}

#[test]
fn the_move_keeps_other_files_under_the_old_docs_folder() {
    let fx = Fixture::new("bs-move-other");
    let entry = fx.entry(vec![fx.repo("api", true)]);
    fx.run(&entry, None).unwrap();
    make_old_layout(&fx.root);
    fs::write(fx.root.join("spec/docs/notes.md"), "mine\n").unwrap();

    fx.run(&entry, None).unwrap();
    assert!(!fx.root.join("spec/docs/superpowers").exists());
    assert_eq!(
        fs::read_to_string(fx.root.join("spec/docs/notes.md")).unwrap(),
        "mine\n"
    );
}

#[test]
fn a_linked_docs_folder_refuses_before_anything_is_written() {
    for (name, linked) in [
        ("new", "docs"),
        ("new-inner", "docs/superpowers/plans"),
        ("old", "spec/docs"),
        ("old-specs", "spec/docs/superpowers/specs"),
        ("old-plans", "spec/docs/superpowers/plans"),
    ] {
        let fx = Fixture::new(&format!("bs-link-{name}"));
        let entry = fx.entry(vec![fx.repo("api", true)]);
        let outside = fx.base.join("outside");
        fs::create_dir_all(outside.join("superpowers/plans")).unwrap();
        fs::write(outside.join("superpowers/plans/a.md"), "a\n").unwrap();
        let link = fx.root.join(linked);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        if linked.starts_with("spec/docs/superpowers") {
            fs::write(link.with_file_name("loose.md"), "loose\n").unwrap();
        }
        let before = (snapshot(&fx.root), snapshot(&outside));

        let err = fx.run(&entry, None).unwrap_err();
        assert!(err.contains(link.to_str().unwrap()), "{name}: {err}");
        assert_eq!((snapshot(&fx.root), snapshot(&outside)), before, "{name}");
    }
}

#[test]
fn a_repository_named_docs_keeps_the_old_place() {
    let fx = Fixture::new("bs-docs-repo");
    let docs = fx.repo("docs", false);
    fs::create_dir_all(docs.path.join("superpowers/plans")).unwrap();
    fs::write(docs.path.join("superpowers/plans/own.md"), "own\n").unwrap();
    commit_all(&docs.path, "own plans");
    let entry = fx.entry(vec![fx.repo("api", true), docs.clone()]);
    for run in ["first", "second"] {
        fx.run(&entry, None).unwrap();
        for dir in ["specs", "plans"] {
            let keep = fx.root.join("spec/docs/superpowers").join(dir);
            assert!(keep.join(".gitkeep").is_file(), "{run}");
            assert!(
                agents_md(&fx).contains(&format!("`{}/YYYY", keep.display())),
                "{run}"
            );
        }
        assert!(!docs.path.join("superpowers/specs").exists(), "{run}");
        assert_eq!(git(&docs.path, &["status", "--porcelain"]), "", "{run}");
    }
}
