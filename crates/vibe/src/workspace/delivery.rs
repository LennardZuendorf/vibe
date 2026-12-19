//! Task 5. Prepare one exact effect, admit it through Flow, and reconcile by observation.
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use vibe_core::dirs::Env;
use vibe_flow::{
    candidate,
    guided::{self, EffectAdmission, GuidedState},
    paths::FlowPaths,
};
use vibe_spec::{ContextSelector, Runtime, SpecApi, SpecRequest, ValidateRequest, ValidationScope};

use super::{
    git, id, register,
    registry::{self, Entry, Registration},
    start,
};
use crate::{
    cmd::task::{PrArgs, PrOperation},
    flow::FlowEnv,
    paths::Paths,
};

const MAX_EFFECTS: usize = 256;
const MAX_PAGES: usize = 20;
const MAX_REPLY: usize = 16384;

fn strict(text: &str) -> Result<Value, String> {
    vibe_core::json::parse(text).map_err(|_| "invalid or duplicate-key JSON".to_owned())?;
    serde_json::from_str(text).map_err(|_| "invalid JSON".into())
}

fn field<'a>(doc: &'a Value, key: &str) -> Result<&'a str, String> {
    doc[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("missing delivery field {key}"))
}

fn number(doc: &Value, key: &str) -> Result<u64, String> {
    doc[key]
        .as_u64()
        .filter(|n| *n != 0)
        .ok_or_else(|| format!("missing delivery number {key}"))
}

fn exact_keys(doc: &Value, keys: &[&str]) -> bool {
    doc.as_object()
        .is_some_and(|obj| obj.len() == keys.len() && keys.iter().all(|key| obj.contains_key(*key)))
}

pub(super) fn validate_history(value: &Value, task: &str, reservation: &str) -> Result<(), String> {
    let records = value.as_array().ok_or("invalid Task delivery history")?;
    let mut keys = std::collections::BTreeSet::new();
    if records.len() > MAX_EFFECTS {
        return Err("Task delivery history exceeds its limit".into());
    }
    for (index, record) in records.iter().enumerate() {
        let tuple = &record["tuple"];
        let key = field(record, "key")?;
        if !exact_keys(record, &["key", "reservation", "tuple", "result"])
            || !git::oid(key)
            || !keys.insert(key)
            || record["reservation"] != reservation
            || tuple["task_id"] != task
            || validate_tuple(tuple).is_err()
            || (record["result"].is_null() && index + 1 != records.len())
            || (!record["result"].is_null() && !record["result"].is_object())
        {
            return Err("invalid Task delivery effect".into());
        }
    }
    Ok(())
}

pub(super) fn status(
    history: &Value,
    root: &Path,
    permit: Option<&Value>,
) -> Result<Value, String> {
    let records = history.as_array().into_iter().flatten();
    let pending = if let Some(permit) = permit {
        let record = records
            .clone()
            .find(|r| r["key"] == permit["key"])
            .ok_or("Flow admission has no matching Task delivery record")?;
        if !permit_matches(root, record, permit)? {
            return Err("Task delivery and Flow admission identities disagree".into());
        }
        Some(record)
    } else {
        records
            .clone()
            .last()
            .filter(|last| last["result"].is_null())
    };
    let latest = |operation: &str| {
        records
            .clone()
            .rev()
            .find(|r| r["tuple"]["operation"] == operation && !r["result"].is_null())
            .map(|r| &r["result"])
    };
    Ok(json!({
        "candidate":latest("prepare-commit"),
        "pr":latest("draft"),
        "pending_effect":pending.map(|r| json!({"key":r["key"],"operation":r["tuple"]["operation"],
            "run_id":r["tuple"]["run_id"],"head":r["tuple"]["head"],
            "state":if permit.is_some() {"admitted"} else {"prepared"}})),
        "next_action":pending.map(|_| "reconcile"),
    }))
}

struct Task<'a> {
    env: &'a Env,
    paths: &'a Paths,
    entry: Entry,
    registration: Registration,
    flow: FlowPaths,
    history: Vec<Value>,
}

impl<'a> Task<'a> {
    fn open(env: &'a Env, paths: &'a Paths, id: &str) -> Result<Self, String> {
        let view = registry::load_view(paths)?;
        let entry = view
            .legacy
            .find(id)
            .cloned()
            .ok_or_else(|| format!("no workspace {id:?}"))?;
        let registration = view
            .registrations
            .get(id)
            .cloned()
            .ok_or("delivery requires an external Task registration")?;
        if !registration.checkout.current(&entry.branch) {
            return Err("the registered checkout or branch changed".into());
        }
        let flow = FlowPaths::resolve(Some(&entry.root), None, &entry.root, &FlowEnv(env))
            .with_embedded(crate::payload::flow_embedding());
        let history = view
            .delivery
            .get(id)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        register::checked_source(paths, id, &registration)?;
        Ok(Self {
            env,
            paths,
            entry,
            registration,
            flow,
            history,
        })
    }

    fn state(&self) -> Result<GuidedState, String> {
        let state =
            guided::active(&self.flow)?.ok_or("delivery requires an attached guided Flow run")?;
        let reference = self
            .registration
            .guided
            .as_ref()
            .filter(|r| !r.released)
            .ok_or("attach the guided Flow run before preparing delivery")?;
        if reference.run_id != state.run_id
            || state.task_id != self.entry.id
            || state.reservation_id != self.registration.reservation
            || state.context()["root"] != json!(self.entry.root)
            || state.context()["branch"] != format!("refs/heads/{}", self.entry.branch)
            || state.context()["project"] != self.entry.repos[0].project
            || state.context()["base_ref"] != json!(self.registration.base_ref)
            || state.context()["base_commit"] != self.registration.base_commit
            || state.context()["feature"] != self.registration.feature
            || state.context()["identity"] != registry::identity_value(&self.registration.checkout)
        {
            return Err("delivery Flow context differs from the registered Task".into());
        }
        Ok(state)
    }

    fn save(&mut self, next: Vec<Value>) -> Result<(), String> {
        let id = &self.entry.id;
        self.history = registry::update_view(self.paths, |view| {
            if view.legacy.find(id) != Some(&self.entry)
                || view.registrations.get(id) != Some(&self.registration)
                || view
                    .delivery
                    .get(id)
                    .and_then(Value::as_array)
                    .map(Vec::as_slice)
                    .unwrap_or_default()
                    != self.history
            {
                return Err("Task delivery registry compare-and-swap failed".into());
            }
            view.delivery.insert(id.clone(), json!(next));
            Ok(next)
        })?;
        Ok(())
    }

    fn last_pending(&self) -> Option<&Value> {
        self.history
            .last()
            .filter(|record| record["result"].is_null())
    }

    fn commit(&self, state: &GuidedState) -> Option<&Value> {
        let approval = state.json();
        self.history.iter().rev().find(|r| {
            r["tuple"]["operation"] == "prepare-commit"
                && r["tuple"]["run_id"] == state.run_id
                && r["tuple"]["approval_id"] == approval["approval_id"]
                && r["result"]["head"].is_string()
        })
    }

    fn base_tuple(&self, state: &GuidedState, op: &str, candidate: &Value) -> Value {
        json!({
            "task_id":state.task_id, "run_id":state.run_id, "revision":state.revision,
            "approval_id":state.json()["approval_id"],"operation":op,
            "source_ref":state.context()["branch"],"head":candidate["head"],
        })
    }

    fn attach_observation(
        &mut self,
        record: &Value,
        permit: &Value,
        result: Value,
    ) -> Result<Value, String> {
        let mut next = self.history.clone();
        let latest = next
            .iter_mut()
            .find(|r| r["key"] == record["key"])
            .ok_or("delivery effect missing from the Task registry")?;
        if *latest != *record || (!latest["result"].is_null() && latest["result"] != result) {
            return Err("delivery result would overwrite a different observation".into());
        }
        latest["result"] = result.clone();
        self.save(next)?;
        guided::resolve_effect(&self.flow, permit)?;
        Ok(result)
    }

    fn intent(&mut self, tuple: &Value, key: &str) -> Result<(), String> {
        if guided::pending_effect(&self.flow)?.is_some() {
            return Err("a possibly completed effect already requires reconciliation".into());
        }
        let record = json!({"key":key,"reservation":self.registration.reservation,"tuple":tuple,"result":null});
        if let Some(pending) = self.last_pending() {
            if pending == &record {
                return Ok(());
            }
            return Err("reconcile the existing delivery intent first".into());
        }
        if self.history.iter().any(|r| r["key"] == key) {
            return Err("delivery effect was already observed; reconcile instead".into());
        }
        let mut next = self.history.clone();
        next.push(record);
        self.save(next)
    }

    fn permit(
        &self,
        tuple: &Value,
        candidate: &Value,
        key: &str,
        attestation: &Value,
    ) -> Result<guided::EffectPermit, String> {
        guided::admit_effect(
            &self.flow,
            &EffectAdmission {
                key,
                candidate,
                observation: tuple,
                attestation,
                reservation_id: &self.registration.reservation,
            },
        )
    }

    fn observe_local(&mut self, record: &Value, permit: &Value) -> Result<Value, String> {
        let tuple = &record["tuple"];
        let parent = field(tuple, "head")?;
        let tree = field(tuple, "tree")?;
        let head = git::commit_at(&self.entry.root, "HEAD")?;
        if head == parent {
            return Err("the prepared commit has not been observed; compare the parent and tree before committing".into());
        }
        git::exact_commit(&self.entry.root, &head, parent, tree)?;
        self.attach_observation(
            record,
            permit,
            json!({"state":"observed","head":head,"tree":tree,"parent":parent}),
        )
    }

    fn reconcile(&mut self, only_commit: bool) -> Result<Value, String> {
        let Some(permit) = guided::pending_effect(&self.flow)? else {
            if let Some(last) = self.last_pending().cloned() {
                if only_commit {
                    return Err("the prepared commit was not admitted; use reconcile".into());
                }
                let mut next = self.history.clone();
                next.pop();
                self.save(next)?;
                return Ok(json!({"state":"not_admitted","key":last["key"]}));
            }
            if only_commit {
                return self
                    .history
                    .iter()
                    .rev()
                    .find(|r| r["tuple"]["operation"] == "prepare-commit")
                    .map(|r| r["result"].clone())
                    .ok_or("no prepared commit to observe".into());
            }
            return self.observe_history();
        };
        let record = self
            .history
            .iter()
            .find(|r| r["key"] == permit["key"])
            .cloned()
            .ok_or("the Flow permit has no matching Task delivery intent")?;
        let tuple = &record["tuple"];
        if !permit_matches(&self.entry.root, &record, &permit)? {
            return Err("Flow and Task disagree on the original delivery effect".into());
        }
        let local = tuple["operation"] == "prepare-commit";
        if only_commit && !local {
            return Err("observe-commit requires a prepared local commit".into());
        }
        if !record["result"].is_null() {
            if local {
                let observed = &record["result"];
                git::exact_commit(
                    &self.entry.root,
                    field(observed, "head")?,
                    field(tuple, "head")?,
                    field(tuple, "tree")?,
                )?;
            } else {
                let github = self.observation_client(tuple)?;
                if observe_effect(&self.entry.root, &github, &record)?.as_ref()
                    != Some(&record["result"])
                {
                    return Err(
                        "saved delivery observation changed before permit resolution".into(),
                    );
                }
            }
            guided::resolve_effect(&self.flow, &permit)?;
            return Ok(record["result"].clone());
        }
        if local {
            return self.observe_local(&record, &permit);
        }
        let github = self.observation_client(tuple)?;
        let observed = observe_effect(&self.entry.root, &github, &record)?
            .ok_or("possibly sent effect has no proven result; pause without replay")?;
        self.attach_observation(&record, &permit, observed)
    }

