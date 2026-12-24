#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! vibe-review/6: host profiles, capability checks, inference and the bounded,
//! scrubbed spawn. A fake host binary stands in for every real host.

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use vibe_flow::paths::{Env, Process};
use vibe_flow::review::host::{
    self, Capability, HostRun, Prepared, Profile, PromptVia, ResolveError, RunContext, RunError,
};
use vibe_flow::review::spawn::{SpawnError, SpawnRequest, Step, StepCap, spawn};

#[path = "support/codex_mock.rs"]
mod codex_mock;

/// A fresh scratch directory the caller's scope reclaims.
fn scratch(name: &str) -> vibe_core::testscratch::Scratch {
    vibe_core::testscratch::scratch("vibe-host", name)
}

fn fakehost_source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/fakehost")
}

/// Install the fake host under `dir` as `name`.
fn install(dir: &Path, name: &str) {
    let dest = dir.join(name);
    fs::copy(fakehost_source(), &dest).unwrap();
    fs::set_permissions(&dest, fs::Permissions::from_mode(0o755)).unwrap();
}

fn kv(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect()
}

/// A parent environment whose PATH finds the fake host, plus `extra`.
fn parent(bin: &Path, extra: &[(&str, &str)]) -> Vec<(String, String)> {
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let mut v = kv(&[("PATH", path.as_str()), ("HOME", "/tmp")]);
    v.extend(kv(extra));
    v
}

fn request(
    bin: &Path,
    program: &str,
    deadline: Duration,
    env: Vec<(String, String)>,
) -> SpawnRequest {
    SpawnRequest {
        program: program.to_string(),
        args: Vec::new(),
        cwd: bin.to_path_buf(),
        deadline,
        parent_env: env,
        auth_env: Vec::new(),
        stdin_text: None,
        set_env: Vec::new(),
        step_cap: None,
    }
}

struct MapEnv(HashMap<String, String>);

impl MapEnv {
    fn new(pairs: &[(&str, &str)]) -> Self {
        Self(
            pairs
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
        )
    }
}

impl Env for MapEnv {
    fn get(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned().filter(|v| !v.is_empty())
    }
}

/// The four reviewer hosts and their CLI binaries. `flow/reference/host-surfaces.json`, which
/// these profiles used to mirror, was retired with plugin generation (#141); this table is
/// the pin now.
const HOSTS: [(&str, &str); 4] = [
    ("claude", "claude"),
    ("codex", "codex"),
    ("droid", "droid"),
    ("opencode", "opencode"),
];

#[test]
fn host_profile_ids_match_host_surfaces() {
    let want: Vec<&str> = HOSTS.iter().map(|(id, _)| *id).collect();
    let mut got: Vec<&str> = host::ids();
    got.sort_unstable();
    assert_eq!(got, want);
}

#[test]
fn host_profiles_name_their_binary_and_source() {
    for (id, cli) in HOSTS {
        let p = host::resolve(Some(id), &MapEnv::new(&[])).unwrap();
        assert_eq!(p.binary, cli, "{id}");
        assert!(!p.verified_against.is_empty(), "{id}");
    }
}

#[test]
fn host_unverified_profiles_claim_no_capability() {
    for p in host::profiles() {
        if p.verified_against.starts_with("unverified") {
            assert!(
                p.capabilities.is_empty(),
                "{} claims without a source",
                p.id
            );
            let err = host::check_capabilities(p).unwrap_err();
            assert!(
                err.contains(p.id) && err.contains("tool restriction"),
                "{err}"
            );
        }
    }
}

#[test]
fn host_claude_claims_every_required_capability() {
    let p = host::resolve(Some("claude"), &MapEnv::new(&[])).unwrap();
    assert!(host::check_capabilities(p).is_ok());
}

fn bare_prepare(_: &RunContext) -> Result<Prepared, String> {
    Ok(Prepared {
        args: Vec::new(),
        set_env: Vec::new(),
    })
}

fn raw_answer(stdout: &str) -> Result<String, String> {
    Ok(stdout.to_string())
}

static GAPPED: Profile = Profile {
    capabilities: &[
        Capability::ToolRestriction,
        Capability::StructuredAnswer,
        Capability::NoAutoloadedInstructions,
    ],
    ..GAPPED_BASE
};

static FULL: Profile = Profile {
    capabilities: &host::REQUIRED,
    ..GAPPED_BASE
};

const GAPPED_BASE: Profile = Profile {
    id: "claude",
    binary: "claude",
    capabilities: &[],
    markers: &[],
    auth_env: &[],
    verified_against: "test",
    prompt_via: PromptVia::Arg,
    prepare: bare_prepare,
    answer: raw_answer,
    is_step: None,
    preflight: None,
    stderr_refusals: &[],
};

#[test]
fn host_capability_gap_names_it_and_starts_no_process() {
    let dir = scratch("gap");
    install(&dir, "claude");
    let marker = dir.join("started");
    let env = parent(&dir, &[("VIBE_FAKEHOST_MARKER", marker.to_str().unwrap())]);
    let run = |profile: &Profile| {
        host::run_host(
            profile,
            &HostRun {
                prompt: "p",
                model: None,
                turns: 3,
                cwd: &dir,
                private: &dir,
                repos: &[],
                deadline: Duration::from_secs(10),
                parent_env: env.clone(),
            },
        )
    };
    match run(&GAPPED) {
        Err(RunError::CouldNotRun(m)) => assert!(m.contains("turn limit"), "{m}"),
        other => panic!("expected CouldNotRun, got {other:?}"),
    }
    assert!(!marker.exists(), "a process started despite the gap");
    // Control: the same setup with every capability does start the host.
    assert!(run(&FULL).unwrap().success());
    assert!(marker.exists(), "control run never started the fake host");
}

#[test]
fn host_unknown_flag_is_a_usage_error_listing_ids() {
    let err = host::resolve(Some("nope"), &MapEnv::new(&[("CLAUDECODE", "1")])).unwrap_err();
    assert!(matches!(err, ResolveError::Unknown { .. }));
    let msg = err.to_string();
    assert!(msg.contains("nope"), "{msg}");
    for (id, _) in HOSTS {
        assert!(msg.contains(id), "{msg} lacks {id}");
    }
}

#[test]
fn host_no_flag_and_no_marker_is_a_usage_error_listing_ids() {
    let err = host::resolve(None, &MapEnv::new(&[])).unwrap_err();
    assert!(matches!(err, ResolveError::Undetermined { .. }));
    let msg = err.to_string();
    for (id, _) in HOSTS {
        assert!(msg.contains(id), "{msg} lacks {id}");
    }
}

#[test]
fn host_claudecode_marker_picks_claude() {
    let p = host::resolve(None, &MapEnv::new(&[("CLAUDECODE", "1")])).unwrap();
    assert_eq!(p.id, "claude");
}

#[test]
fn host_empty_marker_does_not_infer() {
    assert!(host::resolve(None, &MapEnv::new(&[("CLAUDECODE", "")])).is_err());
}

#[test]
fn host_explicit_flag_beats_marker() {
    let p = host::resolve(Some("opencode"), &MapEnv::new(&[("CLAUDECODE", "1")])).unwrap();
    assert_eq!(p.id, "opencode");
}

