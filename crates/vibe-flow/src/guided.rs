//! Guided Feature v1 owns its claim and journal beside the shared Flow cursor.
use crate::{
    candidate, cursor,
    ledger::GuidedLedger,
    machine::{Machine, split_target},
    paths::FlowPaths,
    runtime::{self, RuntimeLock},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{ErrorKind, Read},
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
use vibe_core::fs::write_atomic;

const MARKER: &str = "guided.marker.json";
const BINDING: &str = "guided.binding.json";
const JOURNAL: &str = "guided.journal.json";
const MAX_REQUEST: u64 = 512 * 1024;
const MAX_RECORD: u64 = 16 * 1024 * 1024;
const RETRIES: u64 = 2;
static NEXT_ID: AtomicU64 = AtomicU64::new(0);

/// Input to the binding writer. Use the registration's exact selection and fingerprint.
#[derive(Clone, Debug)]
pub struct BindRequest {
    pub task_id: String,
    pub reservation_id: String,
    pub expected_fingerprint: String,
    pub expected_spec_revision: String,
    pub context: Value,
}

impl BindRequest {
    pub fn parse(doc: &Value) -> Result<Self, String> {
        fields(
            doc,
            &[
                "task_id",
                "reservation_id",
                "expected_fingerprint",
                "expected_spec_revision",
                "context",
            ],
            &[],
        )?;
        selection(&doc["context"])?;
        Ok(Self {
            task_id: id(doc, "task_id")?.into(),
            reservation_id: id(doc, "reservation_id")?.into(),
            expected_fingerprint: text(doc, "expected_fingerprint")?.into(),
            expected_spec_revision: text(doc, "expected_spec_revision")?.into(),
            context: doc["context"].clone(),
        })
    }
}

/// A compare-and-swap request for the single guided cursor.
#[derive(Clone, Debug)]
pub struct AdvanceRequest {
    pub run_id: String,
    pub expected_revision: u64,
    pub expected_fingerprint: String,
    pub target: String,
    pub approval: Option<Value>,
    pub rework: Option<Value>,
}

impl AdvanceRequest {
    pub fn parse(doc: &Value) -> Result<Self, String> {
        fields(
            doc,
            &[
                "run_id",
                "expected_revision",
                "expected_fingerprint",
                "target",
            ],
            &["approval", "rework"],
        )?;
        Ok(Self {
            run_id: id(doc, "run_id")?.into(),
            expected_revision: number(doc, "expected_revision")?,
            expected_fingerprint: text(doc, "expected_fingerprint")?.into(),
            target: text(doc, "target")?.into(),
            approval: doc.get("approval").cloned(),
            rework: doc.get("rework").cloned(),
        })
    }
}

/// Live Flow position, projected from the binding and the cursor.
#[derive(Clone, Debug)]
pub struct GuidedState {
    pub run_id: String,
    pub reservation_id: String,
    pub task_id: String,
    pub revision: u64,
    pub cursor_fingerprint: String,
    pub state: String,
    document: Value,
}

impl GuidedState {
    pub fn json(&self) -> Value {
        let doc = &self.document;
        json!({
            "status": "bound", "run_id": self.run_id, "task_id": self.task_id,
            "context": doc["context"],
            "reservation_id": self.reservation_id, "revision": self.revision,
            "cursor_fingerprint": self.cursor_fingerprint, "state": self.state,
            "rework_count": doc["rework_count"], "verify_epoch": doc["verify_epoch"],
            "approval_id": doc["approval"]["id"], "approved_artifacts": self.approved_artifacts(),
            "attempt": doc["attempt"]["packet"]["attempt_id"],
            "attempt_status": if doc["attempt"].is_null() { None } else {
                Some(if doc["attempt"]["result"].is_null() { "pending" } else { "ready" })
            },
            "accepted": doc["accepted"], "terminal": doc["terminal"],
            "approved_units": doc["approval"]["units"].as_array().map(|units| units.len()),
            "verify_candidate": doc["verify_candidate"],
        })
    }

    fn project(&self, approval_error: Option<String>) -> Value {
        let doc = &self.document;
        let mut status = self.json();
        let approved = doc["approval"]["units"].as_array();
        let mut recorded = 0;
        let mut accepted = 0;
        let units: Vec<_> = approved.into_iter().flatten().map(|unit| {
            let id = unit["id"].as_str().unwrap_or_default();
            let receipt = &doc["accepted"][id];
            if !receipt.is_null() {
                let current = approval_error.is_none()
                    && receipt["approval_id"] == doc["approval"]["id"]
                    && receipt["run_id"] == self.run_id && receipt["unit"] == id
                    && receipt["checks"].as_array().is_some_and(|observed| {
                        unit["checks"].as_array().is_some_and(|approved| observed == approved)
                    });
                recorded += 1;
                if current { accepted += 1; }
                return json!({
                    "unit":id,"status":if current {"accepted"} else {"stale"},
                    "id":receipt["id"],"revision":receipt["revision"],"attempt_id":receipt["attempt_id"],
                    "head":receipt["candidate"]["head"],"checks":receipt["checks"],
                });
            }
            let attempt = &doc["attempt"];
            let state = if approval_error.is_some() { "stale" }
                else if attempt["packet"]["unit"] == id { if attempt["result"].is_null() { "pending" } else { "ready" } }
                else if doc["reopened"].as_array().is_some_and(|units|units.iter().any(|u|u == id)) { "reopened" }
                else { "approved" };
            json!({"unit":id,"status":state,"attempt_id":if attempt["packet"]["unit"] == id { &attempt["packet"]["attempt_id"] } else { &Value::Null }})
        }).collect();
        status["progress"] = json!({"accepted":accepted,"recorded":recorded,"total":status["approved_units"],"units":units});
        status["approval_current"] = json!(approved.map(|_| approval_error.is_none()));
        if let Some(error) = approval_error {
            status["approval_problem"] = json!(error);
            status["accepted"] = json!({});
            status["verify_candidate"] = Value::Null;
        }
        status
    }

    pub(crate) fn project_live(&self, paths: &FlowPaths) -> Value {
        self.project(
            self.approved_artifacts()
                .map(|_| check_approved_spec(paths, self, &live_spec, &plan_text))
                .and_then(Result::err)
                .or_else(|| {
                    (!self.document["approval"].is_null() && self.approved_artifacts().is_none())
                        .then(|| "guided approval has no pinned artifacts".into())
                }),
        )
    }

    pub(crate) fn project_preview(&self, paths: &FlowPaths, preview: Option<&Value>) -> Value {
        let result = if self.document["approval"].is_null() {
            Ok(())
        } else {
            preview
                .filter(|p| same_spec(self.context(), p))
                .ok_or("pinned Spec preview unavailable or changed".into())
                .and_then(|preview| {
                    plan_text(self.context(), preview)
                        .and_then(|plan| verify_approval(paths, self, preview, &plan))
                })
        };
        self.project(result.err())
    }

    pub fn context(&self) -> &Value {
        &self.document["context"]
    }

    /// The approved artifact identities needed by independent review.
    pub fn approved_artifacts(&self) -> Option<&Value> {
        self.document.get("approval")?.get("artifacts")
    }
}

fn fields(doc: &Value, required: &[&str], optional: &[&str]) -> Result<(), String> {
    let object = doc
        .as_object()
        .ok_or("guided request must be a JSON object")?;
    for key in object.keys() {
        if !required.contains(&key.as_str()) && !optional.contains(&key.as_str()) {
            return Err(format!("unknown guided field {key}"));
        }
    }
    for key in required {
        if !object.contains_key(*key) {
            return Err(format!("missing guided field {key}"));
        }
    }
    Ok(())
}

fn text<'a>(doc: &'a Value, key: &str) -> Result<&'a str, String> {
    doc[key]
        .as_str()
        .filter(|s| !s.trim().is_empty() && !s.contains(['\n', '\r', '\0']))
        .ok_or_else(|| format!("invalid guided {key}"))
}

fn number(doc: &Value, key: &str) -> Result<u64, String> {
    doc[key]
        .as_u64()
        .ok_or_else(|| format!("invalid guided {key}"))
}

fn safe_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 240
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn id<'a>(doc: &'a Value, key: &str) -> Result<&'a str, String> {
    let value = text(doc, key)?;
    safe_id(value)
        .then_some(value)
        .ok_or_else(|| format!("invalid guided {key}"))
}

fn strict_json(bytes: &[u8]) -> Result<Value, String> {
    let input = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
    vibe_core::json::parse(input).map_err(|e| e.to_string())?;
    serde_json::from_slice(bytes).map_err(|e| e.to_string())
}

pub(crate) fn stdin_json() -> Result<Value, String> {
    let mut bytes = Vec::new();
    std::io::stdin()
        .lock()
        .take(MAX_REQUEST + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_REQUEST {
        return Err("guided JSON request is too large".into());
    }
    strict_json(&bytes)
}

fn path(paths: &FlowPaths, name: &str) -> PathBuf {
    paths.cursor_path().with_file_name(name)
}

fn present(paths: &FlowPaths, name: &str) -> Result<bool, String> {
    let path = path(paths, name);
    match fs::symlink_metadata(&path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format!(
            "cannot inspect guided metadata {}: {error}",
            path.display()
        )),
    }
}

/// A partial claim has the same exclusion rights as a complete binding.
pub fn claim_present(paths: &FlowPaths) -> Result<bool, String> {
    for name in [JOURNAL, MARKER, BINDING] {
        if present(paths, name)? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) fn refuse_existing(paths: &FlowPaths) -> Result<(), String> {
    if claim_present(paths)? {
        return Err("guided Flow claim exists; use guided status or recovery".into());
    }
    Ok(())
}

fn read_record(paths: &FlowPaths, p: &Path) -> Result<Option<Vec<u8>>, String> {
    runtime::confined(paths, p)?;
    match fs::symlink_metadata(p) {
        Ok(meta) if meta.is_file() && meta.len() <= MAX_RECORD => fs::read(p)
            .map(Some)
            .map_err(|e| format!("{}: {e}", p.display())),
        Ok(_) => Err(format!(
            "guided record {} is not a bounded regular file",
            p.display()
        )),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", p.display())),
    }
}

fn read_doc(paths: &FlowPaths, p: &Path) -> Result<Option<Value>, String> {
    read_record(paths, p)?
        .map(|bytes| strict_json(&bytes))
        .transpose()
}

fn primary(paths: &FlowPaths) -> Result<Option<Vec<u8>>, String> {
    read_record(paths, &paths.cursor_path())
}

type CursorInput = (&'static str, Vec<u8>);

fn unbound_input(paths: &FlowPaths) -> Result<Option<CursorInput>, String> {
    // Keep the unbound cursor reader's precedence and apply guided record limits.
    for (kind, path) in [
        ("primary", paths.cursor_path()),
        ("legacy", paths.legacy_cursor_path()),
        ("legacy-flow", paths.root().join(".agents/flow/state.json")),
    ] {
        if let Some(bytes) = read_record(paths, &path)? {
            return Ok(Some((kind, bytes)));
        }
    }
    Ok(None)
}

pub(crate) fn fingerprint_for(
    paths: &FlowPaths,
    kind: &str,
    bytes: &[u8],
) -> Result<String, String> {
    reject_git_override()?;
    let mut tagged = kind.as_bytes().to_vec();
    tagged.push(0);
    tagged.extend_from_slice(bytes);
    candidate::digest(paths.root(), &tagged)
}

fn input_fingerprint(paths: &FlowPaths, input: Option<&CursorInput>) -> Result<String, String> {
    match input {
        Some((kind, bytes)) => fingerprint_for(paths, kind, bytes),
        None => Ok("absent".into()),
    }
}

/// Observe the exact current primary or legacy cursor input without seeding either path.
pub fn fingerprint(paths: &FlowPaths) -> Result<String, String> {
    if claim_present(paths)? {
        let bytes = primary(paths)?.ok_or("guided primary cursor is missing; recovery required")?;
        return fingerprint_for(paths, "primary", &bytes);
    }
    runtime::legacy_write_allowed(paths)?;
    input_fingerprint(paths, unbound_input(paths)?.as_ref())
}

fn mark(doc: &Value) -> Value {
    json!({
        "v": 1, "task_id": doc["task_id"], "reservation_id": doc["reservation_id"],
        "run_id": doc["run_id"], "root": doc["context"]["root"]
    })
}

fn load(paths: &FlowPaths) -> Result<Option<(GuidedState, cursor::Cursor)>, String> {
    if !claim_present(paths)? {
        return Ok(None);
    }
    if present(paths, JOURNAL)? {
        return Err("guided move pending recovery".into());
    }
    if runtime::adoption_records_present(paths)? {
        return Err("guided claim conflicts with v2 adoption".into());
    }
    let marker =
        read_doc(paths, &path(paths, MARKER))?.ok_or("guided marker missing; recovery required")?;
    let doc = read_doc(paths, &path(paths, BINDING))?
        .ok_or("guided binding missing; recovery required")?;
    let bytes = primary(paths)?.ok_or("guided primary cursor missing; recovery required")?;
    let cursor = parse_cursor(paths, &bytes)?;
    validate_binding(paths, &doc, &marker)?;
    if cursor.state == "idle" && doc["terminal"] == true {
        if !cursor.feature.is_null() {
            return Err("guided terminal cursor disagrees with binding".into());
        }
    } else if cursor.feature != doc["context"]["feature"] || !cursor.state.starts_with("feature.") {
        return Err("guided cursor disagrees with binding".into());
    }
    let fp = fingerprint_for(paths, "primary", &bytes)?;
    if doc["cursor_fingerprint"] != fp {
        return Err("guided cursor changed; recovery required".into());
    }
    let state = GuidedState {
        run_id: id(&doc, "run_id")?.into(),
        task_id: id(&doc, "task_id")?.into(),
        reservation_id: id(&doc, "reservation_id")?.into(),
        revision: number(&doc, "revision")?,
        cursor_fingerprint: fp,
        state: cursor.state.clone(),
        document: doc,
    };
    Ok(Some((state, cursor)))
}

pub(crate) fn bound_cursor(paths: &FlowPaths) -> Result<Option<cursor::Cursor>, String> {
    load(paths).map(|bound| bound.map(|(_, cursor)| cursor))
}

/// Read the current bound run without mutating its state.
pub fn active(paths: &FlowPaths) -> Result<Option<GuidedState>, String> {
    load(paths).map(|bound| bound.map(|(state, _)| state))
}

fn validate_binding(paths: &FlowPaths, binding: &Value, claim: &Value) -> Result<(), String> {
    fields(
        binding,
        &[
            "v",
            "task_id",
            "reservation_id",
            "run_id",
            "context",
            "checkout",
            "cursor_fingerprint",
            "revision",
            "approval",
            "attempt",
            "accepted",
            "rework_count",
            "verify_epoch",
            "terminal",
        ],
        &["verify_candidate", "reopened"],
    )?;
    if binding["v"] != 1
        || claim != &mark(binding)
        || binding["terminal"].as_bool().is_none()
        || !binding["accepted"].is_object()
        || binding["checkout"] != binding["context"]["identity"]
    {
        return Err("guided binding and marker disagree; recovery required".into());
    }
    for key in ["task_id", "reservation_id", "run_id"] {
        id(binding, key)?;
    }
    for key in ["revision", "verify_epoch", "rework_count"] {
        number(binding, key)?;
    }
    text(binding, "cursor_fingerprint")?;
    check_root(paths, &binding["context"])
}

fn parse_cursor(paths: &FlowPaths, bytes: &[u8]) -> Result<cursor::Cursor, String> {
    let value = strict_json(bytes)?;
    if value.get("v").is_some() {
        return Err("guided Feature refuses versioned cursors".into());
    }
    fields(&value, &["flow", "phase", "feature", "updated"], &[])?;
    text(&value, "flow")?;
    text(&value, "phase")?;
    cursor::parse(&paths.cursor_path(), bytes)
}

fn selection(doc: &Value) -> Result<(), String> {
    fields(
        doc,
        &[
            "root",
            "project",
            "branch",
            "feature",
            "anchor",
            "layer",
            "base_commit",
            "base_ref",
            "identity",
        ],
        &[],
    )?;
    let feature = id(doc, "feature")?;
    if feature.contains('_')
        || !Path::new(text(doc, "root")?).is_absolute()
        || !Path::new(text(doc, "anchor")?).is_absolute()
        || !text(doc, "branch")?.starts_with("refs/heads/")
        || !matches!(text(doc, "layer")?, "superpowers" | "fallback")
        || !object_id(text(doc, "base_commit")?)
        || (!doc["base_ref"].is_null() && !text(doc, "base_ref")?.starts_with("refs/"))
    {
        return Err("invalid guided checkout or Spec selection".into());
    }
    text(doc, "project")?;
    fields(&doc["identity"], &["directory", "git_dir", "common"], &[])?;
    for key in ["directory", "git_dir", "common"] {
        let directory = &doc["identity"][key];
        fields(directory, &["path", "device", "inode"], &[])?;
        if !Path::new(text(directory, "path")?).is_absolute() {
            return Err("relative registered Git directory".into());
        }
        number(directory, "device")?;
        number(directory, "inode")?;
    }
    Ok(())
}

fn canonical(path: &Path) -> Result<PathBuf, String> {
    path.canonicalize()
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn check_root(paths: &FlowPaths, selection_doc: &Value) -> Result<(), String> {
    selection(selection_doc)?;
    if canonical(paths.root())? != Path::new(text(selection_doc, "root")?) {
        return Err("guided Flow must run at the pinned checkout root".into());
    }
    Ok(())
}

fn matched(doc: &Value, reservation: Option<&str>, run: Option<&str>) -> bool {
    reservation.is_some_and(|id| doc["reservation_id"] == id)
        || run.is_some_and(|id| doc["run_id"] == id)
}

fn check_selector(reservation: Option<&str>, run: Option<&str>) -> Result<(), String> {
    if reservation.is_some() == run.is_some() || !reservation.or(run).is_some_and(safe_id) {
        return Err("select one valid guided reservation or run".into());
    }
    Ok(())
}

/// A read never completes an interrupted move.
pub fn status(
    paths: &FlowPaths,
    reservation: Option<&str>,
    run: Option<&str>,
) -> Result<Value, String> {
    read_status(paths, reservation, run, |state| state.project_live(paths))
}

/// Project Flow progress using Task's already-read scoped Spec preview.
pub fn status_with_spec(
    paths: &FlowPaths,
    reservation: &str,
    preview: Option<&Value>,
) -> Result<Value, String> {
    read_status(paths, Some(reservation), None, |state| {
        state.project_preview(paths, preview)
    })
}

/// Historical rows resolve their own terminal record without inspecting a new run at this root.
pub fn released_status(paths: &FlowPaths, reservation: &str, run: &str) -> Result<Value, String> {
    if !safe_id(reservation) || !safe_id(run) {
        return Err("invalid historic guided run reference".into());
    }
    let archive = history(paths, None, Some(run))?
        .filter(|doc| {
            doc["status"] == "released"
                && doc["reservation_id"] == reservation
                && doc["run_id"] == run
        })
        .ok_or("historic guided run not found for the pinned reservation")?;
    check_root(paths, &archive["context"])?;
    Ok(archive)
}

fn read_status(
    paths: &FlowPaths,
    reservation: Option<&str>,
    run: Option<&str>,
    project: impl FnOnce(GuidedState) -> Value,
) -> Result<Value, String> {
    check_selector(reservation, run)?;
    match active(paths) {
        Ok(Some(state)) if matched(&state.document, reservation, run) => Ok(project(state)),
        Ok(None) => {
            Ok(history(paths, reservation, run)?.unwrap_or_else(|| json!({"status":"unbound"})))
        }
        Ok(Some(_)) => history(paths, reservation, run)?
            .ok_or("guided claim belongs to a different reservation or run".into()),
        Err(reason) => Ok(json!({"status":"pending_recovery","reason":reason})),
    }
}

/// Task's reservation CAS holds the runtime lock through its final identity check.
pub fn observe_locked<T>(
    paths: &FlowPaths,
    reservation: &str,
    observe: impl FnOnce(Value) -> Result<T, String>,
) -> Result<T, String> {
    let _held = runtime::locked(paths)?;
    observe(read_status(paths, Some(reservation), None, |state| {
        state.json()
    })?)
}

fn unique(prefix: &str) -> String {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!(
        "{prefix}-{}-{stamp}-{}",
        std::process::id(),
        NEXT_ID.fetch_add(1, Ordering::Relaxed)
    )
}

fn object_id(s: &str) -> bool {
    matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn reject_git_override() -> Result<(), String> {
    // Candidate's existing Git helpers inherit environment. Repository, index and
    // config overrides cannot participate in checkout identity.
    let inherited = [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_NAMESPACE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_CONFIG",
        "GIT_CONFIG_PARAMETERS",
        "GIT_GRAFT_FILE",
        "GIT_SHALLOW_FILE",
        "GIT_QUARANTINE_PATH",
        "GIT_REPLACE_REF_BASE",
    ];
    if let Some(key) = inherited
        .into_iter()
        .find(|key| std::env::var_os(key).is_some())
    {
        return Err(format!("guided checkout refuses Git override {key}"));
    }
    if let Some(count) = std::env::var_os("GIT_CONFIG_COUNT") {
        let count = count
            .to_str()
            .and_then(|n| n.parse::<usize>().ok())
            .filter(|n| *n <= 256)
            .ok_or("invalid ambient Git config count")?;
        for index in 0..count {
            let key = std::env::var(format!("GIT_CONFIG_KEY_{index}"))
                .map_err(|_| "missing ambient Git config key")?
                .to_ascii_lowercase();
            // The local plumbing commands use neither HTTP nor credential settings.
            if !key.starts_with("credential.") && !key.starts_with("http.") {
                return Err("guided checkout refuses ambient Git config overrides".into());
            }
        }
    }
    Ok(())
}

fn git_bytes(root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    reject_git_override()?;
    let out = Command::new("git")
        .current_dir(root)
        .args(["--no-replace-objects", "-c", "core.fsmonitor=false"])
        .args(args)
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "guided Git {} failed",
            args.first().copied().unwrap_or("command")
        ));
    }
    Ok(out.stdout)
}

pub(crate) fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    String::from_utf8(git_bytes(root, args)?)
        .map(|value| value.trim_end_matches('\n').to_string())
        .map_err(|e| e.to_string())
}