    fn observe_history(&self) -> Result<Value, String> {
        let Some(last) = self
            .history
            .iter()
            .rev()
            .find(|r| r["tuple"]["destination"].is_object())
        else {
            if self.registration.outcome == "draft" {
                let github = GitHub::connect(&self.entry.root)?;
                let dest = authenticated_destination(&github, self)?;
                let (head, base) = current_tips(&github, &dest)?;
                return Ok(
                    json!({"state":"no_remote_effects","destination":dest,"head":head,"base":base}),
                );
            }
            return Ok(json!({"state":"no_remote_effects"}));
        };
        let github = self.observation_client(&last["tuple"])?;
        let mut result = observe_effect(&self.entry.root, &github, last)?
            .ok_or("saved delivery object was deleted, edited or moved")?;
        if result != last["result"] {
            return Err("saved delivery object changed; pause for reconciliation".into());
        }
        let tuple = &last["tuple"];
        let dest = &tuple["destination"];
        let handoff = (|| {
            let state = self.state()?;
            let head = field(tuple, "head")?;
            let review = self.review(&state, head, None)?;
            let checks = guided::delivery_checks(&self.flow, &state)?;
            let spec = self.validate_spec()?;
            let pull = number(&result, "pr")?;
            let all_threads = threads(&github, dest, pull)?;
            if all_threads
                .iter()
                .any(|thread| thread["isResolved"] != true)
            {
                return Err("unresolved review threads remain".to_owned());
            }
            let ci = required_checks(&github, dest, head, field(tuple, "base_tip")?)?;
            let current = observe_effect(&self.entry.root, &github, last)?;
            if current.as_ref() != Some(&last["result"]) {
                return Err("delivery changed during handoff observation".to_owned());
            }
            guided::verify_delivery_handoff(
                &self.flow,
                &state,
                &checks["candidate"],
                field(&review, "run_id")?,
            )?;
            Ok(json!({"state":"passed","checks":checks["checks"],"spec":spec,"required_ci":ci}))
        })();
        result["handoff"] =
            handoff.unwrap_or_else(|reason| json!({"state":"paused","reason":reason}));
        Ok(result)
    }

    fn observation_client(&self, tuple: &Value) -> Result<GitHub, String> {
        let github = GitHub::connect(&self.entry.root)?;
        if tuple["account_id"] != github.account_id || tuple["account"] != github.account {
            return Err(
                "the authenticated observation account differs from the original delivery account"
                    .into(),
            );
        }
        Ok(github)
    }
}

pub(super) fn permit_matches(root: &Path, record: &Value, permit: &Value) -> Result<bool, String> {
    let mut tuple = serde_json::to_vec(&record["tuple"]).map_err(|e| e.to_string())?;
    tuple.push(b'\n');
    Ok(permit["key"] == record["key"]
        && permit["reservation_id"] == record["reservation"]
        && permit["observation_digest"] == candidate::digest(root, &tuple)?
        && ["run_id", "task_id", "revision", "approval_id", "operation"]
            .iter()
            .all(|name| permit[name] == record["tuple"][name]))
}

fn validate_tuple(tuple: &Value) -> Result<(), String> {
    let mut keys = vec![
        "task_id",
        "run_id",
        "revision",
        "approval_id",
        "operation",
        "source_ref",
        "head",
    ];
    let op = field(tuple, "operation")?;
    if op == "prepare-commit" {
        keys.push("tree");
        if !git::oid(field(tuple, "tree")?) {
            return Err("invalid prepared commit tree".into());
        }
    } else {
        keys.extend([
            "account_id",
            "account",
            "transport_account_id",
            "destination",
            "old_tip",
            "base_tip",
            "expected_state",
            "pr",
            "review_run",
            "thread",
            "comment",
            "source_digest",
            "body_digest",
            "draft_key",
            "draft_digest",
        ]);
        if !matches!(op, "push" | "draft" | "summary" | "reply") {
            return Err("unknown delivery operation".into());
        }
        validate_destination(&tuple["destination"])?;
        number(tuple, "account_id")?;
        if tuple["account_id"] != tuple["destination"]["account_id"]
            || tuple["account"] != tuple["destination"]["account"]
            || tuple["source_ref"] != tuple["destination"]["head_ref"]
            || tuple["old_tip"].as_str().is_some_and(|tip| !git::oid(tip))
        {
            return Err("delivery destination binding differs from the observed tuple".into());
        }
        if !slug_part(field(tuple, "account")?) || !git::oid(field(tuple, "base_tip")?) {
            return Err("invalid delivery account or base tip".into());
        }
    }
    if !exact_keys(tuple, &keys)
        || tuple["revision"].as_u64().is_none()
        || !git::oid(field(tuple, "head")?)
        || !field(tuple, "source_ref")?.starts_with("refs/heads/")
    {
        return Err("invalid delivery tuple".into());
    }
    Ok(())
}

fn digest(root: &Path, value: &Value) -> Result<String, String> {
    candidate::digest(root, value.to_string().as_bytes())
}

fn key(root: &Path, tuple: &Value) -> Result<String, String> {
    let dest = &tuple["destination"];
    let identity = match field(tuple, "operation")? {
        "prepare-commit" => json!([
            tuple["run_id"],
            tuple["approval_id"],
            tuple["head"],
            tuple["tree"]
        ]),
        "push" => json!([
            dest["head_id"],
            dest["head_ref"],
            tuple["old_tip"],
            tuple["head"]
        ]),
        "draft" => json!([
            tuple["task_id"],
            dest["head_id"],
            dest["base_id"],
            dest["head_ref"],
            dest["base_ref"]
        ]),
        "summary" => json!([
            dest["base_id"],
            tuple["pr"],
            tuple["head"],
            tuple["review_run"]
        ]),
        "reply" => json!([
            dest["base_id"],
            tuple["pr"],
            tuple["thread"],
            tuple["comment"],
            tuple["head"]
        ]),
        _ => return Err("unknown delivery operation".into()),
    };
    let digest = digest(root, &json!([tuple["operation"], identity]))?;
    digest
        .strip_prefix("git-object:")
        .map(str::to_owned)
        .ok_or("invalid delivery key".into())
}

fn require_consent(args: &PrArgs, tuple: &Value) -> Result<Value, String> {
    let raw = args
        .attestation
        .as_deref()
        .filter(|text| text.len() <= 32768)
        .ok_or("require the exact invocation-scoped attestation from --preview")?;
    let attestation = strict(raw)?;
    if attestation != *tuple {
        return Err(
            "fresh delivery observation differs from the invocation-scoped attestation".into(),
        );
    }
    Ok(attestation)
}

pub(crate) fn run(
    env: &Env,
    paths: &Paths,
    id: &str,
    args: PrArgs,
    body: Option<&str>,
) -> Result<Value, String> {
    id::validate(id)?;
    let _task = (!args.preview)
        .then(|| start::lock_workspace(paths, id, "delivery"))
        .transpose()?;
    let mut task = Task::open(env, paths, id)?;
    match args.operation {
        PrOperation::Reconcile => return task.reconcile(false),
        PrOperation::ObserveCommit => return task.reconcile(true),
        _ => {}
    }
    let state = task.state()?;
    let candidate = guided::delivery_candidate(&task.flow, &state)?;
    if matches!(args.operation, PrOperation::PrepareCommit) {
        if state.state != "feature.impl" {
            return Err("prepare-commit requires guided implementation before verify".into());
        }
        let root = &task.entry.root;
        let source = field(state.context(), "branch")?;
        let source_branch = branch_name(source)?;
        let base = task.registration.base_ref.as_deref().unwrap_or_default();
        let base_branch = base.strip_prefix("refs/heads/").or_else(|| {
            base.strip_prefix("refs/remotes/")
                .and_then(|path| path.split_once('/'))
                .map(|(_, branch)| branch)
        });
        let default = git::run(
            root,
            &["for-each-ref", "--format=%(symref)", "refs/remotes/"],
        )?;
        if matches!(source_branch, "main" | "master")
            || base_branch == Some(source_branch)
            || default.lines().any(|name| {
                name.strip_prefix("refs/remotes/")
                    .and_then(|name| name.split_once('/'))
                    .is_some_and(|(_, branch)| branch == source_branch)
            })
        {
            return Err("commit preparation requires a non-default branch distinct from the registered base".into());
        }
        let baseline = guided::delivery_baseline(&state);
        let original = task
            .commit(&state)
            .map_or(&baseline["head"], |r| &r["result"]["head"]);
        if candidate["head"] != *original
            || (task.commit(&state).is_none() && baseline["merge_base"] != *original)
        {
            return Err("commit preparation found unrelated commits on the source branch".into());
        }
        let mut tuple = task.base_tuple(&state, "prepare-commit", &candidate);
        guided::commit_delivery_scope(&task.flow, &state)?;
        tuple["tree"] = json!(git::staged_tree(root)?);
        if guided::delivery_candidate(&task.flow, &state)? != candidate {
            return Err("staged candidate changed while recording the intended tree".into());
        }
        if args.preview {
            return Ok(tuple);
        }
        let attestation = require_consent(&args, &tuple)?;
        let key = key(root, &tuple)?;
        task.intent(&tuple, &key)?;
        task.permit(&tuple, &candidate, &key, &attestation)?;
        return Ok(
            json!({"state":"prepared","key":key,"parent":tuple["head"],"tree":tuple["tree"]}),
        );
    }
    task.remote(&state, &candidate, &args, body)
}

fn slug_part(value: &str) -> bool {
    !matches!(value, "" | "." | "..")
        && value.len() <= 100
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

fn slug(value: &str) -> bool {
    value
        .split_once('/')
        .is_some_and(|(owner, repo)| slug_part(owner) && slug_part(repo))
}

fn github_slug(url: &str) -> Result<&str, String> {
    let path = url
        .strip_prefix("https://github.com/")
        .ok_or("delivery requires a canonical GitHub HTTPS URL without embedded credentials")?;
    let name = path.strip_suffix(".git").unwrap_or(path);
    if !slug(name) {
        return Err("unsupported GitHub HTTPS URL or credentials in its path".into());
    }
    Ok(name)
}

fn escape(value: &str) -> String {
    let mut result = String::new();
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            result.push(char::from(b));
        } else {
            use std::fmt::Write as _;
            let _ = write!(result, "%{b:02X}");
        }
    }
    result
}

fn valid_ref(name: &str) -> bool {
    name.strip_prefix("refs/heads/")
        .is_some_and(|branch| !branch.is_empty())
        && !name.contains(['\n', '\r', '\0', ':'])
}

