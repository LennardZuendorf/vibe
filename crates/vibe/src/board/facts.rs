//! What one folder says about its task: cursor, plan, receipt and Git.
//!
//! Only files are read, and Git runs without locks. The caller's environment is never used: a
//! `VIBE_ROOT` or `VIBE_SPEC_ROOT` in a shell must not redirect the read of another folder.
use std::collections::VecDeque;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use vibe_core::dirs::Env;
use vibe_flow::cursor;
use vibe_flow::paths::FlowPaths;
use vibe_spec::PlanProgress;

use super::places::{Kind, Place};
use crate::flow::FlowEnv;
use crate::workspace::git;
use crate::workspace::layout::Layout;
use crate::workspace::registry::{Entry, Repo, State};
use crate::workspace::status::{ledger, parse_ts};

/// The state of a folder without an active flow.
pub const IDLE: &str = "idle";
/// The state of a folder that is missing or whose cursor cannot be read.
pub const UNKNOWN: &str = "unknown";
/// The problem of a folder whose files could not be read in time.
pub const NO_ANSWER: &str = "the folder does not answer";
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
    /// Whether Git gave no answer this time, so that the values are from before, or absent.
    pub old: bool,
}

/// What Git says about a folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitFacts {
    /// One entry per checkout; empty for a folder outside Git.
    pub repos: Vec<RepoGit>,
    /// Whether an answer is missing, so that a value is from before, or absent.
    pub old: bool,
    /// Whether the time of a change is not known: Git gave no answer, more than 200 files
    /// changed, a submodule has changes inside, or a file or the folder that a file left has no
    /// readable time. Then a newer change can exist.
    pub times_missing: bool,
    /// Why `old` is set, one line per checkout.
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
    /// The last change of the design file.
    pub design_touched: Option<u64>,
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

impl Facts {
    /// A folder of which nothing has been read.
    pub fn unread(place: &Place) -> Facts {
        Facts {
            place: place.clone(),
            state: UNKNOWN.to_string(),
            feature: None,
            moved: None,
            plan: Plan::None,
            design: None,
            plan_touched: None,
            design_touched: None,
            verdict: None,
            verdict_at: None,
            moves: Vec::new(),
            git: None,
            problems: Vec::new(),
        }
    }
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
                members: Vec::new(),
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
            in_store: in_store(repo),
            members: Vec::new(),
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
        members: (entry.repos.iter())
            .filter(|repo| is_worktree(&repo.path))
            .collect(),
    };
    facts(place, root, &plans, problems)
}

fn facts(place: &Place, flow: Flow, plans: &Plans, mut problems: Vec<String>) -> Facts {
    let feature = flow.feature.as_deref().filter(|_| flow.state != IDLE);
    let (plan, design) = feature.map_or((Plan::None, None), |feature| {
        plans.of(feature, &mut problems)
    });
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
        design_touched: design.as_deref().and_then(modified),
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
            verdict_at: receipt.as_ref().map(|receipt| epoch(receipt.written)),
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
    /// The repositories of a workspace. They are searched when the workspace itself has no plan
    /// of the feature.
    members: Vec<&'a Repo>,
}

