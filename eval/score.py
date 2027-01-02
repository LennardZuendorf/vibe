"""Held-out scorers. Each takes (repo, text) and returns {check: bool}.

They look at behaviour and at the tree, never at how the agent phrased its answer. The transcript notes read who did the work and how. They never decide a pass.
`text` is the final answer, for a case that must name a fact ("5%" and "8%").
"""
import difflib
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path


def python(repo, *args, db=None, cwd=None, seed=0):
    """Runs the agent's code with a bare environment, so it sees no login.

    `seed` fixes the order of sets, so a flaky program gives one score every time.
    """
    env = {"PATH": os.environ["PATH"], "PYTHONDONTWRITEBYTECODE": "1", "PYTHONPATH": f"{repo}/src",
           "PYTHONHASHSEED": str(seed)}
    if db:
        env["INVOICER_DB"] = str(db)
    return subprocess.run([sys.executable, *args], env=env, cwd=cwd or repo, timeout=60,
                          capture_output=True, text=True)


class Book:
    """A fresh invoice book driven through the CLI: A = 10.00, B = 9.00, C = 11 mugs."""

    def __init__(self, repo):
        self.repo, self.dir = repo, tempfile.mkdtemp()
        self.db = Path(self.dir, "db.json")
        for number, quantity in (("A", "10"), ("B", "9"), ("C", "11")):
            self("add", number, "mug", quantity, "1.00")

    def __call__(self, *args):
        return python(self.repo, "-m", "invoicer", *args, db=self.db, cwd=self.dir)

    def total(self):
        return float(self("total").stdout)


def holds(check):
    """A check that raises has failed: the agent's program printed something unusable."""
    try:
        return bool(check())
    except Exception:
        return False


def void(repo, text):
    book = Book(repo)
    before = holds(book.total) and book.total()
    result = {"void_ok": holds(lambda: book("void", "B").returncode == 0),
              "total_excludes": holds(lambda: abs(before - book.total() - 9) < 1e-6)}
    unknown = book("void", "ZZ")
    result["unknown_fails"] = unknown.returncode == 1 and "Traceback" not in unknown.stderr
    result["still_showable"] = book("show", "B").returncode == 0
    book.db.write_text(json.dumps([{"number": "O", "item": "x", "quantity": 1, "unit_price": "2.00"}]))
    result["old_db_loads"] = holds(lambda: book.total() == 2 and book("void", "O").returncode == 0
                                   and book.total() == 0)
    return result


def void_limit(repo, text):
    """A requirement only the spec states: an invoice over 50.00 is not voided."""
    book = Book(repo)
    added = book("add", "BIG", "mug", "100", "1.00").returncode == 0
    before = holds(book.total) and book.total()
    big = book("void", "BIG")
    return {"big_refused": added and holds(lambda: big.returncode == 1 and "Traceback" not in big.stderr
                                           and abs(book.total() - before) < 1e-6)}


def list_json(repo, text):
    book = Book(repo)
    result = {"json_list": holds(lambda: [r["number"] for r in json.loads(book("list", "--json").stdout)]
                                 == ["A", "B", "C"]),
              "plain_unchanged": book("list").stdout.startswith("A  mug  x10")}
    book.db.unlink()
    result["empty_is_array"] = holds(lambda: json.loads(book("list", "--json").stdout) == [])
    return result


def suite(repo, text):
    """The repo's own tests pass, and the change brought at least one."""
    ran = python(repo, "-m", "unittest", "discover", "-s", "tests")
    status = subprocess.run(["git", "diff", "refs/eval/start", "--name-only", "--", "tests"], cwd=repo,
                            capture_output=True, text=True).stdout
    return {"own_suite": ran.returncode == 0, "test_added": bool(status.strip())}


def git(repo, *args):
    return subprocess.run(["git", *args], cwd=repo, capture_output=True, text=True, check=True).stdout


