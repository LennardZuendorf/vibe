#![allow(clippy::unwrap_used, clippy::expect_used)]
//! `vibe task list` and `vibe task status`, through the real binary: real git worktrees, a
//! scratch store holding a hand-written registry, and cursors written straight to disk.
mod common;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::git::{git, init_repo};
use common::{Out, output};
use serde_json::{Value, json};
use vibe::paths::Paths;
use vibe::workspace::registry::{self, Entry, Repo, State};
use vibe_core::dirs::Env;
use vibe_core::testscratch::scratch;

struct Fx {
    base: PathBuf,
    /// Keeps the reservation alive; the owner above `base` would otherwise drop at the end
    /// of `new`, deleting the directory the fixture then uses (#175's trap).
    _owner: vibe_core::testscratch::Scratch,
}

impl Fx {
    fn new(name: &str) -> Fx {
        let owner = scratch("vibe", name);
        let base = fs::canonicalize(&*owner).unwrap();
        fs::create_dir_all(base.join("cwd")).unwrap();
        Fx {
            base,
            _owner: owner,
        }
    }

    fn store(&self) -> PathBuf {
        self.base.join("store")
    }

    fn paths(&self) -> Paths {
        let env = Env::new(
            [
                ("HOME".to_string(), self.base.display().to_string()),
                ("VIBE_STORE".to_string(), self.store().display().to_string()),
            ],
            false,
        );
        Paths::from_env(&env).unwrap()
    }

    fn vibe(&self, args: &[&str]) -> Out {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_vibe"));
        cmd.current_dir(self.base.join("cwd"))
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", &self.base)
            .env("VIBE_STORE", self.store())
            .env("VIBE_WORKSPACES", self.base.join("ws"))
            .env("LC_ALL", "C")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args(args);
        let o = output(&mut cmd).unwrap();
        Out {
            code: o.status.code().unwrap_or(-1),
            stdout: o.stdout,
            stderr: String::from_utf8_lossy(&o.stderr).into_owned(),
        }
    }

    /// A workspace `<base>/ws/<id>` with one worktree per name in `repos`, on `task/<id>`.
    fn workspace(&self, id: &str, repos: &[&str], state: State) -> Entry {
        let root = self.base.join("ws").join(id);
        fs::create_dir_all(&root).unwrap();
        let branch = format!("task/{id}");
        let repos = repos
            .iter()
            .map(|name| {
                let main = self.base.join("main").join(id).join(name);
                init_repo(&main);
                let path = root.join(name);
                git(
                    &main,
                    &["worktree", "add", "-b", &branch, path.to_str().unwrap()],
                );
                Repo {
                    name: (*name).to_string(),
                    project: format!("p-{name}"),
                    base: "main".to_string(),
                    path,
                    spec_mode: "repo-first".to_string(),
                    main_checkout: main,
                }
            })
            .collect();
        Entry {
            id: id.to_string(),
            root,
            branch,
            created: "2026-11-29T10:00:00Z".to_string(),
            state,
            repos,
        }
    }

    fn register(&self, entries: Vec<Entry>) {
        fs::create_dir_all(self.store()).unwrap();
        registry::update(&self.paths(), |reg| {
            reg.workspaces = entries;
            Ok(())
        })
        .unwrap();
    }
}

fn write_cursor(root: &Path, flow: &str, phase: &str, feature: &str) {
    let dir = root.join(".vibe/run/flow");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("state.json"),
        format!(
            "{{\"flow\":\"{flow}\",\"phase\":\"{phase}\",\"feature\":\"{feature}\",\"updated\":\"2026-11-29T10:00:00Z\"}}\n"
        ),
    )
    .unwrap();
}

fn write_ledger(root: &Path, lines: &[(&str, &str, &str)]) {
    let dir = root.join(".vibe/run/flow");
    fs::create_dir_all(&dir).unwrap();
    let text: String = lines
        .iter()
        .map(|(ts, from, to)| {
            format!(
                "{{\"ts\":\"{ts}\",\"kind\":\"transition\",\"from\":\"{from}\",\"to\":\"{to}\",\"feature\":\"x\"}}\n"
            )
        })
        .collect();
    fs::write(dir.join("ledger.jsonl"), text).unwrap();
}

fn json_of(out: &Out) -> Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("not JSON ({e}): {}", out.text()))
}

fn row<'a>(doc: &'a Value, id: &str) -> &'a Value {
    doc["workspaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == id)
        .unwrap_or_else(|| panic!("no row {id} in {doc}"))
}

