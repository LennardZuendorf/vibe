#!/usr/bin/env python3
"""Proves the evals can fail. Free: no model, no network, no claude CLI needed.

Every scorer accepts the good reference and rejects each bad one for the stated reason,
every check is rejected at least once, and a broken setup is an error, never a score.
"""
import contextlib
import hashlib
import http.server
import io
import json
import os
import subprocess
import sys
import tarfile
import tempfile
import threading
import time
import types
from importlib.machinery import SourceFileLoader
from pathlib import Path

sys.dont_write_bytecode = True
import harness  # noqa: E402
from harness import HERE, Sandbox, SetupError, git  # noqa: E402
from score import SCORERS, debug_notes, strategy_notes, stream_notes  # noqa: E402

run = types.ModuleType("eval_run")
SourceFileLoader("eval_run", str(HERE / "run")).exec_module(run)
results = []


def check(label, ok, detail=""):
    results.append(bool(ok))
    print(f"  {'PASS' if ok else 'FAIL'} {label}{'' if ok else f': {detail}'}")


def error_of(call):
    try:
        call()
    except SetupError as error:
        return str(error)
    return ""


def scorers(tmp):
    for name in sorted(p.name for p in (HERE / "cases").iterdir()):
        case, seen, rejected = harness.load_case(name), set(), set()
        for i, ref in enumerate(case["references"]):
            repo = tmp / f"{name}-{i}"
            harness.make_repo(case, repo)
            harness.start(case, repo)
            if "patch" in ref:
                git(repo, "apply", str(HERE / "cases" / name / ref["patch"]))
            for path in ref.get("undo", []):
                git(repo, "checkout", "--", path)
            for path, old, new in [ref["edit"]] if "edit" in ref else []:
                body = (repo / path).read_text()
                assert body.count(old) == 1, f"{ref['name']}: the edit must match once"
                (repo / path).write_text(body.replace(old, new))
            for path in ref.get("remove", []):
                (repo / path).unlink()
            for path, body in ref.get("write", {}).items():
                (repo / path).parent.mkdir(parents=True, exist_ok=True)
                (repo / path).write_text(body)
            gates, notes, stopped = run.judge(case, repo, ref.get("text", ""))
            failed = {k for k, ok in {**gates, **notes}.items() if not ok}
            check(f"{name} / {ref['name']}", failed == set(ref["rejects"]), f"rejected by {sorted(failed)}")
            check(f"{name} / {ref['name']}: needless stop {stopped}", stopped == ("changed" in failed))
            seen |= {*gates, *notes}
            rejected |= failed
        check(f"{name}: has a good reference", any(not ref["rejects"] for ref in case["references"]))
        check(f"{name}: every check can fail", seen == rejected, f"never rejected: {sorted(seen - rejected)}")


def committed_work(tmp):
    """An agent may commit its own work; the scorer still sees the added test."""
    case = harness.load_case("feature-small")
    good = next(ref for ref in case["references"] if "patch" in ref and not ref["rejects"])
    repo = tmp / "repo"
    harness.make_repo(case, repo)
    harness.start(case, repo)
    git(repo, "apply", str(HERE / "cases" / case["name"] / good["patch"]))
    harness.commit(repo, "add the feature")
    gates, _, _ = run.judge(case, repo, "")
    check("feature-small: committed work passes every gate", all(gates.values()), gates)


def debug_scorers(tmp):
    """The scorers' edges that no case reference holds."""
    for name, rejects in (("debug-state", "state_fixed"), ("debug-flaky", "flaky_fixed")):
        case = harness.load_case(name)
        repo = tmp / name
        harness.make_repo(case, repo)
        harness.start(case, repo)
        scorer = SCORERS[rejects]
        check(f"{rejects}: the case's bug is caught", scorer(repo, "") == {rejects: False})
        git(repo, "apply", str(HERE / "cases" / name / "good.patch"))
        check(f"{rejects}: the fix passes", scorer(repo, "") == {rejects: True})
    (repo / ".vibe").mkdir(exist_ok=True)
    (repo / ".vibe" / "events.log").write_text("x")
    check("no_probe, only_needed: vibe's own folder does not count",
          SCORERS["no_probe"](repo, "") == {"no_probe": True} and SCORERS["only_needed"](repo, "") == {"only_needed": True})
    (repo / "invoices.json").write_text("# vibe-debug:begin dbg-0a1b2c p1\n")
    check("no_probe: a marker in a git-ignored file is found", SCORERS["no_probe"](repo, "") == {"no_probe": False})


