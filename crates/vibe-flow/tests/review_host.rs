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
use vibe_flow::review::spawn::{SpawnError, SpawnRequest, StepCap, spawn};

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
    let expect_claude = std::env::var("CLAUDECODE").is_ok_and(|v| !v.is_empty());
    assert_eq!(ambient.is_ok(), expect_claude);
}

fn claude_prepared(model: Option<&str>, turns: u64) -> Prepared {
    let p = host::resolve(Some("claude"), &MapEnv::new(&[])).unwrap();
    (p.prepare)(&RunContext {
        cwd: Path::new("/work"),
        private: Path::new("/private"),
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

fn is_step(line: &str) -> bool {
    line.starts_with("step ")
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
