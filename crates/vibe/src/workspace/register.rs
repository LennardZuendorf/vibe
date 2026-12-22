//! Reservation of an existing checkout, with a pinned Spec selection and private source.
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use crate::flow::FlowEnv;
use serde_json::{Value, json};
use vibe_core::{dirs::Env, exit, markers::hash_bytes};
use vibe_flow::{guided, paths::FlowPaths};

use super::git::{self, CheckoutIdentity};
use super::registry::{self, Entry, GuidedRef, Registration, Repo, Source, State};
use super::{guard, id, start, status};
use crate::cmd::task::RegisterArgs;
use crate::paths::Paths;

const BRIEF_MAX: u64 = 64 * 1024;
const RESERVATION_ATTEMPTS: usize = 8;

pub(crate) fn run(request: RegisterArgs, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    if let Err(message) = id::validate(&request.id) {
        let _ = writeln!(err, "vibe: {message}");
        return exit::USAGE;
    }
    let env = Env::from_process();
    let result = (|| {
        let paths = Paths::from_env(&env).map_err(|e| e.to_string())?;
        let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
        reserve(&env, &paths, &cwd, &request)?;
        let rows = status::collect(&env, &paths, Some(&request.id))?;
        out.write_all(status::render_json(&rows).as_bytes())
            .map_err(|e| e.to_string())
    })();
    guard::finish(result, err)
}

