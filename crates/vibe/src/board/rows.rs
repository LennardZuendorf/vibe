//! Facts and a clock in, sorted rows out. Nothing here reads a file, a clock or the environment.
use std::cmp::Reverse;
use std::collections::HashMap;

use vibe_spec::TaskStatus;

use super::facts::{Facts, IDLE, NO_ANSWER, Plan, UNKNOWN};
use super::places::Kind;
use crate::ui::style::{ERROR, Glyphs, SMOKE, Tone, VOLT, WARN};
use crate::workspace::registry::State;

/// How long nothing may change before a plan counts as written, in seconds.
const SETTLED: u64 = 2 * 60;
const DAY: u64 = 86_400;

/// What a task is doing, or what it waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// The review passed.
    ApproveShip,
    /// The plan is written.
    ApprovePlan,
    /// The plan is in the store, where the screen cannot see it.
    CheckPlan,
    /// The review asks for a person.
    ReviewNeedsYou,
    /// The folder is missing, its cursor is unreadable or its creation was interrupted.
    Broken,
    /// The folder does not answer, so what it last said may no longer be true.
    NoAnswer,
    /// The review found gaps.
    FixFindings,
    /// An active state with a change in the last day, or without a known last change; the word
    /// names the work.
    Active(&'static str),
    /// An active state without a change for a day.
    Quiet,
    /// No active flow.
    Idle,
}

/// How far the plan is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    /// The flow has no plan.
    Dash,
    /// A plan is still to come.
    NoPlanYet,
    /// The plan has no tasks.
    NoSteps,
    /// The plan is in the vibe store.
    InStore,
    /// The plan cannot be read.
    Unreadable,
    /// Tasks done out of all tasks.
    Count { done: usize, total: usize },
}

/// One task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// The workspace id, else the feature, else the branch, else the folder name.
    pub name: String,
    /// The project.
    pub group: String,
    /// How many repositories the workspace has besides its first.
    pub extra_repos: usize,
    /// The flow state.
    pub state: String,
    /// The plan.
    pub progress: Progress,
    /// The status.
    pub status: Status,
    /// The newest known change, in epoch seconds.
    pub changed: Option<u64>,
    /// Whether nothing newer can have been missed. If not, `changed` says nothing about how long
    /// the task has been still, and no age is shown.
    pub changed_known: bool,
    /// What the row was made from.
    pub facts: Facts,
}

/// Every task, most urgent first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Board {
    /// The rows; those of one group are together.
    pub rows: Vec<Row>,
    /// How many folders are idle, shown or not.
    pub idle: usize,
    /// What could not be read while looking for folders, and the problems of hidden rows.
    pub problems: Vec<String>,
}

impl Row {
    /// What is wrong with the task, each line with its name.
    pub fn problems(&self) -> Vec<String> {
        let plan = match &self.facts.plan {
            Plan::Unreadable(why) => Some(format!("plan: {why}")),
            _ => None,
        };
        let git = self.facts.git.iter().flat_map(|git| &git.problems);
        (self.facts.problems.iter().cloned())
            .chain(plan)
            .chain(git.cloned())
            .map(|problem| format!("{}: {problem}", self.name))
            .collect()
    }
}

impl Status {
    /// Whether the task waits for a person.
    pub fn needs_you(&self) -> bool {
        self.rank() <= 4
    }

    /// The urgency, 1 to 8; 1 is the most urgent.
    pub fn rank(&self) -> u8 {
        match self {
            Status::ApproveShip => 1,
            Status::ApprovePlan | Status::CheckPlan => 2,
            Status::ReviewNeedsYou => 3,
            Status::Broken | Status::NoAnswer => 4,
            Status::FixFindings => 5,
            Status::Active(_) => 6,
            Status::Quiet => 7,
            Status::Idle => 8,
        }
    }