fn validate_destination(dest: &Value) -> Result<(), String> {
    if !exact_keys(
        dest,
        &[
            "host",
            "head_repo",
            "base_repo",
            "head_id",
            "base_id",
            "push_url",
            "head_ref",
            "base_ref",
            "account",
            "account_id",
        ],
    ) || dest["host"] != "github.com"
        || github_slug(field(dest, "push_url")?)? != field(dest, "head_repo")?
        || !slug(field(dest, "base_repo")?)
        || !valid_ref(field(dest, "head_ref")?)
        || !valid_ref(field(dest, "base_ref")?)
    {
        return Err("invalid or unsupported delivery destination".into());
    }
    number(dest, "head_id")?;
    number(dest, "base_id")?;
    number(dest, "account_id")?;
    if !slug_part(field(dest, "account")?) {
        return Err("invalid destination account".into());
    }
    Ok(())
}

struct Page {
    body: Value,
    next: bool,
}

trait Api {
    fn request(&self, path: &str, body: Option<&Value>) -> Result<Option<Page>, String>;
}

struct GitHub {
    token: String,
    account_id: u64,
    account: String,
}

impl GitHub {
    fn connect(root: &Path) -> Result<Self, String> {
        let out = Command::new("gh")
            .current_dir(root)
            .args(["auth", "token", "--hostname", "github.com"])
            .env("GH_PROMPT_DISABLED", "1")
            .env_remove("GH_DEBUG")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|_| "GitHub API authentication is unavailable")?;
        if !out.status.success() {
            return Err("GitHub API authentication is unavailable".into());
        }
        let decoded = std::str::from_utf8(&out.stdout).map_err(|_| "invalid GitHub credential")?;
        Self::authenticate(check_token(decoded.trim())?.to_owned())
    }

    fn authenticate(token: String) -> Result<Self, String> {
        let mut client = Self {
            token,
            account_id: 0,
            account: String::new(),
        };
        let user = get(&client, "/user")?;
        let account = field(&user, "login")?;
        if !slug_part(account) || user["type"] != "User" {
            return Err("GitHub credentials did not identify a supported user account".into());
        }
        client.account = account.to_owned();
        client.account_id = number(&user, "id")?;
        Ok(client)
    }

    fn push_credential(&self, root: &Path, dest: &Value) -> Result<String, String> {
        let repo = field(dest, "head_repo")?;
        let (username, token) = git::transport_credential(root, repo)?;
        if !slug_part(&username) {
            return Err("invalid Git HTTPS credential username".into());
        }
        check_token(&token)?;
        let identity = Self::authenticate(token)?;
        if identity.account_id != self.account_id || identity.account != self.account {
            return Err("Git transport and GitHub API authenticated different accounts".into());
        }
        let repository = repository(&identity, repo)?;
        if repository["permissions"]["push"] != true || repository["id"] != dest["head_id"] {
            return Err(
                "Git transport credential has no write permission for the pinned repository".into(),
            );
        }
        let credentials = format!("{username}:{}", identity.token);
        Ok(format!(
            "Authorization: Basic {}",
            base64(credentials.as_bytes())
        ))
    }
}

fn base64(bytes: &[u8]) -> String {
    let digits = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut result = String::new();
    for chunk in bytes.chunks(3) {
        let a = chunk[0];
        let b = chunk.get(1).copied().unwrap_or_default();
        let c = chunk.get(2).copied().unwrap_or_default();
        result.push(char::from(digits[(a >> 2) as usize]));
        result.push(char::from(digits[(((a & 3) << 4) | (b >> 4)) as usize]));
        result.push(if chunk.len() > 1 {
            char::from(digits[(((b & 15) << 2) | (c >> 6)) as usize])
        } else {
            '='
        });
        result.push(if chunk.len() > 2 {
            char::from(digits[(c & 63) as usize])
        } else {
            '='
        });
    }
    result
}

fn check_token(token: &str) -> Result<&str, String> {
    if token.is_empty()
        || token.len() > 1024
        || !token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
    {
        return Err("invalid GitHub credential".into());
    }
    Ok(token)
}

impl Api for GitHub {
    fn request(&self, path: &str, body: Option<&Value>) -> Result<Option<Page>, String> {
        if !path.starts_with('/') || path.starts_with("//") || path.contains(['\n', '\r', '\0']) {
            return Err("invalid GitHub API route".into());
        }
        let url = format!("https://api.github.com{path}");
        let mut config = format!("header = \"Authorization: Bearer {}\"\n", self.token);
        if let Some(body) = body {
            let quoted = body.to_string().replace('\\', "\\\\").replace('"', "\\\"");
            config.push_str(&format!("data-binary = \"{quoted}\"\n"));
        }
        let mut child = Command::new("curl")
            .args([
                "--disable",
                "--silent",
                "--include",
                "--suppress-connect-headers",
                "--noproxy",
                "*",
                "--proto",
                "=https",
                "--max-time",
                "20",
                "--max-filesize",
                "8388608",
                "--header",
                "Accept: application/vnd.github+json",
                "--header",
                "Content-Type: application/json",
                "--header",
                "X-GitHub-Api-Version: 2022-11-28",
                "--config",
                "-",
                "--url",
                &url,
            ])
            .env_remove("SSLKEYLOGFILE")
            .env_remove("CURL_CA_BUNDLE")
            .env_remove("SSL_CERT_FILE")
            .env_remove("SSL_CERT_DIR")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "could not start the GitHub request")?;
        child
            .stdin
            .take()
            .ok_or("GitHub request input unavailable")?
            .write_all(config.as_bytes())
            .map_err(|_| "GitHub request input closed")?;
        let out = child
            .wait_with_output()
            .map_err(|_| "GitHub response was interrupted")?;
        if !out.status.success() {
            return Err("GitHub response was incomplete or unavailable".into());
        }
        parse_http(&out.stdout)
    }
}

fn parse_http(response: &[u8]) -> Result<Option<Page>, String> {
    let response = std::str::from_utf8(response).map_err(|_| "GitHub returned non-UTF-8 data")?;
    let (headers, body) = response
        .split_once("\r\n\r\n")
        .ok_or("incomplete GitHub HTTP response")?;
    let code = headers
        .lines()
        .next()
        .filter(|line| line.starts_with("HTTP/"))
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or("missing GitHub HTTP status")?;
    if code == 404 {
        return Ok(None);
    }
    if !matches!(code, 200 | 201) {
        return Err(format!(
            "GitHub returned HTTP {code}; delivery observation is blocked"
        ));
    }
    let mut next = false;
    for line in headers.lines().skip(1) {
        let (header, value) = line
            .split_once(':')
            .ok_or("invalid GitHub response header")?;
        if header.eq_ignore_ascii_case("link") {
            for part in value.split(',') {
                let (url, link) = part
                    .trim()
                    .split_once(">; rel=\"")
                    .ok_or("invalid pagination link")?;
                if !url.starts_with("<https://api.github.com/") || !link.ends_with('"') {
                    return Err("unsupported GitHub pagination link".into());
                }
                if link == "next\"" {
                    if next {
                        return Err("ambiguous GitHub pagination".into());
                    }
                    next = true;
                }
            }
        }
        if header.eq_ignore_ascii_case("location") {
            return Err("redirected GitHub identity".into());
        }
    }
    Ok(Some(Page {
        body: strict(body)?,
        next,
    }))
}

fn get(api: &dyn Api, path: &str) -> Result<Value, String> {
    let page = api
        .request(path, None)?
        .ok_or("required GitHub object is unavailable")?;
    if page.next {
        return Err("expected one complete GitHub object".into());
    }
    Ok(page.body)
}

fn list(api: &dyn Api, path: &str, key: Option<&str>) -> Result<Vec<Value>, String> {
    list_bound(api, path, key, None)
}

fn list_bound(
    api: &dyn Api,
    path: &str,
    key: Option<&str>,
    sha: Option<&str>,
) -> Result<Vec<Value>, String> {
    let separator = if path.contains('?') { '&' } else { '?' };
    let mut all = Vec::new();
    let mut ids = std::collections::BTreeSet::new();
    let mut total = None;
    let mut expected_next = false;
    for index in 1..=MAX_PAGES {
        let endpoint = format!("{path}{separator}per_page=100&page={index}");
        let response = api
            .request(&endpoint, None)?
            .ok_or("GitHub listing is unavailable")?;
        if sha.is_some_and(|sha| response.body["sha"] != sha) {
            return Err(
                "combined GitHub status envelope does not identify the approved head".into(),
            );
        }
        let rows = if let Some(key) = key {
            let page_total = response.body["total_count"]
                .as_u64()
                .ok_or("missing GitHub listing count")?;
            if total
                .replace(page_total)
                .is_some_and(|old| old != page_total)
            {
                return Err("GitHub listing changed while paging".into());
            }
            response.body[key].as_array()
        } else {
            response.body.as_array()
        }
        .ok_or("incomplete GitHub listing")?;
        if rows.len() > 100 || ((expected_next || response.next) && rows.is_empty()) {
            return Err("inconsistent GitHub page size".into());
        }
        for item in rows {
            if let Some(id) = item["id"].as_u64()
                && !ids.insert(id)
            {
                return Err("GitHub listing repeated an identity while paging".into());
            }
            all.push(item.clone());
        }
        expected_next = response.next;
        if !response.next && rows.len() < 100 {
            if total.is_some_and(|count| count != all.len() as u64) {
                return Err("GitHub listing did not return its advertised count".into());
            }
            return Ok(all);
        }
    }
    Err("GitHub listing exceeded its complete pagination bound".into())
}

fn config_one(root: &Path, setting: &str) -> Result<Option<String>, String> {
    let values = git::config_values(root, setting)?;
    match values.as_slice() {
        [] => Ok(None),
        [value] if !value.is_empty() => Ok(Some(value.clone())),
        _ => Err("delivery refuses multiple effective Git remote settings".into()),
    }
}

fn remote_repo(root: &Path, name: &str, push: bool) -> Result<(String, String), String> {
    if !slug_part(name) || name.starts_with('-') {
        return Err("unsupported registered Git remote name".into());
    }
    let fetch = config_one(root, &format!("remote.{name}.url"))?
        .ok_or("registered Git remote has no URL")?;
    github_slug(&fetch)?;
    let url = if push {
        config_one(root, &format!("remote.{name}.pushurl"))?.unwrap_or(fetch)
    } else {
        fetch
    };
    let repo = github_slug(&url)?.to_owned();
    let args = if push {
        vec!["remote", "get-url", "--push", "--all", name]
    } else {
        vec!["remote", "get-url", "--all", name]
    };
    if git::run(root, &args)?.lines().collect::<Vec<_>>() != [url.as_str()] {
        return Err(
            "configured Git remote does not resolve to one approved HTTPS destination".into(),
        );
    }
    Ok((repo, url))
}

fn repository(api: &dyn Api, name: &str) -> Result<Value, String> {
    if !slug(name) {
        return Err("invalid GitHub repository selector".into());
    }
    let repo = get(api, &format!("/repos/{name}"))?;
    if !field(&repo, "full_name")?.eq_ignore_ascii_case(name)
        || repo["archived"] != false
        || repo["disabled"] != false
        || !field(&repo, "default_branch").is_ok_and(|s| !s.is_empty())
    {
        return Err("GitHub repository moved or cannot accept delivery".into());
    }
    number(&repo, "id")?;
    Ok(repo)
}

fn authenticated_destination(github: &GitHub, task: &Task<'_>) -> Result<Value, String> {
    let mut dest = destination(github, task)?;
    dest["account_id"] = json!(github.account_id);
    dest["account"] = json!(github.account);
    validate_destination(&dest)?;
    Ok(dest)
}

