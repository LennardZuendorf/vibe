//! The `spec_feature` op set over the typed API: `status`, `task`, `read` and
//! `write` today, the other ops as their tasks land, plus the `spec_plan` view
//! and `spec_tick`. Every op resolves one feature name through
//! `query::feature_data` (`Lookup` refusals and miss), so the CLI, MCP and
//! typed callers cannot disagree on routing.
use std::borrow::Cow;
use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::documents::{self, Files};
use crate::query::{self, FALLBACK_DOCS, Row};
use crate::root::FeatureLayer;
use crate::tasks::{Form, Step, TaskSteps, TickError, loose_boxes, task_steps, tasks, tick};
use crate::text::is_date;
use crate::{ContextSelector, SpecApi, SpecContext, SpecError, SpecResponse, StorageMode};

/// One committed change to a feature's bound artifacts.
///
/// A `task` op reports `id: Some(task id)` with `from`/`to` the task's status
/// before and after (`todo` | `in-progress` | `done`). A `write` op reports
/// `id: None` with `from`/`to` the feature digest before and after. `digest`
/// is always the feature digest after the change, as `status` reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeEvent {
    pub feature: String,
    pub id: Option<String>,
    pub from: String,
    pub to: String,
    pub digest: String,
}

/// Receives one [`ChangeEvent`] per committed `task`, tick or `write`, never for a
/// refusal, a tick that changes nothing, a strategy write or a close. `emit` runs after the transaction
/// has committed and its lock is released; it must not block for long.
pub trait ChangeSink: Send + Sync {
    fn emit(&self, event: &ChangeEvent);
}

/// The sink a `SpecApi` carries; `Debug` is opaque because sinks need not be.
#[derive(Clone)]
pub(crate) struct SinkHandle(pub(crate) std::sync::Arc<dyn ChangeSink>);
impl std::fmt::Debug for SinkHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ChangeSink")
    }
}

/// One `spec_feature` operation.
#[derive(Clone, Debug)]
pub enum FeatureOp {
    /// No name: list features. A name: that feature with its task rows.
    Status {
        feature: Option<String>,
    },
    Read {
        feature: String,
        path: String,
    },
    Write {
        feature: String,
        path: String,
        content: String,
        expected_revision: String,
    },
    Task {
        feature: String,
        id: String,
        step: Option<usize>,
        done: bool,
        expected_revision: String,
    },
    Check {
        feature: String,
    },
    Close {
        feature: String,
        confirm: bool,
        expected_revision: String,
    },
}

#[derive(Clone, Debug)]
pub struct FeatureOpRequest {
    pub selector: ContextSelector,
    pub op: FeatureOp,
}

/// One `spec_strategy` operation: the root spec (`spec/...`), never a feature artifact.
#[derive(Clone, Debug)]
pub enum StrategyOp {
    Read {
        path: String,
    },
    Write {
        path: String,
        content: String,
        expected_revision: String,
    },
    Check {
        strict: bool,
    },
}

#[derive(Clone, Debug)]
pub struct StrategyOpRequest {
    pub selector: ContextSelector,
    pub op: StrategyOp,
}

/// The plan view: one feature's tasks and steps, or every feature's counts.
#[derive(Clone, Debug)]
pub struct PlanStepsRequest {
    pub selector: ContextSelector,
    pub feature: Option<String>,
}

/// Set one box, named by its number and its text.
#[derive(Clone, Debug)]
pub struct TickRequest {
    pub selector: ContextSelector,
    pub feature: String,
    pub task: String,
    /// 1-based over the task's boxes.
    pub step: usize,
    /// The box's text, or at least its first 12 characters.
    pub step_text: String,
    pub done: bool,
}

/// A shorter start of a step's text could name too many steps.
const STEP_TEXT_MIN: usize = 12;

const TABLE_NOTE: &str = "This plan keeps its status in a table. Edit the status cell in the file.";
const NO_HEADINGS_NOTE: &str = "This plan has checkboxes but no `### Task <n>: title` headings, so its steps cannot be ticked here.";

/// The arguments of one `task` op.
struct TaskCall {
    feature: String,
    id: String,
    step: Option<usize>,
    done: bool,
    expected_revision: String,
}

/// The arguments of one `write` op.
struct WriteCall {
    feature: String,
    path: String,
    content: String,
    expected_revision: String,
}

/// Whether a logical plan path lies in the superpowers layer.
fn is_superpowers(path: &str) -> bool {
    path.starts_with("superpowers/")
}

/// How a plan keeps its tasks.
enum PlanForm {
    /// Task or unit headings with checkboxes under them.
    Headings(Form),
    /// The `| Unit | Status |` table of a fallback plan.
    Table(Vec<Row>),
}

fn plan_form(superpowers: bool, text: &[u8]) -> PlanForm {
    if superpowers {
        return PlanForm::Headings(Form::Task);
    }
    let rows = query::table_rows(text);
    if rows.is_empty() {
        PlanForm::Headings(Form::Unit)
    } else {
        PlanForm::Table(rows)
    }
}

/// The plan of a feature whose boxes can be ticked.
struct BoundPlan {
    path: String,
    form: Form,
    source: Vec<(String, String)>,
}

/// One resolved feature: its status entry and its task rows.
struct Resolved {
    entry: Value,
    rows: Vec<Value>,
    layer: Value,
    docs: Value,
}