fn checkout(paths: &FlowPaths, ctx: &Value) -> Result<Value, String> {
    check_root(paths, ctx)?;
    let root = paths.root();
    if canonical(Path::new(&git(root, &["rev-parse", "--show-toplevel"])?))? != canonical(root)?
        || git(root, &["symbolic-ref", "HEAD"])? != text(ctx, "branch")?
    {
        return Err("guided checkout identity or branch changed".into());
    }
    fn directory(path: PathBuf) -> Result<Value, String> {
        let location = canonical(&path)?;
        let metadata = fs::metadata(&location).map_err(|e| e.to_string())?;
        if !metadata.is_dir() {
            return Err("guided checkout component is not a directory".into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            Ok(json!({"path": location, "device": metadata.dev(), "inode": metadata.ino()}))
        }
        #[cfg(not(unix))]
        {
            Ok(json!({"path": location,"device":0,"inode":0}))
        }
    }
    let identity = json!({
        "directory": directory(root.to_path_buf())?,
        "git_dir": directory(PathBuf::from(git(root, &["rev-parse","--absolute-git-dir"])?))?,
        "common": directory(root.join(git(root, &["rev-parse","--git-common-dir"])?))?
    });
    if ctx["identity"] != identity {
        return Err("guided selection no longer refers to the registered checkout identity".into());
    }
    Ok(identity)
}

fn spec_command() -> Result<Command, String> {
    let own = std::env::current_exe().map_err(|e| e.to_string())?;
    let directory = own
        .parent()
        .ok_or("cannot locate the installed Spec tool")?;
    let bundled = directory.join("vibe");
    if bundled.is_file() {
        let mut command = Command::new(bundled);
        command.arg("spec");
        return Ok(command);
    }
    let tool = directory.join("vibe-spec");
    if tool.is_file() {
        return Ok(Command::new(tool));
    }
    Err("guided Flow requires the installed Spec tool beside Flow".into())
}

fn spec_call(ctx: &Value, args: &[&str]) -> Result<Value, String> {
    reject_git_override()?;
    let root = text(ctx, "root")?;
    let output = spec_command()?
        .current_dir(root)
        .args(["--project", text(ctx, "project")?, "--checkout", root])
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() || output.stdout.len() as u64 > MAX_RECORD {
        return Err("cannot read the pinned guided Spec project".into());
    }
    strict_json(&output.stdout)
}

pub(crate) fn live_spec(ctx: &Value) -> Result<Value, String> {
    let full = text(ctx, "branch")?;
    let branch = full
        .strip_prefix("refs/heads/")
        .ok_or("missing code branch")?;
    let root = text(ctx, "root")?;
    let preview = spec_call(
        ctx,
        &[
            "feature",
            "preview",
            text(ctx, "feature")?,
            "--expect-branch",
            branch,
            "--flow-root",
            root,
            "--json",
        ],
    )?;
    if !same_spec(ctx, &preview) {
        return Err("guided Spec selection changed or is unavailable".into());
    }
    Ok(preview)
}

fn same_spec(ctx: &Value, preview: &Value) -> bool {
    preview["problem"].is_null()
        && preview["v"] == 1
        && preview["store"] == "global"
        && preview["project"] == ctx["project"]
        && preview["checkout"] == ctx["root"]
        && preview["layer"] == ctx["layer"]
        && preview["anchor"] == ctx["anchor"]
        && preview["feature"] == ctx["feature"]
        && (preview["branch"] == ctx["branch"]
            || ctx["branch"]
                .as_str()
                .and_then(|branch| branch.strip_prefix("refs/heads/"))
                == preview["branch"].as_str())
}

fn artifact_id(preview: &Value, name: &str) -> Result<Value, String> {
    let doc = &preview[name];
    text(doc, "path")?;
    text(doc, "revision")?;
    text(doc, "digest")?;
    Ok(doc.clone())
}

fn approval_identity(preview: &Value) -> Result<Value, String> {
    Ok(
        json!({"design":artifact_id(preview,"design")?, "plan":artifact_id(preview,"plan")?,
        "requirements":text(&preview["requirements"],"digest")?}),
    )
}

fn plan_text(ctx: &Value, preview: &Value) -> Result<String, String> {
    let artifact = &preview["plan"];
    let show = text(artifact, "path")?;
    if !validate_path(show)
        || !show.ends_with(".md")
        || !matches!(show.split('/').next(), Some("spec" | "superpowers"))
    {
        return Err("invalid approved Spec plan path".into());
    }
    let anchor = Path::new(text(ctx, "anchor")?);
    let branch = anchor.parent().ok_or("missing global Spec branch root")?;
    let file = branch.join(show);
    if canonical(&file)? != file || canonical(anchor)? != anchor {
        return Err("approved plan path contains a link".into());
    }
    let metadata = fs::symlink_metadata(&file).map_err(|e| e.to_string())?;
    if !metadata.is_file() || metadata.len() > MAX_REQUEST {
        return Err("approved plan is not a bounded regular file".into());
    }
    let content = fs::read_to_string(&file).map_err(|e| e.to_string())?;
    if artifact["revision"] != vibe_core::markers::hash_bytes(content.as_bytes()) {
        return Err("approved plan bytes changed while reading them".into());
    }
    Ok(content)
}

/// Temporarily closed pending strategy disposition for guided v1. The public
/// writer has no config, environment, request, or attestation override.
fn strategy_disposition() -> Result<(), String> {
    Err("guided Feature activation requires an approved strategy disposition".into())
}

pub fn bind(paths: &FlowPaths, request: &BindRequest) -> Result<GuidedState, String> {
    strategy_disposition()?;
    bind_inner(paths, request, &live_spec)
}

fn bind_inner(
    paths: &FlowPaths,
    request: &BindRequest,
    spec: &dyn Fn(&Value) -> Result<Value, String>,
) -> Result<GuidedState, String> {
    reject_git_override()?;
    if !safe_id(&request.task_id) || !safe_id(&request.reservation_id) {
        return Err("invalid guided task or reservation id".into());
    }
    let identity = checkout(paths, &request.context)?;
    let held = runtime::locked(paths)?;
    if let Some(current) = active(paths)? {
        if current.task_id == request.task_id
            && current.reservation_id == request.reservation_id
            && current.context() == &request.context
            && current.document["checkout"] == identity
        {
            return Ok(current);
        }
        return Err("the checkout already has a competing guided binding".into());
    }
    if let Some(history) = history(paths, Some(&request.reservation_id), None)? {
        return Err(format!(
            "guided reservation released; historic run {}",
            history["run_id"]
        ));
    }
    runtime::legacy_write_allowed(paths)?;
    let source = unbound_input(paths)?;
    if input_fingerprint(paths, source.as_ref())? != request.expected_fingerprint
        || checkout(paths, &request.context)? != identity
    {
        return Err("guided cursor fingerprint or checkout changed before bind".into());
    }
    let cursor = source
        .as_ref()
        .map(|(_, bytes)| parse_cursor(paths, bytes))
        .transpose()?;
    let previous = cursor
        .as_ref()
        .map_or("idle", |cursor| cursor.state.as_str());
    let preview = spec(&request.context)?;
    if preview["revision"] != request.expected_spec_revision {
        return Err("scoped Spec preview revision changed before guided bind".into());
    }
    match previous {
        "idle"
            if cursor
                .as_ref()
                .is_none_or(|cursor| cursor.feature.is_null()) => {}
        "feature.design" | "feature.plan"
            if cursor
                .as_ref()
                .is_some_and(|cursor| cursor.feature == request.context["feature"]) =>
        {
            if previous == "feature.plan" {
                artifact_id(&preview, "design")?;
            }
        }
        _ => {
            return Err(
                "guided bind requires idle or compatible preapproval Feature cursor".into(),
            );
        }
    }
    let next = if previous == "idle" {
        "feature.design"
    } else {
        previous
    };
    if previous != next {
        Machine::load_paths(paths)?
            .check_transition(previous, next, false)
            .map_err(|e| e.message())?;
    }
    let (flow, phase) = split_target(next);
    let bytes = cursor::body(&flow, &phase, &request.context["feature"])?;
    let run = unique("guided");
    let doc = json!({
        "v":1, "task_id":request.task_id, "reservation_id":request.reservation_id, "run_id":run,
        "context":request.context, "checkout":identity, "cursor_fingerprint":fingerprint_for(paths,"primary",&bytes)?,
        "revision":0, "approval":null, "attempt":null, "accepted":{}, "rework_count":0,
        "verify_epoch":0, "terminal":false, "reopened":[],
    });
    let changes = vec![
        Change::new(paths, MARKER, Some(encoded(&mark(&doc))?))?,
        Change::new(paths, "state.json", Some(bytes))?,
        Change::new(paths, BINDING, Some(encoded(&doc)?))?,
    ];
    commit(paths, &held, &doc, "bind", previous, next, changes)?;
    active(paths)?.ok_or("guided binding was not published".into())
}

fn encoded(doc: &Value) -> Result<Vec<u8>, String> {
    let mut bytes = serde_json::to_vec(doc).map_err(|e| e.to_string())?;
    bytes.push(b'\n');
    if bytes.len() as u64 > MAX_RECORD {
        return Err("guided record exceeds its size limit".into());
    }
    Ok(bytes)
}

fn history_leaf(run: &str) -> String {
    format!("guided.history.{run}.json")
}

fn history(
    paths: &FlowPaths,
    reservation: Option<&str>,
    run: Option<&str>,
) -> Result<Option<Value>, String> {
    if let Some(run) = run {
        return read_doc(paths, &path(paths, &history_leaf(run)));
    }
    let cursor_path = paths.cursor_path();
    let dir = cursor_path
        .parent()
        .ok_or("guided runtime directory missing")?;
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        let Some(run) = name
            .to_str()
            .and_then(|s| s.strip_prefix("guided.history."))
            .and_then(|s| s.strip_suffix(".json"))
            .filter(|run| safe_id(run))
        else {
            continue;
        };
        let Some(doc) = read_doc(paths, &entry.path())? else {
            continue;
        };
        if matched(&doc, reservation, None) && doc["run_id"] == run {
            return Ok(Some(doc));
        }
    }
    Ok(None)
}

struct Change {
    name: String,
    old: Option<String>,
    new: Option<String>,
}

fn signature(paths: &FlowPaths, bytes: Option<&[u8]>) -> Result<Option<String>, String> {
    bytes
        .map(|bytes| fingerprint_for(paths, "guided-record", bytes))
        .transpose()
}

impl Change {
    fn new(paths: &FlowPaths, name: &str, bytes: Option<Vec<u8>>) -> Result<Self, String> {
        let old = read_record(paths, &path(paths, name))?;
        let old = signature(paths, old.as_deref())?;
        let new = bytes
            .map(String::from_utf8)
            .transpose()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            name: name.into(),
            old,
            new,
        })
    }

    fn from_json(item: &Value) -> Result<Self, String> {
        fields(item, &["name", "old", "new", "new_hash"], &[])?;
        fn optional(item: &Value, key: &str) -> Result<Option<String>, String> {
            if item[key].is_null() {
                return Ok(None);
            }
            item[key]
                .as_str()
                .map(|s| Some(s.into()))
                .ok_or_else(|| format!("invalid journal {key}"))
        }
        Ok(Self {
            name: text(item, "name")?.into(),
            old: optional(item, "old")?,
            new: optional(item, "new")?,
        })
    }

    fn new_hash(&self, paths: &FlowPaths) -> Result<Option<String>, String> {
        signature(paths, self.new.as_deref().map(str::as_bytes))
    }

    fn json(&self, paths: &FlowPaths) -> Result<Value, String> {
        Ok(json!({"name":self.name,"old":self.old,"new":self.new,"new_hash":self.new_hash(paths)?}))
    }

    fn apply(&self, paths: &FlowPaths, held: &RuntimeLock) -> Result<(), String> {
        let p = path(paths, &self.name);
        held.verify()?;
        match &self.new {
            Some(data) if self.name == "state.json" => {
                cursor::write_locked(paths, held, data.as_bytes())
            }
            Some(data) => write_atomic(&p, data.as_bytes()).map_err(|e| e.to_string()),
            None => fs::remove_file(p).map_err(|e| e.to_string()),
        }
    }
}