fn reserve(env: &Env, paths: &Paths, cwd: &Path, request: &RegisterArgs) -> Result<(), String> {
    let _held = start::lock_workspace(paths, &request.id, "register")?;
    let supplied = cwd.join(&request.checkout);
    let supplied = supplied
        .canonicalize()
        .map_err(|e| format!("{}: {e}", supplied.display()))?;
    let checkout = git::toplevel(&supplied)?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if !supplied.starts_with(&checkout) {
        return Err("the selected directory is outside its Git checkout".into());
    }
    if let Some(root) = &request.flow_root {
        let root = cwd
            .join(root)
            .canonicalize()
            .map_err(|e| format!("Flow root: {e}"))?;
        if root != checkout {
            return Err("the Flow root must be the selected checkout root".into());
        }
    }
    let (project, main_checkout) = select_project(env, &checkout, &request.project)?;
    let brief = request
        .brief_file
        .as_ref()
        .map(|file| read_brief(&cwd.join(file)))
        .transpose()?;
    let source = if let Some(bytes) = &brief {
        let store = guard::future_path(&paths.store)?;
        if store
            .ancestors()
            .find(|path| path.is_dir())
            .is_some_and(git::is_repo)
            || store.starts_with(&checkout)
        {
            return Err("the private Task store must be outside Git to save a brief".into());
        }
        Some(Source::Brief {
            digest: hash_bytes(bytes),
        })
    } else {
        request.issue.as_deref().map(parse_issue).transpose()?
    };
    for _ in 0..RESERVATION_ATTEMPTS {
        let before = registry::load_view(paths)?;
        let identity = CheckoutIdentity::read(&checkout)?;
        let branch = git::named_branch(&checkout)?;
        let (base_commit, base_ref) = git::resolve_base(&checkout, &request.base)?;
        git::commit_at(&checkout, "HEAD")?;
        let mut entry = Entry {
            id: request.id.clone(),
            root: checkout.clone(),
            branch: branch.clone(),
            created: vibe_flow::cursor::now_utc_seconds(),
            state: State::Ready,
            repos: vec![Repo {
                name: "checkout".into(),
                project: project.clone(),
                base: request.base.clone(),
                path: checkout.clone(),
                spec_mode: "global-first".into(),
                main_checkout: main_checkout.clone(),
            }],
        };
        let mut registration = Registration {
            reservation: format!(
                "{}-{}",
                request.id,
                hash_bytes(
                    format!(
                        "{}\0{}\0{}\0{}",
                        checkout.display(),
                        identity.directory.device,
                        identity.directory.inode,
                        entry.created
                    )
                    .as_bytes()
                )
            ),
            feature: request.feature.clone(),
            outcome: request.outcome.clone(),
            source: source.clone(),
            checkout: identity,
            base_commit,
            base_ref,
            guided: None,
        };
        let preview = preview(env, &entry, &registration)?;
        let problem = preview["problem"]["code"].as_str();
        if problem == Some("branch_not_found")
            && registration.base_ref.as_ref().is_none_or(|base| {
                preview["stored_branches"]
                    .as_array()
                    .is_none_or(|branches| !branches.iter().any(|branch| branch == base.as_str()))
            })
        {
            return Err("the selected base is not an exact stored Spec branch".into());
        }
        // Capture existing legacy identities on the first v2 write. If a
        // checkout was already absent, its stored destination stays reserved.
        let mut owned = BTreeMap::new();
        let mut owned_roots = BTreeMap::new();
        let mut owned_branches = Vec::new();
        for old in &before.legacy.workspaces {
            if before.registrations.contains_key(&old.id) {
                continue;
            }
            if !before.owned_roots.contains_key(&old.id)
                && let Ok(root) = git::Directory::read(&old.root)
            {
                owned_roots.insert(old.id.clone(), root);
            }
            let mut identities = before.owned.get(&old.id).cloned().unwrap_or_default();
            for repo in &old.repos {
                if let Ok(common) = git::common_directory(&repo.main_checkout) {
                    owned_branches.push((&old.id, &old.branch, common));
                }
                if let Ok(identity) = CheckoutIdentity::read(&repo.path)
                    && !identities
                        .iter()
                        .any(|claim| claim.directory.path == identity.directory.path)
                {
                    identities.push(identity);
                }
            }
            if !identities.is_empty() {
                owned.insert(old.id.clone(), identities);
            }
        }
        let result = registry::update_view(paths, |current| {
            if current != &before || !registration.checkout.current(&branch) {
                return Ok(false);
            }
            if let Some(existing) = current.legacy.find(&entry.id) {
                let previous = current
                    .registrations
                    .get(&entry.id)
                    .ok_or_else(|| format!("{} is a Vibe-owned workspace", entry.id))?;
                entry.created.clone_from(&existing.created);
                registration.reservation.clone_from(&previous.reservation);
                // The original base commit is pinned even as the named base advances.
                registration.base_commit.clone_from(&previous.base_commit);
                registration.guided.clone_from(&previous.guided);
                if existing != &entry || previous != &registration {
                    return Err(format!("{} already has a different registration", entry.id));
                }
                checked_source(paths, &entry.id, previous)?;
                return Ok(true);
            }
            if let Some((id, _, _)) = owned_branches.iter().find(|(_, owned_branch, common)| {
                **owned_branch == branch
                    && common.current()
                    && common.same_object(&registration.checkout.common)
            }) {
                return Err(format!("the checkout branch is already reserved by {id}"));
            }
            current.owned.extend(owned);
            current
                .owned_roots
                .extend(owned_roots.into_iter().filter(|(_, root)| root.current()));
            // Historical external rows still protect destructive lifecycle operations.
            // A reconciled release only gives up the active reservation.
            let mut active = current.clone();
            active.legacy.workspaces.retain(|entry| {
                current
                    .registrations
                    .get(&entry.id)
                    .and_then(|registration| registration.guided.as_ref())
                    .is_none_or(|reference| !reference.released)
            });
            active.registrations.retain(|_, registration| {
                registration
                    .guided
                    .as_ref()
                    .is_none_or(|reference| !reference.released)
            });
            guard::check_checkout(&active, &entry.id, &branch, &registration.checkout)?;
            if let (Some(Source::Brief { digest }), Some(bytes)) = (&source, &brief) {
                let path = brief_path(paths, &entry.id, digest);
                match fs::symlink_metadata(&path) {
                    Ok(_) if read_brief(&path)? == *bytes => {}
                    Ok(_) => return Err("the private task brief snapshot has changed".into()),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {
                        vibe_core::fs::write_atomic(&path, bytes).map_err(|e| e.to_string())?;
                    }
                    Err(e) => return Err(format!("{}: {e}", path.display())),
                }
            }
            current.v2 = true;
            current.registrations.insert(entry.id.clone(), registration);
            current.legacy.workspaces.push(entry);
            Ok(true)
        })?;
        if result {
            return Ok(());
        }
    }
    Err("workspace registry or checkout changed repeatedly during registration".into())
}