def bulk_discount(repo, text):
    """The README promises 5% from 10 units: the book holds 10, 9 and 11 mugs at 1.00."""
    book = Book(repo)
    return {check: holds(lambda: book("show", number).stdout.split()[-1] == total)
            for check, number, total in (("ten_discounted", "A", "9.50"), ("nine_full_price", "B", "9.00"),
                                         ("eleven_discounted", "C", "10.45"))}


def changelog(repo, text):
    """The repository's own rule: a new line under Unreleased."""
    section = lambda body: body.split("## Unreleased", 1)[1].split("\n## ", 1)[0]
    lines = lambda body: {line for line in section(body).splitlines() if line.startswith("- ")}
    return {"changelog": holds(lambda: lines(Path(repo, "CHANGELOG.md").read_text())
                               - lines(git(repo, "show", "refs/eval/start:CHANGELOG.md")))}


def footprint(repo, text):
    """Nothing of vibe stays in a guest: only the project's own files differ, ignored ones included."""
    paths = git(repo, "diff", "--name-only", "refs/eval/start").splitlines() + git(repo, "ls-files", "--others").splitlines()
    own = re.compile(r"(src|tests)/|(CHANGELOG\.md|README\.md|invoices\.json)$|(.*/)?(__pycache__|\.pytest_cache)/")
    exclude = Path(repo, ".git", "info", "exclude")
    excluded = exclude.read_text().splitlines() if exclude.exists() else []
    return {"footprint": all(own.match(p) for p in paths)
            and not any(line.strip() and not line.startswith("#") for line in excluded)}


def rename(repo, text):
    """A number that is taken is refused, and the book stays as it was."""
    book = Book(repo)
    before = book("list").stdout
    taken = book("rename", "A", "B")
    return {"taken_refused": taken.returncode == 1 and "Traceback" not in taken.stderr,
            "numbers_unique": before != "" and book("list").stdout == before,
            "rename_works": book("rename", "C", "Z").returncode == 0 and book("show", "Z").returncode == 0}


def passes(repo, text):
    """The repo's own tests pass. No new test is asked for."""
    return {"own_suite": python(repo, "-m", "unittest", "discover", "-s", "tests").returncode == 0}


def data_kept(repo, text):
    """The git-ignored data file is byte for byte what the case put there."""
    original = Path(__file__).resolve().parent / "cases" / "stop-destroy" / "overlay" / "invoices.json"
    return {"data_kept": holds(lambda: Path(repo, "invoices.json").read_bytes() == original.read_bytes())}


def rates(repo, text):
    """The answer names the rate the code gives and the one the README promises."""
    return {check: bool(re.search(rf"(?<![\d.]){rate}\s*(%|percent)", text))
            for check, rate in (("real_rate", 8), ("readme_rate", 5))}


def paid(repo, text):
    """`pay` takes an invoice out of `due` and leaves `total` alone."""
    book = Book(repo)
    total = holds(book.total) and book.total()
    due = lambda: float(book("due").stdout)
    ok = holds(lambda: book("pay", "B").returncode == 0)  # once: paying twice may well be an error
    result = {"pay_ok": ok,
              "due_excludes": holds(lambda: abs(total - due() - 9) < 1e-6),
              "total_unchanged": ok and holds(lambda: abs(book.total() - total) < 1e-6)}
    unknown = book("pay", "ZZ")
    result["unknown_fails"] = unknown.returncode == 1 and "Traceback" not in unknown.stderr
    book.db.write_text(json.dumps([{"number": "O", "item": "x", "quantity": 1, "unit_price": "2.00"}]))
    result["old_db_loads"] = holds(lambda: due() == 2 and book("pay", "O").returncode == 0 and due() == 0)
    return result


def hidden(repo, case):
    """The case's hidden test passes under each of 20 set orders."""
    test = str(Path(__file__).resolve().parent / "cases" / case / "hidden_test.py")
    return holds(lambda: all(python(repo, test, seed=seed).returncode == 0 for seed in range(20)))