impl SpecApi {
    pub(crate) fn feature_op(&self, request: FeatureOpRequest) -> Result<SpecResponse, SpecError> {
        match request.op {
            FeatureOp::Status { feature } => self.feature_status(&request.selector, feature),
            FeatureOp::Task {
                feature,
                id,
                step,
                done,
                expected_revision,
            } => self.feature_task(
                &request.selector,
                &TaskCall {
                    feature,
                    id,
                    step,
                    done,
                    expected_revision,
                },
            ),
            FeatureOp::Read { feature, path } => {
                self.feature_read(&request.selector, &feature, &path)
            }
            FeatureOp::Write {
                feature,
                path,
                content,
                expected_revision,
            } => self.feature_write(
                &request.selector,
                &WriteCall {
                    feature,
                    path,
                    content,
                    expected_revision,
                },
            ),
            FeatureOp::Check { feature } => self.feature_check(&request.selector, &feature),
            FeatureOp::Close {
                feature,
                confirm,
                expected_revision,
            } => self.feature_close(&request.selector, &feature, confirm, expected_revision),
        }
    }

    pub(crate) fn strategy_op(
        &self,
        request: StrategyOpRequest,
    ) -> Result<SpecResponse, SpecError> {
        match request.op {
            StrategyOp::Read { path } => self.strategy_read(&request.selector, &path),
            StrategyOp::Write {
                path,
                content,
                expected_revision,
            } => self.strategy_write(
                &request.selector,
                &WriteCall {
                    feature: String::new(),
                    path,
                    content,
                    expected_revision,
                },
            ),
            StrategyOp::Check { strict } => self.strategy_check(&request.selector, strict),
        }
    }

    /// Read one root-spec document with its per-file revision.
    fn strategy_read(
        &self,
        selector: &ContextSelector,
        path: &str,
    ) -> Result<SpecResponse, SpecError> {
        ensure_strategy(path)?;
        self.read_domain(selector, |context, files| {
            documents::path(context, path)?;
            let bytes = files
                .get(path)
                .ok_or_else(|| SpecError::new("document_not_found", "document does not exist"))?;
            let content = std::str::from_utf8(bytes).map_err(|_| {
                SpecError::new("invalid_document", "document is not UTF-8 Markdown")
            })?;
            let mut data = header(context);
            if let Some(out) = data.as_object_mut() {
                out.insert("path".into(), json!(path));
                out.insert("content".into(), json!(content));
                out.insert(
                    "revision".into(),
                    json!(vibe_core::markers::hash_bytes(bytes)),
                );
            }
            Ok(data)
        })
    }

    /// Replace (or create) one root-spec document. The caller's per-file
    /// revision is compared with the file's hash under the transaction lock
    /// (a missing file has the hash of the empty file). A refusal leaves every
    /// byte of the one resolved store untouched.
    fn strategy_write(
        &self,
        selector: &ContextSelector,
        call: &WriteCall,
    ) -> Result<SpecResponse, SpecError> {
        ensure_strategy(&call.path)?;
        self.guarded_write(selector, call, |_, _| Ok(None))
    }

    /// `validate` (spec only) and `drift` over the one resolved store.
    fn strategy_check(
        &self,
        selector: &ContextSelector,
        strict: bool,
    ) -> Result<SpecResponse, SpecError> {
        self.read_domain(selector, |context, _| {
            let validation = crate::validate::context_result(
                &self.runtime,
                context,
                crate::ValidationScope::SpecOnly,
                strict,
            )?
            .value();
            let drift = crate::drift::data(
                &crate::api::Execution::new(&self.runtime),
                context,
                &crate::DriftRequest {
                    selector: selector.clone(),
                    scope: crate::ValidationScope::SpecOnly,
                    pre_merge: false,
                },
            )?;
            let mut data = header(context);
            if let Some(out) = data.as_object_mut() {
                out.insert("validation".into(), validation);
                out.insert("drift".into(), drift);
            }
            Ok(data)
        })
    }

    /// Look the feature up (miss, ambiguity and openspec refusals), then run the
    /// strategy-level `drift` and `trace` checks over the one resolved store.
    /// Drift reports the whole root spec: its findings carry no feature field to
    /// filter by. Trace needs the code checkout and is `null`, not an error,
    /// without one.
    fn feature_check(
        &self,
        selector: &ContextSelector,
        feature: &str,
    ) -> Result<SpecResponse, SpecError> {
        self.read_domain(selector, |context, files| {
            let layer = self.feature_layer(context, selector)?;
            let project = self.project_dir(context, selector)?;
            locate(files, feature, layer, project.as_deref())?;
            let scope = if context.code_available {
                crate::ValidationScope::WithCode
            } else {
                crate::ValidationScope::SpecOnly
            };
            let drift = crate::drift::data(
                &crate::api::Execution::new(&self.runtime),
                context,
                &crate::DriftRequest {
                    selector: selector.clone(),
                    scope,
                    pre_merge: false,
                },
            )?;
            // No `<f>/<n>` units (the default superpowers layer has none) is a
            // trace with nothing to trace, not a failed check; any other error propagates.
            let mut note = None;
            let trace = if context.code_available {
                match crate::trace::data(&self.runtime, context, None) {
                    Ok(trace) => trace,
                    Err(e) if e.code == "no_units" => {
                        note = Some("no_units");
                        Value::Null
                    }
                    Err(e) => return Err(e),
                }
            } else {
                Value::Null
            };
            let mut data = header(context);
            if let Some(out) = data.as_object_mut() {
                out.insert("feature".into(), json!(feature));
                let mut strategy = json!({"drift": drift, "trace": trace});
                if let Some(note) = note {
                    strategy["trace_note"] = json!(note);
                }
                out.insert("strategy".into(), strategy);
            }
            Ok(data)
        })
    }