fn select_project(env: &Env, cwd: &Path, selector: &str) -> Result<(String, PathBuf), String> {
    let projects = start::spec_json(env, cwd, &["project", "list"]).map_err(|(_, e)| e)?;
    let mut matched = projects["projects"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["id"] == selector || p["name"] == selector);
    let project = matched
        .next()
        .ok_or("the selected Spec project is not registered")?;
    if matched.next().is_some() {
        return Err("the Spec project selector is ambiguous; use its ID".into());
    }
    let id = project["id"].as_str().ok_or("missing Spec project ID")?;
    let main = project["main_checkout"]
        .as_str()
        .ok_or("missing Spec project main checkout")?;
    Ok((id.into(), PathBuf::from(main)))
}

pub(super) fn preview(
    env: &Env,
    entry: &Entry,
    registration: &Registration,
) -> Result<Value, String> {
    use vibe_spec::{ContextSelector, FeatureOp, FeatureOpRequest, Runtime, SpecApi, SpecRequest};
    let project = entry
        .repos
        .first()
        .ok_or("missing registered project")?
        .project
        .parse()
        .map_err(|e: vibe_spec::SpecError| e.to_string())?;
    let runtime = Runtime {
        cwd: entry.root.clone(),
        env: env
            .iter()
            .map(|(key, value)| (OsString::from(key), OsString::from(value)))
            .collect(),
    };
    SpecApi::new(runtime)
        .and_then(|api| {
            api.execute(SpecRequest::FeatureOp(FeatureOpRequest {
                selector: ContextSelector {
                    project: Some(project),
                    checkout: Some(entry.root.clone()),
                    branch: None,
                },
                op: FeatureOp::Preview {
                    feature: registration.feature.clone(),
                    expected_branch: entry.branch.clone(),
                    flow_root: entry.root.clone(),
                },
            }))
        })
        .map(|response| response.data)
        .map_err(|e| e.to_string())
}

fn flow_paths(env: &Env, entry: &Entry) -> FlowPaths {
    FlowPaths::resolve(Some(&entry.root), None, &entry.root, &FlowEnv(env))
        .with_embedded(crate::payload::flow_embedding())
}

pub(super) fn bind_context(
    entry: &Entry,
    reg: &Registration,
    preview: &Value,
) -> Result<Value, String> {
    let project = &entry
        .repos
        .first()
        .ok_or("missing registered project")?
        .project;
    if preview["project"] != project.as_str()
        || preview["checkout"] != json!(entry.root)
        || preview["store"] != "global"
        || preview["anchor"].as_str().is_none()
    {
        return Err("the registered checkout has no selected global Spec branch".into());
    }
    Ok(json!({
        "root":entry.root,"branch":format!("refs/heads/{}",entry.branch),"project":project,
        "feature":reg.feature,"base_commit":reg.base_commit,"base_ref":reg.base_ref,
        "anchor":preview["anchor"],"layer":preview["layer"],"identity":registry::identity_value(&reg.checkout),
    }))
}

fn matches_registration(entry: &Entry, reg: &Registration, context: &Value) -> bool {
    context["root"] == json!(entry.root)
        && context["identity"] == registry::identity_value(&reg.checkout)
        && context["project"] == entry.repos.first().map_or("", |repo| repo.project.as_str())
        && context["base_commit"] == reg.base_commit
        && context["base_ref"] == json!(reg.base_ref)
        && context["feature"] == reg.feature
        && context["branch"] == format!("refs/heads/{}", entry.branch)
}

pub(super) fn guided_projection(
    env: &Env,
    entry: &Entry,
    reg: &Registration,
    preview: Option<&Value>,
) -> Result<Value, String> {
    let flow = flow_paths(env, entry);
    let reference = reg.guided.as_ref();
    let status = if let Some(released) = reference.filter(|reference| reference.released) {
        guided::released_status(&flow, &reg.reservation, &released.run_id)?
    } else {
        guided::status_with_spec(&flow, &reg.reservation, preview)?
    };
    if status["status"] == "pending_recovery" {
        return Ok(status);
    }
    match status["status"].as_str() {
        Some("bound") => {
            if status["task_id"] != entry.id
                || !matches_registration(entry, reg, &status["context"])
                || reference.is_some_and(|r| r.released || status["run_id"] != r.run_id)
            {
                return Err("guided Flow run does not match the Task attachment".into());
            }
            let mut summary = status;
            summary["attached"] = json!(reference.is_some());
            if let Some(object) = summary.as_object_mut() {
                object.remove("accepted");
            }
            if let Some(candidate) = summary["verify_candidate"].as_object_mut() {
                candidate.remove("files");
            }
            Ok(summary)
        }
        Some("released") => {
            if reference.is_some_and(|r| status["run_id"] != r.run_id)
                || status["task_id"] != entry.id
            {
                return Err("historic guided run does not match the Task attachment".into());
            }
            let mut status = status;
            status["attached"] = json!(reference.is_some_and(|r| r.released));
            Ok(status)
        }
        _ if reference.is_some() => {
            Err("Task attachment has no matching Flow run; recover at the pinned checkout".into())
        }
        _ => {
            let Some(preview) = preview.filter(|p| p["problem"].is_null()) else {
                return Ok(json!({"status":"reserved"}));
            };
            let context = bind_context(entry, reg, preview)?;
            let fingerprint = guided::fingerprint(&flow)?;
            Ok(
                json!({"status":"reserved","bind":{"task_id":entry.id,"reservation_id":reg.reservation,
                "expected_fingerprint":fingerprint,"expected_spec_revision":preview["revision"],"context":context}}),
            )
        }
    }
}