fn destination(api: &dyn Api, task: &Task<'_>) -> Result<Value, String> {
    let entry = &task.entry;
    let branch = &entry.branch;
    let root = &entry.root;
    git::refuse_transport_rewrites(root)?;
    let branch_remote = config_one(root, &format!("branch.{branch}.remote"))?;
    let push_remote = config_one(root, &format!("branch.{branch}.pushRemote"))?
        .or(config_one(root, "remote.pushDefault")?)
        .or(branch_remote.clone())
        .unwrap_or_else(|| "origin".into());
    let base = task
        .registration
        .base_ref
        .as_deref()
        .ok_or("GitHub delivery needs a named registered base")?;
    let (base_remote, base_branch) = if let Some(path) = base.strip_prefix("refs/remotes/") {
        let (remote, branch) = path
            .split_once('/')
            .ok_or("invalid remote-tracking base ref")?;
        (remote.to_owned(), branch)
    } else if let Some(branch) = base.strip_prefix("refs/heads/") {
        (
            config_one(root, &format!("branch.{branch}.remote"))?
                .unwrap_or_else(|| "origin".into()),
            branch,
        )
    } else {
        return Err("GitHub delivery needs a registered base branch".into());
    };
    let (head_repo, url) = remote_repo(root, &push_remote, true)?;
    let (base_repo, _) = remote_repo(root, &base_remote, false)?;
    let head = repository(api, &head_repo)?;
    let base = repository(api, &base_repo)?;
    if branch == base_branch
        || head["default_branch"] == branch.as_str()
        || base["default_branch"] == branch.as_str()
    {
        return Err(
            "delivery refuses the default or selected base branch as source/destination".into(),
        );
    }
    let dest = json!({
        "host":"github.com","head_repo":head_repo,"base_repo":base_repo,
        "head_id":head["id"],"base_id":base["id"],"push_url":url,
        "head_ref":format!("refs/heads/{branch}"),"base_ref":format!("refs/heads/{base_branch}"),
    });
    Ok(dest)
}

fn branch_name(reference: &str) -> Result<&str, String> {
    reference
        .strip_prefix("refs/heads/")
        .filter(|s| !s.is_empty())
        .ok_or("expected full branch ref".into())
}

fn tip(api: &dyn Api, repo: &str, reference: &str) -> Result<Option<String>, String> {
    let name = branch_name(reference)?
        .split('/')
        .map(escape)
        .collect::<Vec<_>>()
        .join("/");
    let page = api.request(&format!("/repos/{repo}/git/ref/heads/{name}"), None)?;
    let Some(page) = page else { return Ok(None) };
    let sha = field(&page.body["object"], "sha")?;
    if page.next
        || page.body["ref"] != reference
        || page.body["object"]["type"] != "commit"
        || !git::oid(sha)
    {
        return Err("GitHub returned a different or incomplete ref".into());
    }
    Ok(Some(sha.into()))
}

fn current_tips(api: &dyn Api, dest: &Value) -> Result<(Option<String>, String), String> {
    validate_destination(dest)?;
    let head = field(dest, "head_repo")?;
    let base = field(dest, "base_repo")?;
    if repository(api, head)?["id"] != dest["head_id"]
        || repository(api, base)?["id"] != dest["base_id"]
    {
        return Err("GitHub repository IDs changed".into());
    }
    Ok((
        tip(api, head, field(dest, "head_ref")?)?,
        tip(api, base, field(dest, "base_ref")?)?
            .ok_or("the required remote base ref is missing")?,
    ))
}

fn matching_pr(api: &dyn Api, dest: &Value) -> Result<Option<Value>, String> {
    let base = field(dest, "base_repo")?;
    let owner = field(dest, "head_repo")?
        .split_once('/')
        .ok_or("invalid head repository")?
        .0;
    let branch = branch_name(field(dest, "head_ref")?)?;
    let head_filter = escape(&format!("{owner}:{branch}"));
    let matches = list(
        api,
        &format!("/repos/{base}/pulls?state=all&head={head_filter}"),
        None,
    )?;
    if matches.len() > 1 {
        return Err("multiple GitHub pull requests match the source branch".into());
    }
    matches
        .first()
        .map(|pr| {
            get(
                api,
                &format!("/repos/{base}/pulls/{}", number(pr, "number")?),
            )
        })
        .transpose()
}

fn pr_title(task: &str) -> String {
    format!("Draft for {task}")
}

fn marker(key: &str) -> String {
    format!("<!-- vibe-task-effect:{key} -->")
}

fn observe_body(
    root: &Path,
    object: &Value,
    tuple: &Value,
    key: &Value,
    expected: &Value,
) -> Result<(), String> {
    let body = field(object, "body")?;
    if object["user"]["id"] != tuple["account_id"]
        || object["user"]["login"] != tuple["account"]
        || !body.ends_with(&marker(key.as_str().ok_or("missing delivery marker key")?))
        || json!(digest(root, &json!(body))?) != *expected
    {
        return Err("GitHub object author, marker or approved content changed".into());
    }
    Ok(())
}

fn verify_pr(
    pr: &Value,
    tuple: &Value,
    draft_key: &Value,
    draft_digest: &Value,
    root: &Path,
) -> Result<(), String> {
    let dest = &tuple["destination"];
    if pr["state"] != "open" || pr["draft"] != true || pr["merged"] != false {
        return Err("the GitHub pull request was closed, merged or taken out of draft".into());
    }
    if pr["head"]["repo"]["id"] != dest["head_id"]
        || pr["base"]["repo"]["id"] != dest["base_id"]
        || pr["head"]["ref"] != branch_name(field(dest, "head_ref")?)?
        || pr["base"]["ref"] != branch_name(field(dest, "base_ref")?)?
        || pr["head"]["sha"] != tuple["head"]
        || pr["base"]["sha"] != tuple["base_tip"]
        || pr["title"] != pr_title(field(tuple, "task_id")?)
    {
        return Err("the GitHub draft head, base, title or repository changed".into());
    }
    observe_body(root, pr, tuple, draft_key, draft_digest)
}

fn pr_result(pr: &Value, tuple: &Value) -> Result<Value, String> {
    let number = number(pr, "number")?;
    let repo = field(&tuple["destination"], "base_repo")?;
    let url = format!("https://github.com/{repo}/pull/{number}");
    if !field(pr, "html_url")?.eq_ignore_ascii_case(&url) {
        return Err("GitHub pull request returned an unexpected URL".into());
    }
    Ok(
        json!({"state":"observed","pr":number,"url":url,"head":tuple["head"],"base":tuple["base_tip"]}),
    )
}

fn comments(api: &dyn Api, dest: &Value, pr: u64, reply: bool) -> Result<Vec<Value>, String> {
    let repo = field(dest, "base_repo")?;
    let area = if reply { "pulls" } else { "issues" };
    list(api, &format!("/repos/{repo}/{area}/{pr}/comments"), None)
}

fn threads(api: &dyn Api, dest: &Value, pr: u64) -> Result<Vec<Value>, String> {
    const QUERY: &str = "query($owner:String!,$repo:String!,$pr:Int!,$after:String){repository(owner:$owner,name:$repo){databaseId pullRequest(number:$pr){number reviewThreads(first:50,after:$after){nodes{id isResolved comments(first:1){nodes{databaseId}}} pageInfo{hasNextPage endCursor}}}}}";
    let (owner, repo) = field(dest, "base_repo")?
        .split_once('/')
        .ok_or("invalid base repository")?;
    let mut after = Value::Null;
    let mut all = Vec::new();
    let mut ids = std::collections::BTreeSet::new();
    for _ in 0..MAX_PAGES {
        let body =
            json!({"query":QUERY,"variables":{"owner":owner,"repo":repo,"pr":pr,"after":after}});
        let page = api
            .request("/graphql", Some(&body))?
            .ok_or("GitHub review threads unavailable")?;
        let repo = &page.body["data"]["repository"];
        let pull = &repo["pullRequest"];
        let connection = &pull["reviewThreads"];
        if page.next
            || !page.body["errors"].is_null()
            || repo["databaseId"] != dest["base_id"]
            || pull["number"] != pr
        {
            return Err("incomplete or unrelated GitHub review threads".into());
        }
        let nodes = connection["nodes"]
            .as_array()
            .ok_or("incomplete GitHub thread page")?;
        for entry in nodes {
            let id = field(entry, "id")?;
            if !ids.insert(id.to_owned()) || entry["isResolved"].as_bool().is_none() {
                return Err("duplicate or incomplete GitHub review thread".into());
            }
            number(&entry["comments"]["nodes"][0], "databaseId")?;
            all.push(entry.clone());
        }
        match connection["pageInfo"]["hasNextPage"].as_bool() {
            Some(false) => return Ok(all),
            Some(true) if !nodes.is_empty() => {
                let cursor = field(&connection["pageInfo"], "endCursor")?;
                if after == cursor || cursor.len() > 1024 {
                    return Err("ambiguous GitHub thread cursor".into());
                }
                after = json!(cursor);
            }
            _ => return Err("incomplete GitHub thread page information".into()),
        }
    }
    Err("GitHub review threads exceeded the complete pagination bound".into())
}

fn source_comment(
    api: &dyn Api,
    root: &Path,
    dest: &Value,
    pr: u64,
    id: u64,
    allow_resolved: bool,
) -> Result<(Value, String), String> {
    let matches = threads(api, dest, pr)?;
    let mut matches = matches
        .iter()
        .filter(|t| t["comments"]["nodes"][0]["databaseId"] == id);
    let thread = matches
        .next()
        .ok_or("source is not the first comment of a bound pull-request thread")?;
    if matches.next().is_some() || (!allow_resolved && thread["isResolved"] != false) {
        return Err("source comment has an ambiguous or resolved thread".into());
    }
    let repo = field(dest, "base_repo")?;
    let expected_url = format!("https://api.github.com/repos/{repo}/pulls/{pr}");
    let comment = get(api, &format!("/repos/{repo}/pulls/comments/{id}"))?;
    if comment["id"] != id
        || !field(&comment, "pull_request_url")?.eq_ignore_ascii_case(&expected_url)
        || !comment["in_reply_to_id"].is_null()
    {
        return Err("source comment is not attached to the exact pull-request thread".into());
    }
    number(&comment["user"], "id")?;
    for name in [
        "node_id",
        "body",
        "commit_id",
        "original_commit_id",
        "path",
        "updated_at",
        "created_at",
    ] {
        field(&comment, name)?;
    }
    if !git::oid(field(&comment, "commit_id")?) || !git::oid(field(&comment, "original_commit_id")?)
    {
        return Err("source comment is missing exact commit identities".into());
    }
    let identity = json!([
        comment["id"],
        comment["node_id"],
        comment["body"],
        comment["commit_id"],
        comment["original_commit_id"],
        comment["path"],
        comment["line"],
        comment["user"]["id"],
        comment["updated_at"],
        comment["created_at"]
    ]);
    Ok((thread["id"].clone(), digest(root, &identity)?))
}

fn required_app_id(check: &Value, key: &str) -> Result<Option<u64>, String> {
    let raw = check.get(key);
    // Rulesets make integration_id optional. Classic responses report an unbound app as
    // null, and -1 is the explicit any-app sentinel for that API.
    if matches!(
        (key, raw),
        ("integration_id", None) | ("app_id", Some(Value::Null))
    ) || (key == "app_id" && raw.and_then(Value::as_i64) == Some(-1))
    {
        return Ok(None);
    }
    raw.and_then(Value::as_u64)
        .filter(|id| *id != 0)
        .map(Some)
        .ok_or_else(|| format!("invalid GitHub required check {key}"))
}