fn commit(
    paths: &FlowPaths,
    held: &RuntimeLock,
    binding: &Value,
    action: &str,
    from: &str,
    to: &str,
    changes: Vec<Change>,
) -> Result<(), String> {
    if present(paths, JOURNAL)? {
        return Err("guided journal already requires recovery".into());
    }
    let journal = plan_move(paths, binding, action, from, to, changes)?;
    held.verify()?;
    write_atomic(&path(paths, JOURNAL), &encoded(&journal)?).map_err(|e| e.to_string())?;
    publish(paths, held, &journal, |_| Ok(()))
}

fn plan_move(
    paths: &FlowPaths,
    binding: &Value,
    action: &str,
    from: &str,
    to: &str,
    changes: Vec<Change>,
) -> Result<Value, String> {
    let move_id = unique("move");
    let mut event = json!({
        "ts":cursor::now_utc_seconds(), "kind":if from == to { "guided" } else { crate::ledger::TRANSITION },
        "move_id":move_id, "run_id":binding["run_id"], "revision":binding["revision"],
        "action":action,"from":from,"to":to,"feature":binding["context"]["feature"],
    });
    if from == "feature.plan" && to == "feature.impl" {
        event["confirm"] = json!(true);
    }
    let ledger = GuidedLedger::plan(paths, &event)?;
    let operations = changes
        .iter()
        .map(|change| change.json(paths))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(json!({
        "v":1, "claim":mark(binding), "move_id":move_id, "action":action,
        "ledger":ledger.json(), "changes":operations,
    }))
}

fn publish(
    paths: &FlowPaths,
    held: &RuntimeLock,
    journal: &Value,
    step: impl Fn(&str) -> Result<(), String>,
) -> Result<(), String> {
    fields(
        journal,
        &["v", "claim", "move_id", "action", "ledger", "changes"],
        &[],
    )?;
    if journal["v"] != 1 || runtime::adoption_records_present(paths)? {
        return Err("guided journal conflicts with runtime authority".into());
    }
    let claim = &journal["claim"];
    fields(
        claim,
        &["v", "task_id", "reservation_id", "run_id", "root"],
        &[],
    )?;
    if claim["v"] != 1 {
        return Err("invalid guided journal claim version".into());
    }
    for key in ["task_id", "reservation_id", "run_id"] {
        id(claim, key)?;
    }
    if canonical(paths.root())? != Path::new(text(claim, "root")?) {
        return Err("guided journal belongs to another checkout".into());
    }
    let run = id(claim, "run_id")?;
    let action = text(journal, "action")?;
    let history = history_leaf(run);
    let allowed: &[&str] = match action {
        "bind" => &[MARKER, "state.json", BINDING],
        "advance" | "abort" => &["state.json", BINDING],
        "dispatch" | "worker-result" | "unit-complete" | "revoke" => &[BINDING],
        "release" => &[history.as_str(), BINDING, MARKER],
        _ => return Err("invalid guided journal action".into()),
    };
    let entries = journal["changes"]
        .as_array()
        .ok_or("guided journal has no operations")?;
    if entries.len() != allowed.len() {
        return Err("invalid guided journal operations".into());
    }
    let ledger = GuidedLedger::parse(&journal["ledger"], id(journal, "move_id")?)?;
    let changes = entries
        .iter()
        .map(Change::from_json)
        .collect::<Result<Vec<_>, _>>()?;
    validate_move(paths, claim, action, &journal["ledger"]["event"], &changes)?;
    let mut pending = Vec::new();
    for ((entry, name), change) in entries.iter().zip(allowed).zip(changes) {
        if change.name != *name || json!(change.new_hash(paths)?) != entry["new_hash"] {
            return Err("guided journal operation identity changed".into());
        }
        let current = read_record(paths, &path(paths, name))?;
        let current = signature(paths, current.as_deref())?;
        let new = change.new_hash(paths)?;
        if current == new {
            if current != change.old && !pending.is_empty() {
                return Err("guided journal operations diverged from publication order".into());
            }
        } else if current == change.old {
            pending.push(change);
        } else {
            return Err(format!(
                "guided journal diverged at {name}; preserve the claim"
            ));
        }
    }
    ledger.check(paths, !pending.is_empty())?;
    for change in pending {
        step(&format!("before:{}", change.name))?;
        change.apply(paths, held)?;
        step(&format!("after:{}", change.name))?;
    }
    step("before:ledger")?;
    ledger.publish(paths, held)?;
    step("after:ledger")?;
    held.verify()?;
    fs::remove_file(path(paths, JOURNAL)).map_err(|e| e.to_string())
}

fn validate_move(
    paths: &FlowPaths,
    claim: &Value,
    action: &str,
    event: &Value,
    changes: &[Change],
) -> Result<(), String> {
    fields(
        event,
        &[
            "ts", "kind", "move_id", "run_id", "revision", "action", "from", "to", "feature",
        ],
        &["confirm"],
    )?;
    if event["action"] != action || event["run_id"] != claim["run_id"] {
        return Err("guided journal event does not match the move".into());
    }
    let from = text(event, "from")?;
    let to = text(event, "to")?;
    let kind = if from == to {
        "guided"
    } else {
        crate::ledger::TRANSITION
    };
    let confirmed = from == "feature.plan" && to == "feature.impl";
    if event["kind"] != kind
        || (confirmed && event["confirm"] != true)
        || (!confirmed && event.get("confirm").is_some())
        || text(event, "ts").is_err()
    {
        return Err("guided journal event does not match the recorded edge".into());
    }
    let find = |name| changes.iter().find(|change| change.name == name);
    let next = |name| find(name).and_then(|change| change.new.as_deref());
    let marker = read_doc(paths, &path(paths, MARKER))?;
    if marker.is_none() && !matches!(action, "bind" | "release") {
        return Err("interrupted guided move is missing guided claim marker".into());
    }
    if marker.as_ref().is_some_and(|marker| marker != claim) {
        return Err("guided journal disagrees with the current claim marker".into());
    }
    let before = read_doc(paths, &path(paths, BINDING))?;
    if let Some(binding) = &before {
        validate_binding(paths, binding, claim)?;
    }
    let primary = primary(paths)?;
    let previous_cursor = primary
        .as_deref()
        .map(|bytes| parse_cursor(paths, bytes))
        .transpose()?;
    if let Some(cursor) = &previous_cursor
        && cursor.state != from
        && cursor.state != to
    {
        return Err("guided journal disagrees with the current cursor phase".into());
    }
    if let Some(marker) = next(MARKER)
        && strict_json(marker.as_bytes())? != *claim
    {
        return Err("guided journal would publish a different claim marker".into());
    }
    if action == "release" {
        let leaf = history_leaf(id(claim, "run_id")?);
        let archive =
            next(leaf.as_str()).ok_or("guided release must retain its historical reference")?;
        let archive = strict_json(archive.as_bytes())?;
        if archive["status"] != "released"
            || mark(&archive) != *claim
            || from != "idle"
            || to != "idle"
            || previous_cursor
                .is_none_or(|cursor| cursor.state != "idle" || !cursor.feature.is_null())
            || before
                .as_ref()
                .is_some_and(|binding| binding["terminal"] != true)
            || next(BINDING).is_some()
            || next(MARKER).is_some()
        {
            return Err("guided release would change the terminal cursor or claim identity".into());
        }
        check_root(paths, &archive["context"])?;
        return Ok(());
    }
    let binding = next(BINDING).ok_or("guided move must preserve its binding")?;
    let binding = strict_json(binding.as_bytes())?;
    validate_binding(paths, &binding, claim)?;
    if binding["revision"] != event["revision"] || binding["context"]["feature"] != event["feature"]
    {
        return Err("guided journal binding and event identities disagree".into());
    }
    let bytes = next("state.json")
        .map(str::as_bytes)
        .or(primary.as_deref())
        .ok_or("guided journal requires a primary cursor publication")?;
    if find("state.json").is_some() && next("state.json").is_none() {
        return Err("guided journal would remove the primary cursor".into());
    }
    let cursor = parse_cursor(paths, bytes)?;
    if cursor.state != to
        || binding["cursor_fingerprint"] != fingerprint_for(paths, "primary", bytes)?
    {
        return Err("guided journal cursor does not match its event or binding fingerprint".into());
    }
    if action == "abort" {
        if !from.starts_with("feature.")
            || to != "idle"
            || !cursor.feature.is_null()
            || binding["terminal"] != true
            || !binding["approval"].is_null()
            || !binding["attempt"].is_null()
            || !binding["verify_candidate"].is_null()
            || binding["accepted"] != json!({})
        {
            return Err(
                "guided abort journal would grant authority or move to a non-idle cursor".into(),
            );
        }
    } else if binding["terminal"] != false
        || cursor.feature != binding["context"]["feature"]
        || !matches!(
            to,
            "feature.design" | "feature.plan" | "feature.impl" | "feature.verify"
        )
        || (action == "bind"
            && (!matches!(to, "feature.design" | "feature.plan") || !binding["approval"].is_null()))
    {
        return Err("guided journal contains an incompatible cursor or feature".into());
    }
    Ok(())
}

pub fn recover(
    paths: &FlowPaths,
    reservation: Option<&str>,
    run: Option<&str>,
) -> Result<Value, String> {
    recover_inner(paths, reservation, run, &strategy_disposition)
}

fn recover_inner(
    paths: &FlowPaths,
    reservation: Option<&str>,
    run: Option<&str>,
    activate: &dyn Fn() -> Result<(), String>,
) -> Result<Value, String> {
    check_selector(reservation, run)?;
    reject_git_override()?;
    let held = runtime::locked(paths)?;
    if let Some(journal) = read_doc(paths, &path(paths, JOURNAL))? {
        if !matched(&journal["claim"], reservation, run) {
            return Err("guided recovery belongs to another reservation or run".into());
        }
        if !matches!(journal["action"].as_str(), Some("abort" | "release")) {
            activate()?;
        }
        publish(paths, &held, &journal, |_| Ok(()))?;
    }
    status(paths, reservation, run)
}

/// Release is explicit. Callers must first reconcile effects in the Task store.
pub fn release(
    paths: &FlowPaths,
    reservation: Option<&str>,
    run: Option<&str>,
    reconciled: bool,
) -> Result<Value, String> {
    release_inner(paths, reservation, run, reconciled)
}

fn release_inner(
    paths: &FlowPaths,
    reservation: Option<&str>,
    run: Option<&str>,
    reconciled: bool,
) -> Result<Value, String> {
    check_selector(reservation, run)?;
    let held = runtime::locked(paths)?;
    if !reconciled {
        return Err("guided release requires reconciled Task effects".into());
    }
    if let Some(journal) = read_doc(paths, &path(paths, JOURNAL))? {
        if journal["action"] != "release" || !matched(&journal["claim"], reservation, run) {
            return Err("guided release waits for recovery".into());
        }
        publish(paths, &held, &journal, |_| Ok(()))?;
    }
    let Some(state) = active(paths)? else {
        return history(paths, reservation, run)?.ok_or("no matching guided run to release".into());
    };
    if !matched(&state.document, reservation, run)
        || state.state != "idle"
        || state.document["terminal"] != true
    {
        return Err("guided release requires the matching terminal run".into());
    }
    if pending_effect(paths)?.is_some() {
        return Err("reconcile the original Task effect before releasing its Flow claim".into());
    }
    let archive_name = history_leaf(&state.run_id);
    if present(paths, &archive_name)? {
        return Err("guided history already exists for a live run".into());
    }
    let archive = json!({
        "status":"released", "v":1, "run_id":state.run_id, "task_id":state.task_id,
        "reservation_id":state.reservation_id, "revision":state.revision, "context":state.context(),
    });
    let changes = vec![
        Change::new(paths, &archive_name, Some(encoded(&archive)?))?,
        Change::new(paths, BINDING, None)?,
        Change::new(paths, MARKER, None)?,
    ];
    commit(
        paths,
        &held,
        &state.document,
        "release",
        "idle",
        "idle",
        changes,
    )?;
    Ok(archive)
}

fn current(paths: &FlowPaths, run_id: &str) -> Result<GuidedState, String> {
    active(paths)?
        .filter(|s| s.run_id == run_id && s.document["terminal"] == false)
        .ok_or("guided run is not current and active".into())
}

fn check_revision(state: &GuidedState, revision: u64) -> Result<(), String> {
    if state.revision != revision {
        return Err("guided revision changed".into());
    }
    Ok(())
}

fn write_binding(
    paths: &FlowPaths,
    held: &RuntimeLock,
    doc: &Value,
    action: &str,
    phase: &str,
) -> Result<(), String> {
    let change = Change::new(paths, BINDING, Some(encoded(doc)?))?;
    commit(paths, held, doc, action, phase, phase, vec![change])
}

fn validate_path(path: &str) -> bool {
    safe_relative(path) && !path.starts_with(".vibe/run/")
}

fn safe_relative(path: &str) -> bool {
    !path.is_empty()
        && !path.contains(['\\', '\0', '\r', '\n', ':'])
        && path.split('/').all(|part| !part.is_empty())
        && Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
        && !path.split('/').any(|p| p.eq_ignore_ascii_case(".git"))
}

fn plan_units(plan: &str) -> Vec<(String, &str)> {
    let mut units = Vec::new();
    let mut current = None;
    let mut fence = None;
    let mut offset = 0;
    for line in plan.split_inclusive('\n') {
        let fence_mark = ["```", "~~~"]
            .into_iter()
            .find(|mark| line.trim_start().starts_with(mark));
        match (fence, fence_mark) {
            (None, Some(mark)) => fence = Some(mark),
            (Some(mark), Some(end)) if mark == end => fence = None,
            (None, None)
                if line.starts_with("# ")
                    || line.starts_with("## ")
                    || line.starts_with("### ") =>
            {
                if let Some((id, start)) = current.take() {
                    units.push((id, &plan[start..offset]));
                }
                if let Some((number, _)) = line
                    .strip_prefix("### Task ")
                    .and_then(|line| line.split_once(':'))
                    && number
                        .parse::<u32>()
                        .is_ok_and(|n| n > 0 && n.to_string() == number)
                {
                    current = Some((format!("Task {number}"), offset + line.len()));
                }
            }
            _ => {}
        }
        offset += line.len();
    }
    if let Some((id, start)) = current {
        units.push((id, &plan[start..]));
    }
    units
}

fn plan_mentions(body: &str, value: &str) -> bool {
    body.split('`')
        .skip(1)
        .step_by(2)
        .any(|code| code.trim() == value)
        || body.lines().any(|line| line.trim() == value)
}

fn plan_check(body: &str, argv: &Value) -> Result<bool, String> {
    if plan_mentions(body, &argv.to_string()) {
        return Ok(true);
    }
    let args = array(argv, "approved check argv")?
        .iter()
        .map(|arg| arg.as_str().ok_or("invalid approved check argument"))
        .collect::<Result<Vec<_>, _>>()?;
    // The usual Markdown form is a literal command. JSON argv is the
    // unambiguous representation when an argument contains whitespace.
    Ok(args.iter().all(|arg| !arg.contains(char::is_whitespace))
        && plan_mentions(body, &args.join(" ")))
}

fn unit_id(doc: &Value) -> Result<&str, String> {
    let unit = text(doc, "id")?;
    if !unit.strip_prefix("Task ").is_some_and(|number| {
        number
            .parse::<u32>()
            .is_ok_and(|n| n > 0 && n.to_string() == number)
    }) {
        return Err("guided unit needs a stable Task N id".into());
    }
    Ok(unit)
}