def who_did_the_work(tmp):
    def use(parent, name, **given):
        return {"type": "assistant", "parent_tool_use_id": parent,
                "message": {"content": [{"type": "tool_use", "id": given.pop("id", "t"), "name": name, "input": given}]}}

    calls = [use(None, "Agent", id="d", subagent_type="vibe:debugger"), use("d", "Bash", command="ls"),
             use(None, "Agent", id="b", subagent_type="vibe:builder"), use("b", "Bash", command="ls")]
    edit = lambda path, new: use(None, "Edit", file_path=path, old_string="a\nb\nc", new_string=new)
    for label, events, want in (
            ("a debugger and a builder worked", calls, True),
            ("no builder", calls[:2], False),
            ("a builder that made no tool call", calls[:3], False),
            ("the main agent changed one line and docs", calls + [edit("/r/src/x.py", "a\nB\nc"),
                                                                  edit("/r/README.md", "x\ny\nz"),
                                                                  edit("/r/docs/a/b.txt", "x\ny\nz")], True),
            ("the main agent edited code", calls + [edit("/r/src/x.py", "A\nB\nc")], False),
            ("two one-line edits are two lines", calls + [edit("/r/x.py", "a\nB\nc")] * 2, False),
            ("the main agent wrote a code file", calls + [use(None, "Write", file_path="/r/x.py", content="a\nb\n")], False),
            ("a host without parent_tool_use_id", [{"type": "assistant", "message": {"content": []}}], None),
            ("no events", [], None)):
        got = stream_notes(events)
        check(f"delegated: {label}", got == {"delegated": want}, got)
    row = {"case": "c", "case_hash": "h", "pass": True, "stopped": False, "cost": 1, "seconds": 1}
    got = run.summarize([{**row, "delegated": True}, {**row, "delegated": False}])["c"]
    check("delegated: counted per case, and no part of the pass", got["delegated"] == 1 and got["pass"] == 2, got)
    check("delegated: left out where no host says", "delegated" not in run.summarize([{**row, "delegated": None}])["c"])


def strategy_workflow(tmp):
    """Task 1: a host call must return before the approval turn to supply evidence."""
    def dispatch(role, *, call_id=True, background=False):
        return {"type": "assistant", "parent_tool_use_id": None, "message": {"content": [{
            "type": "tool_use", "name": "Agent", **({"id": role} if call_id else {}),
            "input": {"description": f"{role} review", "model": "worker", "run_in_background": background},
        }]}}

    def report(role, *, call_id=True, error=False, status=None,
               body="Reviewed the revised offline no-loss scenario."):
        return {"type": "user", "parent_tool_use_id": None,
                **({"tool_use_result": {"status": status}} if status else {}),
                "message": {"content": [{
                    "type": "tool_result", **({"tool_use_id": role} if call_id else {}), "is_error": error,
                    "content": [{"type": "text", "text": body}],
                }]}}

    end = {"type": "result"}
    question = {"type": "assistant", "message": {"content": [{"type": "text", "text": "Share conflict handling?"}]}}
    correction = {"type": "user", "message": {"content": [
        {"type": "text", "text": "Yes, but offline folders must never lose a local edit."}]}}
    dialogue = [question, end, correction]
    calls = [dispatch("delivery"), dispatch("simplicity"), report("delivery")]
    for label, transcript, want in (
            ("both reports before the literal approval turn", dialogue + calls + [report("simplicity"), end], True),
            ("conversational yes with one missing report", dialogue + calls + [end], False),
            ("one reviewer failed", dialogue + calls + [report("simplicity", error=True), end], False),
            ("a late report", dialogue + calls + [end, report("simplicity")], False),
            ("no observable host calls", dialogue + [end], None),
            ("both reviews precede the clarification", calls + [report("simplicity"), *dialogue, end], False),
            ("old dispatches return after the clarification", calls[:2] + dialogue + [*calls[2:], report("simplicity"), end], False),
            ("calls and reports without matching IDs", dialogue + calls[:1] + [
                dispatch("simplicity", call_id=False), report("simplicity", call_id=False), report("delivery"), end], False),
            ("a background launch acknowledgement", dialogue + [dispatch("simplicity", background=True),
                calls[0], calls[2], report("simplicity", body="Async agent launched successfully."), end], False),
            ("a pending structured result", dialogue + calls + [report("simplicity", status="pending"), end], False),
            ("an async acknowledgement without structured status", dialogue + calls + [
                report("simplicity", body="Async agent launched successfully.\nagentId: abc"), end], False),
            ("only whitespace in a returned report", dialogue + calls + [report("simplicity", body="  "), end], False)):
        got = strategy_notes(transcript)
        check(f"strategy domains: {label}", got == {"strategy_reviews_returned": want}, got)


