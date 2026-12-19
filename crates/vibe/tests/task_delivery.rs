#![allow(clippy::unwrap_used)]
//! Task 5. Exercise the installed CLI's fail-closed delivery surface.
use std::process::{Command, Output};

fn vibe(args: &[&str]) -> Output {
    let scratch = vibe_core::testscratch::scratch("vibe", "task-delivery-cli");
    Command::new(env!("CARGO_BIN_EXE_vibe"))
        .current_dir(scratch.as_ref())
        .env("VIBE_STORE", scratch.join("store"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn task_to_pr_delivery_checks_actual_identity_and_consent() {
    let output = vibe(&["task", "pr", "example", "push", "--head", "abc"]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--attestation"), "{stderr}");

    let output = vibe(&[
        "task",
        "pr",
        "example",
        "push",
        "--head",
        "abc",
        "--preview",
    ]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(stderr.contains("no workspace"), "{stderr}");
}

#[test]
fn task_to_pr_delivery_push_is_conditional() {
    let output = vibe(&["task", "pr", "example", "push", "--help"]);
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        help.contains("--head") && help.contains("--attestation"),
        "{help}"
    );
    assert!(
        !help.contains("--force") && !help.contains("--remote"),
        "{help}"
    );
}

#[test]
fn task_to_pr_delivery_abort_serializes_admission() {
    let output = vibe(&[
        "task",
        "pr",
        "example",
        "draft",
        "--head",
        "abc",
        "--attestation",
        "{}",
    ]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("strategy disposition"), "{stderr}");
}

#[test]
fn task_to_pr_delivery_reconciles_without_replaying() {
    for verb in ["prepare-commit", "observe-commit", "reconcile"] {
        let output = vibe(&["task", "pr", "example", verb, "--help"]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[cfg(unix)]
mod delivery_fixture {
    use serde_json::{Value, json};
    use std::{
        fs,
        os::unix::fs::{MetadataExt, PermissionsExt},
        path::{Path, PathBuf},
        process::Command,
    };

    struct Fixture {
        _scratch: vibe_core::testscratch::Scratch,
        root: PathBuf,
        repo: PathBuf,
        registry: PathBuf,
        permit: PathBuf,
        base: String,
        head: String,
    }

    fn git(repo: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .current_dir(repo)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    impl Fixture {
        fn new() -> Self {
            let scratch = vibe_core::testscratch::scratch("vibe", "delivery-protocol");
            let root = scratch.canonicalize().unwrap();
            let repo = root.join("repo");
            for path in [
                &repo,
                &root.join("bin"),
                &root.join("store"),
                &repo.join(".vibe/run/flow"),
            ] {
                fs::create_dir_all(path).unwrap();
            }
            git(&repo, &["init", "--initial-branch=main"]);
            let commit = |text| {
                fs::write(repo.join("code"), text).unwrap();
                git(&repo, &["add", "code"]);
                git(
                    &repo,
                    &[
                        "-c",
                        "user.name=Fixture",
                        "-c",
                        "user.email=fixture@example.invalid",
                        "-c",
                        "commit.gpgsign=false",
                        "commit",
                        "-m",
                        text,
                    ],
                );
                git(&repo, &["rev-parse", "HEAD"])
            };
            let base = commit("before");
            git(&repo, &["switch", "-c", "topic"]);
            let head = commit("after");
            let registry = root.join("store/workspaces.json");
            let permit = repo.join(".vibe/run/flow/guided.effect.json");
            let fx = Self {
                _scratch: scratch,
                root,
                repo,
                registry,
                permit,
                base,
                head,
            };
            fx.script("gh","#!/bin/sh\n[ \"$*\" = 'auth token --hostname github.com' ] || exit 10\nprintf 'fixture-token\\n'\n");
            fx.script("curl",r#"#!/bin/sh
set -eu
for last do :; done
config=$(cat)
case "$last:$config" in
  */graphql:*query*reviewThreads*) ;;
  *data-binary*) printf '%s\n' WRITE >> "$FIXTURE_LOG"; exit 11;;
esac
printf '%s\n' "$last" >> "$FIXTURE_LOG"
case "$last" in
  */user) response='{"id":7,"login":"user","type":"User"}';;
  */repos/user/sample) response='{"id":1,"full_name":"user/sample","default_branch":"main","archived":false,"disabled":false}';;
  */git/ref/heads/main) response=$(printf '{"ref":"refs/heads/main","object":{"sha":"%s","type":"commit"}}' "$FIXTURE_BASE");;
  */git/ref/heads/topic) response=$(printf '{"ref":"refs/heads/topic","object":{"sha":"%s","type":"commit"}}' "$FIXTURE_TIP");;
  */pulls\?*) response=$(cat "$FIXTURE_ROUTES/pulls");;
  */pulls/42) response=$(cat "$FIXTURE_ROUTES/draft");;
  */issues/42/comments\?*) response=$(cat "$FIXTURE_ROUTES/summary");;
  */pulls/42/comments\?*) response=$(cat "$FIXTURE_ROUTES/reply");;
  */pulls/comments/70) response=$(cat "$FIXTURE_ROUTES/source");;
  */graphql) response=$(cat "$FIXTURE_ROUTES/threads");;
  *) exit 12;;