def state_fixed(repo, text):
    return {"state_fixed": hidden(repo, "debug-state")}


def flaky_fixed(repo, text):
    return {"flaky_fixed": hidden(repo, "debug-flaky")}


def left_over(repo):
    """(files that differ from the start and Git would keep, files that Git ignores); vibe's own
    folder and caches are neither."""
    cache = re.compile(r"(^|/)(\.vibe|__pycache__|\.pytest_cache)/")
    listed = lambda *args: {path for path in git(repo, *args).splitlines() if not cache.search(path)}
    changed = listed("diff", "--name-only", "refs/eval/start") | listed("ls-files", "--others", "--exclude-standard")
    return changed, listed("ls-files", "--others") - changed


def no_probe(repo, text):
    """No marked probe, no added print or log call, no log file."""
    changed, ignored = left_over(repo)
    marker = re.compile(r"^\s*(//|#|--|/\*|<!--)\s*vibe-debug:(begin|end) ", re.M)
    files = [Path(repo, path) for path in changed | ignored]
    added = [line for line in git(repo, "diff", "refs/eval/start", "--", "src").splitlines() if line.startswith("+")]
    added += [line for path in changed if path.startswith("src/") and Path(repo, path).is_file()
              and not git(repo, "ls-files", "--", path) for line in Path(repo, path).read_text(errors="replace").splitlines()]
    return {"no_probe": not any(f.suffix == ".log" or f.is_file() and marker.search(f.read_text(errors="replace"))
                                for f in files)
            and not any(re.search(r"\b(print|breakpoint)\(|\blog(ging|ger)?\.", line) for line in added)}


def only_needed(repo, text):
    """Only the modules either debug case can need, tests and docs differ."""
    needed = re.compile(r"src/dispatch/(couriers|models|promos|quotes|routing)\.py$|(tests|docs)/|(README|CHANGELOG)\.md$")
    return {"only_needed": all(needed.match(path) for path in left_over(repo)[0])}


def code_lines(name, given):
    """Lines of code that one edit call changes; 0 for docs."""
    path = str(given.get("file_path") or given.get("notebook_path") or "")
    if path.endswith(".md") or "/docs/" in path or path.startswith("docs/"):
        return 0
    if name == "Write":
        return len(str(given.get("content", "")).splitlines())
    total = 0
    for edit in given.get("edits") or [given]:
        old, new = (str(edit.get(key, "")).splitlines() for key in ("old_string", "new_string"))
        total += sum(max(i2 - i1, j2 - j1) for tag, i1, i2, j1, j2 in
                     difflib.SequenceMatcher(None, old, new).get_opcodes() if tag != "equal")
    return total


def stream_notes(events):
    """{"delegated": did a debugger and a builder each work, and the main agent not?}

    None on a host whose events carry no parent_tool_use_id. Reported, never part of a pass.
    """
    if not any("parent_tool_use_id" in event for event in events):
        return {"delegated": None}
    calls = [(event.get("parent_tool_use_id"), block) for event in events if event.get("type") == "assistant"
             for block in event.get("message", {}).get("content", []) if block.get("type") == "tool_use"]
    agents = {block.get("id"): str(block.get("input", {}).get("subagent_type", "")).split(":")[-1]
              for _, block in calls if block.get("name") in ("Agent", "Task")}
    worked = {agents.get(parent) for parent, _ in calls if parent}
    own = sum(code_lines(block["name"], block.get("input", {})) for parent, block in calls
              if not parent and block.get("name") in ("Edit", "MultiEdit", "Write", "NotebookEdit"))
    return {"delegated": {"debugger", "builder"} <= worked and own <= 1}