fn valid_units(units: &Value, plan: &str) -> Result<(), String> {
    let units = units
        .as_array()
        .filter(|u| !u.is_empty())
        .ok_or("approval has no guided units")?;
    let sections = plan_units(plan);
    if units.len() != sections.len()
        || sections
            .iter()
            .map(|(id, _)| id)
            .collect::<BTreeSet<_>>()
            .len()
            != sections.len()
    {
        return Err("approved units do not match the stable headings in the actual plan".into());
    }
    for (unit, (id_in_plan, body)) in units.iter().zip(sections) {
        fields(unit, &["id", "paths", "checks"], &[])?;
        if unit_id(unit)? != id_in_plan {
            return Err(
                "approved units do not match the stable headings in the actual plan".into(),
            );
        }
        let paths = unit["paths"]
            .as_array()
            .filter(|p| !p.is_empty())
            .ok_or("guided unit has no paths")?;
        if paths.iter().any(|path| {
            !path
                .as_str()
                .is_some_and(|path| validate_path(path) && plan_mentions(body, path))
        }) {
            return Err("guided unit paths must be present in the approved plan section".into());
        }
        let checks = unit["checks"]
            .as_array()
            .filter(|c| !c.is_empty())
            .ok_or("guided unit has no checks")?;
        let mut ids = BTreeSet::new();
        for check in checks {
            fields(check, &["id", "argv", "exit"], &[])?;
            let id = id(check, "id")?;
            if !ids.insert(id) || check["exit"] != 0 {
                return Err(
                    "guided checks require distinct ids and a passing expected exit".into(),
                );
            }
            if check["argv"].as_array().is_none_or(|args| {
                args.is_empty()
                    || args.iter().any(|arg| {
                        arg.as_str()
                            .is_none_or(|arg| arg.is_empty() || arg.contains(['\n', '\r', '\0']))
                    })
            }) {
                return Err("guided check requires a bounded command and arguments".into());
            }
            if !plan_check(body, &check["argv"])? {
                return Err(
                    "guided check argv must be present in the approved plan section".into(),
                );
            }
        }
    }
    Ok(())
}

fn approve(
    paths: &FlowPaths,
    state: &GuidedState,
    request: &Value,
    preview: &Value,
    plan: &str,
) -> Result<Value, String> {
    fields(
        request,
        &[
            "plan_attestation",
            "mode_attestation",
            "mode",
            "artifacts",
            "units",
            "destinations",
            "actions",
        ],
        &[],
    )?;
    let mode = text(request, "mode")?;
    if request["plan_attestation"] != "approve plan"
        || request["mode_attestation"] != format!("approve mode {mode}")
        || !matches!(mode, "subagent" | "self")
    {
        return Err("guided implementation needs named plan and mode attestations".into());
    }
    let artifacts = approval_identity(preview)?;
    if request["artifacts"] != artifacts {
        return Err("guided approval does not identify the live approved artifacts".into());
    }
    valid_units(&request["units"], plan)?;
    for key in ["destinations", "actions"] {
        if request[key].as_array().is_none_or(|values| {
            values.iter().any(|v| {
                v.as_str()
                    .is_none_or(|v| v.is_empty() || v.contains(['\n', '\r', '\0']))
            })
        }) {
            return Err(format!("invalid guided {key}"));
        }
    }
    let mut approval = json!({
        "id":unique("approval"),"mode":mode,"artifacts":artifacts,
        "units":request["units"],"destinations":request["destinations"],"actions":request["actions"],
        "retry_limit":RETRIES,"baseline":candidate_state(paths,state)?,
    });
    approval["plan_bytes"] = json!(fingerprint_for(paths, "approved-plan", plan.as_bytes())?);
    approval["requirements_bytes"] = json!(fingerprint_for(
        paths,
        "approved-requirements",
        &encoded(&preview["requirements"]["source"])?
    )?);
    Ok(approval)
}

fn verify_approval(
    paths: &FlowPaths,
    state: &GuidedState,
    preview: &Value,
    plan: &str,
) -> Result<(), String> {
    let approval = state.document["approval"]
        .as_object()
        .ok_or("guided unit requires a current plan approval")?;
    if approval.get("artifacts") != Some(&approval_identity(preview)?)
        || approval.get("plan_bytes")
            != Some(&json!(fingerprint_for(
                paths,
                "approved-plan",
                plan.as_bytes()
            )?))
        || approval.get("requirements_bytes")
            != Some(&json!(fingerprint_for(
                paths,
                "approved-requirements",
                &encoded(&preview["requirements"]["source"])?
            )?))
    {
        return Err("approved Spec artifacts changed; guided approval revoked".into());
    }
    Ok(())
}

fn advance_inner(
    paths: &FlowPaths,
    request: &AdvanceRequest,
    spec: &dyn Fn(&Value) -> Result<Value, String>,
    plan_read: &dyn Fn(&Value, &Value) -> Result<String, String>,
) -> Result<GuidedState, String> {
    if !matches!(
        request.target.as_str(),
        "feature.design" | "feature.plan" | "feature.impl" | "feature.verify" | "idle"
    ) {
        return Err("guided draft cannot move to production or compound".into());
    }
    let held = runtime::locked(paths)?;
    let state = current(paths, &request.run_id)?;
    check_revision(&state, request.expected_revision)?;
    if state.cursor_fingerprint != request.expected_fingerprint {
        return Err("guided cursor fingerprint changed".into());
    }
    let previous = state.state.as_str();
    let target = request.target.as_str();
    let approving = previous == "feature.plan" && target == "feature.impl";
    let reworking = previous == "feature.verify" && target == "feature.impl";
    if approving != request.approval.is_some() || reworking != request.rework.is_some() {
        return Err("guided move requires the applicable approval or rework data".into());
    }
    if previous == target {
        return Err("guided move must change phase".into());
    }
    Machine::load_paths(paths)?
        .check_transition(previous, target, approving)
        .map_err(|e| e.message())?;
    if matches!(target, "feature.impl" | "feature.verify") && pending_effect(paths)?.is_some() {
        return Err("reconcile the original Task effect before resuming guided work".into());
    }
    let mut doc = state.document.clone();
    if target != "idle" {
        check_checkout(paths, &state)?;
    }
    match (previous, target) {
        ("feature.plan", "feature.impl") => {
            let preview = spec(state.context())?;
            let plan = plan_read(state.context(), &preview)?;
            doc["approval"] = approve(
                paths,
                &state,
                request.approval.as_ref().ok_or("missing plan approval")?,
                &preview,
                &plan,
            )?;
            doc["rework_count"] = json!(0);
            doc["accepted"] = json!({});
            doc["reopened"] = json!([]);
        }
        ("feature.verify", "feature.impl") => {
            if let Err(error) = check_approved_spec(paths, &state, spec, plan_read) {
                revoke(paths, &held, &state)?;
                return Err(error);
            }
            let rework = request.rework.as_ref().ok_or("missing rework scope")?;
            fields(rework, &["approval_id", "units"], &[])?;
            let count = number(&doc, "rework_count")?;
            if count >= RETRIES || rework["approval_id"] != doc["approval"]["id"] {
                return Err("guided rework scope changed or retry limit reached".into());
            }
            let units = rework["units"]
                .as_array()
                .filter(|units| !units.is_empty())
                .ok_or("no affected guided units")?;
            let approved = doc["approval"]["units"]
                .as_array()
                .ok_or("missing approved units")?;
            if units
                .iter()
                .any(|unit| !approved.iter().any(|item| item["id"] == *unit))
            {
                return Err("guided rework would widen the approved unit scope".into());
            }
            let baseline = candidate_state(paths, &state)?;
            check_plan_scope(paths, &held, &state, &baseline)?;
            doc["rework_count"] = json!(count + 1);
            let accepted = doc["accepted"]
                .as_object_mut()
                .ok_or("invalid accepted unit records")?;
            for unit in units {
                accepted.remove(unit.as_str().ok_or("invalid rework unit")?);
            }
            doc["reopened"] = json!(units);
        }
        ("feature.impl", "feature.verify") => {
            if let Err(error) = check_approved_spec(paths, &state, spec, plan_read) {
                revoke(paths, &held, &state)?;
                return Err(error);
            }
            let approved = doc["approval"]["units"]
                .as_array()
                .ok_or("no approved guided units")?;
            if approved
                .iter()
                .any(|unit| doc["accepted"][unit_id(unit).unwrap_or_default()].is_null())
            {
                return Err("guided verify requires every approved unit to be accepted".into());
            }
            doc["verify_epoch"] = json!(
                number(&doc, "verify_epoch")?
                    .checked_add(1)
                    .ok_or("verify epoch exhausted")?
            );
        }
        (_, "idle" | "feature.design" | "feature.plan") => {
            doc["approval"] = Value::Null;
            doc["accepted"] = json!({});
            doc["reopened"] = json!([]);
            doc["terminal"] = json!(target == "idle");
            if target == "feature.plan" && previous == "feature.design" {
                artifact_id(&spec(state.context())?, "design")?;
            }
        }
        _ => {}
    }
    doc["attempt"] = Value::Null;
    doc["verify_candidate"] = if target == "feature.verify" {
        let snapshot = candidate_state(paths, &state)?;
        check_plan_scope(paths, &held, &state, &snapshot)?;
        snapshot
    } else {
        Value::Null
    };
    doc["revision"] = json!(next_revision(&state)?);
    let (flow, phase) = split_target(target);
    let feature = if target == "idle" {
        &Value::Null
    } else {
        &state.context()["feature"]
    };
    let bytes = cursor::body(&flow, &phase, feature)?;
    doc["cursor_fingerprint"] = json!(fingerprint_for(paths, "primary", &bytes)?);
    let moves = vec![
        Change::new(paths, "state.json", Some(bytes))?,
        Change::new(paths, BINDING, Some(encoded(&doc)?))?,
    ];
    commit(
        paths,
        &held,
        &doc,
        if target == "idle" { "abort" } else { "advance" },
        previous,
        target,
        moves,
    )?;
    active(paths)?.ok_or("guided move lost its binding".into())
}

pub fn advance(paths: &FlowPaths, request: &AdvanceRequest) -> Result<GuidedState, String> {
    if request.target != "idle" {
        strategy_disposition()?;
    }
    advance_inner(paths, request, &live_spec, &plan_text)
}

/// Task's effect admission compares the original candidate, scope and exact displayed tuple.
pub struct EffectAdmission<'a> {
    pub key: &'a str,
    pub reservation_id: &'a str,
    pub candidate: &'a Value,
    pub observation: &'a Value,
    pub attestation: &'a Value,
}

/// The Flow-owned identity of a possibly sent operation.
#[derive(Clone, Debug)]
pub struct EffectPermit {
    record: Value,
}

impl EffectPermit {
    pub fn record(&self) -> &Value {
        &self.record
    }
}

const EFFECT: &str = "guided.effect.json";

/// Early GitHub delivery has its own strategy gate, independent of guided activation.
pub fn delivery_disposition() -> Result<(), String> {
    Err("early GitHub delivery requires an approved strategy disposition".into())
}

pub fn delivery_candidate(paths: &FlowPaths, state: &GuidedState) -> Result<Value, String> {
    require_delivery_graph(paths)?;
    check_approved_spec(paths, state, &live_spec, &plan_text)?;
    let candidate = candidate_state(paths, state)?;
    plan_scope(state, &candidate)?;
    Ok(candidate)
}

/// Execute the approved checks outside the Flow writer lock.
pub fn delivery_checks(paths: &FlowPaths, state: &GuidedState) -> Result<Value, String> {
    let candidate = delivery_candidate(paths, state)?;
    if state.state != "feature.verify" || candidate != state.document["verify_candidate"] {
        return Err("delivery needs the current verify candidate".into());
    }
    let mut checks = Vec::new();
    for unit in array(&state.document["approval"]["units"], "approved units")? {
        checks.extend(observe_checks(paths, state, unit, &candidate)?);
    }
    Ok(json!({"candidate":candidate,"checks":checks}))
}

fn demand_delivery_review(
    paths: &FlowPaths,
    state: &GuidedState,
    preview: &Value,
    run: &str,
) -> Result<(), String> {
    let store = crate::review::store::Store::new(paths);
    let result_file = store.run_path(run)?.join("latest.json");
    let result = read_doc(paths, &result_file)?.ok_or("review result is unavailable")?;
    let recorded = crate::review::run::recorded_review(paths, &state.json(), Some(preview))?
        .ok_or("recorded review is unavailable")?;
    if recorded["run_id"] != run
        || recorded["fresh"] != true
        || recorded["verdict"] != "passed"
        || read_doc(paths, &result_file)?.as_ref() != Some(&result)
        || result["verdict"] != "passed"
        || result["findings"].as_array().is_none_or(|findings| {
            findings.iter().any(|finding| {
                matches!(
                    finding["verdict"].as_str(),
                    Some("disputed" | "pending") | None
                )
            })
        })
    {
        return Err("delivery needs current review results with no unresolved disputes".into());
    }
    Ok(())
}

pub fn delivery_review_clear(paths: &FlowPaths, run: &str) -> Result<(), String> {
    let state = active(paths)?.ok_or("guided delivery review has no active Flow run")?;
    demand_delivery_review(paths, &state, &live_spec(state.context())?, run)
}

/// Close a handoff against the reviewed candidate after checks and remote observation.
pub fn verify_delivery_handoff(
    paths: &FlowPaths,
    expected: &GuidedState,
    expected_candidate: &Value,
    review: &str,
) -> Result<(), String> {
    let _held = runtime::locked(paths)?;
    let live = current(paths, &expected.run_id)?;
    check_revision(&live, expected.revision)?;
    let current_candidate = candidate_state(paths, &live)?;
    if live.state != "feature.verify"
        || live.cursor_fingerprint != expected.cursor_fingerprint
        || live.document["approval"]["id"] != expected.document["approval"]["id"]
        || current_candidate != *expected_candidate
        || current_candidate != live.document["verify_candidate"]
    {
        return Err("Flow or the verified candidate changed during delivery handoff".into());
    }
    demand_delivery_review(paths, &live, &live_spec(live.context())?, review)
}

pub fn commit_delivery_scope(paths: &FlowPaths, state: &GuidedState) -> Result<(), String> {
    let names = git_bytes(
        paths.root(),
        &[
            "diff",
            "--cached",
            "--name-only",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
            "-z",
            "HEAD",
            "--",
        ],
    )?;
    let approved = array(&state.document["approval"]["units"], "approved units")?;
    for path in names
        .split(|byte| *byte == 0)
        .filter(|name| !name.is_empty())
    {
        let path = std::str::from_utf8(path).map_err(|_| "staged delivery path is not UTF-8")?;
        if !approved.iter().any(|unit| {
            unit["paths"].as_array().is_some_and(|paths| {
                paths
                    .iter()
                    .filter_map(Value::as_str)
                    .any(|glob| crate::status::glob_matches(glob, path))
            })
        }) {
            return Err(format!(
                "staged path exceeds the approved delivery scope: {path}"
            ));
        }
    }
    Ok(())
}

fn require_delivery_graph(paths: &FlowPaths) -> Result<(), String> {
    let root = paths.root();
    let grafts = git(root, &["rev-parse", "--git-path", "info/grafts"])?;
    let grafts = root.join(grafts);
    if !matches!(fs::symlink_metadata(grafts),Err(error) if error.kind() == ErrorKind::NotFound)
        || git(root, &["rev-parse", "--is-shallow-repository"])? != "false"
        || !git(
            root,
            &["for-each-ref", "--format=%(refname)", "refs/replace"],
        )?
        .is_empty()
    {
        return Err(
            "delivery requires a complete Git graph without grafts or replacement refs".into(),
        );
    }
    Ok(())
}

pub fn delivery_baseline(state: &GuidedState) -> &Value {
    &state.document["approval"]["baseline"]
}

pub fn pending_effect(paths: &FlowPaths) -> Result<Option<Value>, String> {
    Ok(read_doc(paths, &path(paths, EFFECT))?.filter(|record| !record.is_null()))
}

/// Persist admission under the same runtime lock that implements abort and replan.
pub fn admit_effect(paths: &FlowPaths, req: &EffectAdmission<'_>) -> Result<EffectPermit, String> {
    let operation = text(req.observation, "operation")?;
    if operation != "prepare-commit" {
        delivery_disposition()?;
    }
    admit_effect_inner(paths, req, &live_spec, &plan_text)
}

fn admit_effect_inner(
    paths: &FlowPaths,
    req: &EffectAdmission<'_>,
    spec: &dyn Fn(&Value) -> Result<Value, String>,
    plan_read: &dyn Fn(&Value, &Value) -> Result<String, String>,
) -> Result<EffectPermit, String> {
    let observed = req.observation;
    let operation = text(observed, "operation")?;
    let run = id(observed, "run_id")?;
    let revision = number(observed, "revision")?;
    if req.attestation != observed || !object_id(req.key) {
        return Err("delivery requires the exact invocation attestation and effect key".into());
    }
    let _held = runtime::locked(paths)?;
    let state = current(paths, run)?;
    check_revision(&state, revision)?;
    let local = operation == "prepare-commit";
    let valid_phase = if local {
        state.state == "feature.impl"
    } else {
        matches!(operation, "push" | "draft" | "summary" | "reply")
            && state.state == "feature.verify"
    };
    let approval = &state.document["approval"];
    if !valid_phase
        || observed["task_id"] != state.task_id
        || req.reservation_id != state.reservation_id
        || observed["approval_id"] != approval["id"]
        || observed["source_ref"] != state.context()["branch"]
        || !array(&approval["actions"], "approved delivery actions")?.contains(&json!(operation))
        || (!local
            && !array(&approval["destinations"], "approved delivery destinations")?
                .contains(&json!(observed["destination"].to_string())))
    {
        return Err("operation is outside the current guided delivery approval".into());
    }
    require_delivery_graph(paths)?;
    if local {
        commit_delivery_scope(paths, &state)?;
    }
    let preview = spec(state.context())?;
    let plan = plan_read(state.context(), &preview)?;
    verify_approval(paths, &state, &preview, &plan)?;
    let candidate = candidate_state(paths, &state)?;
    plan_scope(&state, &candidate)?;
    if candidate != *req.candidate
        || observed["head"] != candidate["head"]
        || (!local && candidate != state.document["verify_candidate"])
    {
        return Err("approved delivery candidate changed before admission".into());
    }
    if matches!(operation, "summary" | "reply") {
        demand_delivery_review(paths, &state, &preview, text(observed, "review_run")?)?;
    }
    if pending_effect(paths)?.is_some() {
        return Err("a possibly completed effect already requires reconciliation".into());
    }
    let record = json!({
        "key":req.key,"task_id":state.task_id,"reservation_id":state.reservation_id,
        "run_id":run,"revision":revision,"approval_id":approval["id"],"operation":operation,
        "observation_digest":candidate::digest(paths.root(), &encoded(observed)?)?,
    });
    write_atomic(&path(paths, EFFECT), &encoded(&record)?).map_err(|e| e.to_string())?;
    Ok(EffectPermit { record })
}