impl Plans<'_> {
    /// The plan and the design of `feature`. A member that cannot be read is a line in
    /// `problems` when another plan is shown.
    fn of(&self, feature: &str, problems: &mut Vec<String>) -> (Plan, Option<PathBuf>) {
        match self.own(feature) {
            (Plan::None, design) => self.of_members(feature, design, problems),
            found => found,
        }
    }

    /// The first plan in the `docs/superpowers` of a member, else the first fallback plan in a
    /// spec root. Plans in the store are not read, so they count only when nothing is found.
    fn of_members(
        &self,
        feature: &str,
        own: Option<PathBuf>,
        problems: &mut Vec<String>,
    ) -> (Plan, Option<PathBuf>) {
        let (stored, readable): (Vec<&Repo>, Vec<&Repo>) =
            self.members.iter().partition(|repo| in_store(repo));
        let mut unreadable = Vec::new();
        let mut found = None;
        let mut design = None;
        for repo in readable {
            let home = artifacts(&repo.path);
            let plans = Plans {
                project: &repo.path,
                artifacts: vec![home.clone()],
                in_store: false,
                members: Vec::new(),
            };
            let (plan, beside) = plans.own(feature);
            match plan {
                Plan::Read(plan) => {
                    let fallback = !plan.plan.starts_with(&home);
                    if !fallback || found.is_none() {
                        found = Some((Plan::Read(plan), beside));
                    }
                    if !fallback {
                        break;
                    }
                }
                Plan::Unreadable(why) => {
                    unreadable.push((repo.name.as_str(), why));
                    design = design.or(beside);
                }
                Plan::None | Plan::InStore => design = design.or(beside),
            }
        }
        let (plan, design) = match found {
            Some((plan, beside)) => (plan, own.or(beside).or(design)),
            None if !unreadable.is_empty() => {
                let (name, why) = unreadable.remove(0);
                (Plan::Unreadable(format!("{name}: {why}")), own.or(design))
            }
            None if !stored.is_empty() => (Plan::InStore, own.or(design)),
            None => (Plan::None, own.or(design)),
        };
        let lines = unreadable.iter();
        problems.extend(lines.map(|(name, why)| format!("{name}: plan: {why}")));
        (plan, design)
    }

    fn own(&self, feature: &str) -> (Plan, Option<PathBuf>) {
        if self.in_store {
            return (Plan::InStore, None);
        }
        let design = || {
            self.artifacts
                .iter()
                .find_map(|home| vibe_spec::feature_design(self.project, home, feature))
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

fn in_store(repo: &Repo) -> bool {
    repo.spec_mode == "global-first"
}

fn artifacts(project: &Path) -> PathBuf {
    project.join("docs/superpowers")
}

/// Asks Git about the checkout, or about every worktree of a workspace: two calls for each.
/// A value that Git does not give comes from `previous`.
pub fn read_git(place: &Place, previous: Option<&GitFacts>) -> GitFacts {
    read_git_within(place, previous, Limit::Call(git::PROBE_LIMIT))
}

/// How long Git may take for one folder.
#[derive(Clone, Copy)]
pub(super) enum Limit {
    /// For each call.
    Call(Duration),
    /// For all calls together.
    Folder(Instant, Duration),
}

pub(super) fn read_git_within(
    place: &Place,
    previous: Option<&GitFacts>,
    limit: Limit,
) -> GitFacts {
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
                old: false,
            });
        let answer = match top.filter(|top| place.kind == Kind::Checkout || *top == path) {
            Some(top) => ask(&mut repo, top, limit).map_err(Some),
            None => Err(None), // a missing worktree of a workspace; `read` names it
        };
        repo.old = answer.is_err();
        match answer {
            Ok(complete) => facts.times_missing |= !complete,
            Err(problem) => {
                (facts.old, facts.times_missing) = (true, true);
                facts
                    .problems
                    .extend(problem.map(|p| format!("{name}: {p}")));
            }
        }
        facts.repos.push(repo);
    }
    facts
}