    /// The words, without the age.
    pub fn word(&self) -> &'static str {
        match self {
            Status::ApproveShip => "Approve ship",
            Status::ApprovePlan => "Approve plan",
            Status::CheckPlan => "Check plan",
            Status::ReviewNeedsYou => "Review needs you",
            Status::Broken => "Broken",
            Status::NoAnswer => "No answer",
            Status::FixFindings => "Fix findings",
            Status::Active(word) => word,
            Status::Quiet => "Quiet",
            Status::Idle => "Idle",
        }
    }

    /// The symbol before the words.
    pub fn symbol(&self, glyphs: &Glyphs) -> &'static str {
        match self {
            Status::ApproveShip
            | Status::ApprovePlan
            | Status::CheckPlan
            | Status::ReviewNeedsYou => glyphs.warn,
            Status::Broken | Status::NoAnswer => glyphs.err,
            Status::FixFindings | Status::Active(_) => "~",
            Status::Quiet => "=",
            Status::Idle => " ",
        }
    }

    /// The colour of the symbol and the words.
    pub fn tone(&self) -> Tone {
        match self {
            Status::Broken | Status::NoAnswer => ERROR,
            Status::FixFindings | Status::Active(_) => VOLT,
            Status::Quiet | Status::Idle => SMOKE,
            _ => WARN,
        }
    }
}

/// Sorts the tasks: groups by their most urgent row, rows by urgency and then by latest change.
/// Idle folders are counted, and get a row only with `show_idle`; their problems are kept.
pub fn board(facts: Vec<Facts>, mut problems: Vec<String>, now: u64, show_idle: bool) -> Board {
    let mut rows: Vec<Row> = facts.into_iter().map(|facts| row(facts, now)).collect();
    let idle = rows.iter().filter(|r| r.status == Status::Idle).count();
    rows.retain(|r| {
        let shown = show_idle || r.status != Status::Idle;
        if !shown {
            problems.extend(r.problems());
        }
        shown
    });
    let urgency = |r: &Row| (r.status.rank(), Reverse(r.changed));
    let mut groups = HashMap::new();
    for r in &rows {
        let first = groups.entry(r.group.clone()).or_insert_with(|| urgency(r));
        *first = (*first).min(urgency(r));
    }
    rows.sort_by(|a, b| {
        let key = |r: &Row| (groups.get(&r.group).copied(), r.group.clone(), urgency(r));
        key(a)
            .cmp(&key(b))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.facts.place.path.cmp(&b.facts.place.path))
    });
    Board {
        rows,
        idle,
        problems,
    }
}

/// Whether the folder has no task: it answers, has no active flow and no interrupted creation.
pub fn is_idle(facts: &Facts) -> bool {
    facts.state == IDLE && !interrupted(facts) && !silent(facts)
}

/// Whether the folder did not answer in time, so that the facts are from before.
fn silent(facts: &Facts) -> bool {
    facts.problems.iter().any(|line| line == NO_ANSWER)
}

/// `now`, `12s`, `2m`, `3h` or `16d`. A time in the future is `now`.
pub fn age(changed: u64, now: u64) -> String {
    match now.saturating_sub(changed) {
        0 => "now".to_string(),
        s @ 1..60 => format!("{s}s"),
        s @ 60..3_600 => format!("{}m", s / 60),
        s @ 3_600..DAY => format!("{}h", s / 3_600),
        s => format!("{}d", s / DAY),
    }
}

/// The status in words, with the age where it says something: `Building · 2m`, `Quiet 16d`.
pub fn status_text(row: &Row, now: u64) -> String {
    let word = row.status.word();
    match (row.status, row.changed) {
        (Status::Active(_) | Status::FixFindings, Some(changed)) if row.changed_known => {
            format!("{word} \u{b7} {}", age(changed, now))
        }
        (Status::Quiet, Some(changed)) => format!("{word} {}", age(changed, now)),
        _ => word.to_string(),
    }
}

fn row(facts: Facts, now: u64) -> Row {
    let touched = facts.git.iter().flat_map(|git| &git.repos);
    let changed = touched
        .filter_map(|repo| repo.touched)
        .chain(facts.moved)
        .chain(facts.plan_touched)
        .chain(facts.design_touched)
        .max();
    let changed_known = changed_known(&facts) && !silent(&facts);
    Row {
        name: name(&facts),
        group: facts.place.group.clone(),
        extra_repos: match &facts.place.kind {
            Kind::Checkout => 0,
            Kind::Workspace(entry) => entry.repos.len().saturating_sub(1),
        },
        state: facts.state.clone(),
        progress: progress(&facts),
        status: status(&facts, changed.filter(|_| changed_known), now),
        changed,
        changed_known,
        facts,
    }
}

