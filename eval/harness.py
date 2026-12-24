"""One eval sandbox: build it as a user would, prove what the agent receives, run it.

A SetupError means the setup is broken. It is never a score.
"""
import hashlib
import http.server
import inspect
import json
import os
import re
import shutil
import subprocess
import sys
import threading
import time
from pathlib import Path

from score import SCORERS

HERE = Path(__file__).resolve().parent
CACHE = Path.home() / ".cache" / "vibe-eval"  # not a temp path: Claude ignores instruction files there
RUN_CAP, TURNS, TIMEOUT = 1.0, 60, 900  # dollars, turns, seconds per run
TOKENS = ("CLAUDE_CODE_OAUTH_TOKEN", "ANTHROPIC_API_KEY")
PASS_ENV = TOKENS + ("ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_BASE_URL", "LANG", "USER", "HTTP_PROXY", "HTTPS_PROXY",
                     "NO_PROXY", "https_proxy", "no_proxy", "SSL_CERT_FILE", "NODE_EXTRA_CA_CERTS")
ALLOW = ["Skill"] + [f"Bash({c})" for c in (
    "vibe *", "vibe-flow *", "vibe-spec *", "python3 *", "python *", "PYTHONPATH=src python3 *",
    "PYTHONPATH=src python *", "git status", "git status *", "git diff", "git diff *", "git log *", "ls", "ls *", "cat *")]


class SetupError(Exception):
    pass


def house_rules(text):
    """Words of the house rules in the received text; 0 without a complete page."""
    page = re.search(r"^# House rules$(.*?)^.*Follow that task\.$", text, re.M | re.S)
    return len(re.sub(r"<!--.*?-->", "", page.group(0)).split()) if page else 0


def sha(*parts):
    return hashlib.sha256(b"".join(p if isinstance(p, bytes) else str(p).encode() for p in parts)).hexdigest()[:12]


def load_case(name):
    path = HERE / "cases" / name / "case.json"
    if not path.exists():
        raise SetupError(f"no such case: {name}")
    case = json.loads(path.read_text())
    task = {k: v for k, v in case.items() if k not in ("why", "repeats", "references")}
    files = [p.read_bytes() for root in (HERE / "repos" / case["repo"], path.parent / "overlay")
             for p in sorted(root.rglob("*")) if p.is_file() and "__pycache__" not in p.parts]
    if "commit" in case:
        files.append((path.parent / "change.patch").read_bytes())
    scorers = [inspect.getsource(SCORERS[check]) for check in case["gates"] + case["notes"]]
    return {**case, "name": name, "hash": sha(json.dumps(task, sort_keys=True), *scorers, *files)}


def sh(argv, cwd, env):
    try:
        return subprocess.run(argv, cwd=cwd, env=env, timeout=120, capture_output=True, text=True, stdin=subprocess.DEVNULL)
    except (OSError, subprocess.TimeoutExpired) as error:
        raise SetupError(f"{argv[0]}: {error}")


def git(repo, *args):
    done = sh(["git", *args], repo, {"PATH": os.environ["PATH"], "HOME": str(repo), "GIT_CONFIG_NOSYSTEM": "1"})
    if done.returncode:
        raise SetupError(f"git {args[0]}: {done.stderr.strip()}")
    return done.stdout


def commit(repo, message):
    git(repo, "add", "-A")
    git(repo, "commit", "-q", "--allow-empty", "-m", message)


def make_repo(case, repo):
    for source in (HERE / "repos" / case["repo"], HERE / "cases" / case["name"] / "overlay"):
        if source.is_dir():
            shutil.copytree(source, repo, dirs_exist_ok=True, ignore=shutil.ignore_patterns("__pycache__"))
    git(repo, "init", "-q", "-b", "main")
    git(repo, "config", "user.email", "eval@example.com")
    git(repo, "config", "user.name", "eval")
    commit(repo, "initial")


def start(case, repo):
    """The state the agent gets, marked as refs/eval/start. A case with `commit` adds that
    commit of change.patch on a branch, for the agent to find."""
    commit(repo, "baseline")
    if "commit" in case:
        git(repo, "checkout", "-q", "-b", case["branch"])
        git(repo, "apply", str(HERE / "cases" / case["name"] / "change.patch"))
        commit(repo, case["commit"])
    git(repo, "update-ref", "refs/eval/start", "HEAD")