fn required_checks(api: &dyn Api, dest: &Value, head: &str, base: &str) -> Result<Value, String> {
    let name = field(dest, "base_repo")?;
    let branch = escape(branch_name(field(dest, "base_ref")?)?);
    let branch_data = get(api, &format!("/repos/{name}/branches/{branch}"))?;
    if branch_data["commit"]["sha"] != base {
        return Err("required check rules were observed on a different base tip".into());
    }
    let mut required = std::collections::BTreeSet::<(String, Option<u64>)>::new();
    if branch_data["protected"] == true {
        let config = get(api, &format!("/repos/{name}/branches/{branch}/protection"))?;
        if let Some(checks) = config
            .get("required_status_checks")
            .filter(|c| !c.is_null())
        {
            let contexts = checks["contexts"]
                .as_array()
                .ok_or("incomplete classic required checks")?;
            let apps = checks["checks"]
                .as_array()
                .ok_or("incomplete classic required check app bindings")?;
            for context in contexts {
                let name = context.as_str().ok_or("invalid required check name")?;
                let known = apps.iter().any(|app| app["context"] == name);
                if !known {
                    required.insert((name.to_owned(), None));
                }
            }
            for app in apps {
                required.insert((
                    field(app, "context")?.to_owned(),
                    required_app_id(app, "app_id")?,
                ));
            }
        }
    } else if branch_data["protected"] != false {
        return Err("GitHub branch protection observation is incomplete".into());
    }
    for rule in list(api, &format!("/repos/{name}/rules/branches/{branch}"), None)? {
        match field(&rule, "type")? {
            "required_status_checks" => {
                let checks = rule["parameters"]["required_status_checks"]
                    .as_array()
                    .ok_or("incomplete required status check rules")?;
                for check in checks {
                    required.insert((
                        field(check, "context")?.to_owned(),
                        required_app_id(check, "integration_id")?,
                    ));
                }
            }
            "creation"
            | "update"
            | "deletion"
            | "non_fast_forward"
            | "required_linear_history"
            | "required_signatures"
            | "pull_request"
            | "merge_queue" => {}
            _ => {
                return Err(
                    "GitHub requires checks whose complete exact-head evidence is unavailable"
                        .into(),
                );
            }
        }
    }
    let runs = list(
        api,
        &format!("/repos/{name}/commits/{head}/check-runs?filter=latest"),
        Some("check_runs"),
    )?;
    let statuses = list_bound(
        api,
        &format!("/repos/{name}/commits/{head}/status"),
        Some("statuses"),
        Some(head),
    )?;
    let mut observations = Vec::new();
    for (name, app) in required {
        let matched_runs = runs
            .iter()
            .filter(|run| {
                run["head_sha"] == head
                    && run["name"] == name
                    && app.is_none_or(|app| run["app"]["id"] == app)
            })
            .collect::<Vec<_>>();
        let mut candidates = statuses.iter().filter(|status| status["context"] == name);
        let status = candidates.next();
        if candidates.next().is_some()
            || matched_runs.len() > 1
            || (app.is_some() && status.is_some())
        {
            return Err("required CI has ambiguous status or check-run identity".into());
        }
        let passing_run = matched_runs.first().is_none_or(|run| {
            run["status"] == "completed"
                && matches!(
                    run["conclusion"].as_str(),
                    Some("success" | "neutral" | "skipped")
                )
        });
        if (!passing_run || status.is_some_and(|s| s["state"] != "success"))
            || (matched_runs.is_empty() && status.is_none())
        {
            return Err(format!(
                "required exact-head CI is pending or failed for {name}"
            ));
        }
        observations.push(json!({"name":name,"app_id":app,"head":head,"state":"passed"}));
    }
    Ok(json!(observations))
}

fn observe_effect(root: &Path, api: &dyn Api, record: &Value) -> Result<Option<Value>, String> {
    let tuple = &record["tuple"];
    let dest = &tuple["destination"];
    let (head, base) = current_tips(api, dest)?;
    if json!(head) != tuple["head"] || base != field(tuple, "base_tip")? {
        return Err(
            "observed remote head or base differs from the original delivery effect".into(),
        );
    }
    let op = field(tuple, "operation")?;
    if op == "push" {
        let mut result = json!({"state":"observed","head":head,"base":base,"ref":dest["head_ref"]});
        if !tuple["pr"].is_null() {
            let pr =
                matching_pr(api, dest)?.ok_or("the associated draft is missing after the push")?;
            if number(&pr, "number")? != number(tuple, "pr")? {
                return Err("the push's associated draft was replaced".into());
            }
            verify_pr(
                &pr,
                tuple,
                &tuple["draft_key"],
                &tuple["draft_digest"],
                root,
            )?;
            result = pr_result(&pr, tuple)?;
            result["ref"] = dest["head_ref"].clone();
        }
        return Ok(Some(result));
    }
    let Some(pr) = matching_pr(api, dest)? else {
        return Ok(None);
    };
    if op == "draft" {
        verify_pr(&pr, tuple, &record["key"], &tuple["body_digest"], root)?;
        return pr_result(&pr, tuple).map(Some);
    }
    if pr["number"] != tuple["pr"] {
        return Err("the recorded pull request differs from the current draft".into());
    }
    verify_pr(
        &pr,
        tuple,
        &tuple["draft_key"],
        &tuple["draft_digest"],
        root,
    )?;
    let pr_number = number(tuple, "pr")?;
    let reply = op == "reply";
    if reply {
        let (thread, source) =
            source_comment(api, root, dest, pr_number, number(tuple, "comment")?, true)?;
        if thread != tuple["thread"] || source != field(tuple, "source_digest")? {
            return Err("the recorded source comment or thread changed".into());
        }
    }
    let wanted = marker(field(record, "key")?);
    let items = comments(api, dest, pr_number, reply)?;
    let mut found = items.iter().filter(|item| {
        item["body"]
            .as_str()
            .is_some_and(|body| body.contains(&wanted))
    });
    let Some(comment) = found.next() else {
        return Ok(None);
    };
    if found.next().is_some() || (reply && comment["in_reply_to_id"] != tuple["comment"]) {
        return Err("ambiguous response marker or reply attached to a different source".into());
    }
    observe_body(root, comment, tuple, &record["key"], &tuple["body_digest"])?;
    if !record["result"].is_null() && record["result"]["comment"] != comment["id"] {
        return Err("GitHub comment was replaced".into());
    }
    Ok(Some(
        json!({"state":"observed","pr":pr_number,"comment":number(comment,"id")?,"head":head,"base":base}),
    ))
}