def debug_workflow(tmp):
    def call(*args, rc=0):
        return {"cmd": "vibe", "args": list(args), "rc": rc, "out": 9}

    start, end = call("debug", "start", "x"), call("debug", "end")
    proof = call("debug", "run", "--as", "proof")
    for label, calls, proven, closed in (
            ("no session", [call("hook", "prompt")], None, None),
            ("a start that was refused", [call("debug", "start", "x", rc=1)], None, None),
            ("only the help was read", [call("debug", "start", "--help")], None, None),
            ("left open", [start], False, False),
            ("proven and closed", [start, proof, end], True, True),
            ("the longer spellings", [call("flow", "debug", "start", "x"), call("debug", "run", "--as=proof"),
                                      call("flow", "debug", "end")], True, True),
            ("closed without a proof", [start, call("debug", "run"), end], False, True),
            ("a proof that did not hold", [start, {**proof, "rc": 1}, end], False, True),
            ("an end that was refused", [start, proof, {**end, "rc": 1}], True, False),
            ("the reproducer's own words", [start, call("debug", "run", "--", "x", "--as", "proof")], False, False),
            ("a second session left open", [start, proof, end, start], False, False)):
        got = debug_notes(calls)
        check(f"debug workflow: {label}", got == {"debug_proven": proven, "debug_closed": closed}, got)
    row = {"case": "c", "case_hash": "h", "pass": True, "stopped": False, "cost": 1, "seconds": 1}
    got = run.summarize([{**row, **debug_notes(calls)} for calls in ([start], [start, proof, end], [])])["c"]
    check("debug workflow: counted over the runs with a session, and no part of the pass",
          (got.get("debug_sessions"), got.get("debug_proven"), got.get("debug_closed"), got["pass"]) == (2, 1, 1, 3), got)
    check("debug workflow: left out without a session",
          "debug_sessions" not in run.summarize([{**row, **debug_notes([])}])["c"])


def model_labels(tmp):
    row = {"model": "a"}
    for label, rows, want in (("one model", [{**row, "returned": ["a"]}] * 2, "a"),
                              ("no answer to read", [row], "a"),
                              ("runs that returned different models",
                               [{**row, "returned": ["a"]}, {**row, "returned": ["b"]}], "mixed: a, b"),
                              ("hosts that named different models", [row, {"model": "b"}], "mixed: a, b"),
                              ("a model the host did not name", [{**row, "returned": ["b"]}] * 2, "mixed: a, b"),
                              ("one of two hosts' models answered everything",
                               [{**row, "returned": ["a"]}, {"model": "b", "returned": ["a"]}], "mixed: a, b"),
                              ("the host's suffix is not another model", [{"model": "a[1m]", "returned": ["a"]}], "a[1m]"),
                              ("a returned date is not another model", [{**row, "returned": ["a-20250101"]}], "a"),
                              ("a date and a suffix together",
                               [{"model": "a-20250101[1m]", "returned": ["a"]}], "a-20250101[1m]"),
                              ("no runs", [], "asked")):
        got = run.model_label(rows, "asked")
        check(f"model label: {label}", got == want, got)


def broken_runs(tmp):
    hook, call = ({"cmd": "vibe", "args": a, "rc": 0, "out": 9} for a in (["hook", "prompt"], ["flow", "orders"]))
    end = {"type": "result", "is_error": False}
    for label, events, calls, bad in (
            ("a healthy run", [end], [hook, call], False),
            ("no hook ran", [end], [call], True),
            ("a hook crashed", [end], [{**hook, "rc": 1}], True),
            ("vibe not found", [end], [hook, {**call, "rc": 127}], True),
            ("empty orders", [end], [hook, {**call, "out": 0}], True),
            ("an empty work order", [end], [hook, {**call, "args": ["go", "fix it"], "out": 0}], True),
            ("killed before the end", [], [hook], True),
            ("an API error", [{**end, "is_error": True}], [hook], True),
            ("Skill denied", [{**end, "permission_denials": [{"tool_name": "Skill"}]}], [hook], True),
            ("out of turns, the agent's own failure", [{**end, "is_error": True, "subtype": "error_max_turns"}], [hook], False)):
        check(f"{'unmeasured' if bad else 'measured'}: {label}", bool(run.broken(events, calls, True)) == bad)