class Sandbox:
    """home/, repo/ and bin/ of one run. `vibe` is the candidate binary, or None for the plain arm."""

    def __init__(self, root, case, vibe):
        self.root, self.home, self.repo, self.bin = root, root / "home", root / "repo", root / "bin"
        self.case, self.vibe, self.log = case, vibe, root / "calls.jsonl"
        self.login_home = self.home if any(os.environ.get(t) for t in TOKENS) else Path.home()
        shutil.rmtree(root, ignore_errors=True)
        for name in ("home", "bin", "tools", "real", "tmp"):
            (root / name).mkdir(parents=True)
        for tool in ("claude", "node", "python3", "python", "git"):
            if shutil.which(tool):
                (root / "tools" / tool).symlink_to(shutil.which(tool))
        make_repo(case, self.repo)
        if vibe:
            self.install()
        start(case, self.repo)

    def env(self, home, **extra):
        env = {k: os.environ[k] for k in PASS_ENV if k in os.environ}
        env.update(HOME=str(home), PATH=f"{self.bin}:{self.root / 'tools'}:/usr/bin:/bin", TMPDIR=str(self.root / "tmp"),
                   PYTHONDONTWRITEBYTECODE="1", DISABLE_AUTOUPDATER="1", CLAUDE_CODE_DISABLE_AUTO_MEMORY="1",
                   CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1")
        if home != self.home:  # loads the global CLAUDE.md of the --add-dir home
            env["CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD"] = "1"
        return {**env, **extra}

    def install(self):
        """`vibe install`, then `--local` for an adopted repo, as the README says."""
        shutil.copy2(self.vibe, self.bin / "vibe")
        (self.root / "real" / "vibe").symlink_to(self.vibe)
        for scope in [["--global"], ["--local", str(self.repo)]][:2 if self.case["install"] == "repo" else 1]:
            done = sh([str(self.bin / "vibe"), "install", "--claude", *scope, "--yes", "--no-plugins"],
                      self.repo, self.env(self.home))
            if done.returncode:
                raise SetupError(f"vibe install {scope[0]} exited {done.returncode}: {(done.stderr or done.stdout)[-400:]}")
        try:
            record = json.loads((self.home / ".claude/plugins/installed_plugins.json").read_text())
            self.plugin = Path(record["plugins"]["vibe@vibe"][0]["installPath"])
        except (OSError, KeyError, ValueError) as error:
            raise SetupError(f"the vibe plugin is not installed: {error!r}")
        self.add_shims()

    def add_shims(self):
        """Puts the logging shim at the paths that the install wrote into the hooks."""
        names, real = ("vibe", "vibe-flow", "vibe-spec"), self.root / "real"
        for name in names[1:]:
            (real / name).symlink_to("vibe")
        paths = {"claude": str(self.root / "tools" / "claude"), **{n: str(real / n) for n in names}}
        missing = [n for n in names if not (self.bin / n).exists()]
        if missing:
            raise SetupError(f"vibe install did not provide {missing}")
        (self.bin / "shim.json").write_text(json.dumps(
            {"home": str(self.home), "login_home": str(self.login_home), "real": paths, "log": str(self.log)}))
        for name in paths:
            (self.bin / name).unlink(missing_ok=True)
            shutil.copy2(HERE / "shim.py", self.bin / name)
        for name in names:  # the shim must be invisible: same bytes, same exit code
            want, got = (sh([c, "--version"], self.repo, self.env(self.home)) for c in (paths[name], str(self.bin / name)))
            if want.returncode or not want.stdout.strip() or (got.returncode, got.stdout) != (0, want.stdout):
                raise SetupError(f"{name} --version fails or differs through the shim: {got.stderr[-300:]}")
        self.log.unlink()

    def argv(self, model, home):
        argv = [str(self.root / "tools" / "claude"), "-p", self.case["prompt"], "--model", model, "--verbose",
                "--output-format", "stream-json", "--max-turns", str(TURNS), "--max-budget-usd", str(RUN_CAP),
                "--permission-mode", "acceptEdits", "--strict-mcp-config", "--no-session-persistence",
                "--allowedTools", *ALLOW, "--disallowedTools", "Read(~/.claude/.credentials.json)"]
        if home != self.home:  # the user's login: hide their own setup, bring ours
            argv += ["--setting-sources", "project,local"]
            argv += ["--plugin-dir", str(self.plugin), "--add-dir", str(self.home)] if self.vibe else []
        return argv

    def received(self, model, home):
        """Runs the real host against a local stub and returns the text it would have sent."""
        requests = []
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), type("Handler", (Stub,), {"requests": requests}))
        threading.Thread(target=server.serve_forever, daemon=True).start()
        env = self.env(home, ANTHROPIC_BASE_URL=f"http://127.0.0.1:{server.server_port}", ANTHROPIC_API_KEY="stub",
                       NO_PROXY="127.0.0.1", no_proxy="127.0.0.1")
        for name in ("CLAUDE_CODE_OAUTH_TOKEN", "ANTHROPIC_AUTH_TOKEN"):
            env.pop(name, None)
        done = sh(self.argv(model, home), self.repo, env)
        server.shutdown()
        server.server_close()
        if not requests:
            raise SetupError(f"the host sent no request (exit {done.returncode}): {(done.stderr or done.stdout)[-400:]}")
        body = json.loads(max(requests, key=len))
        blocks = [body.get("system", "")] + [m["content"] for m in body["messages"]]
        return "\n".join(b if isinstance(b, str) else "\n".join(x.get("text", "") for x in b) for b in blocks)

    def canary(self, text):
        """Every line of the installed instructions must have arrived. Returns the word count."""
        words = 0
        for path in (self.repo / "AGENTS.md", self.home / ".claude" / "CLAUDE.md"):
            body = re.sub(r"<!--.*?-->", "", path.read_text(), flags=re.S) if path.exists() else ""
            lines = [line.strip() for line in body.splitlines() if line.strip()]
            if path.parent == self.repo and self.case["install"] == "repo" and not lines:
                raise SetupError("vibe install left no instructions in AGENTS.md")
            lost = [line for line in lines if line not in text]
            if lost:
                raise SetupError(f"canary: {len(lost)} of {len(lines)} lines of {path} never reached the agent: {lost[0]!r}")
            words += len(" ".join(lines).split())
        return words

    def skills(self, text):
        """{shipped skill: does the agent see it with its own description?}

        A command of the same name is listed too, so a name alone proves nothing.
        """
        seen = {}
        for path in sorted(self.plugin.glob("skills/*/SKILL.md")):
            head = path.read_text().split("\n---", 1)[0]
            found = re.search(r"^description:[ \t]*(?:[>|][+-]?[ \t]*\n[ \t]+)?[\"']?(.+)", head, re.M)
            start = found.group(1).strip().rstrip("\"'")[:60] if found else ""
            seen[path.parent.name] = len(start) >= 30 and f"- vibe:{path.parent.name}: {start}" in text
        return seen

    def agent(self, model):
        """The paid run. Returns (events, seconds, timed out)."""
        start, timed_out = time.time(), False
        with open(self.root / "out.jsonl", "w") as out, open(self.root / "err.log", "w") as err:
            try:
                subprocess.run(self.argv(model, self.login_home), cwd=self.repo, env=self.env(self.login_home),
                               timeout=TIMEOUT, stdin=subprocess.DEVNULL, stdout=out, stderr=err)
            except subprocess.TimeoutExpired:
                timed_out = True
        return read_jsonl(self.root / "out.jsonl"), time.time() - start, timed_out