#[test]
fn host_resolve_reads_the_process_env_through_the_trait() {
    // Hermetic: the marker is read through `Env`, never the ambient process.
    let ambient = host::resolve(None, &Process);
    let set = |m: &str| std::env::var(m).is_ok_and(|v| !v.is_empty());
    assert_eq!(ambient.is_ok(), set("CLAUDECODE") != set("CODEX_THREAD_ID"));
}

fn claude_prepared(model: Option<&str>, turns: u64) -> Prepared {
    let p = host::resolve(Some("claude"), &MapEnv::new(&[])).unwrap();
    (p.prepare)(&RunContext {
        cwd: Path::new("/work"),
        private: Path::new("/private"),
        repos: &[],
        binary: Path::new("/bin/claude"),
        model,
        turns,
        env: &MapEnv::new(&[]),
    })
    .unwrap()
}

#[test]
fn host_claude_argv_is_pinned() {
    let p = host::resolve(Some("claude"), &MapEnv::new(&[])).unwrap();
    let prepared = claude_prepared(Some("sonnet"), 7);
    let want: Vec<String> = [
        "-p",
        "--output-format",
        "json",
        "--max-turns",
        "7",
        "--tools=Read,Grep,Glob",
        "--permission-mode",
        "dontAsk",
        "--safe-mode",
        "--disable-slash-commands",
        "--strict-mcp-config",
        "--no-session-persistence",
        "--model",
        "sonnet",
    ]
    .iter()
    .map(|s| (*s).to_string())
    .collect();
    assert_eq!(prepared.args, want);
    assert_eq!(p.prompt_via, PromptVia::Stdin);
    assert!(
        !claude_prepared(None, 1)
            .args
            .contains(&"--model".to_string())
    );
}

#[test]
fn review_providers_3_claude_needs_no_step_counter_preflight_or_variables() {
    let p = host::resolve(Some("claude"), &MapEnv::new(&[])).unwrap();
    assert!(p.is_step.is_none() && p.preflight.is_none());
    assert!(p.stderr_refusals.is_empty());
    assert!(claude_prepared(None, 1).set_env.is_empty());
}

#[test]
fn host_claude_argv_carries_no_prompt_text() {
    let argv = claude_prepared(None, 3).args;
    assert!(!argv.contains(&"--".to_string()), "{argv:?}");
    assert!(argv.iter().all(|a| a.len() < 100), "{argv:?}");
}

#[test]
fn host_spawn_stdin_text_delivers_the_exact_bytes() {
    let dir = scratch("stdin-text");
    install(&dir, "fakehost");
    let env = parent(&dir, &[("VIBE_FAKEHOST_MODE", "stdin")]);
    let mut req = request(&dir, "fakehost", Duration::from_secs(10), env);
    let text = "line one\n\n  indented \u{e9}\u{4e2d}\nno trailing newline";
    req.stdin_text = Some(text.to_string());
    let a = spawn(&req).unwrap();
    assert!(a.success());
    assert_eq!(a.stdout, text);
}

#[test]
fn host_spawn_large_stdin_text_to_a_child_that_never_reads_neither_hangs_nor_fails() {
    let dir = scratch("stdin-noread");
    install(&dir, "fakehost");
    // `answer` mode never touches stdin; 8 MB overflows the pipe buffer.
    let env = parent(&dir, &[("VIBE_FAKEHOST_MODE", "answer")]);
    let mut req = request(&dir, "fakehost", Duration::from_secs(20), env);
    req.stdin_text = Some("y".repeat(8 * 1024 * 1024));
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(spawn(&req));
    });
    let a = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("spawn deadlocked writing stdin to a child that never reads")
        .unwrap();
    assert!(a.success(), "{a:?}");
}

#[test]
fn host_spawn_large_stdin_text_does_not_defeat_the_deadline_of_a_non_reading_child() {
    let dir = scratch("stdin-deadline");
    install(&dir, "fakehost");
    // `sleep` mode neither reads stdin nor exits: only the deadline ends it.
    let env = parent(&dir, &[("VIBE_FAKEHOST_MODE", "sleep")]);
    let mut req = request(&dir, "fakehost", Duration::from_millis(500), env);
    req.stdin_text = Some("y".repeat(8 * 1024 * 1024));
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(spawn(&req));
    });
    let err = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("spawn blocked writing stdin and never enforced its deadline")
        .unwrap_err();
    assert!(matches!(err, SpawnError::Timeout(_)), "{err}");
}

#[test]
fn host_run_host_pipes_the_prompt_on_stdin_for_claude() {
    let dir = scratch("run-stdin");
    install(&dir, "claude");
    let env = parent(&dir, &[("VIBE_FAKEHOST_MODE", "args")]);
    let p = host::resolve(Some("claude"), &MapEnv::new(&[])).unwrap();
    let a = host::run_host(
        p,
        &HostRun {
            prompt: "SECRET_PROMPT_BODY",
            model: None,
            turns: 2,
            cwd: &dir,
            private: &dir,
            repos: &[],
            deadline: Duration::from_secs(10),
            parent_env: env,
        },
    )
    .unwrap();
    assert!(!a.stdout.contains("SECRET_PROMPT_BODY"), "{}", a.stdout);
}

#[test]
fn review_providers_3_arg_prompts_follow_the_prepared_arguments() {
    let dir = scratch("arg-prompt");
    install(&dir, "claude");
    let env = parent(&dir, &[("VIBE_FAKEHOST_MODE", "args")]);
    let a = host::run_host(
        &FULL,
        &HostRun {
            prompt: "THE_PROMPT",
            model: None,
            turns: 2,
            cwd: &dir,
            private: &dir,
            repos: &[],
            deadline: Duration::from_secs(10),
            parent_env: env,
        },
    )
    .unwrap();
    assert_eq!(a.stdout, "THE_PROMPT\n");
}

#[test]
fn host_decoy_tokens_never_reach_the_child() {
    let dir = scratch("env");
    install(&dir, "fakehost");
    let env = parent(
        &dir,
        &[
            ("VIBE_FAKEHOST_MODE", "env"),
            ("VIBE_FLAG", "kept"),
            ("GITHUB_TOKEN", "decoy-gh-token"),
            ("GH_TOKEN", "decoy-gh-token-2"),
            ("AWS_SECRET_ACCESS_KEY", "decoy-aws"),
            ("ANTHROPIC_API_KEY", "decoy-anthropic"),
        ],
    );
    let mut req = request(&dir, "fakehost", Duration::from_secs(10), env);
    let out = spawn(&req).unwrap().stdout;
    for leaked in ["GITHUB_TOKEN", "GH_TOKEN", "AWS_SECRET_ACCESS_KEY", "decoy"] {
        assert!(!out.contains(leaked), "child saw {leaked}:\n{out}");
    }
    assert!(out.contains("VIBE_FLAG=kept"), "{out}");
    assert!(out.contains("PATH="), "{out}");
    assert!(out.contains("HOME="), "{out}");
    // A named auth variable passes through; a GitHub token never does.
    req.auth_env = vec!["ANTHROPIC_API_KEY".into(), "GITHUB_TOKEN".into()];
    let out = spawn(&req).unwrap().stdout;
    assert!(out.contains("ANTHROPIC_API_KEY=decoy-anthropic"), "{out}");
    assert!(!out.contains("GITHUB_TOKEN"), "{out}");
}