/// Resolve only the original durable permit after Task saves the proven observation.
pub fn resolve_effect(paths: &FlowPaths, expected: &Value) -> Result<(), String> {
    let _held = runtime::locked(paths)?;
    match pending_effect(paths)? {
        None => Ok(()),
        Some(record) if record == *expected => {
            write_atomic(&path(paths, EFFECT), b"null\n").map_err(|e| e.to_string())
        }
        Some(_) => Err("delivery permit belongs to a different admitted effect".into()),
    }
}

fn next_revision(state: &GuidedState) -> Result<u64, String> {
    state
        .revision
        .checked_add(1)
        .ok_or("guided revision exhausted".into())
}

fn check_checkout(paths: &FlowPaths, state: &GuidedState) -> Result<(), String> {
    if checkout(paths, state.context())? != state.document["checkout"] {
        return Err("guided checkout was replaced".into());
    }
    Ok(())
}

fn check_approved_spec(
    paths: &FlowPaths,
    state: &GuidedState,
    spec: &dyn Fn(&Value) -> Result<Value, String>,
    read_plan: &dyn Fn(&Value, &Value) -> Result<String, String>,
) -> Result<(), String> {
    let preview = spec(state.context())?;
    let content = read_plan(state.context(), &preview)?;
    verify_approval(paths, state, &preview, &content)
}

fn revoke(paths: &FlowPaths, held: &RuntimeLock, state: &GuidedState) -> Result<(), String> {
    let mut doc = state.document.clone();
    doc["approval"] = Value::Null;
    doc["attempt"] = Value::Null;
    doc["accepted"] = json!({});
    doc["reopened"] = json!([]);
    doc["verify_candidate"] = Value::Null;
    doc["revision"] = json!(next_revision(state)?);
    write_binding(paths, held, &doc, "revoke", &state.state)
}

pub(crate) fn candidate_state(paths: &FlowPaths, state: &GuidedState) -> Result<Value, String> {
    check_checkout(paths, state)?;
    let root = paths.root();
    let ctx = state.context();
    let reference = ctx["base_ref"]
        .as_str()
        .unwrap_or(text(ctx, "base_commit")?);
    let resolve = || {
        git(
            root,
            &[
                "rev-parse",
                "--verify",
                "--end-of-options",
                &format!("{reference}^{{commit}}"),
            ],
        )
    };
    let base = resolve()?;
    let head = git(root, &["rev-parse", "--verify", "HEAD^{commit}"])?;
    let tree = git(root, &["rev-parse", "--verify", "HEAD^{tree}"])?;
    let merge_base = git(root, &["merge-base", &head, &base])?;
    let index = git_bytes(root, &["ls-files", "--stage", "-z"])?;
    let digest = candidate::snapshot_guided(root)?;
    let files = changed_paths(paths, &merge_base, &head)?;
    if git(root, &["rev-parse", "--verify", "HEAD^{commit}"])? != head
        || resolve()? != base
        || git_bytes(root, &["ls-files", "--stage", "-z"])? != index
    {
        return Err("guided candidate changed during observation".into());
    }
    Ok(json!({
        "head":head, "tree":tree, "base":base, "merge_base":merge_base, "digest":digest,
        "index":fingerprint_for(paths,"index",&index)?, "files":files,
    }))
}

fn changed_paths(
    paths: &FlowPaths,
    base: &str,
    head: &str,
) -> Result<BTreeMap<String, String>, String> {
    let root = paths.root();
    if !candidate::nested_repositories(root)?.is_empty() {
        return Err("guided candidate contains another checkout".into());
    }
    let mut names = git_bytes(
        root,
        &[
            "diff",
            "--name-only",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
            "-z",
            base,
            "--",
        ],
    )?;
    names.extend_from_slice(&git_bytes(
        root,
        &[
            "diff",
            "--cached",
            "--name-only",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
            "-z",
            base,
            "--",
        ],
    )?);
    names.extend_from_slice(&git_bytes(
        root,
        &[
            "diff",
            "--name-only",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
            "-z",
            base,
            head,
            "--",
        ],
    )?);
    let committed = git_bytes(root, &["ls-tree", "-r", "-z", "--full-tree", head])?;
    let committed = entries_by_path(&committed)?;
    let flags = git_bytes(root, &["ls-files", "-v", "-z"])?;
    if flags
        .split(|b| *b == 0)
        .any(|record| record.first().is_some_and(|tag| *tag != b'H'))
    {
        return Err(
            "guided candidate refuses index entries hidden from normal worktree checks".into(),
        );
    }
    let untracked = git_bytes(root, &["ls-files", "--others", "-z"])?;
    let index = git_bytes(root, &["ls-files", "--stage", "-z"])?;
    let tracked = entries_by_path(&index)?;
    if tracked.values().any(|entry| !entry.ends_with(b" 0")) {
        return Err("guided candidate has an unmerged index".into());
    }
    let diff_paths: BTreeSet<_> = names.split(|b| *b == 0).filter(|n| !n.is_empty()).collect();
    let names: BTreeSet<_> = diff_paths
        .iter()
        .copied()
        .chain(untracked.split(|b| *b == 0).filter(|n| !n.is_empty()))
        .collect();
    let mut files = BTreeMap::new();
    for raw in names {
        let name = std::str::from_utf8(raw).map_err(|_| "guided candidate path is not UTF-8")?;
        // A deletion can be in a Git diff after leaving both HEAD and the index.
        if !diff_paths.contains(raw)
            && !tracked.contains_key(raw)
            && !committed.contains_key(raw)
            && (name.starts_with(".vibe/run/flow/")
                || name.starts_with("target/")
                || candidate::guided_runtime_leaf(root, Path::new(name))?)
        {
            continue;
        }
        if !safe_relative(name) {
            return Err(format!("invalid path in guided candidate: {name}"));
        }
        for ancestor in Path::new(name)
            .ancestors()
            .skip(1)
            .filter(|p| !p.as_os_str().is_empty())
        {
            match fs::symlink_metadata(root.join(ancestor)) {
                Ok(metadata) if !metadata.is_dir() => {
                    return Err(format!("non-directory ancestor of {name}"));
                }
                Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.to_string()),
                _ => {}
            }
        }
        let path = root.join(name);
        let mut bytes = committed.get(raw).copied().unwrap_or_default().to_vec();
        bytes.push(0);
        bytes.extend_from_slice(tracked.get(raw).copied().unwrap_or_default());
        bytes.push(0);
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => bytes.push(0),
            Err(e) => return Err(e.to_string()),
            Ok(meta) => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    bytes.extend_from_slice(&(meta.permissions().mode() & 0o777).to_be_bytes());
                }
                if meta.file_type().is_symlink() {
                    bytes.push(1);
                    bytes.extend_from_slice(
                        fs::read_link(path)
                            .map_err(|e| e.to_string())?
                            .as_os_str()
                            .as_encoded_bytes(),
                    );
                } else if meta.is_file() {
                    bytes.push(2);
                    bytes.extend_from_slice(&fs::read(path).map_err(|e| e.to_string())?);
                } else {
                    return Err(format!("unsupported guided candidate path {name}"));
                }
            }
        }
        files.insert(
            name.to_string(),
            fingerprint_for(paths, "scope-path", &bytes)?,
        );
    }
    Ok(files)
}

fn entries_by_path(bytes: &[u8]) -> Result<BTreeMap<&[u8], &[u8]>, String> {
    bytes
        .split(|byte| *byte == 0)
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            let tab = entry
                .iter()
                .position(|byte| *byte == b'\t')
                .ok_or("invalid candidate Git entry")?;
            Ok((&entry[tab + 1..], &entry[..tab]))
        })
        .collect()
}

fn files_changed(baseline: &Value, candidate: &Value) -> Result<Vec<String>, String> {
    if baseline["base"] != candidate["base"] || baseline["merge_base"] != candidate["merge_base"] {
        return Err("guided base or merge boundary changed".into());
    }
    let before = baseline["files"]
        .as_object()
        .ok_or("missing guided baseline paths")?;
    let after = candidate["files"]
        .as_object()
        .ok_or("missing guided candidate paths")?;
    let keys: BTreeSet<_> = before.keys().chain(after.keys()).collect();
    Ok(keys
        .into_iter()
        .filter(|name| before.get(*name) != after.get(*name))
        .cloned()
        .collect())
}

fn plan_scope(state: &GuidedState, current: &Value) -> Result<(), String> {
    let original = &state.document["approval"]["baseline"];
    let mut allowed = BTreeSet::new();
    for item in array(&state.document["approval"]["units"], "approved units")? {
        for p in array(&item["paths"], "approved paths")? {
            allowed.insert(p.as_str().ok_or("invalid approved path")?);
        }
    }
    for file in files_changed(original, current)? {
        if !allowed
            .iter()
            .any(|p| crate::status::glob_matches(p, &file))
        {
            return Err(format!(
                "guided candidate exceeds the approved plan scope: {file}"
            ));
        }
    }
    Ok(())
}

fn check_plan_scope(
    paths: &FlowPaths,
    held: &RuntimeLock,
    state: &GuidedState,
    candidate: &Value,
) -> Result<(), String> {
    if let Err(drift) = plan_scope(state, candidate) {
        revoke(paths, held, state)?;
        return Err(drift);
    }
    Ok(())
}

fn unit_scope(state: &GuidedState, current: &Value, unit: &Value) -> Result<Vec<String>, String> {
    let attempt = &state.document["attempt"]["baseline"];
    let changed = files_changed(attempt, current)?;
    for file in &changed {
        if !array(&unit["paths"], "unit paths")?.iter().any(|pattern| {
            pattern
                .as_str()
                .is_some_and(|p| crate::status::glob_matches(p, file))
        }) {
            return Err(format!(
                "guided worker changed a path outside its unit: {file}"
            ));
        }
    }
    Ok(changed)
}

fn array<'a>(doc: &'a Value, what: &str) -> Result<&'a Vec<Value>, String> {
    doc.as_array().ok_or_else(|| format!("invalid {what}"))
}

fn approved_unit<'a>(state: &'a GuidedState, unit: &str) -> Result<&'a Value, String> {
    array(
        &state.document["approval"]["units"],
        "approved guided units",
    )?
    .iter()
    .find(|item| item["id"] == unit)
    .ok_or("guided unit is not approved".into())
}

fn implementation(paths: &FlowPaths, run_id: &str) -> Result<GuidedState, String> {
    let state = current(paths, run_id)?;
    if state.state != "feature.impl" || state.document["approval"].is_null() {
        return Err("guided units require a current implementation approval".into());
    }
    Ok(state)
}

pub(crate) fn dispatch(
    paths: &FlowPaths,
    run_id: &str,
    revision: u64,
    unit: &str,
    replace: Option<&str>,
) -> Result<Value, String> {
    strategy_disposition()?;
    dispatch_inner(
        paths, run_id, revision, unit, replace, &live_spec, &plan_text,
    )
}

fn dispatch_inner(
    paths: &FlowPaths,
    run_id: &str,
    revision: u64,
    unit: &str,
    replace: Option<&str>,
    spec: &dyn Fn(&Value) -> Result<Value, String>,
    plan_read: &dyn Fn(&Value, &Value) -> Result<String, String>,
) -> Result<Value, String> {
    let held = runtime::locked(paths)?;
    let state = implementation(paths, run_id)?;
    check_revision(&state, revision)?;
    let unit_doc = approved_unit(&state, unit)?;
    if let Err(error) = check_approved_spec(paths, &state, spec, plan_read) {
        revoke(paths, &held, &state)?;
        return Err(error);
    }
    if !state.document["accepted"][unit].is_null() {
        return Err("guided unit already accepted".into());
    }
    let attempt = &state.document["attempt"];
    let baseline = if let Some(replace) = replace {
        if attempt["packet"]["unit"] != unit
            || attempt["packet"]["attempt_id"] != replace
            || attempt["result"].is_null()
        {
            return Err(
                "guided replacement requires the matching returned attempt for this unit".into(),
            );
        }
        let snapshot = candidate_state(paths, &state)?;
        check_plan_scope(paths, &held, &state, &snapshot)?;
        unit_scope(&state, &snapshot, unit_doc)?;
        attempt["baseline"].clone()
    } else if attempt.is_null() {
        let baseline = candidate_state(paths, &state)?;
        check_plan_scope(paths, &held, &state, &baseline)?;
        baseline
    } else {
        if attempt["packet"]["unit"] != unit {
            return Err("one guided unit already has an active attempt".into());
        }
        if attempt["result"].is_null() {
            return Ok(json!({"status":"pending","packet":attempt["packet"]}));
        }
        let candidate = candidate_state(paths, &state)?;
        check_plan_scope(paths, &held, &state, &candidate)?;
        if attempt["result"]["candidate"] != candidate {
            return Err(
                "guided ready result is stale; inspect and explicitly replace the returned attempt"
                    .into(),
            );
        }
        return Ok(json!({"status":"ready","packet":attempt["packet"],"result":attempt["result"]}));
    };
    let expected = next_revision(&state)?;
    let order = crate::orders::guided_text_at(paths, &state, &state.state, expected);
    let approval = &state.document["approval"];
    let packet = json!({
        "task_id":state.task_id, "run_id":run_id, "reservation_id":state.reservation_id,
        "revision":expected, "approval_id":approval["id"], "attempt_id":unique("attempt"),
        "unit":unit, "supersedes":replace, "root":state.context()["root"], "checkout":state.document["checkout"],
        "branch":state.context()["branch"], "project":state.context()["project"], "mode":approval["mode"],
        "model":crate::status::tier_of(&order), "orders":order,
        "spec":approval["artifacts"], "allowed_paths":unit_doc["paths"],"checks":unit_doc["checks"],
        "method":"superpowers:test-driven-development", "proof":"Run the checks before and after the edit. Report the exact changed paths, check exits, HEAD and the digest from Flow state candidate at the pinned root. The conductor owns all Flow writes.",
    });
    let mut doc = state.document.clone();
    doc["revision"] = json!(expected);
    doc["attempt"] = json!({"packet":packet,"baseline":baseline,"result":null});
    write_binding(paths, &held, &doc, "dispatch", &state.state)?;
    Ok(json!({"status":"dispatched","packet":packet}))
}

fn result_fields(request: &Value) -> Result<(), String> {
    fields(
        request,
        &[
            "task_id",
            "run_id",
            "revision",
            "attempt_id",
            "approval_id",
            "unit",
            "checkout",
            "root",
            "allowed_paths",
            "checks",
            "changed_paths",
            "observations",
            "outcome",
            "candidate_digest",
            "head",
        ],
        &[],
    )?;
    for key in ["task_id", "run_id", "attempt_id", "approval_id"] {
        id(request, key)?;
    }
    number(request, "revision")?;
    if request["outcome"] != "success" {
        return Err("guided worker has not returned a successful result".into());
    }
    Ok(())
}

pub(crate) fn worker_result(paths: &FlowPaths, request: &Value) -> Result<Value, String> {
    result_fields(request)?;
    strategy_disposition()?;
    worker_result_inner(paths, request, &live_spec, &plan_text)
}

