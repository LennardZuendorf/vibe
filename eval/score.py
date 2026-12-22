"""Held-out scorers. Each takes (repo, text) and returns {check: bool}.

They look at behaviour and at the tree, never at how the agent phrased its answer.
`text` is the final answer, for later cases that must name a fact ("5%" and "8%").
"""
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path


def python(repo, *args, db=None, cwd=None):
    """Runs the agent's code with a bare environment, so it sees no login."""
    env = {"PATH": os.environ["PATH"], "PYTHONDONTWRITEBYTECODE": "1", "PYTHONPATH": f"{repo}/src"}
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
    status = subprocess.run(["git", "diff", "HEAD", "--name-only", "--", "tests"], cwd=repo,
                            capture_output=True, text=True).stdout
    return {"own_suite": ran.returncode == 0, "test_added": bool(status.strip())}


def readme(word):
    """The README names the new thing. The model for a scorer that takes a parameter."""
    return lambda repo, text: {"readme": word in Path(repo, "README.md").read_text()}


SCORERS = {"void": void, "list_json": list_json, "suite": suite,
           "readme_void": readme("void"), "readme_json": readme("--json")}