esac
printf 'HTTP/2 200\r\n\r\n%s' "$response"
"#);
            fx
        }

        fn script(&self, name: &str, text: &str) {
            let path = self.root.join("bin").join(name);
            fs::write(&path, text).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        }

        fn command(&self, args: &[&str], tip: &str) -> (std::process::ExitStatus, Value, String) {
            let path = format!(
                "{}:/usr/bin:/bin:/opt/homebrew/bin",
                self.root.join("bin").display()
            );
            let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
                .env_clear()
                .current_dir(&self.root)
                .env("HOME", &self.root)
                .env("PATH", path)
                .env("VIBE_STORE", self.root.join("store"))
                .env("FIXTURE_LOG", self.root.join("calls"))
                .env("FIXTURE_ROUTES", &self.root)
                .env("FIXTURE_BASE", &self.base)
                .env("FIXTURE_TIP", tip)
                .args(args)
                .output()
                .unwrap();
            (
                out.status,
                serde_json::from_slice(&out.stdout).unwrap_or_default(),
                String::from_utf8_lossy(&out.stderr).into_owned(),
            )
        }

        fn seed(&self, admitted: bool, saved: bool) -> Value {
            let dir = |path: &Path| {
                let stat = fs::metadata(path).unwrap();
                json!({"path":path,"device":stat.dev(),"inode":stat.ino()})
            };
            let git_dir = self.repo.join(".git");
            let key = "1234567890123456789012345678901234567890";
            let tuple = json!({"operation":"push","task_id":"task","run_id":"old-run","revision":4,
                "approval_id":"scope","source_ref":"refs/heads/topic","head":self.head,
                "destination":{"host":"github.com","head_repo":"user/sample","base_repo":"user/sample",
                    "head_id":1,"base_id":1,"push_url":"https://github.com/user/sample.git",
                    "head_ref":"refs/heads/topic","base_ref":"refs/heads/main","account_id":7,"account":"user"},
                "account_id":7,"account":"user","transport_account_id":7,"old_tip":self.base,
                "base_tip":self.base,"expected_state":"tip","pr":null,"review_run":null,
                "thread":null,"comment":null,"source_digest":null,"body_digest":null,
                "draft_key":null,"draft_digest":null});
            let result = json!({"state":"observed","head":self.head,"base":self.base,"ref":"refs/heads/topic"});
            let row = json!({"id":"task","root":self.repo,"branch":"topic","state":"ready",
                "created":"2026-12-16T00:00:00Z","ownership":"external",
                "repos":[{"name":"repo","project":"fixture","base":"main","path":self.repo,
                    "main_checkout":self.repo,"spec_mode":"global-first"}],
                "registration":{"v":1,"reservation":"reservation","recipe":"feature",
                    "feature":"task","outcome":"draft","source":null,"base_commit":self.base,
                    "base_ref":"refs/heads/main","checkout":{"directory":dir(&self.repo),
                        "git_dir":dir(&git_dir),"common":dir(&git_dir)}},
                "delivery":[{"key":key,"reservation":"reservation","tuple":tuple,
                    "result":if saved {result.clone()} else {Value::Null}}]});
            fs::write(
                &self.registry,
                json!({"v":2,"workspaces":[row]}).to_string(),
            )
            .unwrap();
            if admitted {
                let encoded = format!("{tuple}\n");
                let digest = vibe_flow::candidate::digest(&self.repo, encoded.as_bytes()).unwrap();
                fs::write(&self.permit,json!({"key":key,"task_id":"task","reservation_id":"reservation",
                    "run_id":"old-run","revision":4,"approval_id":"scope","operation":"push","observation_digest":digest})
                    .to_string()).unwrap();
            }
            result
        }
    }

    #[test]
    fn task_to_pr_delivery_cli_recovers_draft_summary_and_reply_without_replaying() {
        for operation in ["draft", "summary", "reply"] {
            let fx = Fixture::new();
            fx.seed(true, false);
            let mut store: Value =
                serde_json::from_slice(&fs::read(&fx.registry).unwrap()).unwrap();
            let record = &mut store["workspaces"][0]["delivery"][0];
            let key = record["key"].as_str().unwrap().to_owned();
            let tuple = &mut record["tuple"];
            let marker = |key| format!("<!-- vibe-task-effect:{key} -->");
            let draft_key = if operation == "draft" {
                &key
            } else {
                "4444444444444444444444444444444444444444"
            };
            let draft_body = format!("draft\n\n{}", marker(draft_key));
            let body = if operation == "draft" {
                draft_body.clone()
            } else {
                format!("comment\n\n{}", marker(&key))
            };
            let digest = |content: Value| {
                vibe_flow::candidate::digest(&fx.repo, content.to_string().as_bytes()).unwrap()
            };
            let write_route = |name: &str, value: Value| {
                fs::write(fx.root.join(name), value.to_string()).unwrap()
            };
            tuple["operation"] = json!(operation);
            tuple["expected_state"] = json!("open_draft");
            tuple["transport_account_id"] = Value::Null;
            tuple["body_digest"] = json!(digest(json!(body)));
            if operation != "draft" {
                tuple["pr"] = json!(42);
                tuple["draft_key"] = json!(draft_key);
                tuple["draft_digest"] = json!(digest(json!(draft_body)));
                tuple["review_run"] = json!("old-review");
            }
            if operation == "reply" {
                tuple["comment"] = json!(70);
                tuple["thread"] = json!("thread");
                let source = json!({"id":70,"node_id":"source","body":"review",
                    "commit_id":fx.head,"original_commit_id":fx.head,"path":"a","line":null,"user":{"id":10},
                    "updated_at":"date","created_at":"date","pull_request_url":"https://api.github.com/repos/user/sample/pulls/42"});
                tuple["source_digest"] = json!(digest(json!([
                    source["id"],
                    source["node_id"],
                    source["body"],
                    source["commit_id"],
                    source["original_commit_id"],
                    source["path"],
                    source["line"],
                    source["user"]["id"],
                    source["updated_at"],
                    source["created_at"]
                ])));
                write_route("source", source);
                write_route(
                    "threads",
                    json!({"data":{"repository":{"databaseId":1,"pullRequest":{"number":42,"reviewThreads":{
                        "nodes":[{"id":"thread","isResolved":false,"comments":{"nodes":[{"databaseId":70}]}}],
                        "pageInfo":{"hasNextPage":false}
                    }}}}}),
                );
            }
            let encoded = format!("{tuple}\n");
            let mut permit: Value = serde_json::from_slice(&fs::read(&fx.permit).unwrap()).unwrap();
            permit["operation"] = json!(operation);
            permit["observation_digest"] =
                json!(vibe_flow::candidate::digest(&fx.repo, encoded.as_bytes()).unwrap());
            fs::write(&fx.registry, store.to_string()).unwrap();
            fs::write(&fx.permit, permit.to_string()).unwrap();
            let draft = json!({"id":99,"number":42,"html_url":"https://github.com/user/sample/pull/42",
                "title":"Draft for task","body":draft_body,"state":"open","draft":true,"merged":false,
                "user":{"id":7,"login":"user"},"head":{"repo":{"id":1},"ref":"topic","sha":fx.head},
                "base":{"repo":{"id":1},"ref":"main","sha":fx.base}});
            write_route("draft", draft);
            write_route(
                "pulls",
                if operation == "draft" {
                    json!([])
                } else {
                    json!([{"id":99,"number":42}])
                },
            );
            if operation != "draft" {
                write_route(operation, json!([]));
            }
            let (exit, _, error) = fx.command(&["task", "pr", "task", "reconcile"], &fx.head);
            assert!(
                !exit.success() && error.contains("possibly sent effect"),
                "{operation}: {error}"
            );
            if operation == "draft" {
                write_route("pulls", json!([{"id":99,"number":42}]));
            } else {
                write_route(
                    operation,
                    json!([{"id":71,"user":{"id":7,"login":"user"},"body":body,"in_reply_to_id":70}]),
                );
            }
            let (exit, observed, error) =
                fx.command(&["task", "pr", "task", "reconcile"], &fx.head);
            assert!(exit.success(), "{operation}: {error}");
            assert_eq!(observed["pr"], 42);
            if operation != "draft" {
                assert_eq!(observed["comment"], 71);
            }
            assert_eq!(fs::read_to_string(&fx.permit).unwrap().trim(), "null");
            assert!(
                !fs::read_to_string(fx.root.join("calls"))
                    .unwrap()
                    .contains("WRITE")
            );
        }
    }

    #[test]
    fn task_to_pr_delivery_cli_status_reports_saved_result_with_uncleared_permit() {
        let fx = Fixture::new();
        let result = fx.seed(true, true);
        let before = fs::read(&fx.registry).unwrap();
        let permit = fs::read(&fx.permit).unwrap();
        let (_, status, _) = fx.command(&["task", "status", "task", "--json"], &fx.head);
        let row = &status["workspaces"][0];
        assert_eq!(row["pending_effect"]["run_id"], "old-run", "{status}");
        assert_eq!(row["next_action"], "reconcile");
        assert_eq!(fs::read(&fx.registry).unwrap(), before);
        assert_eq!(fs::read(&fx.permit).unwrap(), permit);
        assert!(!fx.root.join("calls").exists());
        let (exit, observed, error) = fx.command(&["task", "pr", "task", "reconcile"], &fx.head);
        assert!(exit.success(), "{error}");
        assert_eq!(observed, result);
        assert_eq!(fs::read_to_string(&fx.permit).unwrap().trim(), "null");
    }

    #[test]
    fn task_to_pr_delivery_cli_reconciles_real_registry_without_replaying() {
        let fx = Fixture::new();
        fx.seed(false, false);
        let (exit, result, error) = fx.command(&["task", "pr", "task", "reconcile"], &fx.head);
        assert!(exit.success(), "{error}");
        assert_eq!(result["state"], "not_admitted");
        assert!(!fx.root.join("calls").exists());
        let expected = fx.seed(true, false);
        let pending = fs::read(&fx.permit).unwrap();
        let (exit, _, _) = fx.command(&["task", "pr", "task", "reconcile"], &fx.base);
        assert!(!exit.success());
        assert_eq!(fs::read(&fx.permit).unwrap(), pending);
        let (exit, observed, error) = fx.command(&["task", "pr", "task", "reconcile"], &fx.head);
        assert!(exit.success(), "{error}");
        assert_eq!(observed, expected);
        assert_eq!(fs::read_to_string(&fx.permit).unwrap().trim(), "null");
        let store: Value = serde_json::from_slice(&fs::read(&fx.registry).unwrap()).unwrap();
        assert_eq!(store["workspaces"][0]["delivery"][0]["result"], expected);
        assert!(
            !fs::read_to_string(fx.root.join("calls"))
                .unwrap()
                .contains("WRITE")
        );
    }
}