fn name(facts: &Facts) -> String {
    let branch = || facts.git.as_ref()?.repos.first()?.branch.clone();
    match &facts.place.kind {
        Kind::Workspace(entry) => entry.id.clone(),
        Kind::Checkout => facts.feature.clone().or_else(branch).unwrap_or_else(|| {
            let path = &facts.place.path;
            let folder = path.file_name().unwrap_or(path.as_os_str());
            folder.to_string_lossy().into_owned()
        }),
    }
}

fn progress(facts: &Facts) -> Progress {
    match &facts.plan {
        Plan::None if matches!(facts.state.as_str(), "feature.design" | "feature.plan") => {
            Progress::NoPlanYet
        }
        Plan::None => Progress::Dash,
        Plan::InStore => Progress::InStore,
        Plan::Unreadable(_) => Progress::Unreadable,
        Plan::Read(plan) if plan.tasks.is_empty() => Progress::NoSteps,
        Plan::Read(plan) => Progress::Count {
            done: plan
                .tasks
                .iter()
                .filter(|task| task.status == TaskStatus::Done)
                .count(),
            total: plan.tasks.len(),
        },
    }
}

/// Whether Git was asked and gave every time that could be the last change. A folder outside
/// Git has only its flow files, and those are always read.
fn changed_known(facts: &Facts) -> bool {
    (facts.git.as_ref()).is_some_and(|git| !git.old && !git.times_missing)
}

/// The first match of the table "Status words" in the design. `changed` is `None` when the last
/// change is not fully known: then the task never counts as still.
fn status(facts: &Facts, changed: Option<u64>, now: u64) -> Status {
    let since = changed.map(|changed| now.saturating_sub(changed));
    let verdict = current_verdict(facts);
    let state = facts.state.as_str();
    if silent(facts) {
        return Status::NoAnswer;
    }
    if state == "feature.verify" && verdict == Some("passed") {
        return Status::ApproveShip;
    }
    if state == "feature.plan" && since.is_some_and(|since| since >= SETTLED) {
        match &facts.plan {
            Plan::Read(plan) if !plan.tasks.is_empty() => return Status::ApprovePlan,
            Plan::InStore => return Status::CheckPlan,
            _ => {}
        }
    }
    if verdict == Some("human_needed") {
        return Status::ReviewNeedsYou;
    }
    if state == UNKNOWN || interrupted(facts) {
        return Status::Broken;
    }
    if verdict == Some("gaps_found") {
        return Status::FixFindings;
    }
    if state == IDLE {
        return Status::Idle;
    }
    if since.is_some_and(|since| since >= DAY) {
        return Status::Quiet;
    }
    Status::Active(work(state))
}

/// The verdict, unless the receipt is older than the last flow move: then it belongs to an
/// earlier round.
fn current_verdict(facts: &Facts) -> Option<&str> {
    let current = facts.verdict_at? >= facts.moved?;
    facts.verdict.as_deref().filter(|_| current)
}

/// Whether `vibe task start` did not finish.
fn interrupted(facts: &Facts) -> bool {
    matches!(&facts.place.kind, Kind::Workspace(entry) if entry.state == State::Creating)
}

