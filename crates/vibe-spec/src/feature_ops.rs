//! The `spec_feature` op set over the typed API: `status`, `task`, `read` and
//! `write` today, the other ops as their tasks land. Every op resolves one feature name through
//! `query::feature_data` (`Lookup` refusals and miss), so the CLI, MCP and
//! typed callers cannot disagree on routing.
use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::documents::{self, Files};
use crate::query::{self, FALLBACK_DOCS};
use crate::root::FeatureLayer;
use crate::tasks::{Form, TickError, tasks, tick};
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

/// Receives one [`ChangeEvent`] per committed `task` or `write`, never for a
/// refusal, a strategy write or a close. `emit` runs after the transaction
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
    /// Read one explicitly selected feature context without recovery.
    Preview {
        feature: String,
        expected_branch: String,
        flow_root: std::path::PathBuf,
    },
    /// Create a new artifact in the scoped backend.
    Create {
        feature: String,
        expected_branch: String,
        flow_root: std::path::PathBuf,
        kind: String,
        path: String,
        content: String,
        expected_revision: String,
    },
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
            FeatureOp::Preview {
                feature,
                expected_branch,
                flow_root,
            } => {
                let scoped = self.scoped_feature_api();
                let selector = crate::context::scoped_feature_selector(
                    &scoped.runtime,
                    &request.selector,
                    &expected_branch,
                    &flow_root,
                )?;
                scoped.feature_preview(&selector, &feature)
            }
            FeatureOp::Create {
                feature,
                expected_branch,
                flow_root,
                kind,
                path,
                content,
                expected_revision,
            } => {
                let scoped = self.scoped_feature_api();
                let selector = crate::context::scoped_feature_selector(
                    &scoped.runtime,
                    &request.selector,
                    &expected_branch,
                    &flow_root,
                )?;
                scoped.feature_create(
                    &selector,
                    &kind,
                    WriteCall {
                        feature,
                        path,
                        content,
                        expected_revision,
                    },
                )
            }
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

    fn scoped_feature_api(&self) -> Self {
        let mut scoped = self.clone();
        scoped
            .runtime
            .env
            .insert("GIT_NO_LAZY_FETCH".into(), "1".into());
        scoped
    }

    fn feature_preview(
        &self,
        selector: &ContextSelector,
        feature: &str,
    ) -> Result<SpecResponse, SpecError> {
        require_feature_name(feature)?;
        match crate::transaction::read_preview(self, selector, |context| {
            let (files, layer, located) = self.scoped_artifacts(context, selector, feature)?;
            let mut data = scoped_summary(context, feature, layer);
            if let Some(located) = located {
                let identity = |path: &str| {
                    let bytes = &files[path];
                    let revision = vibe_core::markers::hash_bytes(bytes);
                    json!({"path": path, "revision": revision, "digest": revision})
                };
                let mut requirements = Vec::new();
                let mut revisions = Vec::new();
                for (path, revision) in &located.source {
                    if Some(path) == located.plan.as_ref() {
                        data["plan"] = identity(path);
                    } else {
                        let mut source = identity(path);
                        source["content"] = json!(std::str::from_utf8(&files[path]).map_err(
                            |_| SpecError::new("invalid_document", "requirements are not UTF-8")
                        )?);
                        if located.docs.as_array().is_some_and(|docs| {
                            docs.iter()
                                .any(|doc| doc["path"] == path.as_str() && doc["kind"] == "design")
                        }) {
                            data["design"] = identity(path);
                        }
                        revisions.push((path.clone(), revision.clone()));
                        requirements.push(source);
                    }
                }
                if !requirements.is_empty() {
                    data["requirements"] =
                        json!({"digest": digest(&revisions), "source": requirements});
                }
            }
            Ok(data)
        }) {
            Ok((context, data)) => Ok(SpecResponse {
                context: Some(context),
                data,
            }),
            Err(error) if error.code == "branch_not_found" => {
                let mut data = crate::context::missing_feature_branch(&self.runtime, selector)?;
                let layer =
                    crate::root::feature_layer(selector.checkout.as_deref().ok_or_else(|| {
                        SpecError::new("checkout_unavailable", "the selected checkout is missing")
                    })?)
                    .map_err(|e| SpecError::new("invalid_config", e))?;
                describe_artifacts(
                    &mut data,
                    feature,
                    layer.unwrap_or(FeatureLayer::Superpowers),
                );
                data["problem"] = json!({"code": error.code, "message": error.message});
                Ok(SpecResponse {
                    context: None,
                    data,
                })
            }
            Err(error) if error.code == "recovery_required" => {
                let context = crate::context::resolve_for_transaction(&self.runtime, selector)?;
                let layer = self
                    .feature_layer(&context, selector)?
                    .unwrap_or(FeatureLayer::Superpowers);
                let mut data = scoped_summary(&context, feature, layer);
                data["revision"] = Value::Null;
                data["problem"] = json!({"code": error.code, "message": error.message});
                Ok(SpecResponse {
                    context: None,
                    data,
                })
            }
            Err(error) => Err(error),
        }
    }

    fn scoped_artifacts(
        &self,
        context: &SpecContext,
        selector: &ContextSelector,
        feature: &str,
    ) -> Result<(Files, FeatureLayer, Option<Located>), SpecError> {
        if context.mode != StorageMode::GlobalFirst {
            return Err(SpecError::new(
                "context_changed",
                "the selected backend changed",
            ));
        }
        let code = context.require_code()?;
        if !crate::superpowers::artifacts(code, feature)
            .map_err(documents::io)?
            .is_empty()
            || ["docs/spec", crate::literal::LEGACY]
                .iter()
                .any(|root| code.join(root).join("features").join(feature).exists())
        {
            return Err(SpecError::new(
                "feature_owner_conflict",
                "this feature already has artifacts in the code checkout",
            ));
        }
        let files = documents::collect(context)?;
        let configured = self.feature_layer(context, selector)?;
        let located = match locate(&files, feature, configured, Some(code)) {
            Ok(data) => Some(data),
            Err(error) if matches!(error.code.as_str(), "feature_not_found" | "layer_empty") => {
                None
            }
            Err(error) => return Err(error),
        };
        let layer = configured.unwrap_or_else(|| {
            if located
                .as_ref()
                .is_some_and(|found| found.layer == "fallback")
            {
                FeatureLayer::Fallback
            } else {
                FeatureLayer::Superpowers
            }
        });
        Ok((files, layer, located))
    }

    fn feature_create(
        &self,
        selector: &ContextSelector,
        kind: &str,
        call: WriteCall,
    ) -> Result<SpecResponse, SpecError> {
        require_feature_name(&call.feature)?;
        let (expected_context, _) = call.expected_revision.rsplit_once(':').ok_or_else(|| {
            SpecError::new(
                "revision_changed",
                "read a scoped feature revision before creating an artifact",
            )
        })?;
        let mut selected_layer = None;
        let plan = |context: &SpecContext| {
            let (files, layer, _) = self.scoped_artifacts(context, selector, &call.feature)?;
            if scoped_revision(context, &call.feature, layer) != call.expected_revision {
                return Err(SpecError::new(
                    "revision_changed",
                    "the selected feature or artifact layer changed",
                ));
            }
            selected_layer = Some(layer);
            let valid_path = |path: &str| artifact_path(layer, &call.feature, kind, path);
            if !valid_path(&call.path) {
                return Err(SpecError::new(
                    "path_not_bound",
                    "path is outside the selected artifact destination",
                ));
            }
            collision(&files, &call.path)?;
            if files.keys().any(|path| valid_path(path)) {
                return Err(SpecError::new(
                    "artifact_exists",
                    "an artifact of this kind already exists",
                ));
            }
            Ok(vec![documents::Change {
                path: call.path.clone(),
                content: Some(call.content.clone().into_bytes()),
            }])
        };
        let response = crate::transaction::apply_scoped(self, selector, expected_context, plan)?;
        let context = response
            .context
            .ok_or_else(|| SpecError::new("invalid_context", "write result has no context"))?;
        let mut data = header(&context);
        data["feature"] = json!(call.feature);
        data["path"] = json!(call.path);
        let layer = selected_layer.ok_or_else(|| {
            SpecError::new("invalid_context", "write result has no artifact layer")
        })?;
        data["revision"] = json!(scoped_revision(&context, &call.feature, layer));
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
                    // One unreadable name must not hide the others: it is listed with its code.
                    let features: Vec<Value> = names(files)
                        .into_iter()
                        .map(
                            |name| match resolve(files, &name, layer, project.as_deref()) {
                                Ok(found) => found.entry,
                                Err(e) => json!({"feature": name, "error": e.code}),
                            },
                        )
                        .collect();
                    data["features"] = Value::Array(features);
                }
            }
            Ok(data)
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
        let token = self.resolve_context(selector)?.revision_token;
        let mut written = None;
        let mut event = None;
        let response =
            crate::transaction::apply_reported_planned(self, selector, &token, &[], |context| {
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
        let token = self.resolve_context(selector)?.revision_token;
        let mut done_fields = None;
        let mut event = None;
        let response = crate::transaction::apply_reported_planned(
            self,
            selector,
            &token,
            &[],
            |context| {
                let files = documents::collect(context)?;
                let layer = self.feature_layer(context, selector)?;
                let project = self.project_dir(context, selector)?;
                let located = locate(&files, &call.feature, layer, project.as_deref())?;
                let path = located.plan.clone().ok_or_else(|| {
                    SpecError::new(
                        "task_not_found",
                        format!("{} has no plan to hold tasks", call.feature),
                    )
                })?;
                let text = files.get(&path).map_or(&[][..], Vec::as_slice);
                let form = if path.starts_with("superpowers/") {
                    Form::Task
                } else if query::table_rows(text).is_empty() {
                    Form::Unit
                } else {
                    return Err(SpecError::new(
                        "task_form_unsupported",
                        format!(
                            "{path} tracks units in a | Unit | Status | table; edit the status cell with write"
                        ),
                    ));
                };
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
                let new = tick(text, form, &call.feature, &call.id, call.step, call.done)
                    .map_err(|e| tick_error(&e, call))?;
                let status = tasks(&new, form, &call.feature)
                    .into_iter()
                    .find(|t| t.id == call.id)
                    .map_or("todo", |t| t.status);
                let revision = vibe_core::markers::hash_bytes(&new);
                let source = with_revision(located.source, &path, &revision);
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
            },
        )?;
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

fn tick_error(e: &TickError, call: &TaskCall) -> SpecError {
    let id = &call.id;
    match e {
        TickError::TaskNotFound => SpecError::new(
            "task_not_found",
            format!("no task `{id}` in the plan of {}", call.feature),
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
            format!("`{id}` has no box {}", call.step.unwrap_or(0)),
        ),
        TickError::AlreadySet => SpecError::new(
            "already_set",
            format!(
                "box {} of `{id}` is already {}",
                call.step.unwrap_or(0),
                if call.done { "ticked" } else { "unticked" }
            ),
        ),
    }
}

fn require_feature_name(feature: &str) -> Result<(), SpecError> {
    if query::valid_name(feature) {
        Ok(())
    } else {
        Err(SpecError::new(
            "invalid_feature",
            "expected lowercase-kebab feature name",
        ))
    }
}

fn describe_artifacts(data: &mut Value, feature: &str, layer: FeatureLayer) {
    data["feature"] = json!(feature);
    data["backend"] = json!("superpowers");
    data["layer"] = json!(match layer {
        FeatureLayer::Superpowers => "superpowers",
        FeatureLayer::Fallback => "fallback",
    });
    data["design"] = Value::Null;
    data["requirements"] = Value::Null;
    data["plan"] = Value::Null;
    data["problem"] = Value::Null;
    data["destinations"] = match layer {
        FeatureLayer::Superpowers => json!({
            "design": format!("superpowers/specs/YYYY-MM-DD-{feature}-design.md"),
            "plan": format!("superpowers/plans/YYYY-MM-DD-{feature}.md"),
        }),
        FeatureLayer::Fallback => json!({
            "design": format!("spec/features/{feature}/design.md"),
            "plan": format!("spec/features/{feature}/plan.md"),
        }),
    };
}

fn scoped_revision(context: &SpecContext, feature: &str, layer: FeatureLayer) -> String {
    let authority = format!("{feature}\0{}", layer.key());
    format!(
        "{}:{}",
        context.revision_token,
        vibe_core::markers::hash_bytes(authority.as_bytes())
    )
}

fn scoped_summary(context: &SpecContext, feature: &str, layer: FeatureLayer) -> Value {
    let mut data = header(context);
    data["project"] = json!(context.project_id.as_ref().map(crate::ProjectId::as_str));
    data["checkout"] = json!(context.checkout);
    data["head"] = json!(context.code_head);
    data["revision"] = json!(scoped_revision(context, feature, layer));
    describe_artifacts(&mut data, feature, layer);
    data
}

fn artifact_path(layer: FeatureLayer, feature: &str, kind: &str, path: &str) -> bool {
    let (directory, suffix) = match (layer, kind) {
        (FeatureLayer::Fallback, "design" | "plan") => {
            return path == format!("spec/features/{feature}/{kind}.md");
        }
        (FeatureLayer::Superpowers, "design") => ("superpowers/specs/", "-design.md"),
        (FeatureLayer::Superpowers, "plan") => ("superpowers/plans/", ".md"),
        _ => return false,
    };
    path.strip_prefix(directory)
        .and_then(|path| path.strip_suffix(&format!("-{feature}{suffix}")))
        .is_some_and(|date| is_date(date.as_bytes()))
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
        Some((path, text)) => plan_rows(path, text, name),
        None => Vec::new(),
    };
    let done: usize = rows.iter().map(|r| r.1).sum();
    let total: usize = rows.iter().map(|r| r.2).sum();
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
        rows: rows.into_iter().map(|r| r.0).collect(),
        layer: located.layer,
        docs: located.docs,
    })
}