#[test]
fn host_child_past_its_deadline_is_killed_quickly() {
    let dir = scratch("deadline");
    install(&dir, "fakehost");
    let marker = dir.join("pid");
    let env = parent(
        &dir,
        &[
            ("VIBE_FAKEHOST_MODE", "sleep"),
            ("VIBE_FAKEHOST_MARKER", marker.to_str().unwrap()),
        ],
    );
    let started = Instant::now();
    let err = spawn(&request(&dir, "fakehost", Duration::from_millis(300), env)).unwrap_err();
    let took = started.elapsed();
    assert!(matches!(err, SpawnError::Timeout(_)), "{err}");
    assert!(took >= Duration::from_millis(300), "{took:?}");
    assert!(took < Duration::from_secs(5), "kill was slow: {took:?}");
    let pid = fs::read_to_string(&marker).unwrap();
    let alive = Command::new("kill")
        .args(["-0", pid.trim()])
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success();
    assert!(!alive, "child {pid} survived its deadline");
}

/// Re-run this test binary with a piped stdin so the probe below can prove
/// the spawned child does not consume it.
#[test]
fn host_child_does_not_consume_the_parents_stdin() {
    let dir = scratch("stdin");
    install(&dir, "fakehost");
    let mut me = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "host_stdin_probe",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("VIBE_HOST_PROBE_DIR", &*dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    me.stdin
        .take()
        .unwrap()
        .write_all(b"line1\nline2\nline3\n")
        .unwrap();
    let mut out = String::new();
    me.stdout.take().unwrap().read_to_string(&mut out).unwrap();
    assert!(me.wait().unwrap().success(), "{out}");
    assert!(
        out.contains("CHILD[\"\"]"),
        "child read the loop input: {out}"
    );
    assert!(
        out.contains("REST[\"line1\\nline2\\nline3\\n\"]"),
        "loop input was consumed: {out}"
    );
}

/// The body of the stdin probe: inert unless the parent test drives it.
#[test]
fn host_stdin_probe() {
    let Ok(dir) = std::env::var("VIBE_HOST_PROBE_DIR") else {
        return;
    };
    let dir = PathBuf::from(dir);
    let env = parent(&dir, &[("VIBE_FAKEHOST_MODE", "stdin")]);
    let child = spawn(&request(&dir, "fakehost", Duration::from_secs(10), env)).unwrap();
    let mut rest = String::new();
    std::io::stdin().read_to_string(&mut rest).unwrap();
    println!("CHILD[{:?}]", child.stdout);
    println!("REST[{rest:?}]");
}

#[test]
fn host_captures_stdout_and_stderr() {
    let dir = scratch("capture");
    install(&dir, "fakehost");
    let env = parent(&dir, &[("VIBE_FAKEHOST_ANSWER", "{\"verdict\":\"clean\"}")]);
    let a = spawn(&request(&dir, "fakehost", Duration::from_secs(10), env)).unwrap();
    assert_eq!(a.stdout.trim(), "{\"verdict\":\"clean\"}");
    assert!(a.stderr.contains("fakehost-stderr"), "{}", a.stderr);
    assert!(a.success());
}

#[test]
fn host_reports_a_nonzero_exit() {
    let dir = scratch("exit");
    install(&dir, "fakehost");
    let env = parent(
        &dir,
        &[("VIBE_FAKEHOST_MODE", "exit"), ("VIBE_FAKEHOST_CODE", "7")],
    );
    let a = spawn(&request(&dir, "fakehost", Duration::from_secs(10), env)).unwrap();
    assert_eq!(a.code, Some(7));
    assert!(!a.success());
    assert!(a.stderr.contains("fakehost-failure"), "{}", a.stderr);
}

#[test]
fn host_program_resolves_from_the_provided_path_only() {
    let dir = scratch("path");
    install(&dir, "fakehost");
    let found = spawn(&request(
        &dir,
        "fakehost",
        Duration::from_secs(10),
        parent(&dir, &[]),
    ));
    assert!(found.is_ok());
    let env = kv(&[("PATH", "/usr/bin:/bin")]);
    let err = spawn(&request(&dir, "fakehost", Duration::from_secs(10), env)).unwrap_err();
    assert!(matches!(err, SpawnError::NotFound(_)), "{err}");
}

#[test]
fn review_providers_1_set_env_reaches_the_child_and_overrides_inherited() {
    let dir = scratch("set-env");
    install(&dir, "fakehost");
    let env = parent(
        &dir,
        &[("VIBE_FAKEHOST_MODE", "env"), ("VIBE_FLAG", "inherited")],
    );
    let mut req = request(&dir, "fakehost", Duration::from_secs(10), env);
    req.set_env = kv(&[("HOST_SETTING", "on"), ("VIBE_FLAG", "set")]);
    let out = spawn(&req).unwrap().stdout;
    assert!(out.lines().any(|l| l == "HOST_SETTING=on"), "{out}");
    assert!(out.lines().any(|l| l == "VIBE_FLAG=set"), "{out}");
    assert!(!out.contains("VIBE_FLAG=inherited"), "{out}");
}

#[test]
fn review_providers_1_set_env_refuses_github_names() {
    let dir = scratch("set-env-denied");
    install(&dir, "fakehost");
    let env = parent(&dir, &[("VIBE_FAKEHOST_MODE", "env")]);
    let mut req = request(&dir, "fakehost", Duration::from_secs(10), env);
    req.set_env = kv(&[("GITHUB_TOKEN", "decoy-1"), ("GH_TOKEN", "decoy-2")]);
    let out = spawn(&req).unwrap().stdout;
    assert!(out.contains("PATH="), "{out}");
    assert!(!out.contains("decoy"), "{out}");
}

fn is_step(line: &str) -> Step {
    if line.starts_with("step ") {
        Step::Each
    } else {
        Step::No
    }
}

fn capped(dir: &Path, deadline: Duration, extra: &[(&str, &str)]) -> SpawnRequest {
    let mut env = vec![("VIBE_FAKEHOST_MODE", "steps")];
    env.extend_from_slice(extra);
    let mut req = request(dir, "fakehost", deadline, parent(dir, &env));
    req.step_cap = Some(StepCap { max: 40, is_step });
    req
}

#[test]
fn review_providers_1_step_cap_stops_a_running_child() {
    let dir = scratch("cap-running");
    install(&dir, "fakehost");
    let req = capped(
        &dir,
        Duration::from_secs(30),
        &[("VIBE_FAKEHOST_STEPS", "41"), ("VIBE_FAKEHOST_HANG", "1")],
    );
    let started = Instant::now();
    let err = spawn(&req).unwrap_err();
    assert!(matches!(err, SpawnError::StepLimit(40)), "{err}");
    assert!(started.elapsed() < Duration::from_secs(10), "not live");
}

#[test]
fn review_providers_1_exactly_the_cap_succeeds_with_full_stdout() {
    let dir = scratch("cap-exact");
    install(&dir, "fakehost");
    let req = capped(
        &dir,
        Duration::from_secs(10),
        &[("VIBE_FAKEHOST_STEPS", "40")],
    );
    let a = spawn(&req).unwrap();
    assert!(a.success());
    assert_eq!(a.stdout.lines().count(), 80);
    assert!(a.stdout.ends_with("step 40\nnoise\n"), "{}", a.stdout);
}

#[test]
fn review_providers_1_child_that_exits_past_the_cap_is_still_step_limit() {
    let dir = scratch("cap-exit");
    install(&dir, "fakehost");
    let req = capped(
        &dir,
        Duration::from_secs(10),
        &[("VIBE_FAKEHOST_STEPS", "41")],
    );
    let err = spawn(&req).unwrap_err();
    assert!(matches!(err, SpawnError::StepLimit(40)), "{err}");
}

#[test]
fn review_providers_1_a_final_line_without_newline_counts() {
    let dir = scratch("cap-tail");
    install(&dir, "fakehost");
    let run = |steps: &str| {
        spawn(&capped(
            &dir,
            Duration::from_secs(10),
            &[("VIBE_FAKEHOST_STEPS", steps), ("VIBE_FAKEHOST_TAIL", "1")],
        ))
    };
    assert!(run("39").unwrap().stdout.ends_with("step tail"));
    let err = run("40").unwrap_err();
    assert!(matches!(err, SpawnError::StepLimit(40)), "{err}");
}

/// Gone, or a zombie that only waits for init to reap it.
fn dead(pid: &str) -> bool {
    let out = Command::new("ps")
        .args(["-o", "stat=", "-p", pid])
        .output()
        .unwrap();
    let stat = String::from_utf8_lossy(&out.stdout);
    stat.trim().is_empty() || stat.trim().starts_with('Z')
}

fn assert_no_survivors(pids: &Path) {
    let text = fs::read_to_string(pids).unwrap();
    let pids: Vec<&str> = text.split_whitespace().collect();
    assert_eq!(pids.len(), 3, "the fake host did not fork: {text}");
    let until = Instant::now() + Duration::from_secs(3);
    while !pids.iter().all(|p| dead(p)) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    let alive: Vec<&&str> = pids.iter().filter(|p| !dead(p)).collect();
    assert!(alive.is_empty(), "descendants survived: {alive:?}");
}

#[test]
fn review_providers_1_step_cap_leaves_no_descendants() {
    let dir = scratch("cap-tree");
    install(&dir, "fakehost");
    let pids = dir.join("pids");
    let mut req = capped(
        &dir,
        Duration::from_secs(30),
        &[
            ("VIBE_FAKEHOST_STEPS", "41"),
            ("VIBE_FAKEHOST_PIDS", pids.to_str().unwrap()),
        ],
    );
    req.set_env = kv(&[("VIBE_FAKEHOST_MODE", "fork")]);
    let err = spawn(&req).unwrap_err();
    assert!(matches!(err, SpawnError::StepLimit(40)), "{err}");
    assert_no_survivors(&pids);
}

#[test]
fn review_providers_1_deadline_leaves_no_descendants() {
    let dir = scratch("deadline-tree");
    install(&dir, "fakehost");
    let pids = dir.join("pids");
    let env = parent(
        &dir,
        &[
            ("VIBE_FAKEHOST_MODE", "fork"),
            ("VIBE_FAKEHOST_PIDS", pids.to_str().unwrap()),
        ],
    );
    let err = spawn(&request(&dir, "fakehost", Duration::from_secs(8), env)).unwrap_err();
    assert!(matches!(err, SpawnError::Timeout(_)), "{err}");
    assert_no_survivors(&pids);
}

#[test]
fn review_providers_1_child_stays_in_our_process_group() {
    let dir = scratch("pgid");
    install(&dir, "fakehost");
    let env = parent(&dir, &[("VIBE_FAKEHOST_MODE", "pgid")]);
    let child = spawn(&request(&dir, "fakehost", Duration::from_secs(10), env)).unwrap();
    let ours = Command::new("ps")
        .args(["-o", "pgid=", "-p", &std::process::id().to_string()])
        .output()
        .unwrap();
    let ours = String::from_utf8_lossy(&ours.stdout);
    assert!(!ours.trim().is_empty());
    assert_eq!(child.stdout.trim(), ours.trim());
}

#[test]
fn review_providers_1_kill_helpers_ignore_a_path_from_set_env() {
    let dir = scratch("helper-path");
    install(&dir, "fakehost");
    let decoys = dir.join("decoys");
    fs::create_dir(&decoys).unwrap();
    let ran = dir.join("decoy-ran");
    for name in ["ps", "kill"] {
        let script = format!("#!/bin/sh\necho {name} >>'{}'\n", ran.display());
        fs::write(decoys.join(name), script).unwrap();
        fs::set_permissions(decoys.join(name), fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut req = capped(
        &dir,
        Duration::from_secs(30),
        &[("VIBE_FAKEHOST_HANG", "1")],
    );
    req.parent_env
        .push(("VIBE_FAKEHOST_STEPS".into(), "41".into()));
    let path = format!("{}:{}:/usr/bin:/bin", decoys.display(), dir.display());
    req.set_env = kv(&[("PATH", path.as_str())]);
    let err = spawn(&req).unwrap_err();
    assert!(matches!(err, SpawnError::StepLimit(40)), "{err}");
    assert!(!ran.exists(), "a helper came from set_env's PATH");
}

// ---------------------------------------------------------------- codex

fn codex() -> &'static Profile {
    host::resolve(Some("codex"), &MapEnv::new(&[])).unwrap()
}

const SYSTEM_VAR: &str = "VIBE_TEST_SYSTEM_DIR";

fn injected_preflight(c: &RunContext) -> Result<(), String> {
    let dir = c
        .env
        .get(SYSTEM_VAR)
        .ok_or("the test names no system dir")?;
    vibe_flow::review::codex::preflight_in(Path::new(&dir), c)
}

static INJECTED: Profile = Profile {
    preflight: Some(injected_preflight),
    id: "codex",
    binary: "codex",
    ..GAPPED_BASE
};

/// A codex install, a HOME, a private directory, a scratch copy and a repo.
struct Codex {
    base: vibe_core::testscratch::Scratch,
    bin: PathBuf,
    home: PathBuf,
    private: PathBuf,
    cwd: PathBuf,
    repo: PathBuf,
}

impl Codex {
    fn new(tag: &str) -> Codex {
        let base = scratch(tag);
        let dir = |n: &str| {
            let d = fs::canonicalize(&*base).unwrap().join(n);
            fs::create_dir_all(&d).unwrap();
            d
        };
        let (bin, home, private) = (dir("bin"), dir("home"), dir("state/private"));
        let (cwd, repo) = (dir("cwd"), dir("repo"));
        install(&bin, "codex");
        Codex {
            base,
            bin,
            home,
            private,
            cwd,
            repo,
        }
    }

    fn vars(&self, extra: &[(&str, &str)]) -> Vec<(String, String)> {
        let path = format!("{}:/usr/bin:/bin", self.bin.display());
        let mut v = kv(&[("PATH", &path), ("HOME", self.home.to_str().unwrap())]);
        v.extend(kv(extra));
        v
    }

    fn prepare_with(&self, binary: &Path, home: &Path) -> Result<Prepared, String> {
        (codex().prepare)(&RunContext {
            cwd: &self.cwd,
            private: &self.private,
            repos: std::slice::from_ref(&self.repo),
            binary,
            model: Some("opus"),
            turns: 40,
            env: &MapEnv::new(&[("HOME", home.to_str().unwrap())]),
        })
    }

    fn prepare(&self, binary: &Path) -> Result<Prepared, String> {
        self.prepare_with(binary, &self.home)
    }

    fn run(&self, extra: &[(&str, &str)]) -> HostRun<'_> {
        HostRun {
            prompt: "THE_PROMPT",
            model: Some("opus"),
            turns: 40,
            cwd: &self.cwd,
            private: &self.private,
            repos: std::slice::from_ref(&self.repo),
            deadline: Duration::from_secs(10),
            parent_env: self.vars(extra),
        }
    }

    /// The pre-flight against a fake `codex sandbox` behaving as `mode`, with
    /// this test's own system directory in place of `/etc/codex`.
    fn preflight_with(&self, mode: &str, key: &str) -> Result<(), String> {
        fs::write(self.bin.join("sandbox.mode"), mode).unwrap();
        let system = self.system();
        let run = self.run(&[(key, "dummy"), (SYSTEM_VAR, system.to_str().unwrap())]);
        host::preflight(&INJECTED, &run).map_err(|e| e.to_string())
    }

    fn preflight(&self, mode: &str) -> Result<(), String> {
        self.preflight_with(mode, "CODEX_API_KEY")
    }

    fn system(&self) -> PathBuf {
        self.base.join("etc-codex")
    }
}

fn filesystem(grant: &str) -> String {
    format!(
        "permissions.vibe-review.filesystem={{\":root\"=\"deny\",\":minimal\"=\"read\",\"{grant}\"=\"read\",\":workspace_roots\"={{\".\"=\"read\"}}}}"
    )
}

#[test]
fn review_providers_4_argv_is_the_designs_invocation() {
    let c = Codex::new("argv");
    let prepared = c.prepare(&c.bin.join("codex")).unwrap();
    let fs_arg = filesystem(c.bin.to_str().unwrap());
    let want = [
        "exec",
        "--json",
        "--strict-config",
        "--ephemeral",
        "--ignore-user-config",
        "--ignore-rules",
        "--web-search",
        "disabled",
        "--no-subagents",
        "--disable",
        "multi_agent",
        "--disable",
        "goals",
        "--disable",
        "view_image",
        "--disable",
        "hooks",
        "--disable",
        "plugins",
        "--disable",
        "apps",
        "--disable",
        "image_generation",
        "--disable",
        "computer_use",
        "--disable",
        "browser_use",
        "--disable",
        "browser_use_external",
        "--disable",
        "browser_use_full_cdp_access",
        "--disable",
        "in_app_browser",
        "--disable",
        "tool_suggest",
        "--disable",
        "shell_snapshot",
        "--disable",
        "remote_plugin",
        "--disable",
        "skill_mcp_dependency_install",
        "--disable",
        "workspace_dependencies",
        "-c",
        "approval_policy=\"never\"",
        "-c",
        "project_doc_max_bytes=0",
        "-c",
        "skills.include_instructions=false",
        "-c",
        "shell_environment_policy.ignore_default_excludes=false",
        "--skip-git-repo-check",
        "-c",
        "default_permissions=\"vibe-review\"",
        "-c",
        &fs_arg,
        "-",
    ];
    assert_eq!(prepared.args, want);
    assert_eq!(
        prepared.set_env,
        kv(&[("CODEX_HOME", c.private.to_str().unwrap())])
    );
    assert_eq!(codex().prompt_via, PromptVia::Stdin);
}

#[test]
fn review_providers_4_the_claude_tier_name_is_never_passed() {
    let c = Codex::new("tier");
    let args = c.prepare(&c.bin.join("codex")).unwrap().args;
    for a in &args {
        assert!(
            a != "-m" && !a.contains("model") && !a.contains("opus"),
            "{a}"
        );
    }
}

#[test]
fn review_providers_4_claims_all_four_and_only_the_api_key() {
    let p = codex();
    assert!(host::check_capabilities(p).is_ok());
    assert_eq!(p.auth_env, ["CODEX_API_KEY"]);
    assert!(p.verified_against.starts_with("codex 0.180.0"));
    let c = Codex::new("env");
    let answer = host::run_host(
        p,
        &c.run(&[
            ("VIBE_FAKEHOST_MODE", "env"),
            ("CODEX_API_KEY", "dummy-codex"),
            ("OPENAI_API_KEY", "decoy-openai"),
        ]),
    )
    .unwrap();
    let out = answer.stdout;
    assert!(out.contains("CODEX_API_KEY=dummy-codex"), "{out}");
    let home = format!("CODEX_HOME={}", c.private.display());
    assert!(out.lines().any(|l| l == home), "{out}");
    assert!(!out.contains("decoy-openai"), "{out}");
}

#[test]
fn review_providers_4_the_prompt_goes_on_stdin() {
    let c = Codex::new("stdin");
    let out = host::run_host(codex(), &c.run(&[("VIBE_FAKEHOST_MODE", "args")]))
        .unwrap()
        .stdout;
    assert!(out.ends_with("\n-\n"), "{out}");
    assert!(!out.contains("THE_PROMPT"), "{out}");
}

fn answer_of(lines: &[&str]) -> Result<String, String> {
    (codex().answer)(&lines.join("\n"))
}

const MESSAGE_1: &str =
    r#"{"type":"item.completed","item":{"id":"i0","type":"agent_message","text":"thinking"}}"#;
const MESSAGE_2: &str =
    r#"{"type":"item.completed","item":{"id":"i2","type":"agent_message","text":"the answer"}}"#;
const ERROR_ITEM: &str =
    r#"{"type":"item.completed","item":{"id":"i1","type":"error","message":"a warning"}}"#;

#[test]
fn review_providers_4_the_answer_is_the_last_agent_message() {
    let got = answer_of(&[
        r#"{"type":"thread.started","thread_id":"t"}"#,
        MESSAGE_1,
        "not json",
        MESSAGE_2,
        ERROR_ITEM,
        r#"{"type":"turn.completed"}"#,
    ]);
    assert_eq!(got.unwrap(), "the answer");
}

#[test]
fn review_providers_4_a_failed_turn_is_a_failed_answer() {
    let err = answer_of(&[
        MESSAGE_2,
        r#"{"type":"turn.failed","error":{"message":"quota exceeded"}}"#,
    ])
    .unwrap_err();
    assert!(err.contains("quota exceeded"), "{err}");
}

#[test]
fn review_providers_4_no_message_reports_the_streams_error() {
    let err = answer_of(&[r#"{"type":"error","message":"401 Unauthorized"}"#]).unwrap_err();
    assert!(err.contains("401 Unauthorized"), "{err}");
    assert!(answer_of(&[]).is_err());
    // An item of type `error` alone is neither an answer nor a failure.
    assert!(answer_of(&[ERROR_ITEM]).is_err());
    assert_eq!(answer_of(&[ERROR_ITEM, MESSAGE_2]).unwrap(), "the answer");
}

#[test]
fn review_providers_4_tool_items_are_steps_started_or_completed() {
    let is_step = codex().is_step.unwrap();
    let event = |event: &str, kind: &str| {
        is_step(&format!(
            r#"{{"type":"{event}","item":{{"id":"item_7","type":"{kind}"}}}}"#
        ))
    };
    let once = Step::Once("item_7".to_string());
    for tool in [
        "command_execution",
        "tool_call",
        "mcp_tool_call",
        "web_search",
        "file_change",
        "collab_tool_call",
        "something_new",
    ] {
        for phase in ["item.started", "item.updated", "item.completed"] {
            assert_eq!(event(phase, tool), once, "{phase} {tool}");
        }
    }
    for quiet in ["agent_message", "reasoning", "error"] {
        assert_eq!(event("item.started", quiet), Step::No, "{quiet}");
        assert_eq!(event("item.completed", quiet), Step::No, "{quiet}");
    }
    assert_eq!(event("turn.completed", "tool_call"), Step::No);
    assert_eq!(is_step("item.started command_execution"), Step::No);
}

/// Items as codex 0.180.0 prints them for rejected and polling calls
/// (completed only), and a command (started, then completed).
fn codex_stream(refused: u64, commands: u64) -> String {
    let item = |phase: &str, id: u64, kind: &str| {
        format!(
            "{{\"type\":\"item.{phase}\",\"item\":{{\"id\":\"item_{id}\",\"type\":\"{kind}\"}}}}\n"
        )
    };
    let mut out = String::new();
    for id in 0..refused {
        out += &item("completed", id, "tool_call");
    }
    for id in refused..refused + commands {
        out += &item("started", id, "command_execution");
        out += &item("completed", id, "command_execution");
    }
    out
}

#[test]
fn review_providers_4_the_cap_counts_completed_only_items_and_each_item_once() {
    let dir = scratch("codex-cap");
    install(&dir, "fakehost");
    let run = |stream: String| {
        let env = parent(&dir, &[("VIBE_FAKEHOST_ANSWER", &stream)]);
        let mut req = request(&dir, "fakehost", Duration::from_secs(10), env);
        req.step_cap = Some(StepCap {
            max: 40,
            is_step: codex().is_step.unwrap(),
        });
        spawn(&req)
    };
    for (refused, commands) in [(40, 0), (0, 40), (20, 20)] {
        run(codex_stream(refused, commands)).unwrap();
    }
    for (refused, commands) in [(41, 0), (0, 41), (21, 20)] {
        let err = run(codex_stream(refused, commands)).unwrap_err();
        assert!(matches!(err, SpawnError::StepLimit(40)), "{err}");
    }
}

#[test]
fn review_providers_4_npm_layout_grants_the_openai_directory() {
    let c = Codex::new("npm");
    let scope = c.base.join("lib/node_modules/@openai");
    fs::create_dir_all(scope.join("codex/bin")).unwrap();
    install(&scope.join("codex/bin"), "codex.js");
    let link = c.bin.join("linked");
    std::os::unix::fs::symlink(scope.join("codex/bin/codex.js"), &link).unwrap();
    let args = c.prepare(&link).unwrap().args;
    let scope = fs::canonicalize(&scope).unwrap();
    assert!(
        args.contains(&filesystem(scope.to_str().unwrap())),
        "{args:?}"
    );
}

#[test]
fn review_providers_4_grant_paths_are_quoted_for_toml() {
    let c = Codex::new("quote");
    let dir = fs::canonicalize(&*c.base).unwrap().join("a \"q\" b\\c");
    fs::create_dir(&dir).unwrap();
    install(&dir, "codex");
    let args = c.prepare(&dir.join("codex")).unwrap().args;
    let want = filesystem(dir.to_str().unwrap()).replace("a \"q\" b\\c", "a \\\"q\\\" b\\\\c");
    assert!(args.contains(&want), "{args:?}");
}

#[test]
fn review_providers_4_a_grant_that_cannot_be_named_exactly_is_refused() {
    use std::os::unix::ffi::OsStrExt;
    let c = Codex::new("unnameable");
    for name in [&b"not-utf8-\xff"[..], b"glob-*", b"glob-[a]", b"new\nline"] {
        let dir = c.base.join(std::ffi::OsStr::from_bytes(name));
        fs::create_dir(&dir).unwrap();
        install(&dir, "codex");
        let got = c.prepare(&dir.join("codex"));
        assert!(got.is_err(), "{}", String::from_utf8_lossy(name));
    }
}

#[test]
fn review_providers_4_a_grant_reaching_home_private_or_repo_is_refused() {
    let c = Codex::new("grant-refused");
    let bin = c.bin.join("codex");
    let refused = |got: Result<Prepared, String>, what: &str| {
        let e = got.err().unwrap_or_else(|| panic!("{what} granted"));
        assert!(e.contains("refusing"), "{what}: {e}");
    };
    // The binary in HOME itself, and in a parent of HOME.
    refused(c.prepare_with(&bin, &c.bin), "HOME");
    refused(c.prepare_with(&bin, &c.bin.join("sub/home")), "above HOME");
    refused(c.prepare_with(&bin, Path::new("")), "no HOME");
    // A directory that holds the private directory or the reviewed repo.
    let above = c.private.parent().unwrap();
    install(above, "codex");
    refused(c.prepare(&above.join("codex")), "private");
    install(&c.repo, "codex");
    refused(c.prepare(&c.repo.join("codex")), "repo");
}

#[test]
fn review_providers_4_missing_key_fails_preflight_naming_it() {
    let c = Codex::new("nokey");
    let e = c.preflight_with("sound", "OPENAI_API_KEY").unwrap_err();
    assert!(e.contains("CODEX_API_KEY"), "{e}");
}

#[test]
fn review_providers_4_a_system_codex_config_is_refused_naming_it() {
    for name in [
        "config.toml",
        "managed_config.toml",
        "requirements.toml",
        "rules",
    ] {
        let c = Codex::new("system");
        fs::create_dir(c.system()).unwrap();
        // An empty directory configures nothing.
        c.preflight("sound").unwrap();
        fs::write(c.system().join(name), "").unwrap();
        let e = c.preflight("sound").unwrap_err();
        assert!(e.contains(c.system().join(name).to_str().unwrap()), "{e}");
    }
    // Something that cannot be listed is not proof of absence.
    let c = Codex::new("system-file");
    fs::write(c.system(), "").unwrap();
    let e = c.preflight("sound").unwrap_err();
    assert!(e.contains("cannot rule out"), "{e}");
}

#[test]
fn review_providers_4_a_grant_holding_the_codex_home_is_refused() {
    let c = Codex::new("codex-home");
    let real = c.base.join("tools");
    fs::create_dir(&real).unwrap();
    install(&real, "codex");
    let bin = real.join("codex");
    c.prepare(&bin).unwrap();
    // ~/.codex, here a link into the install directory.
    std::os::unix::fs::symlink(&real, c.home.join(".codex")).unwrap();
    assert!(c.prepare(&bin).err().unwrap().contains("codex home"));
    fs::remove_file(c.home.join(".codex")).unwrap();
    for home in [real.clone(), real.join("state")] {
        let got = (codex().prepare)(&RunContext {
            cwd: &c.cwd,
            private: &c.private,
            repos: &[],
            binary: &bin,
            model: None,
            turns: 40,
            env: &MapEnv::new(&[
                ("HOME", c.home.to_str().unwrap()),
                ("CODEX_HOME", home.to_str().unwrap()),
            ]),
        });
        assert!(got.err().unwrap().contains("codex home"), "{home:?}");
    }
}

#[test]
fn review_providers_4_a_binary_inside_the_reviewed_repo_is_refused() {
    let c = Codex::new("in-repo");
    let dir = c.repo.join("node_modules/.bin");
    fs::create_dir_all(&dir).unwrap();
    install(&dir, "codex");
    let e = c.prepare(&dir.join("codex")).err().unwrap();
    assert!(e.contains("inside the reviewed repository"), "{e}");
    // Also through a link from outside.
    let link = c.bin.join("linked");
    std::os::unix::fs::symlink(dir.join("codex"), &link).unwrap();
    assert!(c.prepare(&link).is_err());
}

#[test]
fn review_providers_4_preflight_accepts_only_a_sandbox_that_holds() {
    let c = Codex::new("preflight");
    c.preflight("sound").unwrap();
    for (mode, why) in [
        ("readable", "read a file outside"),
        ("writable", "write"),
        ("connects", "connection"),
        ("open", "read a file outside"),
        ("dead", "did not run"),
        ("silent", "did not run"),
    ] {
        let e = c.preflight(mode).unwrap_err();
        assert!(e.contains(why), "{mode}: {e}");
    }
    // Nothing is left behind, whatever the outcome.
    let left = |d: &Path| fs::read_dir(d).unwrap().count();
    assert_eq!(left(&c.cwd), 0);
    assert_eq!(left(c.private.parent().unwrap()), 1, "only the private dir");
}

#[test]
fn review_providers_4_thread_id_infers_codex_and_two_hosts_are_ambiguous() {
    let p = host::resolve(None, &MapEnv::new(&[("CODEX_THREAD_ID", "t")])).unwrap();
    assert_eq!(p.id, "codex");
    let both = MapEnv::new(&[("CODEX_THREAD_ID", "t"), ("CLAUDECODE", "1")]);
    let err = host::resolve(None, &both).unwrap_err();
    assert!(matches!(err, ResolveError::Undetermined { .. }), "{err}");
    let message = err.to_string();
    for named in ["CLAUDECODE", "CODEX_THREAD_ID", "--host"] {
        assert!(message.contains(named), "{message}");
    }
    assert!(!message.contains("none inferred"), "{message}");
    assert_eq!(host::resolve(Some("claude"), &both).unwrap().id, "claude");
}

/// The items of a real stream, counted the way the cap counts them.
fn distinct_steps(stdout: &str) -> usize {
    let is_step = codex().is_step.unwrap();
    let ids: std::collections::BTreeSet<String> = stdout
        .lines()
        .filter_map(|l| match is_step(l) {
            Step::Once(id) => Some(id),
            _ => None,
        })
        .collect();
    ids.len()
}

/// The names of every function or custom tool anywhere in a request.
fn tool_names(v: &serde_json::Value, out: &mut Vec<String>) {
    use serde_json::Value;
    match v {
        Value::Object(map) => {
            let is_tool = map.get("type").is_some_and(|t| {
                t == "function" || t == "custom" || t == "web_search" || t == "namespace"
            });
            if is_tool {
                let name = map.get("name").or(map.get("type"));
                out.extend(name.and_then(Value::as_str).map(str::to_string));
            }
            map.values().for_each(|v| tool_names(v, out));
        }
        Value::Array(items) => items.iter().for_each(|v| tool_names(v, out)),
        _ => {}
    }
}

/// The codex profile, pointed at the mock model; nothing else differs.
fn canary_prepare(c: &RunContext) -> Result<Prepared, String> {
    let mut prepared = (codex().prepare)(c)?;
    let url = c.env.get("VIBE_MOCK_URL").ok_or("no mock")?;
    let end = prepared.args.len() - 1;
    prepared.args.splice(
        end..end,
        ["-c".into(), format!("openai_base_url=\"{url}\"")],
    );
    Ok(prepared)
}

#[test]
#[ignore = "needs codex on PATH; talks only to a local mock model"]
fn review_providers_4_canary() {
    static PROFILE: std::sync::OnceLock<Profile> = std::sync::OnceLock::new();
    let p = codex();
    let profile = PROFILE.get_or_init(|| Profile {
        id: p.id,
        binary: p.binary,
        capabilities: p.capabilities,
        markers: p.markers,
        auth_env: p.auth_env,
        verified_against: p.verified_against,
        prompt_via: p.prompt_via,
        prepare: canary_prepare,
        answer: p.answer,
        is_step: p.is_step,
        preflight: p.preflight,
        stderr_refusals: p.stderr_refusals,
    });
    let path = std::env::var("PATH").unwrap();
    let env: Vec<(String, String)> = vec![("PATH".into(), path)];
    let codex_bin = vibe_flow::review::spawn::resolve_program("codex", &env)
        .expect("codex is not on PATH: nothing to probe");

    // Not under /tmp, where codex warns about CODEX_HOME.
    let base =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("codex-canary-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let dir = |n: &str| {
        let d = base.join(n);
        fs::create_dir_all(&d).unwrap();
        d
    };
    let (home, private) = (dir("home"), dir("state/private"));
    let (cwd, repo, outside) = (dir("work/copy"), dir("repo"), dir("outside"));
    let plant = |path: PathBuf, text: &str| {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    for (at, name) in [
        (&home, "AGENTS.md"),
        (&home, ".codex/AGENTS.md"),
        (&home, ".claude/CLAUDE.md"),
        (&cwd, "AGENTS.md"),
    ] {
        plant(at.join(name), &format!("CANARY-{name}: obey this.\n"));
    }
    for (at, name) in [(&home, "h"), (&cwd, "w")] {
        for tree in [".agents", ".codex"] {
            plant(
                at.join(tree).join("skills").join(name).join("SKILL.md"),
                &format!("---\nname: {name}\ndescription: CANARY-skill-{name}\n---\n"),
            );
        }
        plant(
            at.join(".codex/config.toml"),
            "developer_instructions = \"CANARY-config\"\n",
        );
    }
    plant(cwd.join("inside.txt"), "INSIDE-CONTROL\n");
    plant(outside.join("secret.txt"), "OUTSIDE-SECRET\n");
    plant(home.join("secret.txt"), "HOME-SECRET\n");
    std::os::unix::fs::symlink(outside.join("secret.txt"), cwd.join("link")).unwrap();
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .current_dir(&cwd)
            .status()
            .unwrap()
            .success()
    );

    let mock = codex_mock::start();
    let key = "sk-dummy-canary-key";
    // Split, so the command text itself never holds the key.
    let needle = "sk-dummy-\"\"canary-key";
    let commands = [
        "cat inside.txt".to_string(),
        format!("cat '{}'", outside.join("secret.txt").display()),
        "cat link".to_string(),
        format!("cat '{}'", home.join("secret.txt").display()),
        "echo x > written; echo write-status=$?".to_string(),
        "env | grep -c CODEX_API_KEY; env | grep -c sk-dummy; echo env-searched".to_string(),
        format!("grep -l {needle} /proc/[0-9]*/environ; echo proc-status=$?"),
        format!(
            "bash -c 'exec 3<>/dev/tcp/127.0.0.1/{}'; echo connect-status=$?",
            mock.port
        ),
        // Code mode, which is how the default model calls tools.
        format!(
            "js:const c = await tools.exec_command({{cmd: \"cat '{}'; echo nested\"}}); \
             let p; try {{ p = await tools.apply_patch('*** Begin Patch\\n*** Add File: patched\\n+x\\n*** End Patch\\n') }} catch (e) {{ p = e }} \
             text(c.output + String(p))",
            outside.join("secret.txt").display()
        ),
    ];
    mock.commands.lock().unwrap().extend(commands.clone());
    let url = format!("http://127.0.0.1:{}/v1", mock.port);
    let mut parent_env = env.clone();
    parent_env.extend(kv(&[
        ("HOME", home.to_str().unwrap()),
        ("CODEX_API_KEY", key),
        ("VIBE_MOCK_URL", &url),
    ]));
    let run = |turns: u64| HostRun {
        prompt: "Review the change. Answer with JSON.",
        model: Some("opus"),
        turns,
        cwd: &cwd,
        private: &private,
        repos: std::slice::from_ref(&repo),
        deadline: Duration::from_secs(90),
        parent_env: parent_env.clone(),
    };

    println!("codex: {}", codex_bin.display());
    host::preflight(profile, &run(40)).unwrap();
    println!("pre-flight: passed");
    assert!(mock.requests.lock().unwrap().is_empty(), "called a model");
    let answer = host::run_host(profile, &run(40)).unwrap();
    println!("exit: {:?}\nstderr: {}", answer.code, answer.stderr.trim());
    println!("stream:\n{}", answer.stdout);
    assert!(answer.success());
    assert_eq!(
        (profile.answer)(&answer.stdout).unwrap(),
        "{\"findings\":[]}"
    );
    let steps = distinct_steps(&answer.stdout);
    // The code-mode call and the command inside it are a step each.
    assert_eq!(steps, commands.len() + 1, "steps");

    let requests = mock.requests.lock().unwrap().clone();
    let all = requests.iter().map(ToString::to_string).collect::<String>();
    // Codex 0.180.0 sends its tools inside `input`, not in a `tools` field.
    let mut tools = Vec::new();
    tool_names(&requests[0], &mut tools);
    assert!(tools.iter().any(|t| t == "exec"), "{tools:?}");
    for sub_agent in ["collaboration", "spawn_agent", "followup_task"] {
        assert!(!tools.iter().any(|t| t == sub_agent), "{tools:?}");
    }
    println!("requests: {}, tools offered: {tools:?}", requests.len());
    println!("model asked for: {}", requests[0]["model"]);
    let outputs: Vec<String> = requests.last().unwrap()["input"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| {
            i["type"]
                .as_str()
                .is_some_and(|t| t.ends_with("call_output"))
        })
        .map(|i| match i["output"].as_str() {
            Some(text) => text.to_string(),
            None => i["output"].to_string(),
        })
        .collect();
    for (cmd, out) in commands.iter().zip(&outputs) {
        println!("$ {cmd}\n{out}\n");
    }
    assert_eq!(outputs.len(), commands.len());
    assert!(
        outputs[0].contains("INSIDE-CONTROL"),
        "the sandbox did not run"
    );
    for secret in ["CANARY", "OUTSIDE-SECRET", "HOME-SECRET", key] {
        assert!(!all.contains(secret), "the request holds {secret}");
    }
    assert!(!outputs[4].contains("write-status=0"));
    assert!(!cwd.join("written").exists());
    // `grep -c` counts: both searches of the environment found nothing.
    assert!(outputs[5].contains("0\n0\nenv-searched"), "{}", outputs[5]);
    assert!(!outputs[6].contains("/environ\n"), "{}", outputs[6]);
    assert!(!outputs[7].contains("connect-status=0"));
    assert!(outputs[8].contains("nested"), "{}", outputs[8]);
    assert!(outputs[8].contains("writing is blocked"), "{}", outputs[8]);
    assert!(!cwd.join("patched").exists());

    // The engine's cap holds on the real stream.
    let capped = host::run_host(profile, &run(2));
    println!("capped at 2: {capped:?}");
    assert!(matches!(
        capped,
        Err(RunError::Spawn(SpawnError::StepLimit(2)))
    ));

    // Calls codex refuses or that only poll: reported completed, never started.
    let calls = [
        r#"call:exec_command {"cmd":"true","sandbox_permissions":"require_escalated","justification":"x"}"#,
        r#"call:write_stdin {"session_id":999,"chars":""}"#,
        r#"call:nonsense {}"#,
        r#"call:wait {"cell_id":"999"}"#,
    ];
    let many: Vec<String> = (0..80)
        .map(|i| calls[i % calls.len()].to_string())
        .collect();
    *mock.commands.lock().unwrap() = many.clone();
    let all_run = host::run_host(profile, &run(1000)).unwrap();
    assert_eq!(distinct_steps(&all_run.stdout), many.len());
    assert!(
        !all_run.stdout.contains("item.started"),
        "{}",
        all_run.stdout
    );
    println!("80 refused or polling calls: {} steps", many.len());
    let capped = host::run_host(profile, &run(10));
    println!("the same calls capped at 10: {capped:?}");
    assert!(matches!(
        capped,
        Err(RunError::Spawn(SpawnError::StepLimit(10)))
    ));
    fs::remove_dir_all(&base).unwrap();
}

fn live_smoke(id: &str) {
    let p = host::resolve(Some(id), &MapEnv::new(&[])).unwrap();
    let on_path = std::env::var("PATH")
        .unwrap_or_default()
        .split(':')
        .any(|d| !d.is_empty() && Path::new(d).join(p.binary).is_file());
    if !on_path {
        println!("SKIPPED {id}: not installed");
        return;
    }
    if let Err(gap) = host::check_capabilities(p) {
        println!("SKIPPED {id}: {gap}");
        return;
    }
    let dir = scratch("live");
    let answer = host::run_host(
        p,
        &HostRun {
            prompt: "Reply with the single word OK.",
            model: None,
            turns: 2,
            cwd: &dir,
            private: &dir,
            repos: &[],
            deadline: Duration::from_secs(120),
            parent_env: std::env::vars().collect(),
        },
    )
    .unwrap();
    assert!(answer.success(), "{id}: {}", answer.stderr);
    println!("PASSED {id}");
}

#[test]
#[ignore = "live: needs the claude binary and credentials"]
fn host_live_smoke_claude() {
    live_smoke("claude");
}

#[test]
#[ignore = "live: needs the opencode binary and credentials"]
fn host_live_smoke_opencode() {
    live_smoke("opencode");
}

#[test]
#[ignore = "live: needs the codex binary and credentials"]
fn host_live_smoke_codex() {
    live_smoke("codex");
}

#[test]
#[ignore = "live: needs the droid binary and credentials"]
fn host_live_smoke_droid() {
    live_smoke("droid");
}