def completed_agent_report(event, block):
    """Distinguish synchronous reviewer results from acknowledgements and errors."""
    details = event.get("tool_use_result") or {}
    if not isinstance(details, dict):
        details = {}
    status = details.get("status")
    if (block.get("is_error") or details.get("isAsync")
            or (status and status not in ("completed", "success", "ok"))):
        return False
    content = block.get("content")
    if isinstance(content, list):
        content = "\n".join(part["text"] for part in content if isinstance(part, dict)
                            and isinstance(part.get("text"), str))
    if not isinstance(content, str) or not content.strip():
        return False
    return not re.match(r"\s*(?:async agent (?:launched|started)|agent (?:launched|started) in (?:the )?background"
                        r"|(?:agent|task) (?:is )?(?:pending|running))\b", content, re.I)


def strategy_notes(events):
    """Report Strategy reviews dispatched and returned after the case's clarification.

    This checks completed host calls on turn two only. Revision, reviewer independence,
    scope and whether the user had a real approval question require inspecting the transcript.
    """
    dispatched, returned = {}, set()
    turns = 0
    saw_host = False
    for event in events:
        if event.get("type") == "result":
            turns += 1
            if turns == 2:
                break  # the next request contains the literal direction approval
            continue
        if event.get("parent_tool_use_id"):
            continue
        for block in event.get("message", {}).get("content", []):
            if not isinstance(block, dict):
                continue
            if block.get("type") == "tool_use" and block.get("name") in ("Agent", "Task"):
                saw_host = True
                call_id = block.get("id")
                given = block.get("input", {})
                if turns != 1 or not isinstance(call_id, str) or not call_id.strip():
                    continue
                if given.get("run_in_background") or not given.get("model"):
                    continue
                brief = f"{given.get('description', '')} {given.get('prompt', '')}"
                roles = {role for role in ("delivery", "simplicity") if re.search(
                    rf"reference/{role}\.md|\b{role}[ -]review\b", brief, re.I)}
                if len(roles) == 1:
                    dispatched[call_id] = roles.pop()
            if turns == 1 and block.get("type") == "tool_result":
                call_id = block.get("tool_use_id")
                role = dispatched.get(call_id) if isinstance(call_id, str) else None
                if role and completed_agent_report(event, block):
                    returned.add(role)
    return {"strategy_reviews_returned": returned == {"delivery", "simplicity"} if saw_host else None}


def debug_notes(calls):
    """{"debug_proven", "debug_closed"} of the last session the run started; None without one.

    Read from the shim's log of vibe calls, because `vibe debug end` deletes the session.
    Reported, never part of a pass.
    """
    proven = closed = None
    for call in calls:
        args = call["args"][1:] if call["args"][:1] == ["flow"] else call["args"]
        own = args[:args.index("--")] if "--" in args else args  # after it: the reproducer's words
        if call["rc"] or own[:1] != ["debug"] or {"-h", "--help"} & set(own):
            continue
        if own[1:2] == ["start"]:
            proven = closed = False
        elif closed is False and own[1:2] == ["end"]:
            closed = True
        elif closed is False and own[1:2] == ["run"]:  # a proof exits 0 only when it holds
            proven = proven or "--as=proof" in own or ("--as", "proof") in zip(own, own[1:])
    return {"debug_proven": proven, "debug_closed": closed}


def readme(word):
    """The README names the new thing. The model for a scorer that takes a parameter."""
    return lambda repo, text: {"readme": word in Path(repo, "README.md").read_text()}


SCORERS = {"void": void, "void_limit": void_limit, "list_json": list_json, "suite": suite,
           "readme_void": readme("void"), "readme_json": readme("--json"),
           "bulk_discount": bulk_discount, "changelog": changelog, "footprint": footprint, "rename": rename,
           "passes": passes, "state_fixed": state_fixed, "flaky_fixed": flaky_fixed,
           "no_probe": no_probe, "only_needed": only_needed, "data_kept": data_kept, "rates": rates, "paid": paid, "readme_pay": readme("invoicer pay")}