    /// Close a feature once: `promote <f> --done` through the managed promote
    /// path, which requires a changed durable spec and a valid spec, then
    /// removes every bound artifact in one transaction. `confirm` is checked
    /// before any read; the shared lookup refusals follow, so a second close
    /// finds nothing (`feature_not_found`) and writes nothing. The revision is
    /// the context token, exactly as `spec_promote` takes it.
    fn feature_close(
        &self,
        selector: &ContextSelector,
        feature: &str,
        confirm: bool,
        expected_revision: String,
    ) -> Result<SpecResponse, SpecError> {
        if !confirm {
            return Err(SpecError::new(
                "confirm_required",
                "closing a feature removes its artifacts; pass confirm to proceed",
            ));
        }
        self.read_domain(selector, |context, files| {
            let layer = self.feature_layer(context, selector)?;
            let project = self.project_dir(context, selector)?;
            locate(files, feature, layer, project.as_deref())?;
            Ok(Value::Null)
        })?;
        let promoted = crate::promote::managed(
            self,
            crate::PromoteRequest {
                selector: selector.clone(),
                feature: feature.to_owned(),
                expected_revision,
                dry_run: false,
                done: true,
                target: None,
                base: None,
            },
        )?;
        let context = promoted
            .context
            .ok_or_else(|| SpecError::new("invalid_context", "close result has no context"))?;
        let mut data = header(&context);
        if let Some(out) = data.as_object_mut() {
            out.insert("feature".into(), json!(feature));
            out.insert("removed".into(), promoted.data["deleted"].clone());
        }
        Ok(SpecResponse {
            context: Some(context),
            data,
        })
    }

    fn feature_status(
        &self,
        selector: &ContextSelector,
        feature: Option<String>,
    ) -> Result<SpecResponse, SpecError> {
        self.read_domain(selector, |context, files| {
            let layer = self.feature_layer(context, selector)?;
            let project = self.project_dir(context, selector)?;
            let mut data = header(context);
            match feature.as_deref() {
                Some(name) => {
                    let found = resolve(files, name, layer, project.as_deref())?;
                    // The old `spec_feature` answer `{v, feature, layer, docs}` stays a
                    // subset of this one, so a caller that reads it keeps working.
                    data["feature"] = json!(name);
                    data["layer"] = found.layer;
                    data["docs"] = found.docs;
                    data["features"] = json!([found.entry]);
                    data["rows"] = Value::Array(found.rows);
                }
                None => {
                    let listed = entries(files, layer, project.as_deref());
                    data["features"] = Value::Array(listed.into_iter().map(|(e, ..)| e).collect());
                }
            }
            Ok(data)
        })
    }

    /// The plan of one feature step by step, or without a name the counts of
    /// every feature `status` lists that has a plan or cannot be read.
    pub(crate) fn plan_steps(&self, request: &PlanStepsRequest) -> Result<SpecResponse, SpecError> {
        self.read_domain(&request.selector, |context, files| {
            let layer = self.feature_layer(context, &request.selector)?;
            let project = self.project_dir(context, &request.selector)?;
            match request.feature.as_deref() {
                Some(name) => plan_view(context, files, name, layer, project.as_deref()),
                None => {
                    let features: Vec<Value> = entries(files, layer, project.as_deref())
                        .into_iter()
                        .filter_map(|(entry, rows, planned)| {
                            planned.then(|| summary((entry, rows)))
                        })
                        .collect();
                    Ok(json!({"v": 1, "features": features}))
                }
            }
        })
    }

    /// Read one bound artifact of a feature with its per-file revision.
    fn feature_read(
        &self,
        selector: &ContextSelector,
        feature: &str,
        path: &str,
    ) -> Result<SpecResponse, SpecError> {
        self.read_domain(selector, |context, files| {
            let layer = self.feature_layer(context, selector)?;
            let project = self.project_dir(context, selector)?;
            let located = locate(files, feature, layer, project.as_deref())?;
            ensure_source(&located, feature, path)?;
            let bytes = files.get(path).map_or(&[][..], Vec::as_slice);
            let content = std::str::from_utf8(bytes).map_err(|_| {
                SpecError::new("invalid_document", "document is not UTF-8 Markdown")
            })?;
            let mut data = header(context);
            if let Some(out) = data.as_object_mut() {
                out.insert("feature".into(), json!(feature));
                out.insert("path".into(), json!(path));
                out.insert("content".into(), json!(content));
                out.insert(
                    "revision".into(),
                    json!(vibe_core::markers::hash_bytes(bytes)),
                );
            }
            Ok(data)
        })
    }

