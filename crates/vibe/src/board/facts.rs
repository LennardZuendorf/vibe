//! What one folder says about its task: cursor, plan, receipt and Git.
//!
//! Only files are read, and Git runs without locks. The caller's environment is never used: a
//! `VIBE_ROOT` or `VIBE_SPEC_ROOT` in a shell must not redirect the read of another folder.
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use vibe_core::dirs::Env;
use vibe_flow::cursor;
use vibe_flow::paths::FlowPaths;
use vibe_spec::PlanProgress;

use super::places::{Kind, Place};
use crate::flow::FlowEnv;
use crate::workspace::git;
use crate::workspace::layout::Layout;
use crate::workspace::registry::{Entry, State};
use crate::workspace::status::{ledger, parse_ts};

/// The state of a folder without an active flow.
pub const IDLE: &str = "idle";
/// The state of a folder that is missing or whose cursor cannot be read.
pub const UNKNOWN: &str = "unknown";
/// How many changed files are checked for their time, per repository.
const FILE_TIMES: usize = 200;

/// The plan of the cursor's feature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Plan {
    /// There is no feature, or no plan file.
    None,
    /// The project keeps its plans in the vibe store, which is not read.
    InStore,
    /// The plan file and its tasks.
    Read(PlanProgress),
    /// Why the plan cannot be read.
    Unreadable(String),
}

/// What Git says about one checkout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoGit {
    /// The folder name.
    pub name: String,
    /// The checkout.
    pub path: PathBuf,
    /// The branch; `None` when `HEAD` is detached or Git has not answered yet.
    pub branch: Option<String>,
    /// Uncommitted paths; `None` when Git has not answered yet. That is not a clean checkout.
    pub unsaved: Option<usize>,
    /// The newest of the last commit and the changed files.
    pub touched: Option<u64>,
}

/// What Git says about a folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitFacts {
    /// One entry per checkout; empty for a folder outside Git.
    pub repos: Vec<RepoGit>,
    /// Whether an answer is missing, so that a value is from before, or absent.
    pub old: bool,
    /// Why, one line per checkout.
    pub problems: Vec<String>,
}

/// Everything known about one folder. All times are epoch seconds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    /// The folder.
    pub place: Place,
    /// The state key (`feature.impl`), [`IDLE`] or [`UNKNOWN`].
    pub state: String,
    /// The cursor's feature.
    pub feature: Option<String>,
    /// The last flow move.
    pub moved: Option<u64>,
    /// The feature's plan.
    pub plan: Plan,
    /// The feature's design.
    pub design: Option<PathBuf>,
    /// The last change of the plan file.
    pub plan_touched: Option<u64>,
    /// The verdict of the review receipt, also when it is from an earlier round.
    pub verdict: Option<String>,
    /// When that receipt was written.
    pub verdict_at: Option<u64>,
    /// The last flow moves, oldest first.
    pub moves: Vec<String>,
    /// What Git says; `None` until it was asked.
    pub git: Option<GitFacts>,
    /// What is wrong with the folder, one line each.
    pub problems: Vec<String>,
}

/// Reads the files of one folder. Runs no Git, writes nothing, never fails: what cannot be read
/// is a line in [`Facts::problems`] or an unreadable plan.
pub fn read(place: &Place) -> Facts {
    match &place.kind {
        Kind::Checkout => {
            let flow = Flow::read(&place.path);
            let plans = Plans {
                project: &place.path,
                artifacts: vec![artifacts(&place.path)],
                in_store: place.global_first,
            };
            facts(place, flow, &plans, Vec::new())
        }
        Kind::Workspace(entry) => read_workspace(place, entry),
    }
}

