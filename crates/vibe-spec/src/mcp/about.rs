//! What each tool is for, in words an agent can choose by.

/// What a call may do to the files.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Effect {
    /// Reads only.
    Read,
    /// Writes, and destroys nothing.
    Add,
    /// Writes, and may replace or delete.
    Change,
}
pub(super) struct About {
    pub title: Option<&'static str>,
    pub text: &'static str,
    pub effect: Effect,
    pub idempotent: bool,
}

fn read(text: &'static str) -> About {
    About {
        title: None,
        text,
        effect: Effect::Read,
        idempotent: true,
    }
}
fn add(text: &'static str) -> About {
    About {
        title: None,
        text,
        effect: Effect::Add,
        idempotent: false,
    }
}
fn change(text: &'static str) -> About {
    About {
        title: None,
        text,
        effect: Effect::Change,
        idempotent: false,
    }
}

pub(super) fn about(name: &str) -> About {
    match name {
        "spec_plan" => About {
            title: Some("Show a plan"),
            ..read(
                "Use this to see what to do next in a planned feature, or to resume one. Without `feature` it lists every feature that has a plan, with done and total steps. With `feature` it returns the plan's tasks, the number and text of every step, whether each step is done, and `next`, the first open step. A task's `notes` names the spec notes its plan says to read. It also returns the full paths of the plan and design files, so you can open them. It changes no plan. For a one-off fix without a plan you do not need this tool.",
            )
        },
        "spec_for" => About {
            title: Some("Find the notes for files"),
            ..read(
                "Use this before you change or review files. Lists the spec notes that cover the paths, most specific first, then product.md, tech.md and linked decisions and concepts. Read them. `unowned` holds the paths no bounded context owns. Paths need not exist.",
            )
        },
        "spec_tick" => About {
            title: Some("Tick a plan step"),
            idempotent: true,
            ..add(
                "Use this right after you finish one step of a plan and its check has passed. It sets that one checkbox and returns the next open step. Take `task`, `step` and `step_text` from spec_plan. If the text does not match the step, nothing changes and the answer shows the real text. Ticking a step that is already ticked is fine: the answer says `changed: false`. Set `done` to false to undo a tick. It changes nothing else in the file and does not close the feature.",
            )
        },
        "memory_for" => About {
            title: Some("Find lessons"),
            ..read(
                "Use this before you change files. Returns the saved lessons that apply to the paths, `must` lessons first. Without `paths` it does not filter by file.",
            )
        },
        "memory_learn" => About {
            title: Some("Save a lesson"),
            ..add(
                "Use this to save one rule that the next session must know, such as a correction from the user. Keep it short.",
            )
        },
        "spec_projects" => {
            read("List the spec projects registered on this machine, with the registry revision.")
        }
        "spec_project_show" => {
            read("Show one registered project, its checkouts and its stored spec branches.")
        }
        "spec_project_init" => {
            add("Register this repository as a spec project. Only on the user's request.")
        }
        "spec_project_attach" => add("Add another checkout to a registered project."),
        "spec_branch_init" => {
            add("Create a stored spec branch from an existing one (global-first projects).")
        }
        "spec_context" => {
            read("Show which spec folder, code branch and revision_token a call uses.")
        }
        "spec_documents" => read("List every managed document with its size and revision."),
        "spec_read" => {
            read("Read one spec or plan document by logical path, for example `spec/product.md`.")
        }
        "spec_write" => {
            change("Replace one whole document. Needs revision_token from spec_context.")
        }
        "spec_remove" => change("Delete one document. Needs revision_token from spec_context."),
        "spec_snapshot" => add("Record hand edits of a global-first spec in its private history."),
        "spec_init" => add("Create the starter spec files. Only on the user's request."),
        "spec_validate" => read(
            "Check the spec after you edited it: structure, links and frontmatter. Returns each finding with its file.",
        ),
        "spec_feature" => change(
            "Work on one feature's files: status, read, write, task, check or close. `close` deletes them.",
        ),
        "spec_strategy" => {
            change("Read, replace or check one root spec file (`spec/...`, not `spec/features/`).")
        }
        "spec_lessons" => read("Read the lessons for one or more tags before you change an area."),
        "spec_list_specs" => read("List spec notes with their area, type and the code they cover."),
        "spec_scan_merges" => {
            read("Find facts in feature tech notes that still wait to be merged.")
        }
        "spec_trace" => read("Show which plan units are cited by commits and tests."),
        "spec_drift" => read("Find finished features whose documents were not cleaned up."),
        "spec_promote" => change(
            "Merge a feature's facts into the root spec. `done: true` deletes its documents.",
        ),
        "spec_export" => read("Return the spec as OpenSpec files. Writes nothing to disk."),
        "spec_import" => change("Import OpenSpec changes as feature folders."),
        "spec_reconcile" => {
            change("Preview (`dry_run: true`) or apply a merge of two stored spec branches.")
        }
        "spec_reconciliation_status" => read("Show the state of one spec merge."),
        "spec_reconciliation_read" => {
            read("Show both sides of one conflicting document in a spec merge.")
        }
        "spec_reconciliation_resolve" => {
            change("Submit the full resolution of a conflicting spec merge.")
        }
        "spec_refresh" => About {
            idempotent: true,
            ..add("Run the delayed spec merge check now (global-first projects).")
        },
        _ => read(""),
    }
}

/// The description of one parameter of an agent tool.
pub(super) fn parameter(name: &str) -> &'static str {
    match name {
        "paths" => "Files or folders, relative to the project root or absolute.",
        "state" => "Only lessons for this workflow state, such as `feature.impl`.",
        "agent" => "Only lessons for this agent.",
        "topic" => "Topic file, such as `shell`.",
        "text" => "The rule, at most 300 characters.",
        "description" => "What a new topic file is for.",
        "applies" => {
            "Paths or globs the rule governs. A new topic needs them, or no path finds the lesson."
        }
        "feature" => {
            "Feature name as spec_plan lists it, for example `login-form`. In spec_plan, leave it out to list all features."
        }
        "checkout" => {
            "Absolute path of the repository or worktree you are working in. Pass it when that is not the folder this server was started in."
        }
        "task" => "Task id exactly as spec_plan shows it, for example `Task 3`.",
        "step" => {
            "Position of the checkbox in the task, counted from 1, as spec_plan shows it. It can differ from a label such as \"Step 3b\"."
        }
        "step_text" => {
            "The step's text from spec_plan, or at least its first 12 characters. It guards against ticking the wrong step after the plan changed."
        }
        "done" => "true ticks the step (the default). false unticks it.",
        "project" => "Id of a registered spec project. Rarely needed.",
        "branch" => {
            "Stored spec branch of a global-first project. Rarely needed. Not together with `checkout`."
        }
        _ => "",
    }
}
