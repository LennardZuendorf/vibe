//! The `vibe:workspace` block of a task workspace's AGENTS.md (design §5.4). A pure function.
//!
//! The voice follows the task-context files other task tools write: plain imperative sentences
//! that tell the agent where it is, where the record lives and what to do next.
use std::fmt::Write as _;
use std::path::Path;

use super::layout::Layout;
use super::registry::Entry;

/// A table cell: the text in code ticks, with `|` escaped.
fn cell(text: &str) -> String {
    format!("`{}`", text.replace('|', "\\|"))
}

/// Renders the block body: eight sections, in a fixed order, with no clock or random input.
///
/// Bootstrap supplies the brief and newest design when present. Only their paths are projected.
/// The design's path is relative to the artifact folder.
pub fn workspace_block(
    entry: &Entry,
    global_spec: &Path,
    brief: Option<&str>,
    spec_entry: Option<(String, String)>,
) -> String {
    let root = entry.root.display().to_string();
    let layout = Layout {
        root: entry.root.clone(),
    };
    let spec_dir = layout.spec_dir().display().to_string();
    let artifacts = layout.artifact_home(&entry.repos).display().to_string();
    let id = &entry.id;
    let mut md = String::new();

    // 1. What this is.
    let _ = write!(
        md,
        "## What this is\n\n\
         You are in the task workspace, not inside a repository. The workspace is `{root}`, \
         for task `{id}`. Each repository below is checked out as a folder here, all on branch \
         `{branch}`.\n\n\
         Get the user's separate approval before committing, pushing or opening a pull request.\n\n",
        branch = entry.branch,
    );

    // 2. The spec.
    let _ = write!(
        md,
        "## The spec\n\n\
         The task's spec root is `{spec_dir}`; its designs and plans are in `{artifacts}`. Both \
         are outside every repository. Read them before you work. \
         Ask the user about open requirements. Follow current Flow orders for design, planning \
         and implementation. Use these absolute paths from any checkout.\n\n\
         - Design: `{artifacts}/specs/YYYY-MM-DD-<topic>-design.md`.\n\n\
         - Plan: `{artifacts}/plans/YYYY-MM-DD-<feature>.md`.\n\n\
         ### Plan progress\n\n\
         Use the current Flow orders to record verified progress. Get the user's plan approval \
         before implementing, and return to planning if the scope changes.\n\n",
    );
    if let [a, b, ..] = entry.repos.as_slice() {
        let (a, b) = (&a.name, &b.name);
        let _ = write!(
            md,
            "### Several repositories\n\n\
             One spec for the task, never one per repository.\n\n\
             - Requirements name the repositories that meet them in square brackets, `[{a}, {b}]`.\n\
             - Contracts between repositories (endpoints, events, schemas) are written once, in \
             the design, each naming the repository that provides it and those that use it.\n\
             - Step files group steps under a first-level `# <repo>` heading, by the \
             repositories' folder names (a second-level one ends at the file's own `## Tasks`), \
             or tag a step `[repo]`. A step that waits on another repository's says \
             `(after <repo> <n>)`, as `(after {a} 2)`.\n\
             - Spec files stay in the folders above; do not write spec files inside a \
             repository's worktree.\n\n",
        );
    }
    if let Some((rel, _)) = spec_entry {
        let _ = write!(md, "Current design: `{artifacts}/{rel}`.\n\n");
    }

    // 3. Global spec.
    let _ = write!(
        md,
        "## Global spec\n\n\
         The user's global spec library is `{global}`. Today it holds lessons; more will live \
         there later. It is read-only from a task: do not edit it while you work. Lessons are \
         promoted into it at compound, not during the work.\n\n",
        global = global_spec.display(),
    );

    // 4. Flow.
    md.push_str(
        "## Flow\n\n\
         The flow cursor is at the workspace root, in `.vibe/run/flow/state.json`. It names the \
         current state. Three gates need the user's explicit approval in this conversation: \
         plan to implementation, verify to ship, and strategy direction. Move between states only with \
         `vibe flow state set <flow.phase> [feature]`; never edit the cursor by hand. \
         `vibe flow status` prints where you are.\n\n",
    );
    if brief.is_some() {
        md.push_str("Start from `brief.md` in the workspace root.\n\n");
    }

    // 5. Repositories.
    md.push_str("## Repositories\n\n");
    md.push_str("| folder | project | base | spec mode | main checkout |\n|---|---|---|---|---|\n");
    for repo in &entry.repos {
        let _ = writeln!(
            md,
            "| {} | {} | {} | {} | {} |",
            cell(&format!("{}/", repo.name)),
            cell(&repo.project),
            cell(&repo.base),
            cell(&repo.spec_mode),
            cell(&repo.main_checkout.display().to_string()),
        );
    }
    md.push_str(
        "\nRun git, and each repository's own tests, from inside its folder. A repository's own \
         CLAUDE.md or AGENTS.md lives in that folder and applies there. Never edit the main \
         checkouts: they are on their own branches and are not yours to change. Do not \
         `npm`/`pnpm`/`yarn` init, install, or drop a lockfile in this workspace folder: it is \
         not a package, only a container for the checkouts.\n\n\
         Run each repository's tests with limited parallelism. Many agents running full test \
         suites at once can freeze the machine.\n\n",
    );

    // 6. Adding a repository.
    let _ = write!(
        md,
        "## Adding a repository\n\n\
         If the work needs a repository that is not here, run \
         `vibe task start {id} --repo <name>` with the extra repository. The re-run adds it on \
         the same branch and leaves the existing repositories as they are. The repository must \
         be registered as a vibe spec project first.\n\n",
    );

    // 7. Ending the task.
    let _ = write!(
        md,
        "## Ending the task\n\n\
         Once Flow returns to idle, get the user's approval before cleaning up the workspace. \
         `vibe task archive {id}` moves uncommitted spec files into the vibe store's \
         `archive/{id}/`, outside every repository, then removes the workspace. `vibe task remove {id}` removes \
         the workspace without archiving its spec.\n\n",
    );

    // 8. What earlier tasks learned.
    md.push_str(
        "## What earlier tasks learned\n\n\
         The `vibe:lessons` block below holds the user's global lessons and each repository's \
         own. Read it before you plan, and apply the rules that match the work.\n",
    );
    md
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use std::path::PathBuf;

    use super::super::registry::{Repo, State};
    use super::*;

    const HEADINGS: [&str; 8] = [
        "## What this is",
        "## The spec",
        "## Global spec",
        "## Flow",
        "## Repositories",
        "## Adding a repository",
        "## Ending the task",
        "## What earlier tasks learned",
    ];

    fn repo(name: &str) -> Repo {
        Repo {
            name: name.into(),
            project: format!("proj-{name}"),
            base: "main".into(),
            path: PathBuf::from(format!("/ws/login-fix/{name}")),
            spec_mode: "repo-first".into(),
            main_checkout: PathBuf::from(format!("/src/{name}")),
        }
    }

    fn entry(names: &[&str]) -> Entry {
        Entry {
            id: "login-fix".into(),
            root: PathBuf::from("/ws/login-fix"),
            branch: "task/login-fix".into(),
            created: "2026-11-28T00:00:00Z".into(),
            state: State::Ready,
            repos: names.iter().map(|n| repo(n)).collect(),
        }
    }

    fn block(names: &[&str], brief: Option<&str>, spec: Option<(String, String)>) -> String {
        workspace_block(
            &entry(names),
            Path::new("/home/u/.config/vibe/spec"),
            brief,
            spec,
        )
    }

    #[test]
    fn block_has_all_eight_headings_in_order() {
        let text = block(
            &["a", "b"],
            Some("do it"),
            Some(("specs/x-design.md".into(), "# D\n## S\n".into())),
        );
        let found: Vec<&str> = text.lines().filter(|l| l.starts_with("## ")).collect();
        assert_eq!(found, HEADINGS);
    }

    #[test]
    fn what_this_is_names_task_branch_and_root() {
        let text = block(&["a"], None, None);
        assert!(text.contains("You are in the task workspace, not inside a repository"));
        assert!(text.contains("`login-fix`"));
        assert!(text.contains("`task/login-fix`"));
        assert!(text.contains("/ws/login-fix"));
    }

    #[test]
    fn spec_section_gives_absolute_paths() {
        let text = block(&["a"], None, None);
        assert!(
            text.contains("`/ws/login-fix/docs/superpowers/specs/YYYY-MM-DD-<topic>-design.md`")
        );
        assert!(text.contains("`/ws/login-fix/docs/superpowers/plans/YYYY-MM-DD-<feature>.md`"));
    }

    #[test]
    fn global_spec_section_names_the_path_and_read_only() {
        let text = block(&["a"], None, None);
        assert!(text.contains("`/home/u/.config/vibe/spec`"));
        assert!(text.contains("read-only"));
    }

    #[test]
    fn table_lists_every_repo() {
        let text = block(&["alpha", "beta"], None, None);
        assert!(text.contains("| folder | project | base | spec mode | main checkout |"));
        assert!(
            text.contains("| `alpha/` | `proj-alpha` | `main` | `repo-first` | `/src/alpha` |")
        );
        assert!(text.contains("| `beta/` | `proj-beta` | `main` | `repo-first` | `/src/beta` |"));
    }

    #[test]
    fn brief_pointer_only_when_present() {
        let with = block(&["a"], Some("line one\n\nline two"), None);
        assert!(with.contains("Start from `brief.md`"));
        assert!(!with.contains("line one") && !with.contains("line two"));
        let without = block(&["a"], None, None);
        assert!(!without.contains("brief.md"));
    }

    #[test]
    fn plan_progress_follows_flow() {
        let text = block(&["a"], None, None);
        assert!(text.contains("### Plan progress"));
        assert!(text.contains("Use the current Flow orders to record verified progress."));
        assert!(text.contains("Get the user's plan approval"));
    }

    #[test]
    fn several_repositories_only_with_two_or_more() {
        let one = block(&["a"], None, None);
        assert!(!one.contains("### Several repositories"));
        let two = block(&["a", "b"], None, None);
        assert!(two.contains("### Several repositories"));
        assert!(two.contains("`[a, b]`"));
        assert!(two.contains("`(after a 2)`"));
        assert!(two.contains("do not write spec files inside a repository's worktree"));
    }

    #[test]
    fn spec_entry_keeps_the_absolute_path() {
        let rel = "specs/2026-11-28-x-design.md";
        let text = block(
            &["a"],
            None,
            Some((rel.into(), "# A design excerpt\n".into())),
        );
        assert!(text.contains(&format!(
            "Current design: `/ws/login-fix/docs/superpowers/{rel}`."
        )));
        assert!(!text.contains("A design excerpt"));
    }

    #[test]
    fn excerpt_headings_cannot_forge_a_section() {
        let spec = (
            "specs/x-design.md".to_string(),
            "## What this is\n".to_string(),
        );
        let text = block(&["a"], None, Some(spec));
        let found: Vec<&str> = text.lines().filter(|l| l.starts_with("## ")).collect();
        assert_eq!(found, HEADINGS);
    }

    #[test]
    fn container_and_parallelism_rules_present() {
        let text = block(&["a"], None, None);
        assert!(text.contains("Do not `npm`/`pnpm`/`yarn` init, install, or drop a lockfile"));
        assert!(text.contains("limited parallelism"));
    }

    #[test]
    fn lifecycle_commands_are_named() {
        let text = block(&["a"], None, None);
        assert!(text.contains("vibe task start login-fix --repo <name>"));
        assert!(text.contains("vibe task archive login-fix"));
        assert!(text.contains("vibe task remove login-fix"));
        assert!(text.contains("vibe flow state set"));
    }

    #[test]
    fn no_layer_tool_names() {
        let text = block(&["a", "b"], Some("b"), None);
        for word in [
            "spec_write",
            "spec_task",
            "spec_read",
            "spec_commit",
            "villain-layer",
            "Layer",
        ] {
            assert!(!text.contains(word), "{word}");
        }
    }

    #[test]
    fn block_is_deterministic() {
        let spec = Some(("specs/x-design.md".to_string(), "# T\n".to_string()));
        assert_eq!(
            block(&["a", "b"], Some("b"), spec.clone()),
            block(&["a", "b"], Some("b"), spec)
        );
    }
}