/// A workspace has one cursor in its root. An agent can still move a cursor inside a member
/// worktree: with an idle root that is the task, otherwise it is worth a line.
fn read_workspace(place: &Place, entry: &Entry) -> Facts {
    let mut problems = Vec::new();
    if entry.state == State::Creating {
        problems.push(format!(
            "its creation was interrupted; run `vibe task start {}` to finish it",
            entry.id
        ));
    }
    if !place.path.is_dir() {
        problems.push(format!("the folder {} is missing", place.path.display()));
    }
    let root = Flow::read(&place.path);
    let mut members = Vec::new();
    for repo in &entry.repos {
        if is_worktree(&repo.path) {
            members.push((repo, Flow::read(&repo.path)));
        } else if place.path.is_dir() {
            problems.push(format!("{}: the worktree is missing", repo.name));
        }
    }
    members.retain(|(_, flow)| flow.state != IDLE);
    let shown = (root.state == IDLE && !members.is_empty()).then(|| {
        let readable = members.iter().position(|(_, flow)| flow.state != UNKNOWN);
        members.remove(readable.unwrap_or(0))
    });
    for (repo, flow) in members {
        problems.push(match flow.problem {
            Some(problem) => format!("{}: {problem}", repo.name),
            None => format!("{} has its own flow state {}", repo.name, flow.state),
        });
    }
    if let Some((repo, flow)) = shown {
        let plans = Plans {
            project: &repo.path,
            artifacts: vec![artifacts(&repo.path)],
            in_store: repo.spec_mode == "global-first",
        };
        return facts(place, flow, &plans, problems);
    }
    let layout = Layout {
        root: place.path.clone(),
    };
    let mut homes = vec![layout.artifact_home(&entry.repos), layout.old_artifacts()];
    homes.dedup();
    let plans = Plans {
        project: &place.path,
        artifacts: homes,
        in_store: false,
    };
    facts(place, root, &plans, problems)
}

fn facts(place: &Place, flow: Flow, plans: &Plans, mut problems: Vec<String>) -> Facts {
    let feature = flow.feature.as_deref().filter(|_| flow.state != IDLE);
    let (plan, design) = feature.map_or((Plan::None, None), |feature| plans.of(feature));
    problems.extend(flow.problem);
    // A missing workspace reads as an absent cursor, but it is not an idle one.
    let state = if place.kind == Kind::Checkout || place.path.is_dir() {
        flow.state
    } else {
        UNKNOWN.to_string()
    };
    Facts {
        place: place.clone(),
        state,
        feature: flow.feature,
        moved: flow.moved,
        plan_touched: match &plan {
            Plan::Read(plan) => modified(&plan.plan),
            _ => None,
        },
        plan,
        design,
        verdict: flow.verdict,
        verdict_at: flow.verdict_at,
        moves: flow.moves,
        git: None,
        problems,
    }
}

/// The flow half of one folder.
struct Flow {
    state: String,
    feature: Option<String>,
    moved: Option<u64>,
    verdict: Option<String>,
    verdict_at: Option<u64>,
    moves: Vec<String>,
    problem: Option<String>,
}

impl Flow {
    fn read(root: &Path) -> Flow {
        let unset = Env::new([], false);
        let paths = FlowPaths::resolve(Some(root), None, root, &FlowEnv(&unset))
            .with_embedded(crate::payload::flow_embedding());
        let ledger = ledger(&paths.ledger_path());
        let written = || {
            [
                paths.cursor_path(),
                paths.legacy_cursor_path(),
                root.join(".agents/flow/state.json"),
            ]
            .iter()
            .find_map(|path| modified(path))
        };
        let cursor = match cursor::read_cursor(&paths) {
            Ok(cursor) => cursor,
            Err(problem) => {
                return Flow {
                    state: UNKNOWN.to_string(),
                    feature: None,
                    moved: written(),
                    verdict: None,
                    verdict_at: None,
                    moves: ledger.transitions,
                    problem: Some(problem),
                };
            }
        };
        let feature = cursor.feature.as_str().filter(|text| !text.is_empty());
        let receipt = vibe_flow::status::receipt(&paths, &cursor.state, feature);
        Flow {
            feature: feature.map(str::to_string),
            moved: cursor.updated.as_str().and_then(parse_ts).or_else(written),
            verdict_at: receipt.as_ref().and_then(|receipt| epoch(receipt.written)),
            verdict: receipt.map(|receipt| receipt.verdict),
            moves: ledger.transitions,
            problem: ledger.problem,
            state: cursor.state,
        }
    }
}

/// Where the plans of one folder are.
struct Plans<'a> {
    project: &'a Path,
    /// The `docs/superpowers` folders, in the order in which they count.
    artifacts: Vec<PathBuf>,
    in_store: bool,
}

impl Plans<'_> {
    /// The plan and the design of `feature`.
    fn of(&self, feature: &str) -> (Plan, Option<PathBuf>) {
        if self.in_store {
            return (Plan::InStore, None);
        }
        let design = || {
            self.artifacts
                .iter()
                .find_map(|home| vibe_spec::feature_design(home, feature))
        };
        for home in &self.artifacts {
            match vibe_spec::plan_progress(self.project, home, feature) {
                Ok(Some(plan)) => {
                    let design = plan.design.clone().or_else(design);
                    return (Plan::Read(plan), design);
                }
                Ok(None) => {}
                Err(why) => return (Plan::Unreadable(why), design()),
            }
        }
        (Plan::None, design())
    }
}