#[test]
fn list_shows_idle_midflow_and_corrupt_rows() {
    let fx = Fx::new("st-three");
    let idle = fx.workspace("idle-one", &["api"], State::Ready);
    let mid = fx.workspace("mid-one", &["api"], State::Ready);
    let bad = fx.workspace("bad-one", &["api"], State::Ready);
    write_cursor(&mid.root, "feature", "impl", "login");
    fs::create_dir_all(bad.root.join(".vibe/run/flow")).unwrap();
    fs::write(bad.root.join(".vibe/run/flow/state.json"), "{not json").unwrap();
    fx.register(vec![idle, mid, bad]);

    let out = fx.vibe(&["task", "list"]);
    assert_eq!(out.code, 1, "{}{}", out.text(), out.stderr);
    let text = out.text();
    // The corrupt row does not hide the other two.
    assert!(text.contains("idle-one"), "{text}");
    assert!(text.contains("mid-one"), "{text}");
    assert!(text.contains("feature.impl"), "{text}");
    assert!(text.contains("login"), "{text}");
    assert!(text.contains("bad-one"), "{text}");
    assert!(
        text.contains("problem:") && text.contains("malformed"),
        "{text}"
    );

    let out = fx.vibe(&["task", "list", "--json"]);
    assert_eq!(out.code, 1);
    let doc = json_of(&out);
    assert_eq!(row(&doc, "idle-one")["flow"], "idle");
    assert_eq!(row(&doc, "idle-one")["problems"], json!([]));
    assert_eq!(row(&doc, "mid-one")["flow"], "feature");
    assert_eq!(row(&doc, "mid-one")["phase"], "impl");
    assert_eq!(row(&doc, "mid-one")["feature"], "login");
    assert_eq!(row(&doc, "bad-one")["flow"], "unknown");
    assert!(
        row(&doc, "bad-one")["problems"][0]
            .as_str()
            .unwrap()
            .contains("malformed")
    );
}

#[test]
fn list_counts_uncommitted_across_repos() {
    let fx = Fx::new("st-dirty");
    let ws = fx.workspace("two", &["api", "web"], State::Ready);
    fs::write(ws.repos[0].path.join("a.txt"), "x").unwrap();
    fs::write(ws.repos[0].path.join("b.txt"), "x").unwrap();
    fs::write(ws.repos[1].path.join("c.txt"), "x").unwrap();
    fx.register(vec![ws]);

    let out = fx.vibe(&["task", "status", "two", "--json"]);
    assert_eq!(out.code, 0, "{}{}", out.text(), out.stderr);
    let doc = json_of(&out);
    let r = row(&doc, "two");
    assert_eq!(r["uncommitted"], 3);
    assert_eq!(r["repos"][0]["name"], "api");
    assert_eq!(r["repos"][0]["uncommitted"], 2);
    assert_eq!(r["repos"][1]["uncommitted"], 1);
    assert_eq!(r["repos"][0]["branch"], "task/two");
    assert_eq!(r["repos"][0]["ahead"], 0);
    assert_eq!(r["repos"][0]["behind"], 0);

    let out = fx.vibe(&["task", "list"]);
    assert_eq!(out.code, 0);
    assert!(
        out.text()
            .lines()
            .any(|l| l.contains("two") && l.contains('3'))
    );
}

#[test]
fn ahead_and_behind_count_against_the_base() {
    let fx = Fx::new("st-ahead");
    let ws = fx.workspace("ab", &["api"], State::Ready);
    let repo = &ws.repos[0];
    fs::write(repo.path.join("one.txt"), "1").unwrap();
    common::git::commit_all(&repo.path, "task work");
    fs::write(repo.main_checkout.join("two.txt"), "2").unwrap();
    common::git::commit_all(&repo.main_checkout, "main moved");
    fs::write(repo.main_checkout.join("three.txt"), "3").unwrap();
    common::git::commit_all(&repo.main_checkout, "main moved again");
    fx.register(vec![ws]);

    let doc = json_of(&fx.vibe(&["task", "status", "ab", "--json"]));
    let r = &row(&doc, "ab")["repos"][0];
    assert_eq!(r["ahead"], 1, "{doc}");
    assert_eq!(r["behind"], 2, "{doc}");
}

#[test]
fn deleted_main_checkout_is_a_problem_row_not_a_crash() {
    let fx = Fx::new("st-gone");
    let ok = fx.workspace("fine", &["api"], State::Ready);
    let broken = fx.workspace("broken", &["api", "web"], State::Ready);
    fs::remove_dir_all(&broken.repos[0].main_checkout).unwrap();
    fs::remove_dir_all(&broken.repos[1].path).unwrap();
    fx.register(vec![broken, ok]);

    let out = fx.vibe(&["task", "list", "--json"]);
    assert_eq!(out.code, 1, "{}{}", out.text(), out.stderr);
    let doc = json_of(&out);
    let problems = row(&doc, "broken")["problems"].to_string();
    assert!(problems.contains("main checkout"), "{problems}");
    assert!(problems.contains("worktree"), "{problems}");
    assert!(
        problems.contains("api") && problems.contains("web"),
        "{problems}"
    );
    assert_eq!(row(&doc, "fine")["problems"], json!([]));
}

#[test]
fn missing_workspace_root_is_a_problem_row() {
    let fx = Fx::new("st-noroot");
    let ws = fx.workspace("lost", &["api"], State::Ready);
    fs::remove_dir_all(&ws.root).unwrap();
    fx.register(vec![ws]);

    let out = fx.vibe(&["task", "list", "--json"]);
    assert_eq!(out.code, 1);
    let doc = json_of(&out);
    assert!(
        row(&doc, "lost")["problems"].to_string().contains("root"),
        "{doc}"
    );
}