fn registered(paths: &Paths, id: &str) -> Result<(Entry, Registration), String> {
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
        .ok_or("guided Flow needs an external Task registration")?;
    if !registration.checkout.current(&entry.branch) {
        return Err("the registered checkout identity or branch changed".into());
    }
    Ok((entry, registration))
}

pub(crate) fn selection_at_root(root: &Path) -> Result<Value, String> {
    selection_at_root_in(root, &Env::from_process())
}

pub(crate) fn selection_at_root_in(root: &Path, env: &Env) -> Result<Value, String> {
    let paths = Paths::from_env(env).map_err(|e| e.to_string())?;
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let view = registry::load_view(&paths)?;
    let Some((entry, reg)) = view
        .legacy
        .workspaces
        .iter()
        .filter(|entry| entry.root == root)
        .find_map(|entry| {
            view.registrations
                .get(&entry.id)
                .filter(|reg| {
                    reg.guided
                        .as_ref()
                        .is_none_or(|reference| !reference.released)
                })
                .map(|reg| (entry, reg))
        })
    else {
        return Ok(Value::Null);
    };
    if !reg.checkout.current(&entry.branch) {
        return Err("registered guided checkout identity changed".into());
    }
    let preview = preview(env, entry, reg)?;
    Ok(json!({"context":bind_context(entry,reg,&preview)?}))
}

/// Attach or record release with an entry compare-and-swap. Keep the original
/// reservation and historical run ID even after the active claim is released.
pub(crate) fn attach(
    id: &str,
    expected_run: Option<&str>,
    release: bool,
    reconciled: bool,
) -> Result<Value, String> {
    id::validate(id)?;
    let env = Env::from_process();
    let paths = Paths::from_env(&env).map_err(|e| e.to_string())?;
    let _task = start::lock_workspace(&paths, id, if release { "release" } else { "attach" })?;
    let (entry, reg) = registered(&paths, id)?;
    let flow = flow_paths(&env, &entry);
    if release {
        if let Some(reference) = &reg.guided
            && expected_run.is_some_and(|run| run != reference.run_id)
        {
            return Err("release run differs from the Task attachment".into());
        }
        if reg.guided.is_none() {
            // A registration that never bound a run holds no run, no delivery effect
            // and no approval — `task pr` refuses without an attached run — so
            // releasing it is the inverse of `task register`. It has to work while
            // guided activation is strategy-closed: otherwise a registration made by
            // mistake keeps the checkout's branch reserved against every later task,
            // with no command that gives it back.
            if expected_run.is_some() {
                return Err("no guided Flow run is attached to this Task".into());
            }
            return unregister(&paths, &entry, &reg);
        }
        guided::release(&flow, Some(&reg.reservation), None, reconciled)?;
    }
    guided::observe_locked(&flow, &reg.reservation, |status| {
        let required = if release { "released" } else { "bound" };
        if status["status"] != required
            || status["task_id"] != entry.id
            || !matches_registration(&entry, &reg, &status["context"])
        {
            return Err(format!(
                "Task expected a matching {required} guided Flow run"
            ));
        }
        let run_id = status["run_id"]
            .as_str()
            .ok_or("guided Flow returned no run id")?
            .to_owned();
        if expected_run.is_some_and(|given| given != run_id.as_str()) {
            return Err("guided Flow run differs from the selected run".into());
        }
        registry::update_view(&paths, |view| {
            if view.legacy.find(id) != Some(&entry)
                || view.registrations.get(id) != Some(&reg)
                || !reg.checkout.current(&entry.branch)
            {
                return Err("Task reservation changed before guided attachment".into());
            }
            if reg.guided.as_ref().is_some_and(|reference| {
                reference.run_id != run_id || (reference.released && !release)
            }) {
                return Err(
                    "Task already refers to a different or released guided Flow run".into(),
                );
            }
            view.registrations
                .get_mut(id)
                .ok_or("Task reservation went missing")?
                .guided = Some(GuidedRef {
                run_id,
                released: release,
            });
            Ok(status)
        })
    })
}