fn artifacts(project: &Path) -> PathBuf {
    project.join("docs/superpowers")
}

/// Asks Git about the checkout, or about every worktree of a workspace: two calls for each.
/// A value that Git does not give comes from `previous`.
pub fn read_git(place: &Place, previous: Option<&GitFacts>) -> GitFacts {
    read_git_within(place, previous, git::PROBE_LIMIT)
}

fn read_git_within(place: &Place, previous: Option<&GitFacts>, limit: Duration) -> GitFacts {
    let checkouts: Vec<(String, &Path)> = match &place.kind {
        Kind::Checkout => {
            let name = place.path.file_name().unwrap_or_default();
            vec![(name.to_string_lossy().into_owned(), &place.path)]
        }
        Kind::Workspace(entry) => entry
            .repos
            .iter()
            .map(|repo| (repo.name.clone(), repo.path.as_path()))
            .collect(),
    };
    let mut facts = GitFacts::default();
    for (name, path) in checkouts {
        let top = path.ancestors().find(|dir| is_worktree(dir));
        if top.is_none() && place.kind == Kind::Checkout {
            continue; // a plain folder: there is nothing to ask
        }
        let mut repo = previous
            .and_then(|git| git.repos.iter().find(|repo| repo.path == path))
            .cloned()
            .unwrap_or_else(|| RepoGit {
                name: name.clone(),
                path: path.to_path_buf(),
                branch: None,
                unsaved: None,
                touched: None,
            });
        match top.filter(|top| place.kind == Kind::Checkout || *top == path) {
            Some(top) => {
                if let Err(problem) = ask(&mut repo, top, limit) {
                    facts.old = true;
                    facts.problems.push(format!("{name}: {problem}"));
                }
            }
            // A missing worktree of a workspace; `read` names it.
            None => facts.old = true,
        }
        facts.repos.push(repo);
    }
    facts
}

/// Fills `repo` with what Git answers. After an error the values that are missing stay as they
/// were, and a repository that did not answer is not asked again.
fn ask(repo: &mut RepoGit, top: &Path, limit: Duration) -> Result<(), String> {
    let mut args = vec!["status", "--porcelain=v2", "--branch", "-z"];
    if top != repo.path {
        args.extend(["--", "."]);
    }
    let status = parse_status(&git::run_within(&repo.path, &args, limit)?);
    repo.branch = status.branch;
    repo.unsaved = Some(status.changed.len());
    let files = newest(top, &status.changed);
    if status.unborn {
        repo.touched = files;
        return Ok(());
    }
    match git::run_within(&repo.path, &["log", "-1", "--format=%ct"], limit) {
        Ok(text) => {
            // `log.showSignature` prints more lines before it.
            let commit = text.lines().rev().find_map(|line| line.trim().parse().ok());
            repo.touched = files.max(commit);
            Ok(())
        }
        Err(problem) => {
            repo.touched = repo.touched.max(files);
            Err(problem)
        }
    }
}

/// The answer of `git status --porcelain=v2 --branch -z`.
#[derive(Debug, Default, PartialEq, Eq)]
struct Status {
    branch: Option<String>,
    /// Whether there is no commit yet.
    unborn: bool,
    /// Relative to the root of the checkout. An untracked folder ends with `/`.
    changed: Vec<String>,
}

fn parse_status(text: &str) -> Status {
    let mut status = Status::default();
    let mut records = text.split('\0');
    while let Some(record) = records.next() {
        let Some((kind, rest)) = record.split_once(' ') else {
            continue;
        };
        // How many fields stand before the path.
        let fields = match kind {
            "#" => {
                if let Some(branch) = rest.strip_prefix("branch.head ") {
                    status.branch = (branch != "(detached)").then(|| branch.to_string());
                } else if rest == "branch.oid (initial)" {
                    status.unborn = true;
                }
                continue;
            }
            "1" => 7,
            "2" => 8,
            "u" => 9,
            "?" => 0,
            _ => continue,
        };
        if kind == "2" {
            records.next(); // the old name of a rename
        }
        if let Some(path) = rest.splitn(fields + 1, ' ').nth(fields) {
            status.changed.push(path.to_string());
        }
    }
    status
}