impl Task<'_> {
    fn validate_spec(&self) -> Result<Value, String> {
        let project = self.entry.repos[0]
            .project
            .parse()
            .map_err(|e: vibe_spec::SpecError| e.to_string())?;
        let runtime = Runtime {
            cwd: self.entry.root.clone(),
            env: self
                .env
                .iter()
                .map(|(key, value)| (key.into(), value.into()))
                .collect(),
        };
        let request = ValidateRequest {
            selector: ContextSelector {
                project: Some(project),
                checkout: Some(self.entry.root.clone()),
                branch: None,
            },
            scope: ValidationScope::SpecOnly,
            strict: true,
        };
        let validation = SpecApi::new(runtime)
            .and_then(|api| api.execute(SpecRequest::Validate(request)))
            .map_err(|error| error.to_string())?
            .data;
        if validation["strict"] != true || validation["errors"] != 0 {
            return Err("scoped Spec validation did not pass".into());
        }
        Ok(json!({"strict":true,"errors":0,"warnings":validation["warnings"]}))
    }

    fn review(
        &self,
        state: &GuidedState,
        head: &str,
        requested: Option<&str>,
    ) -> Result<Value, String> {
        let preview = register::preview(self.env, &self.entry, &self.registration)?;
        let observed =
            vibe_flow::review::run::recorded_review(&self.flow, &state.json(), Some(&preview))?
                .ok_or("delivery requires a recorded independent review")?;
        if observed["fresh"] != true
            || observed["verdict"] != "passed"
            || observed["head"] != head
            || requested.is_some_and(|run| observed["run_id"] != run)
        {
            return Err(
                "delivery needs a current passing independent review for the exact head".into(),
            );
        }
        guided::delivery_review_clear(&self.flow, field(&observed, "run_id")?)?;
        Ok(observed)
    }

    fn remote(
        &mut self,
        state: &GuidedState,
        candidate: &Value,
        args: &PrArgs,
        reply: Option<&str>,
    ) -> Result<Value, String> {
        if self.registration.outcome != "draft"
            || state.state != "feature.verify"
            || state.json()["verify_candidate"] != *candidate
        {
            return Err("GitHub delivery requires the registered draft outcome and current verify candidate".into());
        }
        let root = self.entry.root.clone();
        let head = args
            .head
            .as_deref()
            .filter(|h| git::oid(h))
            .ok_or("delivery requires the exact full head SHA")?;
        if candidate["head"] != head {
            return Err("requested delivery head is not the current candidate".into());
        }
        let commit = self
            .commit(state)
            .ok_or("delivery requires an observed authorized local commit")?;
        git::exact_commit(
            &root,
            head,
            field(&commit["result"], "parent")?,
            field(&commit["result"], "tree")?,
        )?;
        let (op, requested_review, source) = match &args.operation {
            PrOperation::Push => ("push", None, None),
            PrOperation::Draft => ("draft", None, None),
            PrOperation::Summary { run } => ("summary", Some(run.as_str()), None),
            PrOperation::Reply { comment } => ("reply", None, Some(*comment)),
            _ => return Err("invalid remote operation".into()),
        };
        let review = matches!(op, "summary" | "reply")
            .then(|| self.review(state, head, requested_review))
            .transpose()?;
        let checks = if args.preview {
            Value::Null
        } else {
            guided::delivery_checks(&self.flow, state)?
        };
        let spec = if args.preview {
            Value::Null
        } else {
            self.validate_spec()?
        };
        let github = GitHub::connect(&root)?;
        let dest = authenticated_destination(&github, self)?;
        let (old, base) = current_tips(&github, &dest)?;
        if candidate["base"] != base {
            return Err("live GitHub base tip differs from the verified base candidate".into());
        }
        let mut tuple = self.base_tuple(state, op, candidate);
        tuple["account_id"] = json!(github.account_id);
        tuple["account"] = json!(github.account);
        tuple["destination"] = dest.clone();
        tuple["old_tip"] = json!(old);
        tuple["base_tip"] = json!(base);
        tuple["expected_state"] = json!(if op == "push" { "tip" } else { "open_draft" });
        for field in [
            "transport_account_id",
            "pr",
            "review_run",
            "thread",
            "comment",
            "source_digest",
            "body_digest",
            "draft_key",
            "draft_digest",
        ] {
            tuple[field] = Value::Null;
        }
        let pr = matching_pr(&github, &dest)?;
        let saved_draft = saved_remote_binding(&self.history, &dest, old.as_deref(), pr.as_ref())?;
        let mut push = None;
        let mut ci = Value::Null;
        let mut post = None;
        if op == "push" {
            if let Some(old) = &old {
                git::require_ancestor(&root, old, head)?;
            }
            if let Some(pr) = &pr {
                let draft =
                    saved_draft.ok_or("the current draft is not owned by a saved Task effect")?;
                let mut old_tuple = tuple.clone();
                tuple["pr"] = json!(number(pr, "number")?);
                tuple["draft_key"] = draft["key"].clone();
                tuple["draft_digest"] = draft["tuple"]["body_digest"].clone();
                old_tuple["head"] = json!(old.as_deref().ok_or("draft source ref is missing")?);
                verify_pr(
                    pr,
                    &old_tuple,
                    &draft["key"],
                    &draft["tuple"]["body_digest"],
                    &root,
                )?;
            }
            tuple["transport_account_id"] = json!(github.account_id);
            push = Some(github.push_credential(&root, &dest)?);
        } else {
            if old.as_deref() != Some(head) {
                return Err("GitHub source branch has not published the verified head".into());
            }
            if op == "draft" {
                if let Some(pr) = &pr {
                    let draft = saved_draft
                        .ok_or("the current draft is not owned by a saved Task effect")?;
                    verify_pr(
                        pr,
                        &tuple,
                        &draft["key"],
                        &draft["tuple"]["body_digest"],
                        &root,
                    )?;
                    if !args.preview {
                        return pr_result(pr, &tuple);
                    }
                }
            } else {
                let pr = pr.as_ref().ok_or("no current open draft for this task")?;
                let draft =
                    saved_draft.ok_or("the current draft is not owned by a saved Task effect")?;
                let pr_number = number(pr, "number")?;
                tuple["pr"] = json!(pr_number);
                tuple["draft_key"] = draft["key"].clone();
                tuple["draft_digest"] = draft["tuple"]["body_digest"].clone();
                tuple["review_run"] =
                    review.as_ref().ok_or("missing current review")?["run_id"].clone();
                verify_pr(
                    pr,
                    &tuple,
                    &tuple["draft_key"],
                    &tuple["draft_digest"],
                    &root,
                )?;
                ci = required_checks(&github, &dest, head, &base)?;
                if let Some(comment) = source {
                    let (thread, source_digest) =
                        source_comment(&github, &root, &dest, pr_number, comment, false)?;
                    tuple["thread"] = thread;
                    tuple["comment"] = json!(comment);
                    tuple["source_digest"] = json!(source_digest);
                } else if threads(&github, &dest, pr_number)?
                    .iter()
                    .any(|t| t["isResolved"] != true)
                {
                    return Err("the exact-head draft has unresolved review threads".into());
                }
            }
        }
        let key = key(&root, &tuple)?;
        if op != "push" {
            let text = match op {
                "draft" => "Draft for independent review.".to_owned(),
                "summary" => format!(
                    "Independent Vibe review passed for head {head}. The required CI checks observed for this head passed."
                ),
                _ => redacted_reply(reply)?.to_owned(),
            };
            let body = format!("{text}\n\n{}", marker(&key));
            tuple["body_digest"] = json!(digest(&root, &json!(body))?);
            post = Some(post_request(&tuple, &body)?);
        }
        validate_tuple(&tuple)?;
        if args.preview {
            return Ok(tuple);
        }
        let attestation = require_consent(args, &tuple)?;
        if authenticated_destination(&github, self)? != dest
            || current_tips(&github, &dest)? != (old.clone(), base.clone())
            || matching_pr(&github, &dest)? != pr
        {
            return Err("GitHub destination, tips or draft changed before admission".into());
        }
        if review.is_some() {
            self.review(state, head, Some(field(&tuple, "review_run")?))?;
        }
        if let Some(comment) = source {
            let (thread, observed) =
                source_comment(&github, &root, &dest, number(&tuple, "pr")?, comment, false)?;
            if thread != tuple["thread"] || observed != field(&tuple, "source_digest")? {
                return Err("reply source changed before admission".into());
            }
        }
        if op == "summary"
            && threads(&github, &dest, number(&tuple, "pr")?)?
                .iter()
                .any(|t| t["isResolved"] != true)
        {
            return Err("unresolved review threads appeared before admission".into());
        }
        if matches!(op, "summary" | "reply") && required_checks(&github, &dest, head, &base)? != ci
        {
            return Err("required CI observation changed before admission".into());
        }
        if old.as_deref() == Some(head) && op == "push" {
            return Ok(json!({"state":"already_current","head":head,"ref":dest["head_ref"]}));
        }
        self.intent(&tuple, &key)?;
        let permit = self.permit(&tuple, candidate, &key, &attestation)?;
        let record = self
            .last_pending()
            .cloned()
            .ok_or("admitted delivery intent disappeared")?;
        let observed = submit_and_observe(&root, &github, &record, post, || {
            git::conditional_push(
                &root,
                field(&dest, "push_url")?,
                field(&dest, "head_ref")?,
                head,
                old.as_deref(),
                push.as_deref(),
            )
        })?;
        let mut result = self.attach_observation(&record, permit.record(), observed)?;
        result["checks"] = checks["checks"].clone();
        result["spec"] = spec;
        if let Some(review) = review {
            let post_check = (|| {
                if required_checks(&github, &dest, head, &base)? != ci {
                    return Err("required CI changed after the observed delivery effect".to_owned());
                }
                if op == "summary"
                    && threads(&github, &dest, number(&tuple, "pr")?)?
                        .iter()
                        .any(|thread| thread["isResolved"] != true)
                {
                    return Err(
                        "unresolved review threads appeared after the observed summary".to_owned(),
                    );
                }
                guided::verify_delivery_handoff(
                    &self.flow,
                    state,
                    candidate,
                    field(&review, "run_id")?,
                )
            })();
            if let Err(reason) = post_check {
                result["verification"] = json!({"state":"paused","reason":reason});
                ci = Value::Null;
            }
        }
        result["required_ci"] = ci;
        Ok(result)
    }
}

fn saved_remote_binding<'a>(
    history: &'a [Value],
    dest: &Value,
    old: Option<&str>,
    pr: Option<&Value>,
) -> Result<Option<&'a Value>, String> {
    let mut observed = history.iter().rev().filter(|record| {
        matches!(
            record["tuple"]["operation"].as_str(),
            Some("push" | "draft")
        ) && record["result"]["state"] == "observed"
    });
    let latest = observed.clone().next();
    if let Some(last) = latest {
        let saved = &last["tuple"]["destination"];
        if saved != dest {
            return Err(
                "GitHub repository or ref differs from the Task's saved delivery destination"
                    .into(),
            );
        }
        if old != Some(field(&last["result"], "head")?) {
            return Err("the previously observed GitHub source ref was removed or moved; reconcile the Task".into());
        }
    }
    let draft = observed.find(|r| r["tuple"]["operation"] == "draft");
    if draft.is_none() && latest.is_some_and(|last| !last["result"]["pr"].is_null()) {
        return Err("saved push refers to a draft whose Task record is missing".into());
    }
    match (draft, pr) {
        (None, None) => Ok(None),
        (Some(draft), Some(pr)) => {
            if draft["tuple"]["destination"] != *dest
                || number(&draft["result"], "pr")? != number(pr, "number")?
                || pr["head"]["repo"]["id"] != dest["head_id"]
                || pr["base"]["repo"]["id"] != dest["base_id"]
                || pr["head"]["ref"] != branch_name(field(dest, "head_ref")?)?
                || pr["base"]["ref"] != branch_name(field(dest, "base_ref")?)?
                || pr["head"]["sha"].as_str() != old
            {
                return Err(
                    "the previously observed GitHub draft was replaced or retargeted".into(),
                );
            }
            Ok(Some(draft))
        }
        (Some(_), None) => {
            Err("the previously observed GitHub draft disappeared; reconcile the Task".into())
        }
        (None, Some(_)) => Err("the current draft is not owned by a saved Task effect".into()),
    }
}

fn submit_and_observe(
    root: &Path,
    api: &dyn Api,
    admitted: &Value,
    post: Option<(String, Value)>,
    push: impl FnOnce() -> Result<(), String>,
) -> Result<Value, String> {
    let sent = match post {
        Some((path, body)) => api.request(&path, Some(&body)).map(|_| ()),
        None => push(),
    };
    observe_effect(root, api, admitted)?.ok_or_else(|| {
        sent.err()
            .unwrap_or_else(|| "possibly completed delivery is not yet observable".into())
    })
}

fn post_request(tuple: &Value, body: &str) -> Result<(String, Value), String> {
    let dest = &tuple["destination"];
    let repo = field(dest, "base_repo")?;
    let request = match field(tuple, "operation")? {
        "draft" => {
            let head_repo = field(dest, "head_repo")?;
            let branch = branch_name(field(dest, "head_ref")?)?;
            let base_branch = branch_name(field(dest, "base_ref")?)?;
            let (owner, head_name) = head_repo.split_once('/').ok_or("invalid head repository")?;
            let data = json!({"title":pr_title(field(tuple,"task_id")?),"body":body,
                "head":format!("{owner}:{branch}"),"head_repo":head_name,"base":base_branch,"draft":true});
            (format!("/repos/{repo}/pulls"), data)
        }
        "summary" => (
            format!("/repos/{repo}/issues/{}/comments", number(tuple, "pr")?),
            json!({"body":body}),
        ),
        "reply" => (
            format!(
                "/repos/{repo}/pulls/{}/comments/{}/replies",
                number(tuple, "pr")?,
                number(tuple, "comment")?
            ),
            json!({"body":body}),
        ),
        _ => return Err("unexpected GitHub request operation".into()),
    };
    Ok(request)
}

fn redacted_reply(reply: Option<&str>) -> Result<&str, String> {
    let reply = reply
        .filter(|body| !body.trim().is_empty() && body.len() <= MAX_REPLY)
        .ok_or("reply stdin needs the exact approved redacted text")?;
    let lower = reply.to_ascii_lowercase();
    if reply.contains(['\0', '\r'])
        || [
            "vibe-task-effect:",
            "github_pat_",
            "ghp_",
            "authorization:",
            "-----begin ",
            "bearer ",
            "token=",
            "/users/",
            "/home/",
        ]
        .iter()
        .any(|fragment| lower.contains(fragment))
    {
        return Err(
            "reply contains a reserved marker or unredacted credential or local path".into(),
        );
    }
    Ok(reply)
}