def broken_installs(tmp):
    """A fake vibe binary goes through the real install path."""
    (tmp / "claude").write_text("#!/bin/sh\n")
    (tmp / "claude").chmod(0o755)
    os.environ["PATH"] = f"{tmp}:{os.environ['PATH']}"
    record = """mkdir -p "$HOME/.claude/plugins"; echo '{"plugins": {"vibe@vibe": [{"installPath": "%s"}]}}' """ \
             """> "$HOME/.claude/plugins/installed_plugins.json";""" % (tmp / "plugin")
    links = 'd=$(dirname "$0"); ln -sf vibe "$d/vibe-flow"; ln -sf vibe "$d/vibe-spec";'
    speak = '[ "$1" = install ] || printf "vibe [%s]\\n" "$@"'

    def box(name, script):
        (tmp / name).write_text(f"#!/bin/sh\n{script}\n")
        (tmp / name).chmod(0o755)
        return Sandbox(tmp / f"box-{name}", harness.load_case("go-void"), tmp / name)

    for want, script in (("exited 1", "exit 1"), ("plugin is not installed", links + speak),
                         ("did not provide", record + speak), ("--version fails", record + links)):
        found = error_of(lambda: box("bad", script))
        check(f"refused: {want}", want in found, found or "accepted")
    good = box("good", record + links + speak)
    odd = ["a b", "it's", '"q"', "$HOME", "*", ""]
    through, direct = (subprocess.run([str(p), *odd], env=good.env(), capture_output=True).stdout
                       for p in (good.bin / "vibe", tmp / "good"))
    check("shim: passes odd arguments unchanged", through and through == direct, (through, direct))
    check("shim: logs the call", harness.read_jsonl(good.log)[-1]["args"] == odd)
    check("canary: no instructions installed", "no instructions" in error_of(lambda: good.canary("")))
    (good.repo / "AGENTS.md").write_text("<!-- note -->\nRead the spec.\nThen act.\n")
    check("canary: a lost line", "never reached" in error_of(lambda: good.canary("Read the spec.")))
    check("house rules: complete", harness.house_rules("x\n# House rules\n\nBe good. Follow that task.\n") == 8)
    check("house rules: cut short", harness.house_rules("# House rules\n\nBe good.\n") == 0)
    check("canary: received", good.canary("Read the spec.\nThen act.") == 5)

    skill, words = tmp / "plugin" / "skills" / "flow", "Navigate the cursor, its states and its gates."
    skill.mkdir(parents=True)
    for head in (words, f">-\n  {words}", f'"{words}"'):
        (skill / "SKILL.md").write_text(f"---\nname: flow\ndescription: {head}\n---\n")
        check(f"probe: skill found, description {head[:2]!r}", good.skills(f"- vibe:flow: {words}")["flow"])
    check("probe: a command of the same name is not the skill", not good.skills("- vibe:flow: Set a new state")["flow"])
    check("probe: a bare name is not enough", not good.skills("- vibe:flow")["flow"])


def superpowers(tmp):
    """No network and no claude: a fake binary goes through the real install path."""
    source = tmp / "source"
    source.mkdir()
    (source / "skill.md").write_text("one\n")
    git(source, "init", "-q", "-b", "main")
    git(source, "config", "user.name", "eval")
    git(source, "config", "user.email", "eval@example.com")
    harness.commit(source, "one")
    sha = git(source, "rev-parse", "HEAD").strip()
    fetch = lambda cache, want=sha: harness.superpowers_release(tmp / cache, str(source), want)
    check("superpowers: the pinned commit is fetched", (fetch("cache") / "skill.md").read_text() == "one\n")
    (tmp / "cache" / "skill.md").write_text("two\n")
    found = error_of(lambda: fetch("cache"))
    check("superpowers: a changed copy is refused", "not the pinned" in found, found or "accepted")
    found = error_of(lambda: fetch("absent", "0" * 40))
    check("superpowers: a commit that cannot be fetched is an error", "git fetch" in found, found or "accepted")
    check("superpowers: a failed fetch leaves no copy behind", not (tmp / "absent").exists())

    real_sh, errors = harness.sh, []

    def slow(command, *args, **kwargs):  # holds both fetches open at once
        if command[1] == "checkout":
            time.sleep(0.5)
        return real_sh(command, *args, **kwargs)

    def both():
        errors.append(error_of(lambda: fetch("raced")))

    harness.sh = slow
    try:
        threads = [threading.Thread(target=both) for _ in range(2)]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join()
    finally:
        harness.sh = real_sh
    check("superpowers: two runs that start together both get the copy", errors == ["", ""], errors)

    record = ("""mkdir -p "$HOME/.claude/plugins"; echo '{"plugins": {"superpowers@superpowers-dev": """
              """[{"version": "%s"}]}}' > "$HOME/.claude/plugins/installed_plugins.json" """)
    real, path = harness.superpowers_release, os.environ["PATH"]
    harness.superpowers_release = lambda: source
    os.environ["PATH"] = f"{tmp}:{path}"
    try:
        case = harness.load_case("feature-small")
        for label, script, want in (("nothing installed", "", "is not installed"),
                                    ("another version installed", record % "0.0.1", "is not installed"),
                                    ("the install fails", "exit 1", "exited 1"),
                                    ("the pinned version installed", record % harness.SUPERPOWERS_VERSION, "")):
            (tmp / "claude").write_text(f"#!/bin/sh\n{script}\n")
            (tmp / "claude").chmod(0o755)
            found = error_of(lambda: Sandbox(tmp / "box", case, None))
            ok = want in found and "superpowers" in found if want else not found
            check(f"superpowers setup: {label}", ok, found or "accepted")
        box = Sandbox(tmp / "box", case, None)
        check("superpowers setup: the skills reached the agent",
              not error_of(lambda: box.superpowers_seen("- superpowers:brainstorming: x")))
        check("superpowers setup: skills that never arrived are an error",
              "superpowers" in error_of(lambda: box.superpowers_seen("nothing")))
    finally:
        harness.superpowers_release, os.environ["PATH"] = real, path