    /// Replace one bound artifact. The name is looked up (miss, ambiguity and
    /// openspec refusals), the path checked against the feature's bound files
    /// and the caller's per-file revision compared with the file's hash, all
    /// under the transaction lock and before any byte is planned: a hand edit
    /// since `read` is `revision_changed` and the file is never touched. Only
    /// existing files write, so a write never creates an artifact; creation
    /// stays with the backend's writer. Size and UTF-8 limits are the document
    /// layer's own, applied to the planned change.
    fn feature_write(
        &self,
        selector: &ContextSelector,
        call: &WriteCall,
    ) -> Result<SpecResponse, SpecError> {
        self.guarded_write(selector, call, |context, files| {
            let layer = self.feature_layer(context, selector)?;
            let project = self.project_dir(context, selector)?;
            let located = locate(files, &call.feature, layer, project.as_deref())?;
            ensure_source(&located, &call.feature, &call.path)
                .map_err(|e| bound_elsewhere(e, files, call))?;
            Ok(Some(located.source))
        })
    }

    /// One whole-file replace under the transaction lock. `check` runs on the
    /// locked snapshot before any byte is planned; then the caller's per-file
    /// revision must equal the file's hash (`revision_changed` otherwise).
    fn guarded_write(
        &self,
        selector: &ContextSelector,
        call: &WriteCall,
        check: impl FnOnce(&SpecContext, &Files) -> Result<Option<Vec<(String, String)>>, SpecError>,
    ) -> Result<SpecResponse, SpecError> {
        let mut written = None;
        let mut event = None;
        let response = crate::transaction::apply_checked_planned(self, selector, |context| {
            let files = documents::collect(context)?;
            let bound = check(context, &files)?;
            collision(&files, &call.path)?;
            let current = files.get(&call.path).map_or(&[][..], Vec::as_slice);
            if vibe_core::markers::hash_bytes(current) != call.expected_revision {
                return Err(SpecError::new(
                    "revision_changed",
                    format!(
                        "{} changed since it was read; read a fresh revision before retrying",
                        call.path
                    ),
                ));
            }
            let content = call.content.clone().into_bytes();
            let revision = vibe_core::markers::hash_bytes(&content);
            let mut fields = json!({
                "path": call.path,
                "revision": revision,
            });
            if !call.feature.is_empty() {
                fields["feature"] = json!(call.feature);
            }
            written = Some(fields);
            event = bound.map(|source| {
                let from = digest(&source);
                let to = digest(&with_revision(source, &call.path, &revision));
                ChangeEvent {
                    feature: call.feature.clone(),
                    id: None,
                    from,
                    digest: to.clone(),
                    to,
                }
            });
            Ok((
                vec![documents::Change {
                    path: call.path.clone(),
                    content: Some(content),
                }],
                crate::transaction::PlannedResponse::Receipt,
            ))
        })?;
        let context = response
            .context
            .ok_or_else(|| SpecError::new("invalid_context", "write result has no context"))?;
        self.emit(event);
        let mut data = header(&context);
        if let (Some(out), Some(Value::Object(fields))) = (data.as_object_mut(), written) {
            out.extend(fields);
        }
        Ok(SpecResponse {
            context: Some(context),
            data,
        })
    }

    /// Hand a committed change to the sink, if both exist. Called only after
    /// the transaction returned, so the lock is released and the write is durable.
    fn emit(&self, event: Option<ChangeEvent>) {
        if let (Some(sink), Some(event)) = (&self.sink, event) {
            sink.0.emit(&event);
        }
    }

    /// Flip one box of one task of the bound plan. The plan is looked up,
    /// checked against the caller's per-file revision and ticked under the
    /// transaction lock, so a hand edit between `status` and `task` is
    /// refused (`revision_changed`, the document layer's stale code) and the
    /// file is never touched.
    fn feature_task(
        &self,
        selector: &ContextSelector,
        call: &TaskCall,
    ) -> Result<SpecResponse, SpecError> {
        let mut done_fields = None;
        let mut event = None;
        let response = crate::transaction::apply_checked_planned(self, selector, |context| {
            let files = documents::collect(context)?;
            let BoundPlan { path, form, source } =
                self.bound_plan(context, selector, &files, &call.feature)?;
            let text = files.get(&path).map_or(&[][..], Vec::as_slice);
            if vibe_core::markers::hash_bytes(text) != call.expected_revision {
                return Err(SpecError::new(
                    "revision_changed",
                    format!(
                        "{path} changed since it was read; read a fresh revision before retrying"
                    ),
                ));
            }
            let from = tasks(text, form, &call.feature)
                .into_iter()
                .find(|t| t.id == call.id)
                .map_or("todo", |t| t.status);
            let new =
                tick(text, form, &call.feature, &call.id, call.step, call.done).map_err(|e| {
                    let ids = tasks(text, form, &call.feature).into_iter().map(|t| t.id);
                    tick_error(&e, &call.target(), &ids.collect::<Vec<_>>())
                })?;
            let status = tasks(&new, form, &call.feature)
                .into_iter()
                .find(|t| t.id == call.id)
                .map_or("todo", |t| t.status);
            let revision = vibe_core::markers::hash_bytes(&new);
            let source = with_revision(source, &path, &revision);
            event = Some(ChangeEvent {
                feature: call.feature.clone(),
                id: Some(call.id.clone()),
                from: from.to_owned(),
                to: status.to_owned(),
                digest: digest(&source),
            });
            done_fields = Some(json!({
                "feature": call.feature,
                "id": call.id,
                "step": call.step,
                "status": status,
                "revision": revision,
                "digest": digest(&source),
            }));
            Ok((
                vec![documents::Change {
                    path,
                    content: Some(new),
                }],
                crate::transaction::PlannedResponse::Receipt,
            ))
        })?;
        let context = response
            .context
            .ok_or_else(|| SpecError::new("invalid_context", "task result has no context"))?;
        self.emit(event);
        let mut data = header(&context);
        if let (Some(out), Some(Value::Object(fields))) = (data.as_object_mut(), done_fields) {
            out.extend(fields);
        }
        Ok(SpecResponse {
            context: Some(context),
            data,
        })
    }