#[test]
fn status_lists_last_five_transitions() {
    let fx = Fx::new("st-trans");
    let ws = fx.workspace("tr", &["api"], State::Ready);
    write_cursor(&ws.root, "feature", "plan", "x");
    write_ledger(
        &ws.root,
        &[
            ("2026-11-20T10:00:00Z", "idle", "feature.design"),
            ("2026-11-21T10:00:00Z", "feature.design", "feature.plan"),
            ("2026-11-22T10:00:00Z", "feature.plan", "feature.design"),
            ("2026-11-23T10:00:00Z", "feature.design", "feature.plan"),
            ("2026-11-24T10:00:00Z", "feature.plan", "feature.impl"),
            ("2026-11-25T10:00:00Z", "feature.impl", "feature.verify"),
            ("2026-11-26T10:00:00Z", "feature.verify", "feature.impl"),
        ],
    );
    fx.register(vec![ws]);

    let doc = json_of(&fx.vibe(&["task", "status", "tr", "--json"]));
    let t = row(&doc, "tr")["transitions"].as_array().unwrap().clone();
    assert_eq!(t.len(), 5, "{t:?}");
    assert!(t[0].as_str().unwrap().contains("2026-11-22T10:00:00Z"));
    assert!(
        t[4].as_str().unwrap().contains("feature.verify")
            && t[4].as_str().unwrap().contains("feature.impl")
    );

    let out = fx.vibe(&["task", "status", "tr"]);
    assert_eq!(out.code, 0);
    let text = out.text();
    assert!(text.contains("2026-11-26T10:00:00Z"), "{text}");
    assert!(!text.contains("2026-11-20T10:00:00Z"), "{text}");
    assert!(text.contains("api") && text.contains("task/tr"), "{text}");
}

#[test]
fn age_comes_from_the_last_ledger_event_and_flags_stale() {
    let fx = Fx::new("st-stale");
    let old = fx.workspace("old", &["api"], State::Ready);
    write_ledger(
        &old.root,
        &[("2020-01-01T00:00:00Z", "idle", "feature.design")],
    );
    let fresh = fx.workspace("fresh", &["api"], State::Ready);
    // A ledger that carries no readable timestamp falls back to the file's mtime (now).
    let dir = fresh.root.join(".vibe/run/flow");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("ledger.jsonl"), "garbage\n").unwrap();
    fx.register(vec![old, fresh]);

    let doc = json_of(&fx.vibe(&["task", "list", "--json"]));
    let o = row(&doc, "old");
    assert!(o["age_days"].as_u64().unwrap() > 365, "{o}");
    assert_eq!(o["stale"], true);
    let f = row(&doc, "fresh");
    assert_eq!(f["age_days"], 0, "{f}");
    assert_eq!(f["stale"], false);
}

#[test]
fn incomplete_state_is_flagged() {
    let fx = Fx::new("st-incomplete");
    let ws = fx.workspace("half", &["api"], State::Creating);
    fx.register(vec![ws]);

    let doc = json_of(&fx.vibe(&["task", "list", "--json"]));
    assert_eq!(row(&doc, "half")["state"], "incomplete");
    let out = fx.vibe(&["task", "list"]);
    assert!(out.text().contains("incomplete"), "{}", out.text());
}

#[test]
fn one_workspace_cursor_is_never_read_for_another() {
    let fx = Fx::new("st-isolated");
    let a = fx.workspace("aaa", &["api"], State::Ready);
    let b = fx.workspace("bbb", &["api"], State::Ready);
    write_cursor(&a.root, "feature", "impl", "only-a");
    fx.register(vec![a, b]);

    let doc = json_of(&fx.vibe(&["task", "list", "--json"]));
    assert_eq!(row(&doc, "aaa")["feature"], "only-a");
    assert_eq!(row(&doc, "bbb")["flow"], "idle");
    assert_eq!(row(&doc, "bbb")["feature"], Value::Null);
}