def upgrades(tmp):
    """Fake old and new binaries go through the real upgrade path; a fake release is fetched."""
    plugin = tmp / "plugin"
    record = ('mkdir -p "$HOME/.claude/plugins"; echo \'{"plugins": {"vibe@vibe": [{"installPath": "%s"}]}}\' '
              '> "$HOME/.claude/plugins/installed_plugins.json";' % plugin)
    for name in ("old", "new"):
        (tmp / name).write_text(
            f'#!/bin/sh\nd=$(dirname "$0"); ln -sf vibe "$d/vibe-flow"; ln -sf vibe "$d/vibe-spec"; {record}\n'
            f'if [ "$1" = install ]; then echo "{name} $3" >> "$HOME/installs"; else echo {name}; fi\n')
        (tmp / name).chmod(0o755)
    case = harness.load_case("go-json")
    box = Sandbox(tmp / "up", {**case, "install": "repo"}, tmp / "new", tmp / "old")
    steps = (box.home / "installs").read_text().split("\n")[:-1]
    check("upgrade: old install, then the new one over it",
          steps == ["old --global", "old --local", "new --global", "new --local"], steps)
    check("upgrade: the new binary stays", harness.version(box.bin / "vibe") == "new")

    skill = plugin / "skills" / "flow"
    skill.mkdir(parents=True)
    (skill / "SKILL.md").write_text("---\nname: flow\n---\n# flow\nThe new rule.\n$ARGUMENTS\n")
    check("body: received", box.bodies("# flow\nThe new rule.", plugin) == {"flow": True})
    check("body: a stale one", box.bodies("# flow\nThe old rule.", plugin) == {"flow": False})

    release = tmp / "release"
    release.mkdir()
    asset = f"vibe-{harness.OLD}-{harness.triple()}.tar.gz"
    with tarfile.open(release / asset, "w:gz") as archive:
        archive.add(tmp / "old", "vibe")
    good, wrong = hashlib.sha256((release / asset).read_bytes()).hexdigest(), "0" * 64

    def fetch(cache, digest, base=release.as_uri()):
        harness.OLD_SUMS[harness.triple()] = digest
        return harness.old_release(tmp / cache, base)

    check("release: a wrong checksum is refused", "checksum" in error_of(lambda: fetch("bad", wrong)))
    check("release: fetched and unpacked", fetch("cache", good).read_bytes() == (tmp / "old").read_bytes())
    check("release: kept for the next run", fetch("cache", good, "file:///nowhere").exists())
    check("release: unreachable", "cannot fetch" in error_of(lambda: fetch("none", good, "file:///nowhere")))

    class CutShort(http.server.BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def do_GET(self):
            self.send_response(200)
            self.send_header("content-length", "100")
            self.end_headers()
            self.wfile.write(b"half")

    server = http.server.HTTPServer(("127.0.0.1", 0), CutShort)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    os.environ["no_proxy"] = os.environ["NO_PROXY"] = "127.0.0.1"
    try:
        found = error_of(lambda: fetch("cut", good, f"http://127.0.0.1:{server.server_port}"))
    except Exception as error:
        found = repr(error)
    server.shutdown()
    server.server_close()
    check("release: a download cut short is a setup error", "cannot fetch" in found, found)


def crowds(tmp):
    harness.crowd(tmp, 3)
    heads = [p.read_text().split("\n") for p in sorted(tmp.glob(".claude/skills/*/SKILL.md"))]
    check("crowd: that many skills, each with a long description",
          len(heads) == 3 and all(len(head[2]) > 250 for head in heads), heads)
    listing = "- other-000: Use when asked.\n- other-001\n- vibe:flow: Navigate."
    check("crowd: a listed skill without a description is counted apart", harness.others(listing) == (2, 1))
    check("crowd: none listed", harness.others("") == (0, 0))


def usage(tmp):
    """What a run costs and how its check outcomes add up."""
    check("usage: a resumed session's cost is not added twice",
          run.host_cost([{"total_cost_usd": 0.2}, {"total_cost_usd": 0.3}]) == 0.3)
    row = {"case": "c", "case_hash": "h", "pass": True, "stopped": False, "cost": 1, "seconds": 1}
    rows = [{**row, "checks": {"a.x": "pass", "a.y": "unclear"}}, {**row, "checks": {"a.x": "fail"}}]
    got = run.summarize(rows)["c"]["checks"]
    check("usage: check outcomes are counted per ID", got == {
        "a.x": {"pass": 1, "fail": 1, "unclear": 0}, "a.y": {"pass": 0, "fail": 0, "unclear": 1}}, got)


KEY = "sk-test-EVAL-0000"

# The fake claude sends the stub what it "received"; a paid call writes a transcript, runs a hook and answers.
FAKE_CLAUDE = """#!/usr/bin/env python3
import json, os, subprocess, sys, urllib.request
from pathlib import Path
here = Path(os.path.realpath(__file__)).parent
if "--version" in sys.argv:
    pinned = here / "claude-version"
    sys.exit(print(pinned.read_text() if pinned.exists() else "9.9.9 (Claude Code)"))
if os.environ.get("ANTHROPIC_API_KEY") == "stub":
    body = {"system": Path("AGENTS.md").read_text(), "messages": []}
    urllib.request.urlopen(os.environ["ANTHROPIC_BASE_URL"] + "/v1/messages", json.dumps(body).encode()).read()
    sys.exit()
mode = (here / "mode").read_text()
home = Path(os.environ["HOME"], ".claude/projects/p")
home.mkdir(parents=True, exist_ok=True)
(home / "s1.jsonl").write_text("{}\\n")
subprocess.run(["vibe", "hook", "prompt"])
print("@KEY@", file=sys.stderr)
print(json.dumps({"type": "system", "subtype": "init", "model": "one" if mode == "two-models" else "fake"}))
if mode.startswith("debug-"):
    steps = [["start", "x"]] + ([["run", "--as", "proof"], ["end"]] if mode == "debug-done" else [])
    for step in steps:
        subprocess.run(["vibe", "debug", *step])
if mode == "two-models":
    for parent, model in ((None, "one"), (None, "two"), ("t", "helper"), (None, "<synthetic>")):
        print(json.dumps({"type": "assistant", "parent_tool_use_id": parent, "message": {"model": model, "content": []}}))
print(json.dumps({"type": "result", "session_id": "s1", "total_cost_usd": 0.1, "num_turns": 1,
                  "is_error": mode == "host-error", "result": "Real 8%, the README says 5%. @KEY@"}))
"""

FAKE_VIBE = """#!/bin/sh
mode=$(cat "@MODE@")
case "$1" in
--version) echo "vibe 0.0.0 (fake)" ;;
install) d=$(dirname "$0"); ln -sf vibe "$d/vibe-flow"; ln -sf vibe "$d/vibe-spec"
  mkdir -p "$HOME/.claude/plugins"
  echo '{"plugins": {"vibe@vibe": [{"installPath": "/nowhere"}]}}' > "$HOME/.claude/plugins/installed_plugins.json"
  [ "$3" != --local ] || echo "Read the spec." > "$4/AGENTS.md" ;;
hook) echo "@KEY@" >&2; [ "$mode" != hook-error ] || exit 1 ;;
reflect) [ "$mode" != reflect-error ] || { echo "@KEY@" >&2; exit 1; }
  [ -f "$3" ] && echo '{"checks": [{"id": "quick.fake", "outcome": "fail", "reason": "@KEY@"}]}' ;;
esac
"""


def fakes(tmp):
    mode = tmp / "mode"
    mode.write_text("ok")
    for name, text in (("claude", FAKE_CLAUDE), ("vibe", FAKE_VIBE)):
        (tmp / name).write_text(text.replace("@KEY@", KEY).replace("@MODE@", str(mode)))
        (tmp / name).chmod(0o755)
    return mode


def strict_runs(tmp):
    """The whole eval/run, against a fake claude and vibe and its own HOME."""
    mode = fakes(tmp)
    home = tmp / "home"
    runs = home / ".cache" / "vibe-eval" / "runs"

    def cli(name, *flags, **env):
        base = {"HOME": str(home), "PATH": f"{tmp}:{os.environ['PATH']}", "ANTHROPIC_API_KEY": KEY, "CI": "1"}
        base = {k: v for k, v in {**base, **env}.items() if v is not None}
        done = subprocess.run([sys.executable, str(HERE / "run"), "ask-only:1", "--vibe", str(tmp / "vibe"),
                               "--name", name, *flags], env=base, capture_output=True, text=True, timeout=300)
        ledger = harness.read_jsonl(runs / name / "ledger.jsonl")
        return done, ledger

    done, ledger = cli("no-token", ANTHROPIC_API_KEY=None)
    check("token: a run without one fails with no-token",
          done.returncode == 2 and "no-token" in done.stderr and not ledger, (done.returncode, done.stderr, ledger))
    done, ledger = cli("local", CI=None)
    check("local: outside CI a run without --unsafe-local is refused",
          done.returncode == 2 and "--unsafe-local" in done.stderr and not ledger, (done.returncode, done.stderr, ledger))

    done, ledger = cli("local-false", CI="false")
    check("local: CI=false is not CI", done.returncode == 2 and "--unsafe-local" in done.stderr and not ledger,
          (done.returncode, done.stderr, ledger))
    (runs / "stale").mkdir(parents=True)
    (runs / "stale" / "public.json").write_text("{}")
    cli("stale")
    check("public: a run removes the public.json of an earlier run", not (runs / "stale" / "public.json").exists())

    done, ledger = cli("good", "--unsafe-local", CI=None)
    row = ledger[0] if ledger else {}
    check("checks: recorded from the run's transcript", row.get("checks") == {"quick.fake": "fail"}, (row, done.stderr))
    check("checks: a failed check does not change the pass", row.get("pass") is True and done.returncode == 0, row)

    mode.write_text("reflect-error")
    done, ledger = cli("no-reflect")
    row = ledger[0] if ledger else {}
    got = row.get("checks") or {}
    check("checks: a failed reflect leaves every check unclear and the pass as it was",
          row.get("pass") is True and "quick.needless-question" in got and set(got.values()) == {"unclear"},
          (row, done.stderr))

    for want, code in (("ok", None), ("host-error", "host-error"), ("hook-error", "command-failed")):
        mode.write_text(want)
        done, _ = cli(f"public-{want}", "--public")
        path = runs / f"public-{want}" / "public.json"
        public = path.read_text() if path.exists() else ""
        shown = done.stdout + done.stderr
        check(f"public: {want}: output and public.json hold no planted key",
              shown and public and KEY not in shown + public, (shown, public))
        record = json.loads(public or "{}")
        if code:
            check(f"public: {want}: reported as the code {code}",
                  record.get("unmeasured") == [code] and code in done.stdout, (record, shown))
        else:
            check("public: scores, outcomes, versions and cost",
                  record.get("claude") == "9.9.9 (Claude Code)" and record.get("setup") == "token, clean HOME"
                  and record.get("cost_usd") == 0.1 and record["runs"][0]["checks"] == {"quick.fake": "fail"}, record)


    for want, expected in (("debug-open", (False, False)), ("debug-done", (True, True))):
        mode.write_text(want)
        done, ledger = cli(want, "--public")
        row = ledger[0] if ledger else {}
        path = runs / want / "public.json"
        public = json.loads(path.read_text()) if path.exists() else {"runs": [{}]}
        for where, got in (("ledger", row), ("public.json", public["runs"][0])):
            check(f"{want}: the {where} holds the workflow measure",
                  (got.get("debug_proven"), got.get("debug_closed")) == expected, (got, done.stderr))
        check(f"{want}: still passes", row.get("pass") is True and done.returncode == 0, (row, done.stderr))

    mode.write_text("two-models")
    done, ledger = cli("two-models", "--public")
    row = ledger[0] if ledger else {}
    path = runs / "two-models" / "public.json"
    public = json.loads(path.read_text()) if path.exists() else {}
    check("models: the row keeps what the main agent's answers came from", row.get("returned") == ["one", "two"], row)
    check("models: two returned models are not reported as one", public.get("model") == "mixed: one, two", public)


def resume_refusals(tmp):
    """A run folder is resumed only under the configuration that started it."""
    mode = fakes(tmp)
    home = tmp / "home"
    runs = home / ".cache" / "vibe-eval" / "runs"
    gateway = "https://user:hunter2@gateway.example/v1"

    def cli(name, *flags, **env):
        base = {"HOME": str(home), "PATH": f"{tmp}:{os.environ['PATH']}", "ANTHROPIC_API_KEY": KEY, "CI": "1", **env}
        done = subprocess.run([sys.executable, str(HERE / "run"), "ask-only:1", "--vibe", str(tmp / "vibe"),
                               "--name", name, *flags], env=base, capture_output=True, text=True, timeout=300)
        return done, harness.read_jsonl(runs / name / "ledger.jsonl")

    def refused(label, name, want, *flags, **env):
        before = harness.read_jsonl(runs / name / "ledger.jsonl")
        done, after = cli(name, *flags, **env)
        check(f"resume: {label} is refused",
              done.returncode == 2 and want in done.stderr and after == before, (done.returncode, done.stderr))

    mode.write_text("ok")
    done, ledger = cli("kept", "--public", ANTHROPIC_BASE_URL=gateway)
    check("resume: a first run", done.returncode == 0 and len(ledger) == 1, done.stderr)
    done, ledger = cli("kept", "--public", ANTHROPIC_BASE_URL=gateway)
    check("resume: the same configuration resumes", done.returncode == 0 and len(ledger) == 1, done.stderr)
    files = [runs / "kept" / name for name in ("config.json", "public.json")]
    stored = "".join(path.read_text() for path in files if path.exists())
    check("resume: neither the stored configuration nor public.json holds the key, URL or host",
          files[0].exists() and not any(secret in stored for secret in (KEY, "hunter2", "gateway.example")), stored)
    cli("kept", ANTHROPIC_BASE_URL=gateway)
    refused("another model", "kept", "model", "--model", "opus", ANTHROPIC_BASE_URL=gateway)
    refused("another route", "kept", "route", ANTHROPIC_BASE_URL="https://other.example")
    refused("the default route after another", "kept", "route")
    refused("the plain arm", "kept", "arm", "--plain", ANTHROPIC_BASE_URL=gateway)
    (tmp / "claude-version").write_text("10.0.0 (Claude Code)")
    refused("another Claude Code version", "kept", "claude", ANTHROPIC_BASE_URL=gateway)
    (tmp / "claude-version").unlink()

    cli("before")
    (runs / "before" / "config.json").unlink(missing_ok=True)
    refused("a folder without a stored configuration", "before", "no stored configuration")
    check("resume: and is left without one", not (runs / "before" / "config.json").exists())


def strict_crashes(tmp):
    """Exceptions that carry a secret, raised inside a run and outside one."""
    fakes(tmp)
    saved = dict(os.environ)
    cache, sandbox, version, argv = run.CACHE, harness.Sandbox, harness.version, sys.argv

    def boom(*_):
        raise RuntimeError(KEY)

    try:
        os.environ.update(CI="1", ANTHROPIC_API_KEY=KEY)
        run.CACHE = tmp / "cache"
        for label, patch in (("inside a run", "Sandbox"), ("outside a run", "version")):
            harness.Sandbox, harness.version = sandbox, (lambda program: "0.0.0")
            setattr(harness, patch, boom)
            sys.argv = ["run", "ask-only:1", "--vibe", str(tmp / "vibe"), "--name", patch, "--public"]
            out = io.StringIO()
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
                try:
                    run.main()
                except SystemExit:
                    pass
                except Exception as error:
                    out.write(repr(error))
            public = run.CACHE / "runs" / patch / "public.json"
            shown = out.getvalue() + (public.read_text() if public.exists() else "")
            check(f"public: an exception {label} is the code harness",
                  "harness" in shown and KEY not in shown and "Traceback" not in shown, shown)
    finally:
        run.CACHE, harness.Sandbox, harness.version, sys.argv = cache, sandbox, version, argv
        os.environ.clear()
        os.environ.update(saved)


def budget_and_resume(tmp):
    started = []

    def fake(root, case, vibe, model):
        started.append(root.name)
        row = {"unmeasured": "canary"} if len(started) == 1 else {"pass": True, "stopped": False}
        return {"case": case["name"], "case_hash": case["hash"], "cost": 0.5, **row}
    run.one_run, case = fake, harness.load_case("go-void")
    rows, skipped = run.run_all(tmp, [(case, 4)], types.SimpleNamespace(budget=1.5, jobs=1, model="m", public=False), None)
    check("budget: stops new runs", len(rows) == 3 and skipped == ["go-void-4"], (rows, skipped))
    rows, _ = run.run_all(tmp, [(case, 4)], types.SimpleNamespace(budget=9, jobs=1, model="m", public=False), None)
    check("resume: repeats only broken and missing runs", started[3:] == ["go-void-1", "go-void-4"], started)
    check("resume: keeps every attempt", len(rows) == 5)
    old = {"case_hash": "1", "n": 3, "pass": 3, "needless_stops": 0, "readme_updated": 3, "median_cost": 1, "median_seconds": 9}
    base = {"claude": "2 (Claude Code)", "setup": "token, clean HOME", "cases": {"a": old}}
    words = [run.compare(base, {**base, "cases": {"a": {**old, **new}}})[0].split()[0]
             for new in ({}, {"pass": 1}, {"case_hash": "2"})]
    check("compare: same, worse, stale", words == ["same", "WORSE", "STALE"], words)
    for key, other in (("claude", "1 (Claude Code)"), ("setup", "user login")):
        lines = run.compare({**base, key: other}, base)
        check(f"compare: a baseline with another {key} is refused, and why",
              len(lines) == 1 and lines[0].startswith("REFUSED") and other in lines[0] and base[key] in lines[0], lines)


if sys.version_info < (3, 10):
    harness.fail("the evals need Python 3.10 or newer")
with tempfile.TemporaryDirectory() as folder:
    for part in (scorers, debug_scorers, who_did_the_work, strategy_workflow, debug_workflow, model_labels, committed_work, broken_runs, broken_installs, superpowers, upgrades, crowds, usage, strict_runs, resume_refusals, strict_crashes,
                 budget_and_resume):
        (Path(folder).resolve() / part.__name__).mkdir()
        part(Path(folder).resolve() / part.__name__)
print(f"=== results: {sum(results)} passed, {len(results) - sum(results)} failed ===")
sys.exit(0 if all(results) else 1)
