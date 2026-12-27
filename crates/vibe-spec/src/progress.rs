//! Plan progress and known projects for the status screen: file reads only,
//! never Git. Rows come from the parser behind `feature status`.
use std::path::{Path, PathBuf};

use crate::feature_ops::{PlanRow, plan_rows};
use crate::query::{dated, valid_name};
use crate::root::{self, FeatureLayer, Miss};
use crate::{Runtime, StorageMode};

/// One task of a plan with its box counts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanTask {
    pub id: String,
    pub title: Option<String>,
    pub status: TaskStatus,
    pub done: usize,
    pub total: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskStatus {
    Todo,
    InProgress,
    Done,
}

/// The plan of one feature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanProgress {
    pub plan: PathBuf,
    pub design: Option<PathBuf>,
    /// Older dated plans of the same feature, newest first.
    pub others: Vec<PathBuf>,
    pub tasks: Vec<PlanTask>,
}

/// One project of the store's registry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownProject {
    pub name: String,
    pub global_first: bool,
    pub main_checkout: PathBuf,
    pub checkouts: Vec<PathBuf>,
}

/// Reads the plan of `feature` below `project`. Never runs Git. `Ok(None)`: there is no plan.
///
/// `artifacts` is the `docs/superpowers` folder to read. A link or a special file
/// below it, or below the spec root, is an `Err`. Global-first plans are not read:
/// the caller shows "plan in store" instead of calling this.
pub fn plan_progress(
    project: &Path,
    artifacts: &Path,
    feature: &str,
) -> Result<Option<PlanProgress>, String> {
    if !valid_name(feature) {
        return Err(format!(
            "invalid feature name {feature:?} (lowercase-kebab)"
        ));
    }
    let forced = root::feature_layer(project)?;
    let mut others = if forced == Some(FeatureLayer::Fallback) {
        Vec::new()
    } else {
        documents(project, artifacts, "plans", feature, ".md")?
    };
    let superpowers = others.pop();
    others.reverse();
    let is_superpowers = superpowers.is_some();
    let plan = match superpowers {
        Some(plan) => plan,
        None if forced == Some(FeatureLayer::Superpowers) => return Ok(None),
        None => match root::discover(project, None, None) {
            Ok(found) => {
                let plan = found.dir.join("features").join(feature).join("plan.md");
                refuse_links(&found.dir, &plan)?;
                plan
            }
            Err(Miss::NotFound) => return Ok(None),
            Err(miss) => return Err(miss.message()),
        },
    };
    let text = match std::fs::read(&plan) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", plan.display())),
    };
    Ok(Some(PlanProgress {
        design: documents(project, artifacts, "specs", feature, "-design.md")?.pop(),
        others,
        tasks: plan_rows(is_superpowers, &text, feature)
            .into_iter()
            .map(PlanTask::from)
            .collect(),
        plan,
    }))
}

/// The design of `feature`, also when there is no plan yet.
pub fn feature_design(project: &Path, artifacts: &Path, feature: &str) -> Option<PathBuf> {
    if !valid_name(feature) {
        return None;
    }
    documents(project, artifacts, "specs", feature, "-design.md")
        .ok()?
        .pop()
}

/// The dated documents of `feature` in `artifacts/<folder>`, oldest first. No folder between
/// `project` and them may be a link; an `artifacts` outside `project` may be reached by one.
fn documents(
    project: &Path,
    artifacts: &Path,
    folder: &str,
    feature: &str,
    suffix: &str,
) -> Result<Vec<PathBuf>, String> {
    let dir = artifacts.join(folder);
    let anchor = if artifacts.starts_with(project) {
        project
    } else {
        artifacts
    };
    refuse_links(anchor, &dir)?;
    let found = dated(&dir, feature, suffix).map_err(|e| format!("{}: {e}", dir.display()))?;
    for path in &found {
        refuse_links(anchor, path)?;
    }
    Ok(found)
}

/// Refuses a link or a special file at any component of `path` below `anchor`, as
/// `feature status` does. `anchor` and the folders above it may be links.
fn refuse_links(anchor: &Path, path: &Path) -> Result<(), String> {
    let mut here = anchor.to_path_buf();
    for part in path.strip_prefix(anchor).into_iter().flatten() {
        here.push(part);
        let kind = match std::fs::symlink_metadata(&here) {
            Ok(metadata) => metadata.file_type(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(format!("{}: {e}", here.display())),
        };
        if kind.is_symlink() {
            return Err(format!("{}: is a symlink", here.display()));
        }
        if !(kind.is_file() || kind.is_dir()) {
            return Err(format!("{}: not a regular file", here.display()));
        }
    }
    Ok(())
}

/// Reads `<store>/spec/registry.json`. A missing file is an empty list.
pub fn known_projects(runtime: &Runtime) -> Result<Vec<KnownProject>, String> {
    let registry = crate::registry::load(runtime).map_err(|e| e.to_string())?;
    Ok(registry
        .projects
        .into_iter()
        .map(|p| KnownProject {
            name: p.name,
            global_first: p.mode == StorageMode::GlobalFirst,
            main_checkout: p.main_checkout,
            checkouts: p.checkouts.into_iter().map(|c| c.path).collect(),
        })
        .collect())
}

impl From<PlanRow> for PlanTask {
    /// A table cell other than `done` or `in-progress` reads as not started.
    fn from(row: PlanRow) -> Self {
        let status = match row.status.as_ref() {
            "done" => TaskStatus::Done,
            "in-progress" => TaskStatus::InProgress,
            _ => TaskStatus::Todo,
        };
        PlanTask {
            id: row.id,
            title: row.title,
            status,
            done: row.done,
            total: row.total,
        }
    }
}