#[test]
fn json_matches_schema_fixture() {
    let fx = Fx::new("st-json");
    let ws = fx.workspace("shape", &["api"], State::Ready);
    write_cursor(&ws.root, "feature", "impl", "login");
    write_ledger(
        &ws.root,
        &[("2026-11-24T10:00:00Z", "idle", "feature.design")],
    );
    fx.register(vec![ws]);

    let doc = json_of(&fx.vibe(&["task", "status", "--json"]));
    let contracts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../contracts");
    let golden: Value = serde_json::from_str(
        &fs::read_to_string(contracts.join("fixtures/task-status/status/valid/full.json")).unwrap(),
    )
    .unwrap();
    let schema: Value = serde_json::from_str(
        &fs::read_to_string(contracts.join("task-status.schema.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(doc["v"], 1);
    let mut legacy = doc.clone();
    for row in legacy["workspaces"].as_array_mut().unwrap() {
        row.as_object_mut().unwrap().retain(|key, _| {
            schema["$defs"]["workspace"]["required"]
                .as_array()
                .unwrap()
                .iter()
                .any(|field| field == key)
        });
        for repo in row["repos"].as_array_mut().unwrap() {
            repo.as_object_mut().unwrap().retain(|key, _| {
                schema["$defs"]["repo"]["required"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|field| field == key)
            });
        }
    }
    assert_eq!(same_shape(&legacy, &golden, "$"), Vec::<String>::new());
    // Every field the schema requires is present in the output.
    let required = |def: &str| -> Vec<String> {
        schema["$defs"][def]["required"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect()
    };
    for key in required("status") {
        assert!(doc.get(&key).is_some(), "status lacks {key}");
    }
    for key in required("workspace") {
        assert!(row(&doc, "shape").get(&key).is_some(), "row lacks {key}");
    }
    for key in required("repo") {
        assert!(
            row(&doc, "shape")["repos"][0].get(&key).is_some(),
            "repo lacks {key}"
        );
    }
}

/// Differences in object keys and JSON types between `got` and the golden `want`; `null` in
/// the golden matches any type (an optional field), and arrays compare their first element.
fn same_shape(got: &Value, want: &Value, at: &str) -> Vec<String> {
    let mut out = Vec::new();
    match (got, want) {
        (Value::Object(g), Value::Object(w)) => {
            for key in w.keys() {
                match g.get(key) {
                    None => out.push(format!("{at}.{key}: missing")),
                    Some(v) => out.extend(same_shape(v, &w[key], &format!("{at}.{key}"))),
                }
            }
            for key in g.keys().filter(|k| !w.contains_key(*k)) {
                out.push(format!("{at}.{key}: not in the golden"));
            }
        }
        (Value::Array(g), Value::Array(w)) => {
            if let (Some(g0), Some(w0)) = (g.first(), w.first()) {
                out.extend(same_shape(g0, w0, &format!("{at}[0]")));
            }
        }
        (_, Value::Null) => {}
        (g, w) if std::mem::discriminant(g) == std::mem::discriminant(w) => {}
        (g, w) => out.push(format!("{at}: got {g}, golden {w}")),
    }
    out
}

#[test]
fn empty_registry_prints_nothing_exit_0() {
    let fx = Fx::new("st-empty");
    let out = fx.vibe(&["task", "list"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(out.text(), "");
    let out = fx.vibe(&["task", "list", "--json"]);
    assert_eq!(out.code, 0);
    assert_eq!(json_of(&out), json!({"v": 1, "workspaces": []}));
}

#[test]
fn unknown_id_and_corrupt_registry_exit_1() {
    let fx = Fx::new("st-errors");
    fx.register(vec![fx.workspace("known", &["api"], State::Ready)]);
    let out = fx.vibe(&["task", "status", "nope"]);
    assert_eq!(out.code, 1);
    assert!(out.stderr.starts_with("vibe: "), "{}", out.stderr);
    assert!(out.stderr.contains("nope"));

    fs::write(fx.store().join("workspaces.json"), "{broken").unwrap();
    let out = fx.vibe(&["task", "list"]);
    assert_eq!(out.code, 1);
    assert!(out.stderr.starts_with("vibe: "), "{}", out.stderr);
    assert_eq!(
        fs::read_to_string(fx.store().join("workspaces.json")).unwrap(),
        "{broken"
    );
}

// Task 2: inspect the pinned selection from an unrelated checkout and after it goes offline.
#[test]
fn task_to_pr_status_uses_pinned_paths_without_mutation() {
    let fx = common::ws::Fx::new("register-status");
    let main = fx.registered_unique("api", "api", false, "global-first");
    let linked = fx.base.join("linked");
    git(
        &main,
        &[
            "worktree",
            "add",
            "-b",
            "arbitrary",
            linked.to_str().unwrap(),
        ],
    );
    let brief = fx.base.join("source");
    fs::write(&brief, "private fixture brief").unwrap();
    let out = fx.vibe(
        &fx.plain_dir(),
        &[
            "task",
            "register",
            "alpha",
            "--checkout",
            linked.to_str().unwrap(),
            "--base",
            "main",
            "--project",
            "api",
            "--feature",
            "alpha",
            "--brief-file",
            brief.to_str().unwrap(),
        ],
    );
    assert_eq!(out.code, 0, "{}", out.stderr);
    let list = fx.vibe(&main, &["spec", "project", "list"]);
    let project = json_of(&list)["projects"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let spec_branch = fx.vibe(
        &main,
        &[
            "spec",
            "branch",
            "init",
            "arbitrary",
            "--from",
            "main",
            "--project",
            &project,
        ],
    );
    assert_eq!(spec_branch.code, 0, "{}", spec_branch.stderr);
    let registry = fx.store().join("workspaces.json");
    let bytes = fs::read(&registry).unwrap();
    write_cursor(&linked, "feature", "design", "alpha");
    let index = PathBuf::from(
        git(
            &linked,
            &["rev-parse", "--path-format=absolute", "--git-path", "index"],
        )
        .trim(),
    );
    let index_bytes = fs::read(&index).unwrap();
    let snapshot = common::ws::snapshot(&linked);
    let refs = git(&main, &["show-ref"]);
    let query = |args: &[&str]| fx.vibe(&main, args);
    let status = query(&["task", "status", "alpha", "--json"]);
    let list = query(&["task", "list", "--json"]);
    assert_eq!(status.code, 0, "{}", status.stderr);
    assert_eq!(list.code, 0, "{}", list.stderr);
    assert_eq!(status.stdout, list.stdout);
    assert!(!status.text().contains("private fixture brief"));
    let doc = json_of(&status);
    let alpha = row(&doc, "alpha");
    assert_eq!(alpha["flow_root"], linked.to_str().unwrap());
    assert_eq!(alpha["ownership"], "external");
    assert_eq!(alpha["phase"], "design");
    assert_eq!(alpha["next_action"], Value::Null);
    assert_eq!(alpha["repos"][0]["uncommitted_known"], true);
    let private = alpha["registration"]["source"]["path"].as_str().unwrap();
    assert_eq!(
        fs::read_to_string(private).unwrap(),
        "private fixture brief"
    );
    fs::remove_file(&brief).unwrap();
    assert_eq!(
        query(&["task", "status", "alpha", "--json"]).stdout,
        status.stdout
    );
    let journals = fx.store().join("spec/projects").join(&project);
    let state: Value =
        serde_json::from_slice(&fs::read(journals.join("project.json")).unwrap()).unwrap();
    let stored = state["branches"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["code_ref"] == "refs/heads/arbitrary")
        .unwrap();
    let journal = journals.join(format!(
        "transaction-{}.json",
        stored["id"].as_str().unwrap()
    ));
    fs::write(&journal, b"{}").unwrap();
    let stores = common::ws::snapshot(&fx.store());
    let pending = query(&["task", "list", "--json"]);
    assert_eq!(pending.code, 1, "{}", pending.stderr);
    let pending_doc = json_of(&pending);
    assert_eq!(
        row(&pending_doc, "alpha")["spec"]["problem"]["code"],
        "recovery_required"
    );
    assert_eq!(common::ws::snapshot(&fx.store()), stores);
    fs::remove_file(journal).unwrap();
    fs::write(private, "changed snapshot").unwrap();
    assert_eq!(query(&["task", "status", "alpha", "--json"]).code, 1);
    assert_eq!(fs::read_to_string(private).unwrap(), "changed snapshot");
    fs::write(private, "private fixture brief").unwrap();
    assert_eq!(common::ws::snapshot(&linked), snapshot);
    assert_eq!(fs::read(&index).unwrap(), index_bytes);
    assert_eq!(git(&main, &["show-ref"]), refs);
    git(&linked, &["switch", "-c", "wrong-branch"]);
    let switched = query(&["task", "list", "--json"]);
    assert_eq!(switched.code, 1, "{}", switched.stderr);
    let switched_doc = json_of(&switched);
    assert_eq!(row(&switched_doc, "alpha")["phase"], "unknown");
    fs::rename(&linked, fx.base.join("moved")).unwrap();
    let missing = query(&["task", "status", "alpha", "--json"]);
    assert_eq!(missing.code, 1, "{}", missing.stderr);
    let doc = json_of(&missing);
    let alpha = row(&doc, "alpha");
    assert_eq!(doc["workspaces"].as_array().unwrap().len(), 1);
    assert_eq!(alpha["phase"], "unknown");
    assert_eq!(alpha["repos"][0]["checkout"], linked.to_str().unwrap());
    assert_eq!(alpha["repos"][0]["uncommitted"], 0);
    assert_eq!(alpha["repos"][0]["uncommitted_known"], false);
    assert_eq!(alpha["repos"][0]["head"], Value::Null);
    assert_eq!(fs::read(&registry).unwrap(), bytes);

    let issue = fx.vibe(
        &fx.plain_dir(),
        &[
            "task",
            "register",
            "issue",
            "--checkout",
            main.to_str().unwrap(),
            "--base",
            "main",
            "--project",
            "api",
            "--feature",
            "beta",
            "--issue",
            "https://github.com/example/project/issues/42",
        ],
    );
    assert_eq!(issue.code, 0, "{}", issue.stderr);
    let resuming = query(&["task", "status", "issue", "--json"]);
    let doc = json_of(&resuming);
    assert_eq!(
        row(&doc, "issue")["registration"]["source"],
        json!({
            "kind": "github-issue", "owner": "example", "repo": "project", "number": 42,
        })
    );
    assert_eq!(row(&doc, "issue")["flow"], "idle");
}

// Task 2: reading a promisor checkout cannot fetch unavailable base objects.
#[test]
fn task_to_pr_status_does_not_fetch_promised_objects() {
    use common::ws::{Fx, files_under};
    let fx = Fx::new("read-promisor-checkout");
    let origin = fx.base.join("origin");
    init_repo(&origin);
    git(&origin, &["config", "uploadpack.allowFilter", "true"]);
    git(
        &origin,
        &["config", "uploadpack.allowAnySHA1InWant", "true"],
    );
    git(&origin, &["switch", "-c", "unselected"]);
    git(
        &origin,
        &["commit", "--allow-empty", "-m", "unselected base"],
    );
    let missing = git(&origin, &["rev-parse", "HEAD"]);
    let missing = missing.trim();
    git(&origin, &["switch", "main"]);
    let code = fx.base.join("code");
    git(
        &fx.base,
        &[
            "clone",
            "--filter=blob:none",
            "--single-branch",
            "--no-tags",
            &format!("file://{}", origin.display()),
            code.to_str().unwrap(),
        ],
    );
    let create = fx.vibe(
        &code,
        &[
            "spec",
            "project",
            "init",
            "--mode",
            "global-first",
            "--name",
            "promisor",
        ],
    );
    assert_eq!(create.code, 0, "{}", create.stderr);
    let reg = fx.vibe(
        &fx.plain_dir(),
        &[
            "task",
            "register",
            "promisor",
            "--checkout",
            code.to_str().unwrap(),
            "--base",
            "main",
            "--feature",
            "alpha",
            "--project",
            "promisor",
        ],
    );
    assert_eq!(reg.code, 0, "{}", reg.stderr);
    fx.edit_entry("promisor", |entry| {
        entry["repos"][0]["base"] = json!(missing);
        entry["registration"]["base_commit"] = json!(missing);
        entry["registration"]["base_ref"] = Value::Null;
    });
    let packs = code.join(".git/objects/pack");
    let before = files_under(&packs);
    let index = fs::read(code.join(".git/index")).unwrap();
    let unavailable = Command::new("git")
        .current_dir(&code)
        .env("GIT_NO_LAZY_FETCH", "1")
        .args(["cat-file", "-e", missing])
        .output()
        .unwrap();
    assert!(!unavailable.status.success(), "fixture base must be absent");
    let status = fx.vibe(&fx.plain_dir(), &["task", "status", "promisor", "--json"]);
    assert_eq!(status.code, 1, "{} {}", status.text(), status.stderr);
    let doc = json_of(&status);
    assert_eq!(row(&doc, "promisor")["repos"][0]["ahead"], Value::Null);
    assert_eq!(files_under(&packs), before);
    assert_eq!(fs::read(code.join(".git/index")).unwrap(), index);

    // Check the fixture is discriminating: unguarded Git really does fetch.
    let fetched = Command::new("git")
        .current_dir(&code)
        .env_remove("GIT_NO_LAZY_FETCH")
        .args([
            "rev-list",
            "--left-right",
            "--count",
            &format!("{missing}...HEAD"),
        ])
        .output()
        .unwrap();
    assert!(
        fetched.status.success(),
        "{}",
        String::from_utf8_lossy(&fetched.stderr)
    );
    assert_ne!(files_under(&packs), before);
}

// Task 3: pending binding recovery remains visible from outside the checkout.
#[test]
fn task_to_pr_unit_completion_is_current_and_resumable() {
    let fx = common::ws::Fx::new("guided-task-projection");
    let code = fx.registered_unique("api", "api", false, "global-first");
    let registered = fx.vibe(
        &fx.plain_dir(),
        &[
            "task",
            "register",
            "alpha",
            "--checkout",
            code.to_str().unwrap(),
            "--base",
            "main",
            "--project",
            "api",
            "--feature",
            "alpha",
        ],
    );
    assert_eq!(registered.code, 0, "{}", registered.stderr);
    let initial = json_of(&registered);
    assert_eq!(row(&initial, "alpha")["guided"]["status"], "reserved");
    assert_eq!(
        row(&initial, "alpha")["guided"]["bind"]["expected_fingerprint"],
        "absent"
    );
    let runtime = code.join(".vibe/run/flow");
    fs::create_dir_all(&runtime).unwrap();
    let marker = runtime.join("guided.marker.json");
    fs::write(&marker, b"{}\n").unwrap();
    let registry = fs::read(fx.store().join("workspaces.json")).unwrap();
    let status = fx.vibe(&fx.plain_dir(), &["task", "status", "alpha", "--json"]);
    assert_eq!(status.code, 1, "{}", status.stderr);
    let pending = json_of(&status);
    assert_eq!(
        row(&pending, "alpha")["guided"]["status"],
        "pending_recovery"
    );
    assert_eq!(fs::read(&marker).unwrap(), b"{}\n");
    assert_eq!(
        fs::read(fx.store().join("workspaces.json")).unwrap(),
        registry
    );
    assert!(!runtime.join("state.json").exists());
}

// Task 3: model a lost bind reply with a durable Flow fixture, then use the real
// Task CAS and real terminal writer. The production activation gate stays closed.
#[cfg(unix)]
#[test]
fn task_to_pr_task_attachment_and_release_preserve_history() {
    let fx = common::ws::Fx::new("guided-task-attachment");
    let code = fx.registered_unique("api", "api", false, "global-first");
    let selector = fx.vibe(&code, &["spec", "project", "list"]);
    let selector = json_of(&selector);
    let project = selector["projects"][0]["id"].as_str().unwrap();
    let spec = |args: &[&str], input: Option<&str>| {
        use std::{io::Write, process::Stdio};
        let root = code.to_str().unwrap();
        let mut command = fx.command(&code);
        command
            .args(["spec", "--project", project, "--checkout", root, "feature"])
            .args(args);
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        if let Some(input) = input {
            child
                .stdin
                .take()
                .unwrap()
                .write_all(input.as_bytes())
                .unwrap();
        }
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    let root = code.to_str().unwrap();
    let preview = || {
        spec(
            &[
                "preview",
                "alpha",
                "--expect-branch",
                "main",
                "--flow-root",
                root,
                "--json",
            ],
            None,
        )
    };
    let design_path = "superpowers/specs/2026-12-15-alpha-design.md";
    let plan_path = "superpowers/plans/2026-12-15-alpha.md";
    let design_text = "# Alpha design\n";
    let plan_text = "# Alpha plan\n\n### Task 1: one\n\n`one.txt`\n\n`test -s one.txt`\n\n### Task 2: two\n\n`two.txt`\n\n`test -s two.txt`\n";
    let create = |kind, path, body| {
        let expected = preview();
        spec(
            &[
                "create",
                "alpha",
                "--expect-branch",
                "main",
                "--flow-root",
                root,
                "--kind",
                kind,
                "--path",
                path,
                "--expect-revision",
                expected["revision"].as_str().unwrap(),
            ],
            Some(body),
        )
    };
    create("design", design_path, design_text);
    create("plan", plan_path, plan_text);
    let approved_artifacts = preview();
    let fingerprint_bytes = |kind: &str, bytes: &[u8]| {
        let mut input = kind.as_bytes().to_vec();
        input.push(0);
        input.extend_from_slice(bytes);
        vibe_flow::candidate::digest(&code, &input).unwrap()
    };
    let mut requirements =
        serde_json::to_vec(&approved_artifacts["requirements"]["source"]).unwrap();
    requirements.push(b'\n');
    let head = git(&code, &["rev-parse", "HEAD"]).trim().to_owned();
    for file in ["one.txt", "two.txt"] {
        fs::write(code.join(file), "passing candidate").unwrap();
        assert!(
            Command::new("test")
                .current_dir(&code)
                .args(["-s", file])
                .status()
                .unwrap()
                .success()
        );
    }
    let one = json!([{"id":"check-one","argv":["test","-s","one.txt"],"exit":0}]);
    let two = json!([{"id":"check-two","argv":["test","-s","two.txt"],"exit":0}]);

    let register = |id| {
        fx.vibe(
            &fx.plain_dir(),
            &[
                "task",
                "register",
                id,
                "--checkout",
                code.to_str().unwrap(),
                "--base",
                "main",
                "--project",
                "api",
                "--feature",
                "alpha",
            ],
        )
    };
    let registered = register("alpha");
    assert_eq!(registered.code, 0, "{}", registered.stderr);
    let bind = row(&json_of(&registered), "alpha")["guided"]["bind"].clone();
    assert!(bind.is_object());
    let ctx = &bind["context"];
    let reservation = bind["reservation_id"].as_str().unwrap();
    let run_id = "guided-fixture";
    write_cursor(&code, "feature", "verify", "alpha");
    let paths =
        vibe_flow::paths::FlowPaths::resolve(Some(&code), None, &code, &vibe_flow::paths::Process)
            .with_embedded(vibe::payload::flow_embedding());
    let fingerprint = vibe_flow::guided::fingerprint(&paths).unwrap();
    let cursor = paths.cursor_path();
    let claim =
        json!({"v":1,"task_id":"alpha","reservation_id":reservation,"run_id":run_id,"root":code});
    let approval = json!({
        "id":"approval-fixture",
        "artifacts":{"design":approved_artifacts["design"],"plan":approved_artifacts["plan"],
            "requirements":approved_artifacts["requirements"]["digest"]},
        "plan_bytes":fingerprint_bytes("approved-plan",plan_text.as_bytes()),
        "requirements_bytes":fingerprint_bytes("approved-requirements",&requirements),
        "units":[{"id":"Task 1","paths":["one.txt"],"checks":one},{"id":"Task 2","paths":["two.txt"],"checks":two}],
    });
    let binding = json!({
        "v":1,"task_id":"alpha","reservation_id":reservation,"run_id":run_id,
        "context":ctx,"checkout":ctx["identity"],"cursor_fingerprint":fingerprint,
        "revision":7,"approval":approval,"attempt":null,"rework_count":0,"verify_epoch":1,
        "terminal":false,"accepted":{
                        "Task 1":{"id":"accepted-one","unit":"Task 1","revision":4,"attempt_id":"attempt-one",
                "approval_id":"approval-fixture","run_id":run_id,"candidate":{"head":head},"checks":one},
            "Task 2":{"id":"accepted-two","unit":"Task 2","revision":6,"attempt_id":"attempt-two",
                "approval_id":"approval-fixture","run_id":run_id,"candidate":{"head":head},"checks":two}
        }
    });
    fs::write(
        cursor.with_file_name("guided.marker.json"),
        claim.to_string(),
    )
    .unwrap();
    fs::write(
        cursor.with_file_name("guided.binding.json"),
        binding.to_string(),
    )
    .unwrap();
    let registry = fx.store().join("workspaces.json");
    let original = fs::read(&registry).unwrap();
    let reported = fx.vibe(&fx.plain_dir(), &["task", "status", "alpha", "--json"]);
    assert_eq!(reported.code, 0, "{}", reported.stderr);
    let doc = json_of(&reported);
    assert_eq!(row(&doc, "alpha")["guided"]["attached"], false);
    let current = &row(&doc, "alpha")["guided"];
    assert_eq!(current["approval_current"], true);
    assert_eq!(current["progress"]["accepted"], 2);
    assert_eq!(current["progress"]["units"][0]["status"], "accepted");
    assert_eq!(current["progress"]["units"][1]["checks"], two);
    let saved_binding = fs::read(cursor.with_file_name("guided.binding.json")).unwrap();
    spec(
        &[
            "write",
            "alpha",
            design_path,
            "--expect",
            approved_artifacts["design"]["revision"].as_str().unwrap(),
            "--json",
        ],
        Some("# Changed Alpha design\n"),
    );
    let stale = fx.vibe(&fx.plain_dir(), &["task", "status", "alpha", "--json"]);
    assert_eq!(stale.code, 0, "{}", stale.stderr);
    let stale = json_of(&stale);
    assert_eq!(row(&stale, "alpha")["guided"]["approval_current"], false);
    assert_eq!(
        fs::read(cursor.with_file_name("guided.binding.json")).unwrap(),
        saved_binding
    );
    let progress = &row(&stale, "alpha")["guided"]["progress"];
    assert_eq!(progress["accepted"], 0);
    assert_eq!(progress["recorded"], 2);
    assert_eq!(progress["units"][0]["status"], "stale");
    assert_eq!(progress["units"][1]["status"], "stale");
    assert_eq!(progress["units"][0]["id"], "accepted-one");
    assert_eq!(fs::read(&registry).unwrap(), original);
    let wrong = fx.vibe(
        &fx.plain_dir(),
        &["task", "flow", "alpha", "attach", "--run", "unrelated"],
    );
    assert_ne!(wrong.code, 0);
    assert_eq!(fs::read(&registry).unwrap(), original);
    let attach = || fx.vibe(&fx.plain_dir(), &["task", "flow", "alpha", "attach"]);
    assert_eq!(attach().code, 0);
    let attached = fs::read(&registry).unwrap();
    assert_ne!(attached, original);
    assert_eq!(attach().code, 0);
    assert_eq!(fs::read(&registry).unwrap(), attached);
    assert_ne!(register("alpha-next").code, 0);
    let guarded = fx.vibe(
        &fx.plain_dir(),
        &[
            "task",
            "unit",
            "alpha",
            "complete",
            "Task 2",
            "--attempt",
            "attempt-two",
            "--expect-revision",
            "7",
        ],
    );
    assert_ne!(guarded.code, 0);
    assert!(guarded.stderr.contains("strategy"));
    assert_eq!(fs::read(&registry).unwrap(), attached);

    let abort = vibe_flow::guided::advance(
        &paths,
        &vibe_flow::guided::AdvanceRequest {
            run_id: run_id.into(),
            expected_revision: 7,
            expected_fingerprint: fingerprint,
            target: "idle".into(),
            approval: None,
            rework: None,
        },
    )
    .unwrap();
    assert_eq!(abort.state, "idle");
    // Interruption after Flow releases but before the Task CAS leaves the
    // external registration occupied until the Task operation is resumed.
    vibe_flow::guided::release(&paths, None, Some(run_id), true).unwrap();
    assert_ne!(register("alpha-next").code, 0);
    let release = || {
        fx.vibe(
            &fx.plain_dir(),
            &[
                "task",
                "flow",
                "alpha",
                "release",
                "--run",
                run_id,
                "--reconciled",
            ],
        )
    };
    let released = release();
    assert_eq!(released.code, 0, "{}", released.stderr);
    let receipt = fs::read(&registry).unwrap();
    assert_eq!(release().code, 0);
    assert_eq!(fs::read(&registry).unwrap(), receipt);
    let next = register("alpha-next");
    assert_eq!(next.code, 0, "{}", next.stderr);
    let next_json = json_of(&next);
    let second = &row(&next_json, "alpha-next")["guided"]["bind"];
    let next_context = &second["context"];
    let next_reservation = &second["reservation_id"];
    write_cursor(&code, "feature", "design", "alpha");
    let next_fingerprint = vibe_flow::guided::fingerprint(&paths).unwrap();
    let next_claim = json!({
        "v":1,"task_id":"alpha-next","reservation_id":next_reservation,"run_id":"guided-next","root":code,
    });
    let next_binding = json!({
        "v":1,"task_id":"alpha-next","reservation_id":next_reservation,"run_id":"guided-next",
        "context":next_context,"checkout":next_context["identity"],"cursor_fingerprint":next_fingerprint,
        "revision":0,"approval":null,"attempt":null,"rework_count":0,"verify_epoch":0,
        "terminal":false,"accepted":{},
    });
    fs::write(
        cursor.with_file_name("guided.marker.json"),
        next_claim.to_string(),
    )
    .unwrap();
    fs::write(
        cursor.with_file_name("guided.binding.json"),
        next_binding.to_string(),
    )
    .unwrap();
    write_ledger(&code, &[("2026-12-01T10:00:00Z", "idle", "feature.design")]);
    let old = fx.vibe(&fx.plain_dir(), &["task", "status", "alpha", "--json"]);
    assert_eq!(old.code, 0, "{}", old.stderr);
    let doc = json_of(&old);
    assert_eq!(row(&doc, "alpha")["guided"]["run_id"], run_id);
    assert_eq!(row(&doc, "alpha")["guided"]["status"], "released");
    assert_eq!(row(&doc, "alpha")["guided"]["attached"], true);
    assert_eq!(row(&doc, "alpha")["phase"], "idle");
    assert!(
        row(&doc, "alpha")["transitions"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

// A registration that never bound a Flow run holds no run, no delivery effect and
// no approval, so releasing it is the inverse of `task register`. It has to work
// while guided activation stays strategy-closed: otherwise a registration made by
// mistake keeps the checkout's branch reserved against every later task, and no
// command gives it back.
#[cfg(unix)]
#[test]
fn task_to_pr_unbound_registration_is_released_by_the_task_that_made_it() {
    let fx = common::ws::Fx::new("guided-unbound-release");
    let code = fx.registered_unique("api", "api", false, "global-first");
    let code = code.to_str().unwrap();
    let register = |id: &str| {
        fx.vibe(
            &fx.plain_dir(),
            &[
                "task",
                "register",
                id,
                "--checkout",
                code,
                "--base",
                "main",
                "--project",
                "api",
                "--feature",
                id,
            ],
        )
    };
    let first = register("alpha");
    assert_eq!(first.code, 0, "{}", first.stderr);
    let reserved = register("beta");
    assert_ne!(reserved.code, 0);
    assert!(
        reserved.stderr.contains("alpha"),
        "the refusal must name the task holding the checkout: {}",
        reserved.stderr
    );

    let mislabelled = fx.vibe(
        &fx.plain_dir(),
        &["task", "flow", "alpha", "release", "--run", "no-such-run"],
    );
    assert_ne!(mislabelled.code, 0);
    assert!(fx.has_entry("alpha"));

    let released = fx.vibe(&fx.plain_dir(), &["task", "flow", "alpha", "release"]);
    assert_eq!(released.code, 0, "{}", released.stderr);
    let doc = json_of(&released);
    assert_eq!(doc["status"], "unregistered");
    assert_eq!(doc["task_id"], "alpha");
    assert!(!fx.has_entry("alpha"));

    let freed = register("beta");
    assert_eq!(freed.code, 0, "{}", freed.stderr);
}