    /// Look `feature` up and return the plan `task` and `spec_tick` write.
    fn bound_plan(
        &self,
        context: &SpecContext,
        selector: &ContextSelector,
        files: &Files,
        feature: &str,
    ) -> Result<BoundPlan, SpecError> {
        let layer = self.feature_layer(context, selector)?;
        let project = self.project_dir(context, selector)?;
        let located = locate(files, feature, layer, project.as_deref())?;
        let path = located.plan.ok_or_else(|| {
            SpecError::new(
                "task_not_found",
                format!("{feature} has no plan to hold tasks"),
            )
        })?;
        let text = files.get(&path).map_or(&[][..], Vec::as_slice);
        let PlanForm::Headings(form) = plan_form(is_superpowers(&path), text) else {
            return Err(SpecError::new(
                "task_form_unsupported",
                format!(
                    "{path} tracks units in a | Unit | Status | table; edit the status cell with write"
                ),
            ));
        };
        Ok(BoundPlan {
            path,
            form,
            source: located.source,
        })
    }

    /// Set one box whose number and text both still match the plan. Both are
    /// checked under the transaction lock, so no revision is needed and a
    /// tick elsewhere in the file never refuses this one. A box already in
    /// the asked state writes nothing.
    pub(crate) fn tick_op(&self, request: &TickRequest) -> Result<SpecResponse, SpecError> {
        let mut result = Value::Null;
        let mut event = None;
        let response =
            crate::transaction::apply_checked_planned(self, &request.selector, |context| {
                let files = documents::collect(context)?;
                let BoundPlan { path, form, source } =
                    self.bound_plan(context, &request.selector, &files, &request.feature)?;
                let text = files.get(&path).map_or(&[][..], Vec::as_slice);
                let before = task_steps(text, form, &request.feature);
                let (task, step) = named_step(&before, request)?;
                check_step_text(task, step, &request.step_text)?;
                let changed = step.done != request.done;
                let (after, changes, new_digest) = if changed {
                    let new = tick(
                        text,
                        form,
                        &request.feature,
                        &request.task,
                        Some(request.step),
                        request.done,
                    )
                    .map_err(|e| tick_error(&e, &request.target(), &[]))?;
                    let source =
                        with_revision(source, &path, &vibe_core::markers::hash_bytes(&new));
                    (
                        task_steps(&new, form, &request.feature),
                        vec![documents::Change {
                            path,
                            content: Some(new),
                        }],
                        Some(digest(&source)),
                    )
                } else {
                    (before.clone(), Vec::new(), None)
                };
                let status = after
                    .iter()
                    .find(|t| t.info.id == request.task)
                    .map_or("todo", |t| t.info.status);
                event = new_digest.map(|digest| ChangeEvent {
                    feature: request.feature.clone(),
                    id: Some(request.task.clone()),
                    from: task.info.status.to_owned(),
                    to: status.to_owned(),
                    digest,
                });
                result = json!({
                    "v": 1,
                    "feature": request.feature,
                    "task": request.task,
                    "step": request.step,
                    "step_text": step.text,
                    "done": request.done,
                    "changed": changed,
                    "task_status": status,
                    "next": next_step(&after),
                });
                Ok((changes, crate::transaction::PlannedResponse::Receipt))
            })?;
        self.emit(event);
        Ok(SpecResponse {
            context: response.context,
            data: result,
        })
    }
}

/// The one box `task` and `step` name.
fn named_step<'a>(
    tasks: &'a [TaskSteps],
    request: &TickRequest,
) -> Result<(&'a TaskSteps, &'a Step), SpecError> {
    let refuse = |e: TickError| {
        let ids: Vec<String> = tasks.iter().map(|t| t.info.id.clone()).collect();
        tick_error(&e, &request.target(), &ids)
    };
    let mut hits = tasks.iter().filter(|t| t.info.id == request.task);
    let task = hits.next().ok_or_else(|| refuse(TickError::TaskNotFound))?;
    if hits.next().is_some() {
        return Err(refuse(TickError::TaskAmbiguous));
    }
    let step = request
        .step
        .checked_sub(1)
        .and_then(|k| task.steps.get(k))
        .ok_or_else(|| refuse(TickError::StepNotFound))?;
    Ok((task, step))
}