/// Remove a registration that never bound a Flow run: the reservation, the
/// checkout claim it holds and the empty workspace row go together, because an
/// unbound Task has no run history worth keeping. A bound Task keeps its rows so
/// `task status` can still name the run that ended.
fn unregister(paths: &Paths, entry: &Entry, reg: &Registration) -> Result<Value, String> {
    registry::update_view(paths, |view| {
        if view.legacy.find(&entry.id) != Some(entry)
            || view.registrations.get(&entry.id) != Some(reg)
        {
            return Err("Task reservation changed before release".into());
        }
        view.legacy.workspaces.retain(|row| row.id != entry.id);
        view.registrations.remove(&entry.id);
        Ok(())
    })?;
    Ok(json!({"status": "unregistered", "task_id": entry.id}))
}

pub(crate) fn complete(
    id: &str,
    unit: &str,
    attempt: &str,
    revision: u64,
) -> Result<Value, String> {
    id::validate(id)?;
    let env = Env::from_process();
    let paths = Paths::from_env(&env).map_err(|e| e.to_string())?;
    let _task = start::lock_workspace(&paths, id, "unit completion")?;
    let (entry, reg) = registered(&paths, id)?;
    checked_source(&paths, id, &reg)?;
    let reference = reg
        .guided
        .as_ref()
        .filter(|reference| !reference.released)
        .ok_or("Task has no attached active guided Flow run")?;
    let flow = flow_paths(&env, &entry);
    let request = guided::AcceptUnitRequest {
        task_id: id.into(),
        reservation_id: reg.reservation,
        run_id: reference.run_id.clone(),
        unit: unit.into(),
        attempt_id: attempt.into(),
        expected_revision: revision,
    };
    guided::accept_unit(&flow, &request).map(|result| result.receipt)
}

pub(super) fn brief_path(paths: &Paths, id: &str, digest: &str) -> PathBuf {
    paths
        .store
        .join(format!("workspace-{id}-brief-{digest}.md"))
}

pub(super) fn checked_source(paths: &Paths, id: &str, reg: &Registration) -> Result<(), String> {
    if let Some(Source::Brief { digest }) = &reg.source {
        let bytes = read_brief(&brief_path(paths, id, digest))?;
        if hash_bytes(&bytes) != *digest {
            return Err("the private task brief snapshot has changed".into());
        }
    }
    Ok(())
}

fn read_brief(path: &Path) -> Result<Vec<u8>, String> {
    if !fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file()) {
        return Err(format!(
            "{}: task brief must be a regular file",
            path.display()
        ));
    }
    let file = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(BRIEF_MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() as u64 > BRIEF_MAX || std::str::from_utf8(&bytes).is_err() {
        return Err("task brief must be UTF-8 and at most 64 KiB".into());
    }
    Ok(bytes)
}

pub(super) fn valid_repo(owner: &str, repo: &str) -> bool {
    !owner.is_empty()
        && owner
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && !matches!(repo, "" | "." | "..")
        && repo
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

fn parse_issue(value: &str) -> Result<Source, String> {
    let invalid = || "expected a GitHub issue URL or owner/repository#number".to_string();
    let (repository, number) = if let Some(value) = value.strip_prefix("https://github.com/") {
        value.split_once("/issues/").ok_or_else(invalid)?
    } else {
        value.rsplit_once('#').ok_or_else(invalid)?
    };
    let (owner, repo) = repository.split_once('/').ok_or_else(invalid)?;
    let number = number
        .parse::<u64>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(invalid)?;
    if !valid_repo(owner, repo) {
        return Err(invalid());
    }
    Ok(Source::Issue {
        owner: owner.to_ascii_lowercase(),
        repo: repo.to_ascii_lowercase(),
        number,
    })
}