/// Fills `repo` with what Git answers, and tells whether every time is known. After an error the
/// values that are missing stay as they were, and a repository that did not answer is not asked
/// again.
fn ask(repo: &mut RepoGit, top: &Path, limit: Limit) -> Result<bool, String> {
    let dir = repo.path.clone();
    let run = |args: &[&str]| {
        let (end, named) = match limit {
            Limit::Call(limit) => (Instant::now() + limit, limit),
            Limit::Folder(end, limit) => (end, limit),
        };
        git::output_by(&dir, args, end, named)
    };
    // The file system monitor would start a daemon that stays.
    let mut args = vec!["-c", "core.fsmonitor=false", "status", "--porcelain=v2"];
    args.extend(["--branch", "-z", "--untracked-files=normal"]);
    if top != repo.path {
        args.extend(["--", "."]);
    }
    let status = parse_status(&run(&args)?);
    repo.branch = status.branch;
    repo.unsaved = Some(status.changed.len());
    let (files, complete) = newest(top, &status.changed);
    if status.unborn {
        repo.touched = files;
        return Ok(complete);
    }
    let log = run(&["log", "-1", "--format=%ct"]);
    let commit = log.and_then(
        // `log.showSignature` prints more lines before it.
        |bytes| {
            let text = String::from_utf8_lossy(&bytes);
            let time = text.lines().rev().find_map(|line| line.trim().parse().ok());
            time.ok_or_else(|| "git log gave no commit time".to_string())
        },
    );
    match commit {
        Ok(commit) => {
            repo.touched = files.max(Some(commit));
            Ok(complete)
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
    changed: Vec<Change>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Change {
    /// Relative to the root of the checkout.
    path: PathBuf,
    /// Whether Git names this folder in place of the untracked files in it.
    folder: bool,
    /// Whether the file can be absent.
    deleted: bool,
    /// Whether this is a submodule with another commit checked out, or with a staged change.
    commit: bool,
    /// Whether this is a submodule with changed files inside, which Git does not name.
    hides_changes: bool,
    /// The old name of a renamed or copied file, relative like `path`.
    from: Option<PathBuf>,
}

fn parse_status(answer: &[u8]) -> Status {
    let mut status = Status::default();
    let mut records = answer.split(|byte| *byte == 0);
    while let Some(record) = records.next() {
        let mut parts = record.splitn(2, |byte| *byte == b' ');
        let (Some(kind), Some(rest)) = (parts.next(), parts.next()) else {
            continue;
        };
        // How many fields stand before the path.
        let fields = match kind {
            b"#" => {
                if let Some(branch) = rest.strip_prefix(b"branch.head ") {
                    status.branch = (branch != b"(detached)")
                        .then(|| String::from_utf8_lossy(branch).into_owned());
                } else if rest == b"branch.oid (initial)" {
                    status.unborn = true;
                }
                continue;
            }
            b"1" => 7,
            b"2" => 8,
            b"u" => 9,
            b"?" => 0,
            _ => continue,
        };
        let from = (kind == b"2").then(|| records.next()).flatten();
        let tracked = kind != b"?";
        if let Some(path) = rest.splitn(fields + 1, |byte| *byte == b' ').nth(fields) {
            status.changed.push(Change {
                path: git::path_from_git(path),
                folder: !tracked && path.ends_with(b"/"),
                deleted: tracked && rest.iter().take(2).any(|code| *code == b'D'),
                // `XY S<commit><modified><untracked> …`. A staged commit has no `C`.
                commit: tracked
                    && matches!(rest.get(..5), Some([x, _, _, b'S', c]) if *x != b'.' || *c == b'C'),
                hides_changes: tracked
                    && matches!(rest.get(3..7), Some([b'S', _, m, u]) if *m == b'M' || *u == b'U'),
                from: from.map(git::path_from_git),
            });
        }
    }
    status
}

/// The newest time of the changed files, and whether every one of them is known. Git names an
/// untracked folder, not its files, so those are looked up; links are not followed. At most
/// [`FILE_TIMES`] entries are checked.
fn newest(top: &Path, changed: &[Change]) -> (Option<u64>, bool) {
    let mut queue: VecDeque<Change> = changed
        .iter()
        .take(FILE_TIMES + 1)
        .map(|change| Change {
            path: top.join(&change.path),
            from: change.from.as_ref().map(|from| top.join(from)),
            ..change.clone()
        })
        .collect();
    let (mut newest, mut complete) = (None, true);
    for _ in 0..FILE_TIMES {
        let Some(change) = queue.pop_front() else {
            break;
        };
        complete &= !change.hides_changes;
        // A rename keeps the time of the file, so the old name counts as deleted.
        let deleted = change.deleted.then_some(&change.path);
        for path in deleted.into_iter().chain(&change.from) {
            match left(top, path) {
                Some(time) => newest = newest.max(Some(time)),
                None => complete = false,
            }
        }
        if change.deleted {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&change.path) else {
            complete = false;
            continue;
        };
        match meta.modified() {
            Ok(time) => newest = newest.max(Some(epoch(time))),
            Err(_) => complete = false,
        }
        // A commit inside a submodule leaves the time of its folder.
        if change.commit {
            match head_moved(&change.path) {
                Some(time) => newest = newest.max(Some(time)),
                None => complete = false,
            }
        }
        if change.folder && meta.is_dir() {
            let Ok(entries) = fs::read_dir(&change.path) else {
                complete = false;
                continue;
            };
            for entry in entries.take(FILE_TIMES + 1) {
                match entry {
                    Ok(entry) if entry.file_name() == ".git" => {}
                    Ok(entry) => queue.push_back(Change {
                        path: entry.path(),
                        folder: true,
                        deleted: false,
                        commit: false,
                        hides_changes: false,
                        from: None,
                    }),
                    Err(_) => complete = false,
                }
            }
        }
    }
    (newest, complete && queue.is_empty())
}

/// When the file at `path` below `top` was deleted: the time of the nearest folder above it that
/// is still there, no link followed. A file that is there after all, as after `git rm --cached`,
/// has its own time. `None` when that cannot be read.
fn left(top: &Path, path: &Path) -> Option<u64> {
    let absent =
        |e: &std::io::Error| matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory);
    let mut parts = path.strip_prefix(top).ok()?.components();
    let name = parts.next_back()?;
    let mut folder = top.to_path_buf();
    for part in parts {
        let below = folder.join(part);
        match fs::symlink_metadata(&below) {
            Ok(meta) if meta.is_dir() => folder = below,
            Ok(_) => return modified(&folder),
            Err(e) if absent(&e) => return modified(&folder),
            Err(_) => return None,
        }
    }
    match fs::symlink_metadata(folder.join(name)) {
        Ok(meta) if !meta.is_dir() => Some(epoch(meta.modified().ok()?)),
        Ok(_) => modified(&folder),
        Err(e) if absent(&e) => modified(&folder),
        Err(_) => None,
    }
}

/// When `HEAD` of the submodule at `path` last moved, as far as its Git folder says.
fn head_moved(path: &Path) -> Option<u64> {
    let mut dir = path.join(".git");
    if dir.is_file() {
        let link = fs::read_to_string(&dir).ok()?;
        dir = path.join(
            link.strip_prefix("gitdir: ")?
                .trim_end_matches(['\r', '\n']),
        );
    }
    let times = ["logs/HEAD", "HEAD"].map(|name| modified(&dir.join(name)));
    times.into_iter().flatten().max()
}

fn is_worktree(path: &Path) -> bool {
    path.join(".git").exists()
}

fn modified(path: &Path) -> Option<u64> {
    Some(epoch(fs::metadata(path).ok()?.modified().ok()?))
}

/// A time before 1970 is 0.
fn epoch(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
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
            "1 .D N... 100644 100644 000000 aaaa bbbb gone.rs",
            "1 .M S.M. 160000 160000 160000 aaaa aaaa edited",
            "2 R. SC.U 160000 160000 160000 aaaa bbbb R100 with new file",
            "old sub",
            "1 .M SC.. 160000 160000 160000 aaaa bbbb moved on",
            "1 M. S... 160000 160000 160000 aaaa bbbb staged",
            "? fresh/",
            "",
        ]
        .join("\0");
        let change = |path: &str, folder, deleted| Change {
            path: PathBuf::from(path),
            folder,
            deleted,
            commit: false,
            hides_changes: false,
            from: None,
        };
        let renamed = |path: &str, from: &str, change: Change| Change {
            from: Some(PathBuf::from(from)),
            path: PathBuf::from(path),
            ..change
        };
        let submodule = |path: &str, commit, hides_changes| Change {
            commit,
            hides_changes,
            ..change(path, false, false)
        };
        assert_eq!(
            parse_status(text.as_bytes()),
            Status {
                branch: Some("topic/x".to_string()),
                unborn: false,
                changed: vec![
                    change("with space.rs", false, false),
                    renamed("new name.rs", "old name.rs", change("", false, false)),
                    change("both.rs", false, false),
                    change("gone.rs", false, true),
                    submodule("edited", false, true),
                    renamed("with new file", "old sub", submodule("", true, true)),
                    submodule("moved on", true, false),
                    submodule("staged", true, false),
                    change("fresh/", true, false),
                ],
            }
        );
        let detached = parse_status(b"# branch.oid 1234\0# branch.head (detached)\0");
        assert_eq!(detached.branch, None);
        assert!(parse_status(b"# branch.oid (initial)\0# branch.head main\0").unborn);
    }

    #[cfg(unix)]
    mod git {
        use std::process::Command;
        use std::time::Instant;

        use super::*;
        use crate::workspace::git::tests::{hang, init_repo};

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
        fn more_files_than_the_limit_leave_the_last_change_unknown() {
            let owner = scratch("vibe", "facts-many");
            let dir = owner.canonicalize().unwrap();
            fs::create_dir(dir.join("new")).unwrap();
            let named = |name: String, folder| Change {
                path: PathBuf::from(name),
                folder,
                deleted: false,
                commit: false,
                hides_changes: false,
                from: None,
            };
            let mut changed = Vec::new();
            for index in 0..FILE_TIMES {
                for name in [format!("{index:03}"), format!("new/{index:03}")] {
                    fs::write(dir.join(&name), "").unwrap();
                    age_file(&dir.join(&name), 1_000 + index as u64);
                }
                changed.push(named(format!("{index:03}"), false));
            }
            let last = 1_000 + FILE_TIMES as u64 - 1;
            assert_eq!(newest(&dir, &changed), (Some(last), true));
            changed.insert(0, named("000".to_string(), false));
            assert_eq!(newest(&dir, &changed), (Some(last - 1), false));
            // The folder itself takes one of the entries.
            assert!(!newest(&dir, &[named("new/".to_string(), true)]).1);
            fs::remove_file(dir.join("new/000")).unwrap();
            assert!(newest(&dir, &[named("new/".to_string(), true)]).1);
        }

        fn change(path: &str, deleted: bool) -> Change {
            Change {
                path: PathBuf::from(path),
                folder: false,
                deleted,
                commit: false,
                hides_changes: false,
                from: None,
            }
        }

        #[test]
        fn a_deleted_file_has_the_time_of_the_folder_that_is_still_there() {
            let owner = scratch("vibe", "facts-deleted");
            let top = owner.canonicalize().unwrap().join("top");
            for folder in ["kept", "f", "elsewhere"] {
                fs::create_dir_all(top.join(folder)).unwrap();
            }
            fs::write(top.join("d"), "").unwrap();
            fs::write(top.join("elsewhere/x.rs"), "").unwrap();
            std::os::unix::fs::symlink("elsewhere", top.join("link")).unwrap();
            age_file(&top.join("elsewhere/x.rs"), 9_000);
            age_file(&top.join("d"), 50);
            age_file(&top.join("f"), 50);
            age_file(&top.join("kept"), 2_000);
            age_file(&top, 1_000);
            let of = |path| newest(&top, &[change(path, true)]);
            assert_eq!(of("gone.rs"), (Some(1_000), true));
            assert_eq!(of("kept/gone.rs"), (Some(2_000), true));
            assert_eq!(of("kept/removed/gone.rs"), (Some(2_000), true));
            assert_eq!(of("d/x.rs"), (Some(1_000), true), "a folder became a file");
            assert_eq!(of("f"), (Some(1_000), true), "a file became a folder");
            assert_eq!(
                of("link/x.rs"),
                (Some(1_000), true),
                "a folder became a link"
            );
            assert_eq!(of("d"), (Some(50), true), "only gone from the index");
        }

        #[test]
        fn a_time_that_cannot_be_read_leaves_the_last_change_unknown() {
            let owner = scratch("vibe", "facts-absent");
            assert_eq!(newest(&owner, &[change("gone.rs", false)]), (None, false));
            let long = format!("{}/gone.rs", "x".repeat(300));
            assert_eq!(newest(&owner, &[change(&long, true)]), (None, false));
            let missing = owner.join("missing");
            assert_eq!(newest(&missing, &[change("gone.rs", true)]), (None, false));
        }

        #[test]
        fn a_commit_in_a_submodule_has_the_time_of_its_head() {
            let owner = scratch("vibe", "facts-gitlink");
            let top = owner.canonicalize().unwrap();
            let moved = || {
                let commit = Change {
                    commit: true,
                    ..change("sub", false)
                };
                newest(&top, &[commit])
            };
            fs::create_dir_all(top.join("sub/.git/logs")).unwrap();
            age_file(&top.join("sub"), 50);
            assert_eq!(moved(), (Some(50), false), "no head to read");
            for (name, time) in [("HEAD", 2_000), ("logs/HEAD", 3_000)] {
                let head = top.join("sub/.git").join(name);
                fs::write(&head, "").unwrap();
                age_file(&head, time);
                assert_eq!(moved(), (Some(time), true));
            }
        }

        #[test]
        fn a_rename_is_a_change_although_the_file_keeps_its_time() {
            let owner = scratch("vibe", "facts-rename");
            let top = owner.canonicalize().unwrap();
            fs::create_dir(top.join("old")).unwrap();
            fs::write(top.join("new.rs"), "").unwrap();
            age_file(&top.join("new.rs"), 50);
            age_file(&top.join("old"), 2_000);
            let moved = Change {
                from: Some(PathBuf::from("old/name.rs")),
                ..change("new.rs", false)
            };
            assert_eq!(newest(&top, &[moved]), (Some(2_000), true));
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
            let old: Vec<_> = git.repos.iter().map(|r| r.old).collect();
            assert_eq!(old, [false, true]);
            let mut before = git.clone();
            before.repos[0].old = true;
            assert!(!read_git(&place, Some(&before)).repos[0].old);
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
            let after = read_git_within(&checkout(&repo), Some(&before), Limit::Call(limit));
            let unknown = read_git_within(&checkout(&repo), None, Limit::Call(limit));
            assert!(start.elapsed() < Duration::from_secs(3));
            assert!(after.old && after.times_missing);
            let kept = RepoGit {
                old: true,
                ..before.repos[0].clone()
            };
            assert_eq!(after.repos, [kept]);
            assert!(after.problems[0].contains("no answer"), "{after:?}");
            assert!(unknown.old && unknown.repos[0].old);
            assert_eq!(unknown.repos[0].unsaved, None);
            assert_eq!(unknown.repos[0].branch, None);
            assert_eq!(unknown.repos[0].touched, None);
        }
    }
}