/// `step` must be the step `sent` names: its whole text, or a long enough
/// start of it that no other step of the task shares. `**` and runs of
/// spaces do not count.
fn check_step_text(task: &TaskSteps, step: &Step, sent: &str) -> Result<(), SpecError> {
    let plain = |text: &str| {
        text.replace("**", "")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let want = plain(sent);
    let actual = plain(&step.text);
    if actual == want {
        return Ok(());
    }
    let long = want.chars().count() >= STEP_TEXT_MIN;
    // The whole text of another step names that step, even where it also
    // starts this one.
    let whole = task.steps.iter().any(|other| plain(&other.text) == want);
    if whole || !actual.starts_with(&want) {
        let mut others = task.steps.iter().filter(|other| {
            let text = plain(&other.text);
            other.step != step.step && (text == want || (!whole && long && text.starts_with(&want)))
        });
        let found = match (others.next(), others.next()) {
            (Some(other), None) => format!(" That text is step {}.", other.step),
            _ => String::new(),
        };
        return Err(SpecError::new(
            "step_text_mismatch",
            format!(
                "Step {} of `{}` is \"{}\", not \"{sent}\". Nothing was changed.{found}",
                step.step, task.info.id, step.text
            ),
        ));
    }
    if !long {
        return Err(SpecError::new(
            "step_text_too_short",
            format!("Send the whole step text, or at least its first {STEP_TEXT_MIN} characters."),
        ));
    }
    if task
        .steps
        .iter()
        .filter(|other| plain(&other.text).starts_with(&want))
        .count()
        > 1
    {
        return Err(SpecError::new(
            "step_text_ambiguous",
            "More than one step starts with this text. Send the whole step text.",
        ));
    }
    Ok(())
}

/// A strategy path is a logical `spec/...` path outside the feature layer:
/// the superpowers tree and the fallback `spec/features/` folder belong to the
/// feature ops (bound-file checks, `feature_bound_elsewhere`), never to strategy.
fn ensure_strategy(path: &str) -> Result<(), SpecError> {
    // The folder test ignores ASCII case: on a case-insensitive filesystem
    // `spec/Features/...` is the same folder as `spec/features/...`.
    let features = "spec/features/".len();
    let in_features = path
        .as_bytes()
        .get(..features)
        .is_some_and(|head| head.eq_ignore_ascii_case(b"spec/features/"));
    if path.starts_with("spec/") && !in_features {
        return Ok(());
    }
    Err(SpecError::new(
        "path_not_strategy",
        format!(
            "{path} is not a strategy path; strategy paths are logical `spec/...` paths outside `spec/features/`"
        ),
    ))
}

/// A path that is not a collected key but equals one ignoring ASCII case would
/// reach the existing file on a case-insensitive filesystem while its revision
/// lookup misses; refuse it on every filesystem so a stale check never reads
/// "absent" for a live file.
fn collision(files: &Files, path: &str) -> Result<(), SpecError> {
    if files.contains_key(path) {
        return Ok(());
    }
    match files.keys().find(|key| key.eq_ignore_ascii_case(path)) {
        Some(existing) => Err(SpecError::new(
            "path_case_collision",
            format!("{path} differs only in letter case from the existing {existing}"),
        )),
        None => Ok(()),
    }
}

/// `path` must be one of the feature's resolved source files (the files `status`
/// reports and digests), else `path_not_bound`. A bound-looking file outside that
/// set (the other layer, an older dated plan) is refused: acting on it would
/// leave the digest and the change event blind to a real write.
fn ensure_source(located: &Located, feature: &str, path: &str) -> Result<(), SpecError> {
    if located.source.iter().any(|(p, _)| p == path) {
        return Ok(());
    }
    let own: Vec<&str> = located.source.iter().map(|(p, _)| p.as_str()).collect();
    Err(SpecError::new(
        "path_not_bound",
        format!(
            "{path} is not a source file of {feature} (source: {})",
            own.join(" and ")
        ),
    ))
}

/// Sharpen `path_not_bound` when the path is an existing artifact filed under
/// another feature name: there is no rename, so the write names both paths.
fn bound_elsewhere(e: SpecError, files: &Files, call: &WriteCall) -> SpecError {
    if e.code != "path_not_bound" {
        return e;
    }
    let Some(bytes) = files.get(&call.path) else {
        return e;
    };
    let alone = Files::from([(call.path.clone(), bytes.clone())]);
    let Some(other) = crate::transaction::features(&alone).into_iter().next() else {
        return e;
    };
    if other == call.feature {
        return e;
    }
    let own = query::bound_files(files, &call.feature).join(" and ");
    SpecError::new(
        "feature_bound_elsewhere",
        format!(
            "{} is filed under the name `{other}`, not `{}` ({own}); there is no rename, so a write never moves an artifact between names",
            call.path, call.feature
        ),
    )
}

/// The box a tick names, for its refusals.
struct Target<'a> {
    feature: &'a str,
    id: &'a str,
    step: usize,
    done: bool,
}
impl TaskCall {
    fn target(&self) -> Target<'_> {
        Target {
            feature: &self.feature,
            id: &self.id,
            step: self.step.unwrap_or(0),
            done: self.done,
        }
    }
}
impl TickRequest {
    fn target(&self) -> Target<'_> {
        Target {
            feature: &self.feature,
            id: &self.task,
            step: self.step,
            done: self.done,
        }
    }
}

fn tick_error(e: &TickError, target: &Target<'_>, ids: &[String]) -> SpecError {
    let id = target.id;
    match e {
        TickError::TaskNotFound => SpecError::new(
            "task_not_found",
            format!(
                "no task `{id}` in the plan of {}; {}",
                target.feature,
                if ids.is_empty() {
                    "it has no tasks".to_owned()
                } else {
                    format!("its tasks are {}", query::listed(ids))
                }
            ),
        ),
        TickError::TaskAmbiguous => SpecError::new(
            "task_ambiguous",
            format!("`{id}` heads more than one task in the plan; rename one by hand"),
        ),
        TickError::StepRequired => {
            SpecError::new("step_required", format!("`{id}` has boxes; pass `step`"))
        }
        TickError::StepNotFound => SpecError::new(
            "step_not_found",
            format!("`{id}` has no box {}", target.step),
        ),
        TickError::AlreadySet => SpecError::new(
            "already_set",
            format!(
                "box {} of `{id}` is already {}",
                target.step,
                if target.done { "ticked" } else { "unticked" }
            ),
        ),
    }
}