/// Task rows of a plan as `(json, done, total)`. A superpowers plan reads
/// `### Task <n>` headings; a fallback plan reads the `| Unit | Status |`
/// table (no boxes: a `done` cell counts 1/1, any other 0/1) or, without a
/// table, `### <f>/<n>` headings. Counts are `- [x]`/`- [ ]` boxes.
fn plan_rows(path: &str, text: &[u8], name: &str) -> Vec<(Value, usize, usize)> {
    let table = if path.starts_with("superpowers/") {
        Vec::new()
    } else {
        query::table_rows(text)
    };
    if !table.is_empty() {
        return table
            .into_iter()
            .map(|r| {
                let done = usize::from(r.status == "done");
                (row(&r.id, &r.status, r.title.as_deref(), done, 1), done, 1)
            })
            .collect();
    }
    let form = if path.starts_with("superpowers/") {
        Form::Task
    } else {
        Form::Unit
    };
    tasks(text, form, name)
        .into_iter()
        .map(|t| {
            (
                row(&t.id, t.status, t.title.as_deref(), t.done, t.total),
                t.done,
                t.total,
            )
        })
        .collect()
}

fn row(id: &str, status: &str, title: Option<&str>, done: usize, total: usize) -> Value {
    let mut v = json!({"id": id, "status": status, "done": done, "total": total});
    if let Some(title) = title {
        v["title"] = json!(title);
    }
    v
}