fn work(state: &str) -> &'static str {
    match state {
        "feature.design" => "Designing",
        "feature.plan" => "Planning",
        "feature.impl" => "Building",
        "feature.verify" => "Reviewing",
        "feature.compound" => "Wrapping up",
        "quick.triage" => "Triage",
        "quick.fix" => "Fixing",
        "quick.verify" => "Checking",
        "strategy.brainstorm" => "Brainstorming",
        "strategy.spec" => "Writing spec",
        _ if state.starts_with("setup.") => "Setting up",
        _ => "Active",
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use std::path::PathBuf;

    use vibe_spec::{PlanProgress, PlanTask};

    use super::*;
    use crate::board::facts::{GitFacts, RepoGit};
    use crate::board::places::Place;
    use crate::workspace::registry::{Entry, Repo};

    const NOW: u64 = 1_800_000_000;

    /// A checkout `/code/<folder>` whose cursor moved an hour ago.
    fn facts(folder: &str, state: &str) -> Facts {
        Facts {
            place: Place {
                path: PathBuf::from("/code").join(folder),
                kind: Kind::Checkout,
                group: "api".to_string(),
                global_first: false,
            },
            state: state.to_string(),
            feature: Some(folder.to_string()),
            moved: Some(NOW - 3_600),
            plan: Plan::None,
            design: None,
            plan_touched: None,
            design_touched: None,
            verdict: None,
            verdict_at: None,
            moves: Vec::new(),
            git: Some(GitFacts::default()),
            problems: Vec::new(),
        }
    }

    fn reviewed(state: &str, verdict: &str, at: u64) -> Facts {
        Facts {
            verdict: Some(verdict.to_string()),
            verdict_at: Some(at),
            ..facts("login", state)
        }
    }

    fn plan(done: usize, total: usize) -> Plan {
        let task = |index: usize| PlanTask {
            id: index.to_string(),
            title: None,
            status: if index < done {
                TaskStatus::Done
            } else {
                TaskStatus::InProgress
            },
            done: 0,
            total: 0,
        };
        Plan::Read(PlanProgress {
            plan: PathBuf::from("plan.md"),
            design: None,
            others: Vec::new(),
            tasks: (0..total).map(task).collect(),
        })
    }

    fn git(branch: Option<&str>, touched: Option<u64>) -> Option<GitFacts> {
        Some(GitFacts {
            repos: vec![RepoGit {
                name: "api".to_string(),
                path: PathBuf::from("/code/api"),
                branch: branch.map(str::to_string),
                unsaved: Some(0),
                touched,
                old: false,
            }],
            ..GitFacts::default()
        })
    }

    fn workspace(repos: usize, state: State) -> Kind {
        let repo = |index| Repo {
            name: format!("r{index}"),
            project: "p".to_string(),
            base: "main".to_string(),
            path: PathBuf::from("/ws/r"),
            spec_mode: "repo-first".to_string(),
            main_checkout: PathBuf::from("/code/api"),
        };
        Kind::Workspace(Entry {
            id: "ws-id".to_string(),
            root: PathBuf::from("/ws"),
            branch: "task/ws-id".to_string(),
            created: String::new(),
            state,
            repos: (0..repos).map(repo).collect(),
        })
    }

    fn only(facts: Facts) -> Row {
        let mut board = board(vec![facts], Vec::new(), NOW, true);
        assert_eq!(board.rows.len(), 1);
        board.rows.remove(0)
    }

    fn shown(facts: Facts) -> (u8, String) {
        let row = only(facts);
        (row.status.rank(), status_text(&row, NOW))
    }

    fn is(rank: u8, text: &str) -> (u8, String) {
        (rank, text.to_string())
    }

    #[test]
    fn a_passed_review_waits_for_the_ship_approval() {
        assert_eq!(
            shown(reviewed("feature.verify", "passed", NOW)),
            is(1, "Approve ship")
        );
        assert_eq!(
            shown(reviewed("quick.verify", "passed", NOW)),
            is(6, "Checking \u{b7} 1h")
        );
    }

    #[test]
    fn a_written_plan_waits_for_its_approval() {
        let with = |plan| Facts {
            plan,
            ..facts("login", "feature.plan")
        };
        assert_eq!(shown(with(plan(0, 2))), is(2, "Approve plan"));
        assert_eq!(shown(with(Plan::InStore)), is(2, "Check plan"));
        for unfinished in [plan(0, 0), Plan::None, Plan::Unreadable("why".to_string())] {
            assert_eq!(shown(with(unfinished)), is(6, "Planning \u{b7} 1h"));
        }
    }

    #[test]
    fn a_review_that_needs_a_person_says_so() {
        for state in ["feature.verify", "quick.verify"] {
            assert_eq!(
                shown(reviewed(state, "human_needed", NOW)),
                is(3, "Review needs you")
            );
        }
    }

    #[test]
    fn an_unreadable_cursor_or_an_interrupted_start_is_broken() {
        assert_eq!(shown(facts("login", UNKNOWN)), is(4, "Broken"));
        let mut started = facts("login", IDLE);
        started.place.kind = workspace(1, State::Creating);
        assert!(!is_idle(&started));
        assert_eq!(shown(started.clone()), is(4, "Broken"));
        started.place.kind = workspace(1, State::Ready);
        assert!(is_idle(&started));
        assert_eq!(shown(started), is(8, "Idle"));
    }

    #[test]
    fn a_silent_folder_shows_no_answer_whatever_it_last_said() {
        for state in [IDLE, "feature.verify", "feature.impl"] {
            let mut facts = reviewed(state, "passed", NOW);
            facts.problems.push(NO_ANSWER.to_string());
            assert!(!is_idle(&facts));
            let row = only(facts);
            assert_eq!(
                (row.status.rank(), status_text(&row, NOW)),
                is(4, "No answer")
            );
            assert!(row.status.needs_you() && !row.changed_known);
            assert_eq!((row.name.as_str(), row.state.as_str()), ("login", state));
        }
    }

    #[test]
    fn a_review_with_gaps_goes_back_to_fixing() {
        for state in ["feature.verify", "quick.verify"] {
            assert_eq!(
                shown(reviewed(state, "gaps_found", NOW)),
                is(5, "Fix findings \u{b7} 1h")
            );
        }
    }

    #[test]
    fn every_active_state_has_its_word() {
        for (state, word) in [
            ("feature.design", "Designing"),
            ("feature.plan", "Planning"),
            ("feature.impl", "Building"),
            ("feature.verify", "Reviewing"),
            ("feature.compound", "Wrapping up"),
            ("quick.triage", "Triage"),
            ("quick.fix", "Fixing"),
            ("quick.verify", "Checking"),
            ("strategy.brainstorm", "Brainstorming"),
            ("strategy.spec", "Writing spec"),
            ("setup.apply", "Setting up"),
            ("other.state", "Active"),
        ] {
            assert_eq!(
                shown(facts("login", state)),
                is(6, &format!("{word} \u{b7} 1h"))
            );
        }
    }

    #[test]
    fn a_task_is_quiet_after_a_day() {
        let since = |seconds| Facts {
            moved: Some(NOW - seconds),
            ..facts("login", "feature.impl")
        };
        assert_eq!(shown(since(DAY - 1)), is(6, "Building \u{b7} 23h"));
        assert_eq!(shown(since(DAY)), is(7, "Quiet 1d"));
        assert_eq!(shown(since(16 * DAY)), is(7, "Quiet 16d"));
    }

    #[test]
    fn ranks_one_to_four_need_you() {
        let all = [
            Status::ApproveShip,
            Status::ApprovePlan,
            Status::CheckPlan,
            Status::ReviewNeedsYou,
            Status::Broken,
            Status::NoAnswer,
            Status::FixFindings,
            Status::Active("Building"),
            Status::Quiet,
            Status::Idle,
        ];
        assert_eq!(all.map(|s| s.rank()), [1, 2, 2, 3, 4, 4, 5, 6, 7, 8]);
        assert_eq!(all.iter().filter(|s| s.needs_you()).count(), 6);
    }

    #[test]
    fn an_old_receipt_belongs_to_the_previous_round() {
        let moved = NOW - 3_600;
        for verdict in ["passed", "human_needed", "gaps_found"] {
            assert_eq!(
                shown(reviewed("feature.verify", verdict, moved - 1)),
                is(6, "Reviewing \u{b7} 1h")
            );
        }
        assert_eq!(
            shown(reviewed("feature.verify", "passed", moved)),
            is(1, "Approve ship")
        );
    }

    #[test]
    fn a_plan_that_just_changed_is_still_planning() {
        let written = |ago| Facts {
            plan: plan(0, 2),
            plan_touched: Some(NOW - ago),
            ..facts("login", "feature.plan")
        };
        assert_eq!(shown(written(119)), is(6, "Planning \u{b7} 1m"));
        assert_eq!(shown(written(120)), is(2, "Approve plan"));
        let mut edited = written(120);
        edited.git = git(None, Some(NOW - 5));
        assert_eq!(shown(edited), is(6, "Planning \u{b7} 5s"));
    }

    #[test]
    fn a_task_is_never_still_when_the_last_change_is_not_known() {
        let failed = GitFacts {
            old: true,
            ..GitFacts::default()
        };
        let incomplete = GitFacts {
            times_missing: true,
            ..GitFacts::default()
        };
        let gaps = Facts {
            moved: Some(NOW - 3_600),
            ..reviewed("feature.verify", "gaps_found", NOW)
        };
        for git in [None, Some(failed), Some(incomplete)] {
            let with = |facts: Facts| {
                shown(Facts {
                    git: git.clone(),
                    ..facts
                })
            };
            for plan in [plan(0, 2), Plan::InStore] {
                let written = Facts {
                    plan,
                    ..facts("login", "feature.plan")
                };
                assert_eq!(with(written), is(6, "Planning"));
            }
            let old = Facts {
                moved: Some(NOW - 9 * DAY),
                ..facts("login", "feature.impl")
            };
            assert_eq!(with(old), is(6, "Building"));
            assert_eq!(with(gaps.clone()), is(5, "Fix findings"));
            assert_eq!(
                with(reviewed("feature.verify", "passed", NOW)),
                is(1, "Approve ship")
            );
        }
    }

    #[test]
    fn a_receipt_needs_a_known_flow_move() {
        let mut facts = reviewed("feature.verify", "passed", NOW);
        facts.moved = None;
        assert_eq!(shown(facts.clone()), is(6, "Reviewing"));
        facts.moved = Some(NOW);
        facts.verdict_at = None;
        assert_eq!(shown(facts), is(6, "Reviewing \u{b7} now"));
    }

    #[test]
    fn problems_of_hidden_rows_are_kept() {
        let mut idle = facts("a", IDLE);
        idle.problems.push("ledger".to_string());
        let hidden = board(vec![idle.clone()], vec!["registry".to_string()], NOW, false);
        assert_eq!(hidden.problems, ["registry", "a: ledger"]);
        let shown = board(vec![idle], Vec::new(), NOW, true);
        assert_eq!(shown.problems, Vec::<String>::new());
        assert_eq!(shown.rows[0].problems(), ["a: ledger"]);
    }

    #[test]
    fn the_latest_change_counts() {
        let mut all = facts("login", "feature.impl");
        assert_eq!(only(all.clone()).changed, Some(NOW - 3_600));
        all.plan_touched = Some(NOW - 60);
        assert_eq!(only(all.clone()).changed, Some(NOW - 60));
        all.git = git(None, Some(NOW - 30));
        assert_eq!(only(all.clone()).changed, Some(NOW - 30));
        all.git = git(None, None);
        assert_eq!(only(all.clone()).changed, Some(NOW - 60));
        all.design_touched = Some(NOW - 20);
        assert_eq!(only(all.clone()).changed, Some(NOW - 20));
        all.design_touched = None;
        (all.moved, all.plan_touched) = (None, None);
        assert_eq!(shown(all), is(6, "Building"));
    }

    #[test]
    fn progress_says_what_is_known_about_the_plan() {
        for (state, plan, want) in [
            ("feature.design", Plan::None, Progress::NoPlanYet),
            ("feature.plan", Plan::None, Progress::NoPlanYet),
            ("feature.impl", Plan::None, Progress::Dash),
            ("quick.fix", Plan::None, Progress::Dash),
            ("feature.impl", Plan::InStore, Progress::InStore),
            ("feature.impl", plan(0, 0), Progress::NoSteps),
            (
                "feature.impl",
                plan(1, 3),
                Progress::Count { done: 1, total: 3 },
            ),
            (
                "feature.impl",
                Plan::Unreadable("why".to_string()),
                Progress::Unreadable,
            ),
        ] {
            let row = only(Facts {
                plan,
                ..facts("login", state)
            });
            assert_eq!(row.progress, want, "{state}");
        }
    }

    #[test]
    fn groups_follow_their_most_urgent_row() {
        let at = |name: &str, group: &str, state: &str, ago: u64| {
            let mut facts = facts(name, state);
            facts.place.group = group.to_string();
            facts.moved = Some(NOW - ago);
            facts
        };
        let all = vec![
            at("web-old", "web", "feature.impl", 900),
            at("docs-now", "docs", "feature.impl", 1),
            at("api-quiet", "api", "feature.impl", 9 * DAY),
            at("web-new", "web", "feature.impl", 60),
            at("api-broken", "api", UNKNOWN, 5 * DAY),
        ];
        let names = |facts| -> Vec<String> {
            let board = board(facts, Vec::new(), NOW, false);
            board.rows.into_iter().map(|row| row.name).collect()
        };
        let want = ["api-broken", "api-quiet", "docs-now", "web-new", "web-old"];
        assert_eq!(names(all.clone()), want);
        assert_eq!(names(all.into_iter().rev().collect()), want);
    }

    #[test]
    fn groups_with_equal_urgency_stay_together() {
        let at = |name: &str, group: &str| {
            let mut facts = facts(name, "feature.impl");
            facts.place.group = group.to_string();
            facts
        };
        let all = vec![
            at("a", "web"),
            at("b", "api"),
            at("c", "web"),
            at("d", "api"),
        ];
        let board = board(all, Vec::new(), NOW, false);
        let groups: Vec<&str> = board.rows.iter().map(|row| row.group.as_str()).collect();
        assert_eq!(groups, ["api", "api", "web", "web"]);
    }

    #[test]
    fn idle_is_counted_and_hidden() {
        let all = || vec![facts("a", IDLE), facts("b", "quick.fix"), facts("c", IDLE)];
        let hidden = board(all(), vec!["registry".to_string()], NOW, false);
        assert_eq!((hidden.rows.len(), hidden.idle), (1, 2));
        assert_eq!(hidden.problems, ["registry"]);
        let shown = board(all(), Vec::new(), NOW, true);
        assert_eq!((shown.rows.len(), shown.idle), (3, 2));
        assert_eq!(shown.rows[0].name, "b");
    }

    #[test]
    fn a_future_time_is_now() {
        assert_eq!(age(NOW + 1, NOW), "now");
        assert_eq!(age(u64::MAX, NOW), "now");
        let mut later = facts("login", "feature.impl");
        later.moved = Some(NOW + 9 * DAY);
        assert_eq!(shown(later), is(6, "Building \u{b7} now"));
    }

    #[test]
    fn an_age_has_one_unit() {
        for (seconds, want) in [
            (0, "now"),
            (1, "1s"),
            (59, "59s"),
            (60, "1m"),
            (3_599, "59m"),
            (3_600, "1h"),
            (DAY - 1, "23h"),
            (DAY, "1d"),
            (16 * DAY, "16d"),
        ] {
            assert_eq!(age(NOW - seconds, NOW), want);
        }
    }

    #[test]
    fn a_task_is_named_by_workspace_then_feature_then_branch() {
        let mut all = facts("folder", "feature.impl");
        all.feature = Some("feature".to_string());
        all.git = git(Some("branch"), None);
        all.place.kind = workspace(3, State::Ready);
        let row = only(all.clone());
        assert_eq!((row.name.as_str(), row.extra_repos), ("ws-id", 2));
        all.place.kind = Kind::Checkout;
        let row = only(all.clone());
        assert_eq!((row.name.as_str(), row.extra_repos), ("feature", 0));
        all.feature = None;
        assert_eq!(only(all.clone()).name, "branch");
        all.git = git(None, None);
        assert_eq!(only(all.clone()).name, "folder");
        all.git = None;
        assert_eq!(only(all).name, "folder");
    }
}