/// `{v, store, anchor, branch}`: where the op landed, on every result.
fn header(context: &SpecContext) -> Value {
    json!({
        "v": 1,
        "store": match context.mode {
            StorageMode::RepoFirst => "repo",
            StorageMode::GlobalFirst => "global",
        },
        "anchor": context.spec_root.to_string_lossy(),
        "branch": context.code_ref,
    })
}

/// Feature names the listing shows: `YYYY-MM-DD-<f>.md` plans under the
/// superpowers tree and `features/<f>/` folders holding a fallback doc.
fn names(files: &Files) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for path in files.keys() {
        if let Some(rest) = path.strip_prefix("superpowers/plans/") {
            let Some(stem) = rest.strip_suffix(".md").filter(|s| !s.contains('/')) else {
                continue;
            };
            let b = stem.as_bytes();
            if b.len() > 11 && is_date(&b[..10]) && b[10] == b'-' && query::valid_name(&stem[11..])
            {
                out.insert(stem[11..].to_owned());
            }
        } else if let Some((name, doc)) = path
            .strip_prefix("spec/features/")
            .and_then(|rest| rest.split_once('/'))
            && query::valid_name(name)
            && FALLBACK_DOCS
                .iter()
                .any(|kind| doc.strip_suffix(".md") == Some(kind))
        {
            out.insert(name.to_owned());
        }
    }
    out
}

/// The status entry and task rows of every listed feature, and whether it may have a plan.
/// One unreadable name must not hide the others: it is listed with its code.
fn entries(
    files: &Files,
    layer: Option<FeatureLayer>,
    project: Option<&std::path::Path>,
) -> Vec<(Value, Vec<Value>, bool)> {
    names(files)
        .into_iter()
        .map(|name| match resolve(files, &name, layer, project) {
            Ok(found) => {
                let planned = found
                    .docs
                    .as_array()
                    .is_some_and(|docs| docs.iter().any(|d| d["kind"] == "plan"));
                (found.entry, found.rows, planned)
            }
            Err(e) => (json!({"feature": name, "error": e.code}), Vec::new(), true),
        })
        .collect()
}

/// A status entry as the plan listing shows it; an unreadable one is unchanged.
/// A table plan can be started with no row done, so the rows are read too.
fn summary((entry, rows): (Value, Vec<Value>)) -> Value {
    if entry.get("error").is_some() {
        return entry;
    }
    let (done, total) = (&entry["done"], &entry["total"]);
    let count = |v: &Value| {
        v.as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0)
    };
    let status = if rows.iter().any(|row| row["status"] == "in-progress") {
        "in-progress"
    } else {
        query::status(count(done), count(total).saturating_sub(count(done)))
    };
    json!({"feature": entry["feature"], "status": status, "done": done, "total": total})
}

fn plan_view(
    context: &SpecContext,
    files: &Files,
    name: &str,
    layer: Option<FeatureLayer>,
    project: Option<&std::path::Path>,
) -> Result<Value, SpecError> {
    let located = locate(files, name, layer, project)?;
    let plan = located
        .plan
        .ok_or_else(|| SpecError::new("plan_not_found", format!("{name} has no plan")))?;
    let text = files.get(&plan).map_or(&[][..], Vec::as_slice);
    let listed = located.docs.as_array().map_or(&[][..], Vec::as_slice);
    let mut shown = Vec::new();
    for doc in listed {
        if let Some(path) = doc["path"].as_str() {
            let absolute = documents::path(context, path)?;
            shown.push(json!({
                "kind": doc["kind"],
                "path": path,
                "absolute_path": absolute.to_string_lossy(),
            }));
        }
    }
    let mut steps = Vec::new();
    let (tasks, done, total, note) = match plan_form(is_superpowers(&plan), text) {
        PlanForm::Table(table) => {
            let rows: Vec<PlanRow> = table.into_iter().map(table_row).collect();
            let done = rows.iter().map(|r| r.done).sum::<usize>();
            let total = rows.iter().map(|r| r.total).sum::<usize>();
            let tasks: Vec<Value> = rows
                .into_iter()
                .map(|r| {
                    json!({"id": r.id, "title": r.title, "status": r.status, "notes": null, "steps": []})
                })
                .collect();
            (tasks, done, total, Some(TABLE_NOTE))
        }
        PlanForm::Headings(form) => {
            steps = task_steps(text, form, name);
            let note = (steps.is_empty() && loose_boxes(text) > 0).then_some(NO_HEADINGS_NOTE);
            let done = steps.iter().map(|t| t.info.done).sum();
            let total = steps.iter().map(|t| t.info.total).sum();
            (steps.iter().map(task_value).collect(), done, total, note)
        }
    };
    Ok(json!({
        "v": 1,
        "feature": name,
        "files": shown,
        "done": done,
        "total": total,
        "tasks": tasks,
        "next": next_step(&steps),
        "note": note,
    }))
}

