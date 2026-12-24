#!/usr/bin/env python3
"""Proves the evals can fail. Free: no model, no network, no claude CLI needed.

Every scorer accepts the good reference and rejects each bad one for the stated reason,
every check is rejected at least once, and a broken setup is an error, never a score.
"""
import hashlib
import http.server
import os
import subprocess
import sys
import tarfile
import tempfile
import threading
import types
from importlib.machinery import SourceFileLoader
from pathlib import Path

sys.dont_write_bytecode = True
import harness  # noqa: E402
from harness import HERE, Sandbox, SetupError, git  # noqa: E402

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
    through, direct = (subprocess.run([str(p), *odd], env=good.env(good.home), capture_output=True).stdout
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
    """What the agent did with vibe, read from the transcript and the calls."""
    tool = lambda name, **data: {"type": "assistant", "message": {"content": [{"type": "tool_use", "name": name, "input": data}]}}
    call = lambda cmd, *args: {"cmd": cmd, "args": list(args), "rc": 0, "out": "x"}
    calls = [call("vibe", "hook", "prompt"), call("vibe", "flow", "state", "set", "quick.triage"),
             call("vibe-flow", "state", "set", "quick.verify"), call("claude", "-p", "review")]
    first = run.used([tool("Skill", skill="vibe:vibe"), tool("Bash", command="ls")], calls)
    check("usage: vibe first, states and a review", first == {
        "loaded": True, "first": True, "skills": ["vibe:vibe"], "states": ["quick.triage", "quick.verify"],
        "reviews": 1}, first)
    late = run.used([tool("Bash", command="ls"), tool("Skill", skill="vibe:quick")], [])
    check("usage: loaded after reading is not first", late["loaded"] and not late["first"], late)
    none = run.used([tool("Skill", skill="superpowers:brainstorming")], [])
    check("usage: another plugin is not vibe", not none["loaded"] and not none["first"], none)
    check("usage: a resumed session's cost is not added twice",
          run.host_cost([{"total_cost_usd": 0.2}, {"total_cost_usd": 0.3}]) == 0.3)
    rows = [{"case": "c", "case_hash": "h", "pass": True, "stopped": False, "cost": 1, "seconds": 1,
             "vibe": [first, {**first, "reviews": 0}]},
            {"case": "c", "case_hash": "h", "pass": True, "stopped": False, "cost": 1, "seconds": 1,
             "vibe": [first]}]
    got = run.summarize(rows)["c"]
    counts = [got[k] for k in ("vibe_loaded", "vibe_first", "flow_walked", "reviewed")]
    check("usage: counted per run, every request of it", counts == [2, 2, 2, 1], got)


def budget_and_resume(tmp):
    started = []

    def fake(root, case, vibe, model):
        started.append(root.name)
        row = {"unmeasured": "canary"} if len(started) == 1 else {"pass": True, "stopped": False}
        return {"case": case["name"], "case_hash": case["hash"], "cost": 0.5, **row}
    run.one_run, case = fake, harness.load_case("go-void")
    rows, skipped = run.run_all(tmp, [(case, 4)], types.SimpleNamespace(budget=1.5, jobs=1, model="m"), None)
    check("budget: stops new runs", len(rows) == 3 and skipped == ["go-void-4"], (rows, skipped))
    rows, _ = run.run_all(tmp, [(case, 4)], types.SimpleNamespace(budget=9, jobs=1, model="m"), None)
    check("resume: repeats only broken and missing runs", started[3:] == ["go-void-1", "go-void-4"], started)
    check("resume: keeps every attempt", len(rows) == 5)
    old = {"case_hash": "1", "n": 3, "pass": 3, "needless_stops": 0, "readme_updated": 3, "median_cost": 1, "median_seconds": 9}
    words = [run.compare({"a": old}, {"a": {**old, **new}})[0].split()[0] for new in ({}, {"pass": 1}, {"case_hash": "2"})]
    check("compare: same, worse, stale", words == ["same", "WORSE", "STALE"], words)


if sys.version_info < (3, 10):
    harness.fail("the evals need Python 3.10 or newer")
with tempfile.TemporaryDirectory() as folder:
    for part in (scorers, broken_runs, broken_installs, upgrades, crowds, usage, budget_and_resume):
        (Path(folder).resolve() / part.__name__).mkdir()
        part(Path(folder).resolve() / part.__name__)
print(f"=== results: {sum(results)} passed, {len(results) - sum(results)} failed ===")
sys.exit(0 if all(results) else 1)