#[cfg(all(test, unix))]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use std::{
        cell::{Cell, RefCell},
        collections::BTreeMap,
        fs,
    };
    use vibe_core::testscratch::scratch;

    const OLD: &str = "1111111111111111111111111111111111111111";
    const HEAD: &str = "2222222222222222222222222222222222222222";
    const KEY: &str = "3333333333333333333333333333333333333333";

    #[derive(Default)]
    struct Fixtures {
        routes: RefCell<BTreeMap<String, Value>>,
        writes: Cell<usize>,
    }

    impl Fixtures {
        fn set(&mut self, route: &str, body: Value) {
            self.routes.get_mut().insert(route.into(), body);
        }
    }

    impl Api for Fixtures {
        fn request(&self, route: &str, data: Option<&Value>) -> Result<Option<Page>, String> {
            if data.is_some() && route != "/graphql" {
                self.writes.set(self.writes.get() + 1);
                return Err("interrupted fixture write".into());
            }
            let route = route.split('?').next().unwrap();
            Ok(self.routes.borrow().get(route).map(|body| Page {
                body: body.clone(),
                next: false,
            }))
        }
    }

    fn destination_fixture() -> Value {
        json!({"host":"github.com","head_repo":"user/sample","base_repo":"user/sample",
            "head_id":1,"base_id":1,"push_url":"https://github.com/user/sample.git",
            "head_ref":"refs/heads/topic","base_ref":"refs/heads/main","account_id":7,"account":"user"})
    }

    fn tuple(op: &str) -> Value {
        json!({"operation":op,"task_id":"task","run_id":"run","revision":4,"approval_id":"scope",
            "source_ref":"refs/heads/topic","head":HEAD,"destination":destination_fixture(),
            "old_tip":HEAD,"base_tip":OLD,"account_id":7,"account":"user","transport_account_id":null,
            "pr":42,"expected_state":"open_draft","review_run":"review","thread":"thread",
            "comment":70,"source_digest":null,"body_digest":null,"draft_key":null,"draft_digest":null})
    }

    fn record(tuple: Value) -> Value {
        json!({"key":KEY,"reservation":"reservation","tuple":tuple,"result":null})
    }

    fn remote() -> Fixtures {
        let mut api = Fixtures::default();
        api.set(
            "/repos/user/sample",
            json!({"id":1,"full_name":"user/sample","default_branch":"main",
            "archived":false,"disabled":false}),
        );
        api.set(
            "/repos/user/sample/git/ref/heads/main",
            json!({"ref":"refs/heads/main","object":{"sha":OLD,"type":"commit"}}),
        );
        api.set(
            "/repos/user/sample/git/ref/heads/topic",
            json!({"ref":"refs/heads/topic","object":{"sha":HEAD,"type":"commit"}}),
        );
        api.set("/repos/user/sample/pulls", json!([{"id":99,"number":42}]));
        api.set("/graphql",json!({"data":{"repository":{"databaseId":1,"pullRequest":{"number":42,"reviewThreads":{
            "nodes":[{"id":"thread","isResolved":false,"comments":{"nodes":[{"databaseId":70}]}}],
            "pageInfo":{"hasNextPage":false}
        }}}}}));
        api.set("/repos/user/sample/pulls/comments/70",json!({"id":70,"node_id":"source","body":"review",
            "commit_id":HEAD,"original_commit_id":HEAD,"path":"a","line":1,"user":{"id":10},"updated_at":"date","created_at":"date",
            "pull_request_url":"https://api.github.com/repos/user/sample/pulls/42"}));
        api
    }

    fn draft(body: &str) -> Value {
        json!({"id":99,"number":42,"html_url":"https://github.com/user/sample/pull/42","title":"Draft for task",
            "body":body,"state":"open","draft":true,"merged":false,"user":{"id":7,"login":"user"},
            "head":{"repo":{"id":1},"ref":"topic","sha":HEAD},"base":{"repo":{"id":1},"ref":"main","sha":OLD}})
    }

    #[test]
    fn task_to_pr_delivery_lost_response_observes_one_remote_acceptance() {
        let root = scratch("vibe", "delivery-lost-response");
        git::run(&root, &["init", "--initial-branch=main"]).unwrap();
        let mut api = remote();
        let draft_body = format!("draft\n\n{}", marker(KEY));
        let mut effect = tuple("draft");
        effect["body_digest"] = json!(digest(&root, &json!(draft_body)).unwrap());
        let effect = record(effect);
        let pr_endpoint = "/repos/user/sample/pulls/42";
        let written = (pr_endpoint.to_owned(), draft(&draft_body));
        api.set("/repos/user/sample/pulls", json!([]));
        assert!(observe_effect(&root, &api, &effect).unwrap().is_none());
        let post = post_request(&effect["tuple"], &draft_body).unwrap();
        let outcome = submit_and_observe(&root, &api, &effect, Some(post), || {
            panic!("draft must use API")
        });
        assert!(outcome.is_err());
        assert_eq!(api.writes.get(), 1);
        assert!(observe_effect(&root, &api, &effect).unwrap().is_none());

        // The API commits the first request before its response is lost.
        api.routes.borrow_mut().insert(written.0, written.1);
        api.set("/repos/user/sample/pulls", json!([{"id":99,"number":42}]));
        let first = observe_effect(&root, &api, &effect).unwrap().unwrap();
        let resumed = observe_effect(&root, &api, &effect).unwrap().unwrap();
        assert_eq!(first, resumed);
        assert_eq!(api.writes.get(), 1);
    }

    #[test]
    fn task_to_pr_delivery_never_recreates_a_missing_saved_ref_or_draft() {
        let root = scratch("vibe", "delivery-no-recreation");
        git::run(&root, &["init", "--initial-branch=main"]).unwrap();
        let mut api = remote();
        let dest = destination_fixture();
        let mut push = record(tuple("push"));
        push["result"] =
            json!({"state":"observed","head":HEAD,"base":OLD,"ref":"refs/heads/topic"});
        let mut draft_record = record(tuple("draft"));
        draft_record["result"] = json!({"state":"observed","head":HEAD,"base":OLD,"pr":42});
        api.set("/repos/user/sample/pulls", json!([]));
        api.routes
            .borrow_mut()
            .remove("/repos/user/sample/git/ref/heads/topic");
        let (old, _) = current_tips(&api, &dest).unwrap();
        let pr = matching_pr(&api, &dest).unwrap();
        assert!(
            saved_remote_binding(&[], &dest, old.as_deref(), pr.as_ref())
                .unwrap()
                .is_none()
        );
        for history in [[push.clone()], [draft_record.clone()]] {
            assert!(saved_remote_binding(&history, &dest, old.as_deref(), pr.as_ref()).is_err());
        }
        let history = [push, draft_record];
        assert!(saved_remote_binding(&history, &dest, Some(HEAD), None).is_err());
        assert!(saved_remote_binding(&history[..1], &dest, Some(OLD), None).is_err());
        api.set("/repos/user/sample/pulls", json!([{"id":99,"number":42}]));
        let mut changed = draft("ignored");
        changed["base"]["ref"] = json!("elsewhere");
        api.set("/repos/user/sample/pulls/42", changed);
        let pr = matching_pr(&api, &dest).unwrap();
        assert!(saved_remote_binding(&history, &dest, Some(HEAD), pr.as_ref()).is_err());
        api.set("/repos/user/sample/pulls/42", draft("still owned"));
        let pr = matching_pr(&api, &dest).unwrap();
        assert_eq!(
            saved_remote_binding(&history, &dest, Some(HEAD), pr.as_ref()).unwrap(),
            Some(&history[1])
        );
        assert_eq!(api.writes.get(), 0);
    }

    #[test]
    fn task_to_pr_delivery_ci_never_drops_invalid_app_binding() {
        let mut api = remote();
        let branch = "/repos/user/sample/branches/main";
        let classic = "/repos/user/sample/branches/main/protection";
        let rules = "/repos/user/sample/rules/branches/main";
        api.set(branch, json!({"commit":{"sha":OLD},"protected":false}));
        api.set(
            &format!("/repos/user/sample/commits/{HEAD}/status"),
            json!({"sha":HEAD,"total_count":0,"statuses":[]}),
        );
        api.set(
            &format!("/repos/user/sample/commits/{HEAD}/check-runs"),
            json!({"total_count":1,"check_runs":[{"id":88,"name":"build","head_sha":HEAD,
                "status":"completed","conclusion":"success","app":{"id":12}}]}),
        );
        let rule = |check| json!([{"type":"required_status_checks","parameters":{"required_status_checks":[check]}}]);
        for malformed in [
            json!("12"),
            json!(-1),
            json!(0),
            Value::Null,
            json!({"id":12}),
        ] {
            api.set(
                rules,
                rule(json!({"context":"build","integration_id":malformed})),
            );
            assert!(
                required_checks(&api, &destination_fixture(), HEAD, OLD).is_err(),
                "{malformed}"
            );
        }
        for check in [
            json!({"context":"build"}),
            json!({"context":"build","integration_id":12}),
        ] {
            api.set(rules, rule(check));
            assert!(required_checks(&api, &destination_fixture(), HEAD, OLD).is_ok());
        }
        api.set(rules, rule(json!({"context":"build","integration_id":13})));
        assert!(required_checks(&api, &destination_fixture(), HEAD, OLD).is_err());
        api.set(rules, json!([]));
        api.set(branch, json!({"commit":{"sha":OLD},"protected":true}));
        let protection =
            |check| json!({"required_status_checks":{"contexts":["build"],"checks":[check]}});
        for check in [
            json!({"context":"build","app_id":"12"}),
            json!({"context":"build","app_id":0}),
            json!({"context":"build"}),
        ] {
            api.set(classic, protection(check));
            assert!(required_checks(&api, &destination_fixture(), HEAD, OLD).is_err());
        }
        for binding in [Value::Null, json!(-1), json!(12)] {
            api.set(
                classic,
                protection(json!({"context":"build","app_id":binding})),
            );
            assert!(required_checks(&api, &destination_fixture(), HEAD, OLD).is_ok());
        }
    }

    #[test]
    fn task_to_pr_delivery_push_requires_its_bound_draft_after_send() {
        let root = scratch("vibe", "delivery-push-bound-draft");
        git::run(&root, &["init", "--initial-branch=main"]).unwrap();
        let mut api = remote();
        let body = format!("draft\n\n{}", marker(KEY));
        let mut effect = tuple("push");
        effect["draft_key"] = json!(KEY);
        effect["draft_digest"] = json!(digest(&root, &json!(body)).unwrap());
        let mut pull = draft(&body);
        pull["state"] = json!("closed");
        api.set("/repos/user/sample/pulls/42", pull);
        assert!(observe_effect(&root, &api, &record(effect.clone())).is_err());
        api.set("/repos/user/sample/pulls/42", draft(&body));
        let observed = observe_effect(&root, &api, &record(effect.clone()))
            .unwrap()
            .unwrap();
        assert_eq!(observed["pr"], 42);
        api.set("/repos/user/sample/pulls", json!([]));
        assert!(observe_effect(&root, &api, &record(effect)).is_err());
    }

    #[test]
    fn task_to_pr_delivery_rejects_partial_reply_source_even_with_matching_thread() {
        let root = scratch("vibe", "delivery-partial-comment");
        git::run(&root, &["init", "--initial-branch=main"]).unwrap();
        let mut api = remote();
        assert!(source_comment(&api, &root, &destination_fixture(), 42, 70, false).is_ok());
        api.set(
            "/repos/user/sample/pulls/comments/70",
            json!({"id":70,
            "pull_request_url":"https://api.github.com/repos/user/sample/pulls/42"}),
        );
        assert!(source_comment(&api, &root, &destination_fixture(), 42, 70, false).is_err());
    }

    #[test]
    fn task_to_pr_delivery_status_checks_refuse_wrong_sha_duplicate_context_and_unknown_rules() {
        let mut api = remote();
        api.set(
            "/repos/user/sample/branches/main",
            json!({"commit":{"sha":OLD},"protected":false}),
        );
        let rules = "/repos/user/sample/rules/branches/main";
        let known = json!([{"type":"required_status_checks",
            "parameters":{"required_status_checks":[{"context":"build"}]}}]);
        api.set(rules, known.clone());
        api.set(
            &format!("/repos/user/sample/commits/{HEAD}/check-runs"),
            json!({"total_count":0,"check_runs":[]}),
        );
        let statuses = format!("/repos/user/sample/commits/{HEAD}/status");
        let ok = json!({"id":8,"context":"build","state":"success"});
        let failed = json!({"id":9,"context":"build","state":"failure"});
        api.set(
            &statuses,
            json!({"sha":OLD,"total_count":1,"statuses":[ok]}),
        );
        assert!(required_checks(&api, &destination_fixture(), HEAD, OLD).is_err());
        api.set(
            &statuses,
            json!({"sha":HEAD,"total_count":2,"statuses":[ok,failed]}),
        );
        assert!(required_checks(&api, &destination_fixture(), HEAD, OLD).is_err());
        api.set(
            &statuses,
            json!({"sha":HEAD,"total_count":1,"statuses":[ok]}),
        );
        api.set(
            rules,
            json!([known[0],{"type":"future_required_deployment"}]),
        );
        assert!(required_checks(&api, &destination_fixture(), HEAD, OLD).is_err());
        api.set(rules, known);
        assert_eq!(
            required_checks(&api, &destination_fixture(), HEAD, OLD).unwrap()[0]["head"],
            HEAD
        );
    }

    #[test]
    fn task_to_pr_delivery_checks_actual_identity_and_consent() {
        let root = scratch("vibe", "delivery-identity");
        git::run(&root, &["init", "--initial-branch=main"]).unwrap();
        let topic = tuple("push");
        let text = topic.to_string();
        let mut args = PrArgs {
            operation: PrOperation::Push,
            head: Some(HEAD.into()),
            preview: false,
            attestation: Some(text),
        };
        assert_eq!(require_consent(&args, &topic).unwrap(), topic);
        args.attestation = Some(topic.to_string().replacen(
            "\"account_id\":7",
            "\"account_id\":8,\"account_id\":7",
            1,
        ));
        assert!(require_consent(&args, &topic).is_err());
        assert!(parse_http(b"HTTP/2 301\r\nLocation: https://elsewhere/\r\n\r\n{}").is_err());
        assert!(parse_http(b"HTTP/2 401\r\n\r\n{}").is_err());
        assert!(github_slug("https://secret@github.com/user/sample").is_err());
        assert!(github_slug("git@github.com:user/sample").is_err());
        git::run(
            &root,
            &[
                "remote",
                "add",
                "origin",
                "https://github.com/user/sample.git",
            ],
        )
        .unwrap();
        git::run(
            &root,
            &[
                "config",
                "--add",
                "remote.origin.pushurl",
                "https://github.com/user/sample.git",
            ],
        )
        .unwrap();
        git::run(
            &root,
            &[
                "config",
                "--add",
                "remote.origin.pushurl",
                "https://github.com/user/other.git",
            ],
        )
        .unwrap();
        assert!(remote_repo(&root, "origin", true).is_err());
    }

    #[test]
    fn task_to_pr_delivery_reconciles_without_replaying() {
        let root = scratch("vibe", "delivery-effects");
        git::run(&root, &["init", "--initial-branch=main"]).unwrap();
        let mut api = remote();
        for op in ["push", "draft", "summary", "reply"] {
            let mut effect = tuple(op);
            if op == "push" {
                effect["pr"] = Value::Null;
            }
            let draft_key = "4444444444444444444444444444444444444444";
            let draft_body = format!(
                "draft\n\n{}",
                marker(if op == "draft" { KEY } else { draft_key })
            );
            let body = format!("reply\n\n{}", marker(KEY));
            let (thread, source) =
                source_comment(&api, &root, &effect["destination"], 42, 70, false).unwrap();
            effect["thread"] = thread;
            effect["source_digest"] = json!(source);
            effect["draft_key"] = json!(draft_key);
            effect["draft_digest"] = json!(digest(&root, &json!(draft_body)).unwrap());
            effect["body_digest"] = json!(
                digest(
                    &root,
                    &json!(if op == "draft" { &draft_body } else { &body })
                )
                .unwrap()
            );
            api.set("/repos/user/sample/pulls/42", draft(&draft_body));
            for area in ["issues", "pulls"] {
                api.set(&format!("/repos/user/sample/{area}/42/comments"), json!([]));
            }
            if matches!(op, "summary" | "reply") {
                assert!(
                    observe_effect(&root, &api, &record(effect.clone()))
                        .unwrap()
                        .is_none()
                );
                api.set(&format!("/repos/user/sample/{}/42/comments",if op=="reply" {"pulls"} else {"issues"}),
                    json!([{"id":71,"user":{"id":7,"login":"user"},"body":body,"in_reply_to_id":70}]));
            }
            let observed = observe_effect(&root, &api, &record(effect.clone()))
                .unwrap()
                .unwrap();
            assert_eq!(observed["head"], HEAD);
            assert_eq!(
                observe_effect(&root, &api, &record(effect.clone()))
                    .unwrap()
                    .unwrap(),
                observed
            );
            if op != "push" {
                for (field, invalid) in [
                    ("merged", json!(true)),
                    ("state", json!("closed")),
                    ("body", json!("edited")),
                ] {
                    let mut changed = draft(&draft_body);
                    changed[field] = invalid;
                    api.set("/repos/user/sample/pulls/42", changed);
                    assert!(observe_effect(&root, &api, &record(effect.clone())).is_err());
                }
                let mut retargeted = draft(&draft_body);
                retargeted["base"]["ref"] = json!("elsewhere");
                api.set("/repos/user/sample/pulls/42", retargeted);
                assert!(observe_effect(&root, &api, &record(effect.clone())).is_err());
            }
        }
        assert_eq!(api.writes.get(), 0);
    }

    fn local_commit(root: &Path, contents: &str) -> String {
        fs::write(root.join("one"), contents).unwrap();
        git::run(root, &["add", "one"]).unwrap();
        git::run(
            root,
            &[
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-m",
                contents,
            ],
        )
        .unwrap();
        git::commit_at(root, "HEAD").unwrap()
    }

    #[test]
    fn task_to_pr_delivery_push_is_conditional() {
        let scratch = scratch("vibe", "delivery-leases");
        let root = scratch.join("checkout");
        let remote = scratch.join("remote");
        fs::create_dir(&root).unwrap();
        fs::create_dir(&remote).unwrap();
        git::run(&root, &["init", "--initial-branch=main"]).unwrap();
        git::run(&remote, &["init", "--bare", "--initial-branch=main"]).unwrap();
        let base = local_commit(&root, "base");
        let one = local_commit(&root, "first");
        git::run(&root, &["switch", "-c", "other", &base]).unwrap();
        let two = local_commit(&root, "second");
        let url = remote.to_str().unwrap();
        let branch = "refs/heads/topic";
        git::conditional_push(&root, url, branch, &base, None, None).unwrap();
        assert!(git::conditional_push(&root, url, branch, &one, None, None).is_err());
        let successes = std::thread::scope(|scope| {
            let first =
                scope.spawn(|| git::conditional_push(&root, url, branch, &one, Some(&base), None));
            let second =
                scope.spawn(|| git::conditional_push(&root, url, branch, &two, Some(&base), None));
            usize::from(first.join().unwrap().is_ok()) + usize::from(second.join().unwrap().is_ok())
        });
        assert_eq!(successes, 1);
        let observed = git::commit_at(&remote, branch).unwrap();
        assert!([one, two].contains(&observed));
        assert!(git::conditional_push(&root, url, branch, &base, Some(&observed), None).is_err());
        assert_eq!(git::commit_at(&remote, branch).unwrap(), observed);
        assert!(git::run(&remote, &["show-ref", "--verify", "refs/heads/main"]).is_err());
    }

    #[test]
    fn task_to_pr_delivery_rejects_grafted_non_fast_forward() {
        let scratch = scratch("vibe", "delivery-grafted-lease");
        let root = scratch.join("checkout");
        let remote = scratch.join("remote");
        fs::create_dir(&root).unwrap();
        fs::create_dir(&remote).unwrap();
        git::run(&root, &["init", "--initial-branch=main"]).unwrap();
        git::run(&remote, &["init", "--bare", "--initial-branch=main"]).unwrap();
        let base = local_commit(&root, "base");
        let one = local_commit(&root, "first");
        git::run(&root, &["switch", "-c", "other", &base]).unwrap();
        let two = local_commit(&root, "second");
        let url = remote.to_str().unwrap();
        let branch = "refs/heads/topic";
        git::conditional_push(&root, url, branch, &one, None, None).unwrap();
        fs::write(root.join(".git/info/grafts"), format!("{two} {one}\n")).unwrap();
        assert!(git::conditional_push(&root, url, branch, &two, Some(&one), None).is_err());
        assert_eq!(git::commit_at(&remote, branch).unwrap(), one);
    }

    #[test]
    fn task_to_pr_delivery_observes_exact_single_parent_and_tree() {
        let root = scratch("vibe", "delivery-commit");
        git::run(&root, &["init", "--initial-branch=main"]).unwrap();
        let parent = local_commit(&root, "before");
        fs::write(root.join("one"), "after").unwrap();
        git::run(&root, &["add", "one"]).unwrap();
        let index = fs::read(root.join(".git/index")).unwrap();
        let objects = git::run(&root, &["count-objects", "-v"]).unwrap();
        let tree = git::staged_tree(&root).unwrap();
        assert_eq!(fs::read(root.join(".git/index")).unwrap(), index);
        assert_eq!(git::run(&root, &["count-objects", "-v"]).unwrap(), objects);
        let result = local_commit(&root, "after");
        git::exact_commit(&root, &result, &parent, &tree).unwrap();
        assert!(git::exact_commit(&root, &result, &result, &tree).is_err());
        fs::write(root.join("unrelated"), "untracked").unwrap();
        assert_eq!(
            git::exact_commit(&root, &result, &parent, &tree).unwrap_err(),
            "delivery candidate has unrelated or unstaged worktree changes"
        );
    }

    #[test]
    fn task_to_pr_delivery_pauses_for_incomplete_reads_and_exact_head_ci() {
        let mut api = remote();
        api.set(
            "/repos/user/sample/branches/main",
            json!({"commit":{"sha":OLD},"protected":false}),
        );
        api.set(
            "/repos/user/sample/rules/branches/main",
            json!([{"type":"required_status_checks",
            "parameters":{"required_status_checks":[{"context":"build","integration_id":12}]}}]),
        );
        api.set(
            &format!("/repos/user/sample/commits/{HEAD}/status"),
            json!({"sha":HEAD,"total_count":0,"statuses":[]}),
        );
        let runs = format!("/repos/user/sample/commits/{HEAD}/check-runs");
        let check = json!({"id":88,"name":"build","head_sha":OLD,"status":"completed","conclusion":"success","app":{"id":12}});
        api.set(&runs, json!({"total_count":1,"check_runs":[check]}));
        assert!(required_checks(&api, &destination_fixture(), HEAD, OLD).is_err());
        let mut check = check;
        check["head_sha"] = json!(HEAD);
        api.set(&runs, json!({"total_count":2,"check_runs":[check]}));
        assert!(required_checks(&api, &destination_fixture(), HEAD, OLD).is_err());
        api.set(&runs, json!({"total_count":1,"check_runs":[check]}));
        assert_eq!(
            required_checks(&api, &destination_fixture(), HEAD, OLD).unwrap()[0]["head"],
            HEAD
        );
        api.set(
            "/repos/user/sample/pulls",
            json!([{"id":99,"number":42},{"id":100,"number":70}]),
        );
        assert!(matching_pr(&api, &destination_fixture()).is_err());
    }
}