fn task_value(task: &TaskSteps) -> Value {
    json!({
        "id": task.info.id,
        "title": task.info.title,
        "status": task.info.status,
        "notes": task.info.notes,
        "steps": task
            .steps
            .iter()
            .map(|s| json!({"step": s.step, "text": s.text, "done": s.done}))
            .collect::<Vec<_>>(),
    })
}

/// The first open box in plan order as `{task, step, text}`, or null.
fn next_step(tasks: &[TaskSteps]) -> Value {
    tasks
        .iter()
        .find_map(|t| {
            let s = t.steps.iter().find(|s| !s.done)?;
            Some(json!({"task": t.info.id, "step": s.step, "text": s.text}))
        })
        .unwrap_or(Value::Null)
}

/// A feature as bound on disk: its layer, per-file revisions (sorted by
/// path) and the logical path of its plan, if any.
struct Located {
    layer: Value,
    docs: Value,
    source: Vec<(String, String)>,
    plan: Option<String>,
}

/// Resolve `name` through `feature_data` (invalid name, ambiguity, openspec,
/// layer and miss refusals). `status` and `task` share this one lookup.
fn locate(
    files: &Files,
    name: &str,
    layer: Option<FeatureLayer>,
    project: Option<&std::path::Path>,
) -> Result<Located, SpecError> {
    let found = query::feature_data(files, name, layer, project)?;
    let docs = found["docs"].as_array().map_or(&[][..], Vec::as_slice);
    let mut source: Vec<(String, String)> = docs
        .iter()
        .filter_map(|d| d["path"].as_str())
        .map(|path| {
            let bytes = files.get(path).map_or(&[][..], Vec::as_slice);
            (path.to_owned(), vibe_core::markers::hash_bytes(bytes))
        })
        .collect();
    source.sort();
    let plan = docs
        .iter()
        .find(|d| d["kind"] == "plan")
        .and_then(|d| d["path"].as_str())
        .map(str::to_owned);
    Ok(Located {
        layer: found["layer"].clone(),
        docs: found["docs"].clone(),
        source,
        plan,
    })
}

/// `source` with the revision of `path` replaced.
fn with_revision(
    mut source: Vec<(String, String)>,
    path: &str,
    revision: &str,
) -> Vec<(String, String)> {
    for entry in &mut source {
        if entry.0 == path {
            revision.clone_into(&mut entry.1);
        }
    }
    source
}

/// Whole-feature digest: changes with any bound file, never gates a write.
fn digest(source: &[(String, String)]) -> String {
    vibe_core::markers::hash_bytes(
        source
            .iter()
            .map(|(p, r)| format!("{p}\0{r}"))
            .collect::<Vec<_>>()
            .join("\n")
            .as_bytes(),
    )
}

/// Locate `name` and read its plan rows.
fn resolve(
    files: &Files,
    name: &str,
    layer: Option<FeatureLayer>,
    project: Option<&std::path::Path>,
) -> Result<Resolved, SpecError> {
    let located = locate(files, name, layer, project)?;
    let rows = match located
        .plan
        .as_deref()
        .and_then(|p| files.get(p).map(|t| (p, t)))
    {
        Some((path, text)) => plan_rows(is_superpowers(path), text, name),
        None => Vec::new(),
    };
    let done: usize = rows.iter().map(|r| r.done).sum();
    let total: usize = rows.iter().map(|r| r.total).sum();
    Ok(Resolved {
        entry: json!({
            "feature": name,
            "backend": "superpowers",
            "layer": located.layer,
            "source": located.source.iter().map(|(p, r)| json!({"path": p, "revision": r})).collect::<Vec<_>>(),
            "done": done,
            "total": total,
            "digest": digest(&located.source),
        }),
        rows: rows.iter().map(row).collect(),
        layer: located.layer,
        docs: located.docs,
    })
}

/// One row of a plan, as `feature status` and `plan_progress` report it.
pub(crate) struct PlanRow {
    pub id: String,
    pub title: Option<String>,
    /// A table plan's status cell verbatim, else the status derived from the boxes.
    pub status: Cow<'static, str>,
    pub done: usize,
    pub total: usize,
}

/// Task rows of a plan. A superpowers plan reads `### Task <n>` headings; a
/// fallback plan reads the `| Unit | Status |` table (no boxes: a `done` cell
/// counts 1/1, any other 0/1) or, without a table, `### <f>/<n>` headings.
/// Counts are `- [x]`/`- [ ]` boxes.
pub(crate) fn plan_rows(superpowers: bool, text: &[u8], name: &str) -> Vec<PlanRow> {
    let form = match plan_form(superpowers, text) {
        PlanForm::Headings(form) => form,
        PlanForm::Table(table) => {
            return table.into_iter().map(table_row).collect();
        }
    };
    tasks(text, form, name)
        .into_iter()
        .map(|t| PlanRow {
            id: t.id,
            title: t.title,
            status: t.status.into(),
            done: t.done,
            total: t.total,
        })
        .collect()
}

/// A table row has no boxes: a `done` cell counts 1/1, any other 0/1.
fn table_row(r: Row) -> PlanRow {
    PlanRow {
        done: usize::from(r.status == "done"),
        total: 1,
        id: r.id,
        title: r.title,
        status: r.status.into(),
    }
}

fn row(r: &PlanRow) -> Value {
    let mut v = json!({"id": r.id, "status": r.status, "done": r.done, "total": r.total});
    if let Some(title) = &r.title {
        v["title"] = json!(title);
    }
    v
}