/// The newest time of the changed files. Git names an untracked folder, not its files, so those
/// are looked up; links are not followed. At most [`FILE_TIMES`] entries are checked.
fn newest(top: &Path, changed: &[String]) -> Option<u64> {
    let mut queue: VecDeque<(PathBuf, bool)> = changed
        .iter()
        .take(FILE_TIMES)
        .map(|path| (top.join(path), path.ends_with('/')))
        .collect();
    let mut newest = None;
    for _ in 0..FILE_TIMES {
        let Some((path, untracked)) = queue.pop_front() else {
            break;
        };
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        newest = newest.max(meta.modified().ok().and_then(epoch));
        if untracked && meta.is_dir() {
            let entries = fs::read_dir(&path).into_iter().flatten().flatten();
            let inside = entries.filter(|entry| entry.file_name() != ".git");
            queue.extend(inside.take(FILE_TIMES).map(|entry| (entry.path(), true)));
        }
    }
    newest
}

fn is_worktree(path: &Path) -> bool {
    path.join(".git").exists()
}

fn modified(path: &Path) -> Option<u64> {
    epoch(fs::metadata(path).ok()?.modified().ok()?)
}

fn epoch(time: SystemTime) -> Option<u64> {
    Some(time.duration_since(UNIX_EPOCH).ok()?.as_secs())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use vibe_core::testscratch::scratch;

    fn checkout(path: &Path) -> Place {
        Place {
            path: path.to_path_buf(),
            kind: Kind::Checkout,
            group: "api".to_string(),
            global_first: false,
        }
    }

    #[test]
    fn a_status_answer_gives_branch_and_changed_paths() {
        let text = [
            "# branch.oid 1234",
            "# branch.head topic/x",
            "# branch.upstream origin/x",
            "1 .M N... 100644 100644 100644 aaaa bbbb with space.rs",
            "2 R. N... 100644 100644 100644 aaaa bbbb R100 new name.rs",
            "old name.rs",
            "u UU N... 100644 100644 100644 100644 aaaa bbbb cccc both.rs",
            "? fresh/",
            "",
        ]
        .join("\0");
        assert_eq!(
            parse_status(&text),
            Status {
                branch: Some("topic/x".to_string()),
                unborn: false,
                changed: ["with space.rs", "new name.rs", "both.rs", "fresh/"]
                    .map(str::to_string)
                    .to_vec(),
            }
        );
        let detached = parse_status("# branch.oid 1234\0# branch.head (detached)\0");
        assert_eq!(detached.branch, None);
        assert!(parse_status("# branch.oid (initial)\0# branch.head main\0").unborn);
    }

    #[cfg(unix)]
    mod git {
        use std::process::Command;
        use std::time::Instant;

        use super::*;
        use crate::workspace::git::tests::{hang, init_repo};
        use crate::workspace::registry::Repo;

        fn age_file(path: &Path, seconds: u64) {
            let file = fs::File::options().write(true).open(path);
            let file = file.or_else(|_| fs::File::open(path)).unwrap();
            file.set_modified(UNIX_EPOCH + Duration::from_secs(seconds))
                .unwrap();
        }

        #[test]
        fn a_changed_file_counts_also_inside_a_new_folder() {
            let owner = scratch("vibe", "facts-touched");
            let repo = owner.canonicalize().unwrap().join("api");
            init_repo(&repo);
            let clean = read_git(&checkout(&repo), None);
            assert!(!clean.old, "{:?}", clean.problems);
            assert_eq!(clean.repos[0].branch.as_deref(), Some("main"));
            assert_eq!(clean.repos[0].unsaved, Some(0));
            let commit = clean.repos[0].touched.unwrap();

            fs::create_dir_all(repo.join("new/deep")).unwrap();
            fs::write(repo.join("new/deep/b.rs"), "b").unwrap();
            age_file(&repo.join("new/deep/b.rs"), commit + 5_000);
            let changed = read_git(&checkout(&repo), Some(&clean));
            assert_eq!(changed.repos[0].unsaved, Some(1));
            assert_eq!(changed.repos[0].touched, Some(commit + 5_000));
        }

        #[test]
        fn at_most_two_hundred_file_times_are_read() {
            let owner = scratch("vibe", "facts-many");
            let dir = owner.canonicalize().unwrap();
            for index in 0..FILE_TIMES + 1 {
                fs::write(dir.join(format!("{index:03}")), "").unwrap();
                age_file(&dir.join(format!("{index:03}")), 1_000 + index as u64);
            }
            let changed: Vec<String> = (0..FILE_TIMES + 1).map(|i| format!("{i:03}")).collect();
            assert_eq!(newest(&dir, &changed), Some(1_000 + FILE_TIMES as u64 - 1));
        }

        #[test]
        fn a_repository_without_a_commit_is_not_a_failure() {
            let owner = scratch("vibe", "facts-unborn");
            let repo = owner.canonicalize().unwrap().join("api");
            fs::create_dir_all(&repo).unwrap();
            let made = Command::new("git")
                .args(["init", "-q", "-b", "main"])
                .arg(&repo)
                .status()
                .unwrap();
            assert!(made.success());
            let git = read_git(&checkout(&repo), None);
            assert!(!git.old, "{:?}", git.problems);
            assert_eq!(git.repos[0].branch.as_deref(), Some("main"));
            assert_eq!(git.repos[0].touched, None);
        }

        #[test]
        fn a_missing_worktree_of_a_workspace_is_unknown_not_clean() {
            let owner = scratch("vibe", "facts-member");
            let root = owner.canonicalize().unwrap().join("ws");
            // The repository around the workspace must not answer for the missing worktree.
            init_repo(root.parent().unwrap());
            init_repo(&root.join("api"));
            let repo = |name: &str| Repo {
                name: name.to_string(),
                project: "p".to_string(),
                base: "main".to_string(),
                path: root.join(name),
                spec_mode: "repo-first".to_string(),
                main_checkout: root.join(name),
            };
            let place = Place {
                kind: Kind::Workspace(Entry {
                    id: "big".to_string(),
                    root: root.clone(),
                    branch: "main".to_string(),
                    created: String::new(),
                    state: State::Ready,
                    repos: vec![repo("api"), repo("web")],
                }),
                ..checkout(&root)
            };
            let git = read_git(&place, None);
            assert!(git.old);
            let unsaved: Vec<_> = git.repos.iter().map(|r| (&*r.name, r.unsaved)).collect();
            assert_eq!(unsaved, [("api", Some(0)), ("web", None)]);
            assert_eq!(read(&place).problems, ["web: the worktree is missing"]);
        }

        #[test]
        fn a_checkout_that_is_gone_is_no_task() {
            let owner = scratch("vibe", "facts-gone");
            assert_eq!(read(&checkout(&owner.join("gone"))).state, IDLE);
        }

        #[test]
        fn a_folder_outside_git_has_no_git_facts() {
            let owner = scratch("vibe", "facts-plain");
            let git = read_git(&checkout(&owner.canonicalize().unwrap()), None);
            assert_eq!(git, GitFacts::default());
        }

        #[test]
        fn a_flow_folder_inside_a_repository_sees_its_own_changes() {
            let owner = scratch("vibe", "facts-inner");
            let repo = owner.canonicalize().unwrap().join("api");
            init_repo(&repo);
            fs::create_dir_all(repo.join("part")).unwrap();
            fs::write(repo.join("part/x.rs"), "x").unwrap();
            fs::write(repo.join("outside.rs"), "x").unwrap();
            age_file(&repo.join("part/x.rs"), 4_000_000_000);
            let git = read_git(&checkout(&repo.join("part")), None);
            assert_eq!(git.repos[0].branch.as_deref(), Some("main"));
            assert_eq!(git.repos[0].unsaved, Some(1));
            assert_eq!(git.repos[0].touched, Some(4_000_000_000));
        }

        #[test]
        fn a_git_call_that_hangs_keeps_the_last_facts_and_marks_them_old() {
            let owner = scratch("vibe", "facts-hang");
            let repo = owner.canonicalize().unwrap().join("api");
            init_repo(&repo);
            fs::write(repo.join("new.rs"), "x").unwrap();
            let before = read_git(&checkout(&repo), None);
            hang(&repo);
            let limit = Duration::from_millis(300);
            let start = Instant::now();
            let after = read_git_within(&checkout(&repo), Some(&before), limit);
            let unknown = read_git_within(&checkout(&repo), None, limit);
            assert!(start.elapsed() < Duration::from_secs(3));
            assert!(after.old);
            assert_eq!(after.repos, before.repos);
            assert!(after.problems[0].contains("no answer"), "{after:?}");
            assert!(unknown.old);
            assert_eq!(unknown.repos[0].unsaved, None);
            assert_eq!(unknown.repos[0].branch, None);
            assert_eq!(unknown.repos[0].touched, None);
        }
    }
}