fn worker_result_inner(
    paths: &FlowPaths,
    request: &Value,
    spec: &dyn Fn(&Value) -> Result<Value, String>,
    plan_read: &dyn Fn(&Value, &Value) -> Result<String, String>,
) -> Result<Value, String> {
    result_fields(request)?;
    let held = runtime::locked(paths)?;
    let state = implementation(paths, id(request, "run_id")?)?;
    check_revision(&state, number(request, "revision")?)?;
    let attempt = &state.document["attempt"];
    let packet = &attempt["packet"];
    for key in [
        "task_id",
        "run_id",
        "revision",
        "attempt_id",
        "approval_id",
        "unit",
        "checkout",
        "root",
        "allowed_paths",
        "checks",
    ] {
        if packet[key] != request[key] {
            return Err(format!("guided worker result does not match packet {key}"));
        }
    }
    if let Err(error) = check_approved_spec(paths, &state, spec, plan_read) {
        revoke(paths, &held, &state)?;
        return Err(error);
    }
    let unit = approved_unit(&state, text(request, "unit")?)?;
    let candidate = candidate_state(paths, &state)?;
    check_plan_scope(paths, &held, &state, &candidate)?;
    if candidate["head"] != request["head"] || candidate["digest"] != request["candidate_digest"] {
        return Err("guided worker result refers to a different candidate".into());
    }
    let changed = unit_scope(&state, &candidate, unit)?;
    if request["changed_paths"] != json!(changed) {
        return Err("guided worker result paths differ from the actual candidate".into());
    }
    let claimed = array(&request["observations"], "worker check observations")?;
    let checks = array(&unit["checks"], "approved checks")?;
    if claimed.len() != checks.len() {
        return Err("guided worker result does not cover all approved checks".into());
    }
    for (got, check) in claimed.iter().zip(checks) {
        fields(got, &["id", "red_exit", "green_exit"], &[])?;
        if got["id"] != check["id"]
            || got["green_exit"] != check["exit"]
            || got["red_exit"].as_i64().is_none_or(|n| n == 0)
        {
            return Err(
                "guided worker result lacks the approved failing and passing observations".into(),
            );
        }
    }
    let result = json!({"request":request,"candidate":candidate,"changed_paths":changed});
    if !attempt["result"].is_null() {
        if attempt["result"] == result {
            return Ok(
                json!({"status":"ready","revision":state.revision,"attempt_id":request["attempt_id"]}),
            );
        }
        return Err("a different guided worker result was already recorded".into());
    }
    let mut doc = state.document.clone();
    doc["attempt"]["result"] = result;
    write_binding(paths, &held, &doc, "worker-result", &state.state)?;
    Ok(json!({"status":"ready","revision":state.revision,"attempt_id":request["attempt_id"]}))
}

/// Task's unit completion delegates the compare-and-swap and live checks to Flow.
#[derive(Clone, Debug)]
pub struct AcceptUnitRequest {
    pub task_id: String,
    pub reservation_id: String,
    pub run_id: String,
    pub expected_revision: u64,
    pub unit: String,
    pub attempt_id: String,
}

#[derive(Clone, Debug)]
pub struct AcceptedUnit {
    pub receipt: Value,
}

fn acceptance_key(request: &AcceptUnitRequest) -> Value {
    json!({
        "task_id":request.task_id,"reservation_id":request.reservation_id,"run_id":request.run_id,
        "expected_revision":request.expected_revision,"unit":request.unit,"attempt_id":request.attempt_id,
    })
}

enum Acceptance {
    Replay(AcceptedUnit),
    Check {
        state: Box<GuidedState>,
        candidate: Value,
        unit: Value,
    },
}

fn acceptance(
    paths: &FlowPaths,
    held: &RuntimeLock,
    request: &AcceptUnitRequest,
    spec: &dyn Fn(&Value) -> Result<Value, String>,
    plan_read: &dyn Fn(&Value, &Value) -> Result<String, String>,
) -> Result<Acceptance, String> {
    let state = current(paths, &request.run_id)?;
    if state.task_id != request.task_id || state.reservation_id != request.reservation_id {
        return Err("guided acceptance reservation changed".into());
    }
    if let Err(error) = check_approved_spec(paths, &state, spec, plan_read) {
        if !state.document["approval"].is_null() {
            revoke(paths, held, &state)?;
        }
        return Err(error);
    }
    let candidate = candidate_state(paths, &state)?;
    check_plan_scope(paths, held, &state, &candidate)?;
    let existing = &state.document["accepted"][&request.unit];
    if !existing.is_null() {
        if existing["request"] == acceptance_key(request)
            && existing["candidate"] == candidate
            && existing["approval_id"] == state.document["approval"]["id"]
        {
            return Ok(Acceptance::Replay(AcceptedUnit {
                receipt: existing.clone(),
            }));
        }
        return Err("guided acceptance replay changed or is obsolete".into());
    }
    if state.state != "feature.impl" {
        return Err("new guided unit acceptance requires implementation".into());
    }
    check_revision(&state, request.expected_revision)?;
    let attempt = &state.document["attempt"];
    let packet = &attempt["packet"];
    if packet["attempt_id"] != request.attempt_id
        || packet["unit"] != request.unit
        || packet["approval_id"] != state.document["approval"]["id"]
        || attempt["result"]["candidate"] != candidate
    {
        return Err(
            "guided attempt, approval or exact candidate changed, or return is missing".into(),
        );
    }
    let unit = approved_unit(&state, &request.unit)?.clone();
    unit_scope(&state, &candidate, &unit)?;
    Ok(Acceptance::Check {
        state: Box::new(state),
        candidate,
        unit,
    })
}

fn observe_checks(
    paths: &FlowPaths,
    state: &GuidedState,
    unit: &Value,
    candidate: &Value,
) -> Result<Vec<Value>, String> {
    let mut observed = Vec::new();
    for check in array(&unit["checks"], "approved checks")? {
        let (executable, args) = array(&check["argv"], "pinned check command")?
            .split_first()
            .ok_or("missing check command")?;
        let executable = executable.as_str().ok_or("invalid check command")?;
        let args = args
            .iter()
            .map(|arg| arg.as_str().ok_or("invalid check argument"))
            .collect::<Result<Vec<_>, _>>()?;
        if candidate_state(paths, state)? != *candidate {
            return Err("guided candidate changed before an approved check".into());
        }
        let result = Command::new(executable)
            .current_dir(paths.root())
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| format!("approved check {} could not run: {e}", check["id"]))?;
        let exit = json!(result.code());
        if !result.success() || exit != check["exit"] {
            return Err(format!(
                "approved check {} failed (exit {exit})",
                check["id"]
            ));
        }
        if candidate_state(paths, state)? != *candidate {
            return Err("guided candidate changed while running an approved check".into());
        }
        observed.push(json!({"id":check["id"],"argv":check["argv"],"exit":exit}));
    }
    Ok(observed)
}

pub fn accept_unit(paths: &FlowPaths, request: &AcceptUnitRequest) -> Result<AcceptedUnit, String> {
    strategy_disposition()?;
    accept_inner(paths, request, &live_spec, &plan_text)
}

fn accept_inner(
    paths: &FlowPaths,
    request: &AcceptUnitRequest,
    spec: &dyn Fn(&Value) -> Result<Value, String>,
    plan_read: &dyn Fn(&Value, &Value) -> Result<String, String>,
) -> Result<AcceptedUnit, String> {
    let (checked_state, observed_candidate, approved_unit) = {
        let held = runtime::locked(paths)?;
        match acceptance(paths, &held, request, spec, plan_read)? {
            Acceptance::Replay(record) => return Ok(record),
            Acceptance::Check {
                state,
                candidate,
                unit,
            } => (state, candidate, unit),
        }
    };
    let checks = observe_checks(paths, &checked_state, &approved_unit, &observed_candidate)?;
    let held = runtime::locked(paths)?;
    let (state, candidate, unit) = match acceptance(paths, &held, request, spec, plan_read)? {
        Acceptance::Replay(record) => return Ok(record),
        Acceptance::Check {
            state,
            candidate,
            unit,
        } => (state, candidate, unit),
    };
    if candidate != observed_candidate || unit != approved_unit {
        return Err("guided candidate or approved checks changed during observation".into());
    }
    let revision = next_revision(&state)?;
    let receipt = json!({
        "id":unique("accepted"),"unit":request.unit,"attempt_id":request.attempt_id,
        "run_id":state.run_id,"approval_id":state.document["approval"]["id"],"request":acceptance_key(request),
        "candidate":candidate,"checks":checks,"changed_paths":state.document["attempt"]["result"]["changed_paths"],
        "revision":revision,
    });
    let mut doc = state.document.clone();
    doc["revision"] = json!(revision);
    doc["attempt"] = Value::Null;
    doc["accepted"][&request.unit] = receipt.clone();
    if let Some(units) = doc["reopened"].as_array_mut() {
        units.retain(|unit| unit != &request.unit);
    }
    write_binding(paths, &held, &doc, "unit-complete", &state.state)?;
    Ok(AcceptedUnit { receipt })
}