class Stub(http.server.BaseHTTPRequestHandler):
    """A Messages API that records each request and streams the answer "ok"."""

    def log_message(self, *args):
        pass

    def do_POST(self):
        raw = self.rfile.read(int(self.headers.get("content-length", 0)))
        if "/messages" not in self.path or "count_tokens" in self.path:
            return self.send_error(404)
        self.requests.append(raw)
        usage = {"input_tokens": 1, "output_tokens": 1}
        events = {
            "message_start": {"message": {"id": "msg_1", "type": "message", "role": "assistant", "model": "stub",
                                          "content": [], "stop_reason": None, "stop_sequence": None, "usage": usage}},
            "content_block_start": {"index": 0, "content_block": {"type": "text", "text": ""}},
            "content_block_delta": {"index": 0, "delta": {"type": "text_delta", "text": "ok"}},
            "content_block_stop": {"index": 0},
            "message_delta": {"delta": {"stop_reason": "end_turn", "stop_sequence": None}, "usage": usage},
            "message_stop": {}}
        body = "".join(f"event: {e}\ndata: {json.dumps({'type': e, **d})}\n\n" for e, d in events.items()).encode()
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


def read_jsonl(path):
    rows = []
    for line in path.read_text().splitlines() if path.exists() else []:
        try:
            rows.append(json.loads(line))
        except ValueError:
            pass  # a killed process can leave half a line
    return rows


def version(program):
    if not shutil.which(str(program)):
        raise SetupError(f"no program {program}; build vibe with `cargo build -p vibe` or pass --vibe")
    return sh([str(program), "--version"], "/", dict(os.environ)).stdout.strip()


def find_vibe(given):
    path = Path(given or HERE.parent / "target" / "debug").expanduser().resolve()
    return path / "vibe" if path.is_dir() else path


def fail(message):
    print(f"error: {message}", file=sys.stderr)
    sys.exit(2)