#[cfg(all(test, unix))]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use std::os::unix::fs::MetadataExt;
    use vibe_core::testscratch::{Scratch, scratch};

    #[test]
    fn task_to_pr_delivery_abort_serializes_admission() {
        for abort_first in [true, false] {
            let fixture = Fixture::new();
            fixture.bind();
            fixture.advance("feature.plan");
            let mut approve = fixture.move_request("feature.impl");
            let mut permission = approved();
            permission["actions"] = json!(["prepare-commit"]);
            approve.approval = Some(permission);
            let state = advance_inner(&fixture.paths, &approve, &spec, &plan).unwrap();
            let candidate = candidate_state(&fixture.paths, &state).unwrap();
            let observation = json!({
                "task_id":state.task_id, "run_id":state.run_id, "revision":state.revision,
                "approval_id":state.json()["approval_id"],"operation":"prepare-commit",
                "source_ref":state.context()["branch"],"head":candidate["head"],"tree":candidate["tree"],
            });
            let request = EffectAdmission {
                key: "0123456789012345678901234567890123456789",
                reservation_id: &state.reservation_id,
                candidate: &candidate,
                observation: &observation,
                attestation: &observation,
            };
            let denied = EffectAdmission {
                attestation: &Value::Null,
                ..request
            };
            assert!(admit_effect_inner(&fixture.paths, &denied, &spec, &plan).is_err());
            assert!(pending_effect(&fixture.paths).unwrap().is_none());
            if abort_first {
                fixture.advance("idle");
                assert!(admit_effect_inner(&fixture.paths, &request, &spec, &plan).is_err());
                assert!(pending_effect(&fixture.paths).unwrap().is_none());
            } else {
                let permit = admit_effect_inner(&fixture.paths, &request, &spec, &plan).unwrap();
                assert!(admit_effect_inner(&fixture.paths, &request, &spec, &plan).is_err());
                fixture.advance("idle");
                assert_eq!(
                    pending_effect(&fixture.paths).unwrap().as_ref(),
                    Some(permit.record())
                );
                assert!(release(&fixture.paths, Some(&state.reservation_id), None, true).is_err());
                let mut unrelated = permit.record().clone();
                unrelated["run_id"] = json!("elsewhere");
                assert!(resolve_effect(&fixture.paths, &unrelated).is_err());
                resolve_effect(&fixture.paths, permit.record()).unwrap();
            }
            assert_eq!(
                release(&fixture.paths, Some(&state.reservation_id), None, true).unwrap()["run_id"],
                state.run_id
            );
        }
    }

    #[test]
    fn task_to_pr_delivery_preserves_admitted_remote_effect_across_replan() {
        let fixture = Fixture::new();
        let destination = json!({"head_id":3,"base_id":3,"head_ref":"refs/heads/main","base_ref":"refs/heads/base"});
        fixture.bind();
        fixture.advance("feature.plan");
        let mut approve = fixture.move_request("feature.impl");
        let mut permission = approved();
        permission["actions"] = json!(["push"]);
        permission["destinations"] = json!([destination.to_string()]);
        approve.approval = Some(permission);
        advance_inner(&fixture.paths, &approve, &spec, &plan).unwrap();
        fixture.accept("Task 1", "one.txt");
        fixture.accept("Task 2", "two.txt");
        let state = fixture.advance("feature.verify");
        let candidate = candidate_state(&fixture.paths, &state).unwrap();
        let observation = json!({
            "task_id":state.task_id, "run_id":state.run_id, "revision":state.revision,
            "approval_id":state.json()["approval_id"],"operation":"push",
            "source_ref":state.context()["branch"],"head":candidate["head"],"destination":destination,
        });
        let mut wrong = observation.clone();
        wrong["destination"]["head_id"] = json!(4);
        let request = EffectAdmission {
            key: "0123456789012345678901234567890123456789",
            reservation_id: &state.reservation_id,
            candidate: &candidate,
            observation: &observation,
            attestation: &observation,
        };
        let wrong = EffectAdmission {
            observation: &wrong,
            attestation: &wrong,
            ..request
        };
        assert_eq!(
            admit_effect_inner(&fixture.paths, &wrong, &spec, &plan).unwrap_err(),
            "operation is outside the current guided delivery approval"
        );
        let permit = admit_effect_inner(&fixture.paths, &request, &spec, &plan).unwrap();
        fixture.advance("feature.plan");
        let mut reapprove = fixture.move_request("feature.impl");
        reapprove.approval = Some(approved());
        assert!(advance_inner(&fixture.paths, &reapprove, &spec, &plan).is_err());
        assert!(admit_effect_inner(&fixture.paths, &request, &spec, &plan).is_err());
        resolve_effect(&fixture.paths, permit.record()).unwrap();
        let new = advance_inner(&fixture.paths, &reapprove, &spec, &plan).unwrap();
        assert_ne!(permit.record()["approval_id"], new.json()["approval_id"]);
    }

    #[test]
    fn task_to_pr_delivery_commit_scope_includes_preexisting_staged_paths() {
        let fixture = Fixture::new();
        let root = fixture.paths.root();
        fs::write(root.join("unrelated.txt"), "unrelated").unwrap();
        git(root, &["add", "unrelated.txt"]).unwrap();
        fixture.bind();
        fixture.advance("feature.plan");
        let mut approve = fixture.move_request("feature.impl");
        let mut permission = approved();
        permission["actions"] = json!(["prepare-commit"]);
        approve.approval = Some(permission);
        let state = advance_inner(&fixture.paths, &approve, &spec, &plan).unwrap();
        let candidate = candidate_state(&fixture.paths, &state).unwrap();
        let tuple = json!({
            "task_id":state.task_id, "run_id":state.run_id, "revision":state.revision,
            "approval_id":state.json()["approval_id"],"operation":"prepare-commit",
            "source_ref":state.context()["branch"],"head":candidate["head"],"tree":candidate["tree"],
        });
        let result = admit_effect_inner(
            &fixture.paths,
            &EffectAdmission {
                key: "0123456789012345678901234567890123456789",
                reservation_id: &state.reservation_id,
                candidate: &candidate,
                observation: &tuple,
                attestation: &tuple,
            },
            &spec,
            &plan,
        );
        assert!(result.unwrap_err().contains("unrelated.txt"));
        assert!(pending_effect(&fixture.paths).unwrap().is_none());
    }

    #[test]
    fn task_to_pr_delivery_handoff_refuses_abort_after_observations() {
        let fixture = Fixture::new();
        fixture.to_impl();
        fixture.accept("Task 1", "one.txt");
        fixture.accept("Task 2", "two.txt");
        let state = fixture.advance("feature.verify");
        let candidate = candidate_state(&fixture.paths, &state).unwrap();
        fixture.advance("idle");
        let failure =
            verify_delivery_handoff(&fixture.paths, &state, &candidate, "old-review").unwrap_err();
        assert!(failure.contains("not current and active"), "{failure}");
    }

    #[test]
    fn task_to_pr_delivery_public_remote_admission_has_separate_strategy_gate() {
        let fixture = Fixture::new();
        let tuple = json!({"operation":"draft"});
        let request = EffectAdmission {
            key: "0123456789012345678901234567890123456789",
            reservation_id: &fixture.request.reservation_id,
            candidate: &Value::Null,
            observation: &tuple,
            attestation: &tuple,
        };
        assert!(
            admit_effect(&fixture.paths, &request)
                .unwrap_err()
                .contains("approved strategy disposition")
        );
        assert!(pending_effect(&fixture.paths).unwrap().is_none());
    }

    const PLAN: &str = "# Plan\n\n### Task 1: one\n\n`one.txt`\n\n`test -s one.txt`\n\n### Task 2: two\n\n`two.txt`\n\n`test -s two.txt`\n";

    struct Fixture {
        _scratch: Scratch,
        paths: FlowPaths,
        request: BindRequest,
    }

    impl Fixture {
        fn new() -> Self {
            let scratch = scratch("vibe-flow", "guided-v1");
            let root = scratch.canonicalize().unwrap();
            let paths = FlowPaths::resolve(Some(&root), None, &root, &crate::paths::Process);
            git(&root, &["init", "--initial-branch=main"]).unwrap();
            fs::write(root.join(".gitignore"), ".vibe/run/\n").unwrap();
            fs::create_dir_all(paths.data_dir()).unwrap();
            fs::write(
                paths.machine_path(),
                include_bytes!("../../../flow/state-machine.json"),
            )
            .unwrap();
            git(&root, &["add", "."]).unwrap();
            commit_all(&root);
            let dir = |path: &Path| {
                let stat = fs::metadata(path).unwrap();
                json!({"path":path,"device":stat.dev(),"inode":stat.ino()})
            };
            let request = BindRequest {
                task_id: "alpha".into(),
                reservation_id: "alpha-reservation".into(),
                expected_fingerprint: "absent".into(),
                expected_spec_revision: "fixture-spec-revision".into(),
                context: json!({
                    "root":root,"project":"sample","branch":"refs/heads/main","feature":"alpha",
                    "anchor":root,"layer":"superpowers",
                    "base_commit":git(&root,&["rev-parse","HEAD"]).unwrap(),"base_ref":null,
                    "identity":{"directory":dir(&root),"git_dir":dir(&root.join(".git")),"common":dir(&root.join(".git"))},
                }),
            };
            Self {
                _scratch: scratch,
                paths,
                request,
            }
        }

        fn bind(&self) -> GuidedState {
            bind_inner(&self.paths, &self.request, &spec).unwrap()
        }

        fn move_request(&self, target: &str) -> AdvanceRequest {
            let state = active(&self.paths).unwrap().unwrap();
            AdvanceRequest {
                run_id: state.run_id,
                expected_revision: state.revision,
                expected_fingerprint: state.cursor_fingerprint,
                target: target.into(),
                approval: None,
                rework: None,
            }
        }

        fn advance(&self, target: &str) -> GuidedState {
            let mut request = self.move_request(target);
            if active(&self.paths).unwrap().unwrap().state == "feature.plan"
                && target == "feature.impl"
            {
                request.approval = Some(approved());
            }
            advance_inner(&self.paths, &request, &spec, &plan).unwrap()
        }

        fn to_impl(&self) -> GuidedState {
            self.bind();
            self.advance("feature.plan");
            self.advance("feature.impl")
        }

        fn dispatch(&self, unit: &str) -> Value {
            let state = active(&self.paths).unwrap().unwrap();
            dispatch_inner(
                &self.paths,
                &state.run_id,
                state.revision,
                unit,
                None,
                &spec,
                &plan,
            )
            .unwrap()
        }

        fn prepare_unit(
            &self,
            unit: &str,
            file: &str,
            contents: &str,
        ) -> (Value, AcceptUnitRequest) {
            let sent = self.dispatch(unit);
            assert_eq!(sent["status"], "dispatched");
            let packet = &sent["packet"];
            let root = self.paths.root();
            fs::write(root.join(file), contents).unwrap();
            let mut returned = serde_json::Map::new();
            for key in [
                "task_id",
                "run_id",
                "revision",
                "attempt_id",
                "approval_id",
                "unit",
                "checkout",
                "root",
                "allowed_paths",
                "checks",
            ] {
                returned.insert(key.to_string(), packet[key].clone());
            }
            let mut returned = Value::Object(returned);
            returned["outcome"] = json!("success");
            observe_return(&self.paths, &mut returned);
            returned["changed_paths"] = json!([file]);
            returned["observations"] = json!([{"id":"check","red_exit":1,"green_exit":0}]);
            let complete = AcceptUnitRequest {
                task_id: "alpha".into(),
                reservation_id: "alpha-reservation".into(),
                run_id: id(packet, "run_id").unwrap().into(),
                expected_revision: number(packet, "revision").unwrap(),
                unit: unit.into(),
                attempt_id: id(packet, "attempt_id").unwrap().into(),
            };
            (returned, complete)
        }

        fn accept(&self, unit: &str, file: &str) -> AcceptedUnit {
            let (returned, complete) = self.prepare_unit(unit, file, "passed\n");
            worker_result_inner(&self.paths, &returned, &spec, &plan).unwrap();
            accept_inner(&self.paths, &complete, &spec, &plan).unwrap()
        }
    }

    fn observe_return(paths: &FlowPaths, returned: &mut Value) {
        let state = active(paths).unwrap().unwrap();
        let candidate = candidate_state(paths, &state).unwrap();
        returned["candidate_digest"] = candidate["digest"].clone();
        returned["head"] = candidate["head"].clone();
    }

    fn spec(_: &Value) -> Result<Value, String> {
        Ok(json!({
            "design":{"path":"superpowers/specs/design.md","revision":"d1","digest":"d1"},
            "plan":{"path":"superpowers/plans/plan.md","revision":"p1","digest":"p1"},
            "requirements":{"digest":"r1","source":[]},
            "revision":"fixture-spec-revision",
        }))
    }

    fn plan(_: &Value, _: &Value) -> Result<String, String> {
        Ok(PLAN.into())
    }

    fn approved() -> Value {
        json!({
            "plan_attestation":"approve plan","mode_attestation":"approve mode subagent",
            "mode":"subagent","artifacts":approval_identity(&spec(&Value::Null).unwrap()).unwrap(),
            "units":[
                {"id":"Task 1","paths":["one.txt"],"checks":[{"id":"check","argv":["test","-s","one.txt"],"exit":0}]},
                {"id":"Task 2","paths":["two.txt"],"checks":[{"id":"check","argv":["test","-s","two.txt"],"exit":0}]},
            ],"destinations":[],"actions":[],
        })
    }

    fn commit_all(root: &Path) {
        git(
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
                "fixture",
            ],
        )
        .unwrap();
    }

    #[test]
    fn task_to_pr_guided_respects_flow_dir_cursor_fallback() {
        let mut fx = Fixture::new();
        let legacy = fx.paths.legacy_cursor_path();
        let flow_cursor = fx.paths.root().join(".agents/flow/state.json");
        fs::create_dir_all(flow_cursor.parent().unwrap()).unwrap();
        let quick = cursor::body("quick", "triage", &Value::Null).unwrap();
        fs::write(&flow_cursor, &quick).unwrap();
        assert_eq!(
            cursor::read_unbound_cursor(&fx.paths).unwrap().state,
            "quick.triage"
        );
        assert!(
            bind_inner(&fx.paths, &fx.request, &spec)
                .unwrap_err()
                .contains("fingerprint")
        );
        let flow_fingerprint = fingerprint(&fx.paths).unwrap();
        assert_ne!(flow_fingerprint, "absent");
        fx.request.expected_fingerprint = flow_fingerprint.clone();
        assert!(
            bind_inner(&fx.paths, &fx.request, &spec)
                .unwrap_err()
                .contains("compatible preapproval")
        );
        assert!(!fx.paths.cursor_path().exists());

        fs::write(&legacy, &quick).unwrap();
        let legacy_fingerprint = fingerprint(&fx.paths).unwrap();
        assert_eq!(
            legacy_fingerprint,
            fingerprint_for(&fx.paths, "legacy", &quick).unwrap()
        );
        assert_ne!(flow_fingerprint, legacy_fingerprint);
        fs::write(fx.paths.cursor_path(), &quick).unwrap();
        assert_eq!(
            fingerprint(&fx.paths).unwrap(),
            fingerprint_for(&fx.paths, "primary", &quick).unwrap()
        );
        fs::remove_file(fx.paths.cursor_path()).unwrap();
        fs::remove_file(&legacy).unwrap();

        fs::File::create(&flow_cursor)
            .unwrap()
            .set_len(MAX_RECORD + 1)
            .unwrap();
        assert!(fingerprint(&fx.paths).unwrap_err().contains("bounded"));
        fs::remove_file(&flow_cursor).unwrap();
        let linked = fx.paths.root().join("linked-cursor");
        fs::write(&linked, &quick).unwrap();
        std::os::unix::fs::symlink(&linked, &flow_cursor).unwrap();
        assert!(fingerprint(&fx.paths).unwrap_err().contains("regular file"));
        assert!(
            bind_inner(&fx.paths, &fx.request, &spec)
                .unwrap_err()
                .contains("regular file")
        );
        fs::remove_file(&flow_cursor).unwrap();

        let feature = cursor::body("feature", "design", &json!("alpha")).unwrap();
        fs::write(&flow_cursor, &feature).unwrap();
        fx.request.expected_fingerprint = fingerprint(&fx.paths).unwrap();
        assert_eq!(fx.bind().state, "feature.design");
        assert_eq!(fs::read(&flow_cursor).unwrap(), feature);
        fs::remove_file(fx.paths.cursor_path()).unwrap();
        assert!(fingerprint(&fx.paths).unwrap_err().contains("primary"));
    }

    #[test]
    fn task_to_pr_guided_never_adopts_v2_or_bypasses_partial_bind() {
        let fx = Fixture::new();
        let held = runtime::locked(&fx.paths).unwrap();
        assert!(
            bind_inner(&fx.paths, &fx.request, &spec)
                .unwrap_err()
                .contains("busy")
        );
        drop(held);
        let cursor = fx.paths.cursor_path();
        fs::write(&cursor, b"{\"v\":2}").unwrap();
        assert!(
            bind_inner(&fx.paths, &fx.request, &spec)
                .unwrap_err()
                .contains("versioned")
        );
        fs::remove_file(&cursor).unwrap();
        fs::create_dir(path(&fx.paths, "runs")).unwrap();
        assert!(
            bind_inner(&fx.paths, &fx.request, &spec)
                .unwrap_err()
                .contains("adopted")
        );
        fs::remove_dir(path(&fx.paths, "runs")).unwrap();
        let bound = fx.bind();
        assert_eq!(fx.bind().run_id, bound.run_id);
        let mut other = fx.request.clone();
        other.reservation_id = "another-reservation".into();
        assert!(
            bind_inner(&fx.paths, &other, &spec)
                .unwrap_err()
                .contains("competing")
        );
        fs::remove_file(cursor).unwrap();
        assert!(active(&fx.paths).unwrap_err().contains("primary"));
        assert!(runtime::legacy_write_allowed(&fx.paths).is_err());
    }

    #[test]
    fn task_to_pr_guided_recovers_each_publication_once() {
        for point in [
            "before:guided.marker.json",
            "after:guided.marker.json",
            "before:state.json",
            "after:state.json",
            "before:guided.binding.json",
            "after:guided.binding.json",
            "before:ledger",
            "after:ledger",
        ] {
            let fx = Fixture::new();
            let state = fx.bind();
            let doc = state.document;
            let bytes = primary(&fx.paths).unwrap().unwrap();
            for name in [MARKER, BINDING, "state.json", "ledger.jsonl"] {
                fs::remove_file(path(&fx.paths, name)).unwrap();
            }
            let changes = vec![
                Change::new(&fx.paths, MARKER, Some(encoded(&mark(&doc)).unwrap())).unwrap(),
                Change::new(&fx.paths, "state.json", Some(bytes)).unwrap(),
                Change::new(&fx.paths, BINDING, Some(encoded(&doc).unwrap())).unwrap(),
            ];
            let journal =
                plan_move(&fx.paths, &doc, "bind", "idle", "feature.design", changes).unwrap();
            let held = runtime::locked(&fx.paths).unwrap();
            write_atomic(&path(&fx.paths, JOURNAL), &encoded(&journal).unwrap()).unwrap();
            let stopped = publish(&fx.paths, &held, &journal, |at| {
                if at == point {
                    Err("fixture crash".into())
                } else {
                    Ok(())
                }
            });
            assert_eq!(stopped, Err("fixture crash".into()), "{point}");
            drop(held);
            assert_eq!(
                status(&fx.paths, Some(&fx.request.reservation_id), None).unwrap()["status"],
                "pending_recovery"
            );
            let wrong = recover_inner(&fx.paths, None, Some("incorrect"), &|| Ok(()));
            assert!(wrong.unwrap_err().contains("another"));
            for _ in 0..2 {
                let receipt = recover_inner(
                    &fx.paths,
                    Some(&fx.request.reservation_id),
                    None,
                    &|| Ok(()),
                )
                .unwrap();
                assert_eq!(receipt["run_id"], state.run_id);
            }
            assert_eq!(fx.bind().run_id, state.run_id);
            let log = fs::read_to_string(fx.paths.ledger_path()).unwrap();
            assert_eq!(log.lines().count(), 1, "{point}: {log}");
            assert!(log.contains(id(&journal, "move_id").unwrap()));
            assert!(!path(&fx.paths, "runs").exists());
        }
    }

    #[test]
    fn task_to_pr_guided_recovers_rotation_and_interrupted_release() {
        let fx = Fixture::new();
        fx.bind();
        let aborted = advance(&fx.paths, &fx.move_request("idle")).unwrap();
        let history = history_leaf(&aborted.run_id);
        let archive = json!({
            "status":"released","v":1,"run_id":aborted.run_id,"task_id":aborted.task_id,
            "reservation_id":aborted.reservation_id,"revision":aborted.revision,"context":aborted.context()
        });
        let old_log = fx.paths.ledger_path();
        let mut old = vec![b' '; crate::ledger::ROTATE_AT as usize];
        old.push(b'\n');
        fs::write(&old_log, &old).unwrap();
        let rotated = crate::ledger::rotated_path(&old_log);
        fs::write(&rotated, b"older generation\n").unwrap();
        let changes = vec![
            Change::new(&fx.paths, &history, Some(encoded(&archive).unwrap())).unwrap(),
            Change::new(&fx.paths, BINDING, None).unwrap(),
            Change::new(&fx.paths, MARKER, None).unwrap(),
        ];
        let held = runtime::locked(&fx.paths).unwrap();
        let journal = plan_move(
            &fx.paths,
            &aborted.document,
            "release",
            "idle",
            "idle",
            changes,
        )
        .unwrap();
        write_atomic(&path(&fx.paths, JOURNAL), &encoded(&journal).unwrap()).unwrap();
        let stopped = publish(&fx.paths, &held, &journal, |point| {
            if point == "before:ledger" {
                fs::rename(&old_log, &rotated).unwrap();
                Err("fixture crash after ledger rotation".into())
            } else {
                Ok(())
            }
        });
        assert!(stopped.is_err());
        drop(held);
        assert!(runtime::legacy_write_allowed(&fx.paths).is_err());
        assert_eq!(
            recover(&fx.paths, None, Some(&aborted.run_id)).unwrap(),
            archive
        );
        assert_eq!(
            recover(&fx.paths, None, Some(&aborted.run_id)).unwrap(),
            archive
        );
        assert_eq!(fs::read(rotated).unwrap(), old);
        let log = fs::read_to_string(old_log).unwrap();
        assert_eq!(log.lines().count(), 1);
        assert!(log.contains(id(&journal, "move_id").unwrap()));
        assert!(runtime::legacy_write_allowed(&fx.paths).is_ok());
    }

    #[test]
    fn task_to_pr_guided_orders_replace_same_phase_delivery() {
        let mut fx = Fixture::new();
        let first = fx.bind();
        let prompt = crate::inject::prompt(&fx.paths, b"");
        assert!(prompt.stdout.contains(&first.run_id));
        assert!(
            prompt
                .stdout
                .contains("superpowers/specs/YYYY-MM-DD-alpha-design.md")
        );
        assert!(
            !crate::inject::prompt(&fx.paths, b"")
                .stdout
                .contains("superpowers/specs/")
        );
        let aborted = advance(&fx.paths, &fx.move_request("idle")).unwrap();
        release(&fx.paths, None, Some(&aborted.run_id), true).unwrap();
        fx.request.reservation_id = "new-reservation".into();
        fx.request.expected_fingerprint = fingerprint(&fx.paths).unwrap();
        let second = fx.bind();
        assert_eq!(first.state, second.state);
        assert_ne!(first.run_id, second.run_id);
        let prompt = crate::inject::prompt(&fx.paths, b"");
        assert!(prompt.stdout.contains(&second.run_id));
        assert!(!prompt.stdout.contains(&first.run_id));
        assert!(
            prompt
                .stdout
                .contains("superpowers/specs/YYYY-MM-DD-alpha-design.md")
        );
        let orders = crate::orders::run(&fx.paths, None);
        assert!(orders.stdout.contains(&second.run_id));
        assert!(runtime::hook_cursor(&fx.paths).unwrap().is_none());
    }

    #[test]
    fn task_to_pr_guided_public_recovery_rejects_self_consistent_versioned_abort() {
        let fx = Fixture::new();
        let state = fx.bind();
        let old = primary(&fx.paths).unwrap().unwrap();
        let forged =
            b"{\"v\":2,\"flow\":\"idle\",\"phase\":\"idle\",\"feature\":null,\"updated\":\"now\"}"
                .to_vec();
        let mut doc = state.document;
        doc["terminal"] = json!(true);
        doc["cursor_fingerprint"] = json!(fingerprint_for(&fx.paths, "primary", &forged).unwrap());
        let changes = vec![
            Change::new(&fx.paths, "state.json", Some(forged)).unwrap(),
            Change::new(&fx.paths, BINDING, Some(encoded(&doc).unwrap())).unwrap(),
        ];
        let journal =
            plan_move(&fx.paths, &doc, "abort", "feature.design", "idle", changes).unwrap();
        write_atomic(&path(&fx.paths, JOURNAL), &encoded(&journal).unwrap()).unwrap();
        assert!(
            recover(&fx.paths, None, Some(&state.run_id))
                .unwrap_err()
                .contains("versioned")
        );
        assert_eq!(primary(&fx.paths).unwrap().unwrap(), old);
        assert!(path(&fx.paths, JOURNAL).is_file());
    }

    #[test]
    fn task_to_pr_guided_gates_scope_and_rework() {
        let fx = Fixture::new();
        fx.bind();
        fx.advance("feature.plan");
        let mut request = fx.move_request("feature.impl");
        assert!(
            advance_inner(&fx.paths, &request, &spec, &plan)
                .unwrap_err()
                .contains("approval")
        );
        request.approval = Some(approved());
        request.approval.as_mut().unwrap()["mode_attestation"] = json!("from brief");
        assert!(
            advance_inner(&fx.paths, &request, &spec, &plan)
                .unwrap_err()
                .contains("attestations")
        );
        request.approval = Some(approved());
        request.expected_fingerprint = "stale".into();
        assert!(
            advance_inner(&fx.paths, &request, &spec, &plan)
                .unwrap_err()
                .contains("fingerprint")
        );
        request.expected_fingerprint = fx.move_request("feature.impl").expected_fingerprint;
        let mut widened = approved();
        widened["units"][0]["paths"] = json!(["unapproved.txt"]);
        request.approval = Some(widened);
        assert!(
            advance_inner(&fx.paths, &request, &spec, &plan)
                .unwrap_err()
                .contains("plan")
        );
        let mut wrong_check = approved();
        wrong_check["units"][0]["checks"][0]["argv"] = json!(["true"]);
        request.approval = Some(wrong_check);
        assert!(
            advance_inner(&fx.paths, &request, &spec, &plan)
                .unwrap_err()
                .contains("plan")
        );
        let accepted = fx.advance("feature.impl");
        assert_eq!(accepted.json()["approved_units"], 2);
        fx.accept("Task 1", "one.txt");
        git(fx.paths.root(), &["add", "one.txt"]).unwrap();
        commit_all(fx.paths.root());
        fx.accept("Task 2", "two.txt");
        let verify = fx.advance("feature.verify");
        let approval_id = verify.document["approval"]["id"].clone();
        for round in 1..=2 {
            let mut fix = fx.move_request("feature.impl");
            fix.rework = Some(json!({"approval_id":approval_id,"units":["Task 2"]}));
            let implementation = advance_inner(&fx.paths, &fix, &spec, &plan).unwrap();
            assert_eq!(implementation.json()["rework_count"], round);
            assert!(implementation.json()["accepted"]["Task 1"].is_object());
            assert!(implementation.json()["accepted"]["Task 2"].is_null());
            assert!(implementation.json()["verify_candidate"].is_null());
            assert_eq!(
                implementation.project(None)["progress"]["units"][0]["status"],
                "accepted"
            );
            assert_eq!(
                implementation.project(None)["progress"]["units"][1]["status"],
                "reopened"
            );
            let (returned, request) =
                fx.prepare_unit("Task 2", "two.txt", &format!("rework {round}"));
            worker_result_inner(&fx.paths, &returned, &spec, &plan).unwrap();
            accept_inner(&fx.paths, &request, &spec, &plan).unwrap();
            let verify = fx.advance("feature.verify");
            assert_eq!(verify.json()["verify_epoch"], round + 1);
        }
        let mut fix = fx.move_request("feature.impl");
        fix.rework = Some(json!({"approval_id":approval_id,"units":["Task 2"]}));
        assert!(
            advance_inner(&fx.paths, &fix, &spec, &plan)
                .unwrap_err()
                .contains("retry limit")
        );
        let compound = fx.move_request("feature.compound");
        assert!(
            advance_inner(&fx.paths, &compound, &spec, &plan)
                .unwrap_err()
                .contains("compound")
        );
        let plan = fx.advance("feature.plan");
        assert!(plan.json()["approval_id"].is_null());
        let aborted = advance(&fx.paths, &fx.move_request("idle")).unwrap();
        assert_eq!(aborted.json()["terminal"], true);
        assert!(release(&fx.paths, None, Some(&aborted.run_id), false).is_err());
        assert_eq!(
            release(&fx.paths, None, Some(&aborted.run_id), true).unwrap()["status"],
            "released"
        );
        assert_eq!(
            release(&fx.paths, None, Some(&aborted.run_id), true).unwrap()["run_id"],
            aborted.run_id
        );
    }

    #[test]
    fn task_to_pr_guided_dispatch_rejects_stale_results() {
        let fx = Fixture::new();
        fx.to_impl();
        let (mut returned, request) = fx.prepare_unit("Task 1", "one.txt", "ok");
        assert_eq!(fx.dispatch("Task 1")["status"], "pending");
        let state = active(&fx.paths).unwrap().unwrap();
        assert_eq!(
            state.project(None)["progress"]["units"][0]["status"],
            "pending"
        );
        assert_eq!(
            state.project(None)["progress"]["units"][1]["status"],
            "approved"
        );
        assert!(
            dispatch_inner(
                &fx.paths,
                &state.run_id,
                state.revision,
                "Task 2",
                None,
                &spec,
                &plan
            )
            .unwrap_err()
            .contains("active attempt")
        );
        assert!(
            accept_inner(&fx.paths, &request, &spec, &plan)
                .unwrap_err()
                .contains("missing")
        );
        for key in [
            "run_id",
            "revision",
            "unit",
            "checkout",
            "root",
            "allowed_paths",
            "checks",
            "candidate_digest",
            "head",
        ] {
            let mut wrong = returned.clone();
            wrong[key] = json!("changed");
            assert!(
                worker_result_inner(&fx.paths, &wrong, &spec, &plan).is_err(),
                "{key}"
            );
        }
        fs::write(fx.paths.root().join("two.txt"), "wrong scope").unwrap();
        observe_return(&fx.paths, &mut returned);
        assert!(
            worker_result_inner(&fx.paths, &returned, &spec, &plan)
                .unwrap_err()
                .contains("outside its unit")
        );
        fs::remove_file(fx.paths.root().join("two.txt")).unwrap();
        observe_return(&fx.paths, &mut returned);
        worker_result_inner(&fx.paths, &returned, &spec, &plan).unwrap();
        let resumed = fx.dispatch("Task 1");
        assert_eq!(resumed["status"], "ready");
        assert_eq!(resumed["packet"]["attempt_id"], request.attempt_id);
        assert_eq!(resumed["packet"]["mode"], "subagent");
        assert_eq!(resumed["packet"]["allowed_paths"], json!(["one.txt"]));
        assert!(
            resumed["packet"]["orders"]
                .as_str()
                .unwrap()
                .contains("guided advance")
        );
        fs::write(fx.paths.root().join("one.txt"), "changed after return").unwrap();
        assert!(
            accept_inner(&fx.paths, &request, &spec, &plan)
                .unwrap_err()
                .contains("candidate")
        );
    }

    #[test]
    fn task_to_pr_unit_completion_is_current_and_resumable() {
        let fx = Fixture::new();
        fx.to_impl();
        let (result, request) = fx.prepare_unit("Task 1", "one.txt", "ok");
        worker_result_inner(&fx.paths, &result, &spec, &plan).unwrap();
        let accepted = accept_inner(&fx.paths, &request, &spec, &plan).unwrap();
        let repeated = accept_inner(&fx.paths, &request, &spec, &plan).unwrap();
        assert_eq!(accepted.receipt, repeated.receipt);
        assert_eq!(
            active(&fx.paths).unwrap().unwrap().revision,
            request.expected_revision + 1
        );
        git(fx.paths.root(), &["add", "one.txt"]).unwrap();
        commit_all(fx.paths.root());
        assert!(
            accept_inner(&fx.paths, &request, &spec, &plan)
                .unwrap_err()
                .contains("obsolete")
        );
        let second = fx.accept("Task 2", "two.txt");
        assert_ne!(
            second.receipt["candidate"]["head"],
            accepted.receipt["candidate"]["head"]
        );
        let verify = fx.advance("feature.verify");
        assert_eq!(verify.json()["accepted"].as_object().unwrap().len(), 2);
        assert_eq!(verify.json()["verify_epoch"], 1);
    }

    #[test]
    fn task_to_pr_guided_verify_and_rework_refuse_out_of_scope_edits() {
        for target in ["feature.verify", "feature.impl"] {
            let fx = Fixture::new();
            fx.to_impl();
            fx.accept("Task 1", "one.txt");
            fx.accept("Task 2", "two.txt");
            if target == "feature.impl" {
                fx.advance("feature.verify");
            }
            fs::write(fx.paths.root().join("unapproved.txt"), "unapproved").unwrap();
            let mut request = fx.move_request(target);
            if target == "feature.impl" {
                let verify = active(&fx.paths).unwrap().unwrap();
                request.rework = Some(json!({
                    "approval_id":verify.document["approval"]["id"],"units":["Task 2"],
                }));
            }
            let error = advance_inner(&fx.paths, &request, &spec, &plan).unwrap_err();
            assert!(error.contains("approved plan scope"), "{target}: {error}");
            let revoked = active(&fx.paths).unwrap().unwrap();
            assert_eq!(revoked.revision, request.expected_revision + 1);
            assert!(revoked.document["approval"].is_null());
            assert!(revoked.document["verify_candidate"].is_null());
        }
    }

    #[test]
    fn task_to_pr_guided_scope_detects_committed_edit_masked_by_staged_restore() {
        let fx = Fixture::new();
        fx.to_impl();
        let (mut returned, _) = fx.prepare_unit("Task 1", "one.txt", "ok");
        let root = fx.paths.root();
        fs::write(root.join("unapproved.txt"), "committed outside scope").unwrap();
        git(root, &["add", "unapproved.txt"]).unwrap();
        commit_all(root);
        git(root, &["rm", "unapproved.txt"]).unwrap();
        observe_return(&fx.paths, &mut returned);
        let error = worker_result_inner(&fx.paths, &returned, &spec, &plan).unwrap_err();
        assert!(error.contains("approved plan scope"), "{error}");
    }

    #[test]
    fn task_to_pr_guided_scope_preserves_tracked_deletions_under_generated_paths() {
        for output_dir in ["target", ".vibe/run/flow"] {
            for deletion in ["none", "worktree", "staged", "committed"] {
                let mut fx = Fixture::new();
                let root = fx.paths.root();
                let fixture = format!("{output_dir}/tracked-fixture.txt");
                fs::create_dir_all(root.join(output_dir)).unwrap();
                fs::write(root.join(&fixture), "tracked from the base").unwrap();
                git(root, &["add", "-f", &fixture]).unwrap();
                commit_all(root);
                fx.request.context["base_commit"] =
                    json!(git(root, &["rev-parse", "HEAD"]).unwrap());
                fx.to_impl();
                let (mut returned, _) = fx.prepare_unit("Task 1", "one.txt", "ok");
                fs::write(
                    root.join(output_dir).join("generated-output"),
                    "untracked build output",
                )
                .unwrap();
                match deletion {
                    "worktree" => fs::remove_file(root.join(&fixture)).unwrap(),
                    "staged" | "committed" => {
                        git(root, &["rm", &fixture]).unwrap();
                        if deletion == "committed" {
                            commit_all(root);
                        }
                    }
                    _ => {}
                }
                observe_return(&fx.paths, &mut returned);
                let result = worker_result_inner(&fx.paths, &returned, &spec, &plan);
                if deletion == "none" {
                    assert_eq!(result.unwrap()["status"], "ready");
                } else {
                    let error = result.unwrap_err();
                    assert!(
                        error.contains("approved plan scope") && error.contains(&fixture),
                        "{deletion}: {error}"
                    );
                    assert!(active(&fx.paths).unwrap().unwrap().document["approval"].is_null());
                }
            }
        }
    }

    #[test]
    fn task_to_pr_guided_recovery_must_keep_existing_claim_marker() {
        let fx = Fixture::new();
        let state = fx.bind();
        let primary = primary(&fx.paths).unwrap().unwrap();
        let log_before = fs::read(fx.paths.ledger_path()).unwrap();
        let mut doc = state.document;
        doc["terminal"] = json!(true);
        let new_cursor = cursor::body("idle", "idle", &Value::Null).unwrap();
        doc["cursor_fingerprint"] =
            json!(fingerprint_for(&fx.paths, "primary", &new_cursor).unwrap());
        let changes = vec![
            Change::new(&fx.paths, "state.json", Some(new_cursor)).unwrap(),
            Change::new(&fx.paths, BINDING, Some(encoded(&doc).unwrap())).unwrap(),
        ];
        let journal =
            plan_move(&fx.paths, &doc, "abort", "feature.design", "idle", changes).unwrap();
        write_atomic(&path(&fx.paths, JOURNAL), &encoded(&journal).unwrap()).unwrap();
        fs::remove_file(path(&fx.paths, MARKER)).unwrap();
        let error = recover(&fx.paths, None, Some(&state.run_id)).unwrap_err();
        assert!(error.contains("missing guided claim marker"), "{error}");
        assert_eq!(self::primary(&fx.paths).unwrap().unwrap(), primary);
        assert!(path(&fx.paths, JOURNAL).is_file());
        assert_eq!(fs::read(fx.paths.ledger_path()).unwrap(), log_before);
    }

    #[test]
    fn task_to_pr_guided_recovery_preflights_every_ledger_position() {
        for failure in ["after-equals-before", "different-event"] {
            let fx = Fixture::new();
            let state = fx.bind();
            let prior_cursor = primary(&fx.paths).unwrap().unwrap();
            let log_before = fs::read(fx.paths.ledger_path()).unwrap();
            let mut doc = state.document;
            doc["terminal"] = json!(true);
            let new_cursor = cursor::body("idle", "idle", &Value::Null).unwrap();
            doc["cursor_fingerprint"] =
                json!(fingerprint_for(&fx.paths, "primary", &new_cursor).unwrap());
            let moves = vec![
                Change::new(&fx.paths, "state.json", Some(new_cursor)).unwrap(),
                Change::new(&fx.paths, BINDING, Some(encoded(&doc).unwrap())).unwrap(),
            ];
            let mut journal =
                plan_move(&fx.paths, &doc, "abort", "feature.design", "idle", moves).unwrap();
            if failure == "after-equals-before" {
                journal["ledger"]["after"] = journal["ledger"]["before"].clone();
            } else {
                journal["ledger"]["event"]["ts"] = json!("2080-01-03T00:00:00Z");
            }
            write_atomic(&path(&fx.paths, JOURNAL), &encoded(&journal).unwrap()).unwrap();
            let outcome = recover(&fx.paths, None, Some(&state.run_id));
            assert!(outcome.is_err(), "{failure}: unexpectedly recovered");
            assert_eq!(
                primary(&fx.paths).unwrap().unwrap(),
                prior_cursor,
                "{failure}"
            );
            assert!(path(&fx.paths, JOURNAL).is_file(), "{failure}");
            assert_eq!(
                fs::read(fx.paths.ledger_path()).unwrap(),
                log_before,
                "{failure}"
            );
        }
    }

    #[test]
    fn task_to_pr_guided_packet_uses_the_revision_it_reserves() {
        let fx = Fixture::new();
        fx.to_impl();
        let reply = fx.dispatch("Task 1");
        let current = crate::orders::run(&fx.paths, None);
        assert_eq!(current.code, 0);
        assert_eq!(reply["packet"]["orders"], current.stdout.trim_end());
    }

    #[test]
    fn task_to_pr_unit_completion_observes_failed_check_on_exact_candidate() {
        let fx = Fixture::new();
        fx.to_impl();
        let (mut result, mut request) = fx.prepare_unit("Task 1", "one.txt", "");
        let previous = request.clone();
        let retry = |attempt: &str, revision| {
            dispatch_inner(
                &fx.paths,
                &request.run_id,
                revision,
                "Task 1",
                Some(attempt),
                &spec,
                &plan,
            )
        };
        assert!(
            retry(&request.attempt_id, request.expected_revision)
                .unwrap_err()
                .contains("returned attempt")
        );
        worker_result_inner(&fx.paths, &result, &spec, &plan).unwrap();
        assert!(
            accept_inner(&fx.paths, &request, &spec, &plan)
                .unwrap_err()
                .contains("failed")
        );
        assert_eq!(
            active(&fx.paths).unwrap().unwrap().json()["accepted"],
            json!({})
        );
        fs::write(fx.paths.root().join("one.txt"), "corrected").unwrap();
        let replacement = retry(&request.attempt_id, request.expected_revision).unwrap();
        let packet = &replacement["packet"];
        assert_eq!(packet["supersedes"], previous.attempt_id);
        assert!(accept_inner(&fx.paths, &previous, &spec, &plan).is_err());
        assert!(worker_result_inner(&fx.paths, &result, &spec, &plan).is_err());
        request.attempt_id = text(packet, "attempt_id").unwrap().into();
        request.expected_revision = number(packet, "revision").unwrap();
        result["attempt_id"] = packet["attempt_id"].clone();
        result["revision"] = packet["revision"].clone();
        observe_return(&fx.paths, &mut result);
        worker_result_inner(&fx.paths, &result, &spec, &plan).unwrap();
        let accepted = accept_inner(&fx.paths, &request, &spec, &plan).unwrap();
        assert_eq!(accepted.receipt["attempt_id"], request.attempt_id);
        assert!(
            accept_inner(&fx.paths, &previous, &spec, &plan)
                .unwrap_err()
                .contains("obsolete")
        );
    }
}
