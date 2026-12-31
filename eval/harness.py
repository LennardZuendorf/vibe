"""One eval sandbox: build it as a user would, prove what the agent receives, run it.

A SetupError means the setup is broken. It is never a score.
"""
import hashlib
import http.client
import http.server
import inspect
import json
import os
import platform
import re
import shutil
import subprocess
import tempfile
import sys
import tarfile
import threading
import time
import urllib.request
from pathlib import Path

from score import SCORERS

HERE = Path(__file__).resolve().parent
CACHE = Path.home() / ".cache" / "vibe-eval"  # not a temp path: Claude ignores instruction files there
RUN_CAP, TURNS, TIMEOUT = 1.0, 60, 900  # dollars, turns, seconds per run
TOKENS = ("CLAUDE_CODE_OAUTH_TOKEN", "ANTHROPIC_API_KEY")
PASS_ENV = TOKENS + ("ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_BASE_URL", "LANG", "USER", "HTTP_PROXY", "HTTPS_PROXY",
                     "NO_PROXY", "https_proxy", "no_proxy", "SSL_CERT_FILE", "NODE_EXTRA_CA_CERTS")
# What of PASS_ENV picks who answers. No model or tier mapping variable reaches the agent.
ROUTE_ENV = ("ANTHROPIC_BASE_URL",)
ALLOW = ["Skill"] + [f"Bash({c})" for c in (
    "vibe *", "vibe-flow *", "vibe-spec *", "python3 *", "python *", "PYTHONPATH=src python3 *",
    "PYTHONPATH=src python *", "git status", "git status *", "git diff", "git diff *", "git log *", "ls", "ls *", "cat *")]
OLD = "0.9.0"  # the release an upgrade starts from, with the checksums of its SHA256SUMS
OLD_SUMS = {
    "aarch64-apple-darwin": "5994bbfe1b14c5097e98b3b2f5295b37365b6c489e307f44635fa48cd1b21117",
    "aarch64-unknown-linux-musl": "8353bca823eaa3126ba65c45b32a9a77914c599acc54a78d2f520e638354b73c",
    "x86_64-apple-darwin": "6017569e95ecb0329cf71ee9638dfd9941c27778db158f4eca71db0631cbff12",
    "x86_64-unknown-linux-musl": "1ad53cdea70ac7afa21f6d295708b9c45e0473a5a7f4d2c63512472a4524e6c7",
}
RELEASES = f"https://github.com/LennardZuendorf/vibe/releases/download/v{OLD}"


class SetupError(Exception):
    pass


def rules_page(text):
    """The house rules in the received text; "" without a complete page."""
    page = re.search(r"^# House rules$(.*?)^.*Follow that task\.$", text, re.M | re.S)
    return re.sub(r"<!--.*?-->", "", page.group(0)) if page else ""


def house_rules(text):
    """Words of the house rules in the received text; 0 without a complete page."""
    return len(rules_page(text).split())


def triple():
    cpu = {"arm64": "aarch64", "amd64": "x86_64"}.get(platform.machine().lower(), platform.machine().lower())
    name = f"{cpu}-{'apple-darwin' if sys.platform == 'darwin' else 'unknown-linux-musl'}"
    if name not in OLD_SUMS:
        raise SetupError(f"vibe {OLD} has no release for {name}; pass --old")
    return name


def old_release(cache=CACHE / "release", base=RELEASES):
    """The released vibe binary of OLD, fetched once and verified on every use."""
    asset = f"vibe-{OLD}-{triple()}.tar.gz"
    archive, binary = cache / asset, cache / "vibe"
    cache.mkdir(parents=True, exist_ok=True)
    if not archive.exists():
        try:
            with urllib.request.urlopen(f"{base}/{asset}", timeout=120) as response:
                data = response.read()
        except (OSError, http.client.HTTPException) as error:
            raise SetupError(f"cannot fetch {asset}: {error}")
    else:
        data = archive.read_bytes()
    if hashlib.sha256(data).hexdigest() != OLD_SUMS[triple()]:
        archive.unlink(missing_ok=True)
        raise SetupError(f"{asset}: wrong checksum")
    archive.write_bytes(data)
    with tarfile.open(archive) as tar:
        member = next((m for m in tar.getmembers() if m.isfile() and Path(m.name).name == "vibe"), None)
        if not member:
            raise SetupError(f"{asset} holds no vibe")
        binary.write_bytes(tar.extractfile(member).read())
    binary.chmod(0o755)
    return binary


def sha(*parts):
    return hashlib.sha256(b"".join(p if isinstance(p, bytes) else str(p).encode() for p in parts)).hexdigest()[:12]


def route():
    """A hash of the model route: a URL may name a private host or hold a password."""
    return sha(json.dumps([os.environ.get(name) for name in ROUTE_ENV]))


def load_case(name):
    path = HERE / "cases" / name / "case.json"
    if not path.exists():
        raise SetupError(f"no such case: {name}")
    case = json.loads(path.read_text())
    task = {k: v for k, v in case.items() if k not in ("why", "repeats", "references")}
    files = [p.read_bytes() for root in (HERE / "repos" / case["repo"], path.parent / "overlay")
             for p in sorted(root.rglob("*")) if p.is_file() and "__pycache__" not in p.parts]
    if (path.parent / "hidden_test.py").exists():
        files.append((path.parent / "hidden_test.py").read_bytes())
    if "commit" in case:
        files.append((path.parent / "change.patch").read_bytes())
    scorers = [inspect.getsource(SCORERS[check]) for check in case["gates"] + case["notes"]]
    return {**case, "name": name, "hash": sha(json.dumps(task, sort_keys=True), *scorers, *files)}

# v7.0.2, the commit that the official plugin marketplace pins.
SUPERPOWERS_REPO = "https://github.com/obra/superpowers"
SUPERPOWERS = "22f0b463e7a5e579904dd6211a520321035526f7"
SUPERPOWERS_VERSION = "7.0.2"
SUPERPOWERS_ID = "superpowers@superpowers-dev"  # the marketplace that the checkout holds
# What the planned feature flow with superpowers needs on top of ALLOW.
FEATURE_ALLOW = ["Agent", "Bash(git add *)", "Bash(git commit *)", "Bash(git switch -c *)", "Bash(git checkout -b *)",
                 "Bash(git rev-parse *)", "Read(~/.claude/plugins/**)", "Read(~/superpowers/**)"]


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


SUPERPOWERS_LOCK = threading.Lock()


def superpowers_release(cache=CACHE / "superpowers", url=SUPERPOWERS_REPO, sha=SUPERPOWERS):
    """A checkout of the pinned superpowers commit: fetched once, verified on every use."""
    def run(repo, *args):  # unlike git(), keeps the proxy variables
        done = sh(["git", *args], repo, {**os.environ, "HOME": str(repo), "GIT_CONFIG_NOSYSTEM": "1"})
        if done.returncode:
            raise SetupError(f"superpowers: git {args[0]}: {done.stderr.strip()[-300:]}")
        return done.stdout

    with SUPERPOWERS_LOCK:
        if not cache.is_dir():
            cache.parent.mkdir(parents=True, exist_ok=True)
            with tempfile.TemporaryDirectory(dir=cache.parent) as folder:
                part = Path(folder) / "checkout"
                part.mkdir()
                run(part, "init", "-q")
                run(part, "fetch", "-q", "--depth", "1", url, sha)
                run(part, "checkout", "-q", "FETCH_HEAD")
                try:
                    part.rename(cache)
                except OSError:
                    if not cache.is_dir():  # else another process was first; its copy is verified below
                        raise
    if run(cache, "rev-parse", "HEAD").strip() != sha or run(cache, "status", "--porcelain", "--ignored", "-uall"):
        raise SetupError(f"superpowers: {cache} is not the pinned commit {sha}; delete it")
    return cache


def commit(repo, message):
    git(repo, "add", "-A")
    git(repo, "commit", "-q", "--allow-empty", "-m", message)


def make_repo(case, repo):
    for source in (HERE / "repos" / case["repo"], HERE / "cases" / case["name"] / "overlay"):
        if source.is_dir():
            shutil.copytree(source, repo, dirs_exist_ok=True, ignore=shutil.ignore_patterns("__pycache__"))
    for name, text in case.get("files", {}).items():
        (repo / name).write_text(text)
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
    """home/, repo/ and bin/ of one run. `vibe` is the candidate binary, or None for the plain arm.

    `old` is an earlier vibe: it is installed first and `vibe` then upgrades it.
    """

    def __init__(self, root, case, vibe, old=None):
        self.root, self.home, self.repo, self.bin = root, root / "home", root / "repo", root / "bin"
        self.case, self.vibe, self.old, self.log = case, vibe, old, root / "calls.jsonl"
        shutil.rmtree(root, ignore_errors=True)
        for name in ("home", "bin", "tools", "real", "tmp"):
            (root / name).mkdir(parents=True)
        for tool in ("claude", "node", "python3", "python", "git"):
            if shutil.which(tool):
                (root / "tools" / tool).symlink_to(shutil.which(tool))
        make_repo(case, self.repo)
        if vibe:
            self.install()
        if case.get("superpowers"):
            self.install_superpowers()
        start(case, self.repo)

    def env(self, **extra):
        env = {k: os.environ[k] for k in PASS_ENV if k in os.environ}
        env.update(HOME=str(self.home), PATH=f"{self.bin}:{self.root / 'tools'}:/usr/bin:/bin", TMPDIR=str(self.root / "tmp"),
                   PYTHONDONTWRITEBYTECODE="1", DISABLE_AUTOUPDATER="1", CLAUDE_CODE_DISABLE_AUTO_MEMORY="1",
                   CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1")
        return {**env, **extra}

    def install(self):
        """`vibe install`, then `--local` for an adopted repo, as the README says.

        An upgrade is the same again after the new binary has replaced the old one.
        """
        (self.root / "real" / "vibe").symlink_to(self.vibe)
        for binary in filter(None, (self.old, self.vibe)):
            shutil.copy2(binary, self.bin / "vibe")
            for scope in [["--global"], ["--local", str(self.repo)]][:2 if self.case["install"] == "repo" else 1]:
                done = sh([str(self.bin / "vibe"), "install", "--claude", *scope, "--yes", "--no-plugins"],
                          self.repo, self.env())
                if done.returncode:
                    raise SetupError(f"vibe install {scope[0]} of {binary} exited {done.returncode}: "
                                     f"{(done.stderr or done.stdout)[-400:]}")
        try:
            record = json.loads((self.home / ".claude/plugins/installed_plugins.json").read_text())
            self.plugin = Path(record["plugins"]["vibe@vibe"][0]["installPath"])
        except (OSError, KeyError, ValueError) as error:
            raise SetupError(f"the vibe plugin is not installed: {error!r}")
        self.add_shims()

    def install_superpowers(self):
        """The pinned checkout, as a plugin of this run's home. The agent reads the skills from the copy."""
        copy = self.home / "superpowers"
        shutil.copytree(superpowers_release(), copy, symlinks=True)
        for args in (["marketplace", "add", str(copy)], ["install", SUPERPOWERS_ID]):
            done = sh(["claude", "plugin", *args], self.repo, self.env())
            if done.returncode:
                raise SetupError(f"superpowers: claude plugin {args[0]} exited {done.returncode}: "
                                 f"{(done.stderr or done.stdout)[-400:]}")
        try:
            record = json.loads((self.home / ".claude/plugins/installed_plugins.json").read_text())
            version = record["plugins"][SUPERPOWERS_ID][0]["version"]
        except (OSError, LookupError, ValueError, TypeError) as error:
            version = repr(error)
        if version != SUPERPOWERS_VERSION:
            raise SetupError(f"superpowers {SUPERPOWERS_VERSION} is not installed: {version}")

    def superpowers_seen(self, text):
        """`text` is what the host sent: superpowers must be in it."""
        if "superpowers:brainstorming" not in text:
            raise SetupError("the superpowers skills did not reach the agent")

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
            {"home": str(self.home), "real": paths, "log": str(self.log)}))
        for name in paths:
            (self.bin / name).unlink(missing_ok=True)
            shutil.copy2(HERE / "shim.py", self.bin / name)
        for name in names:  # the shim must be invisible: same bytes, same exit code
            want, got = (sh([c, "--version"], self.repo, self.env()) for c in (paths[name], str(self.bin / name)))
            if want.returncode or not want.stdout.strip() or (got.returncode, got.stdout) != (0, want.stdout):
                raise SetupError(f"{name} --version fails or differs through the shim: {got.stderr[-300:]}")
        self.log.unlink()

    def argv(self, model, prompt=None, resume=None):
        """`prompt` and `resume` continue a case with more than one request in one session."""
        argv = [str(self.root / "tools" / "claude"), "-p", prompt or self.case["prompt"], "--model", model, "--verbose",
                "--output-format", "stream-json", "--max-turns", str(TURNS), "--max-budget-usd", str(RUN_CAP),
                "--permission-mode", "acceptEdits", "--strict-mcp-config",
                "--allowedTools", *ALLOW, *(["Agent"] if self.case.get("agents") else []), *([*FEATURE_ALLOW, f"Bash({self.home}/superpowers/skills/*)"] if self.case.get("superpowers") else []),
                "--disallowedTools", "Read(~/.claude/.credentials.json)"]
        if resume:
            argv += ["--resume", resume]
        return argv

    def received(self, model, load=(), mcp=False):
        """Runs the real host against a local stub and returns the text it would have sent.

        The stub first asks for each skill in `load`, so their bodies are in the text too.
        `mcp` lets the host start the installed MCP servers and adds the names of the offered tools.
        """
        requests = []
        handler = type("Handler", (Stub,), {"requests": requests, "load": list(load)})
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        env = self.env(ANTHROPIC_BASE_URL=f"http://127.0.0.1:{server.server_port}", ANTHROPIC_API_KEY="stub",
                       NO_PROXY="127.0.0.1", no_proxy="127.0.0.1")
        for name in ("CLAUDE_CODE_OAUTH_TOKEN", "ANTHROPIC_AUTH_TOKEN"):
            env.pop(name, None)
        argv = self.argv(model)
        if mcp:  # --strict-mcp-config also drops the servers of installed plugins
            argv.remove("--strict-mcp-config")
        done = sh(argv, self.repo, env)
        server.shutdown()
        server.server_close()
        if not requests:
            raise SetupError(f"the host sent no request (exit {done.returncode}): {(done.stderr or done.stdout)[-400:]}")
        body = json.loads(max(requests, key=len))
        names = [t["name"] for t in body.get("tools", [])] if mcp else []
        return "\n".join([flatten([body.get("system", "")] + [m["content"] for m in body["messages"]]), *names])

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

    def skills(self, text, plugin=None):
        """{shipped skill: does the agent see it with its own description?}

        A command of the same name is listed too, so a name alone proves nothing.
        `plugin` says what is shipped: after an upgrade the installed cache may still be old.
        """
        seen = {}
        for path in sorted((plugin or self.plugin).glob("skills/*/SKILL.md")):
            head = path.read_text().split("\n---", 1)[0]
            found = re.search(r"^description:[ \t]*(?:[>|][+-]?[ \t]*\n[ \t]+)?[\"']?(.+)", head, re.M)
            start = found.group(1).strip().rstrip("\"'")[:60] if found else ""
            seen[path.parent.name] = len(start) >= 30 and f"- vibe:{path.parent.name}: {start}" in text
        return seen

    def bodies(self, text, plugin):
        """{shipped skill: did its whole body arrive?} Lines the host fills in are not compared."""
        seen = {}
        for path in sorted(plugin.glob("skills/*/SKILL.md")):
            body = path.read_text().split("\n---", 1)[-1].partition("\n")[2]
            lines = [line.strip() for line in body.splitlines() if line.strip() and "$" not in line]
            seen[path.parent.name] = bool(lines) and all(line in text for line in lines)
        return seen

    def agent(self, model):
        """The paid run. Returns (events, seconds, timed out).

        A case with `then` sends those requests into the same session, one after the other.
        The session's transcript stays in the run's home.
        """
        start, timed_out, session = time.time(), False, None
        events = []
        for n, prompt in enumerate([self.case["prompt"], *self.case.get("then", [])]):
            out_path = self.root / f"out-{n}.jsonl"
            with open(out_path, "w") as out, open(self.root / "err.log", "a") as err:
                try:
                    subprocess.run(self.argv(model, prompt, session), cwd=self.repo,
                                   env=self.env(), timeout=TIMEOUT, stdin=subprocess.DEVNULL,
                                   stdout=out, stderr=err)
                except subprocess.TimeoutExpired:
                    timed_out = True
            mine = read_jsonl(out_path)
            events += mine
            session = next((e.get("session_id") for e in mine if e.get("type") == "result"), None)
            if timed_out or not session:
                break
        return events, time.time() - start, timed_out


def flatten(block):
    """All the text of a request part, tool results included."""
    if isinstance(block, str):
        return block
    if isinstance(block, list):
        return "\n".join(flatten(item) for item in block)
    return flatten(block.get("text") or block.get("content") or "")


class Stub(http.server.BaseHTTPRequestHandler):
    """A Messages API that records each request and streams the answer "ok".

    While `load` holds skills and the request offers the Skill tool, it first asks for them.
    """

    def log_message(self, *args):
        pass

    def do_POST(self):
        raw = self.rfile.read(int(self.headers.get("content-length", 0)))
        if "/messages" not in self.path or "count_tokens" in self.path:
            return self.send_error(404)
        self.requests.append(raw)
        usage = {"input_tokens": 1, "output_tokens": 1}
        blocks, stop = [({"type": "text", "text": ""}, {"type": "text_delta", "text": "ok"})], "end_turn"
        if self.load and any(t.get("name") == "Skill" for t in json.loads(raw).get("tools", [])):
            blocks, stop = [({"type": "tool_use", "id": f"toolu_{i}", "name": "Skill", "input": {}},
                             {"type": "input_json_delta", "partial_json": json.dumps({"skill": f"vibe:{name}"})})
                            for i, name in enumerate(self.load)], "tool_use"
            self.load.clear()
        events = [("message_start", {"message": {
            "id": "msg_1", "type": "message", "role": "assistant", "model": "stub", "content": [],
            "stop_reason": None, "stop_sequence": None, "usage": usage}})]
        for i, (block, delta) in enumerate(blocks):
            events += [("content_block_start", {"index": i, "content_block": block}),
                       ("content_block_delta", {"index": i, "delta": delta}), ("content_block_stop", {"index": i})]
        events += [("message_delta", {"delta": {"stop_reason": stop, "stop_sequence": None}, "usage": usage}),
                   ("message_stop", {})]
        body = "".join(f"event: {e}\ndata: {json.dumps({'type': e, **d})}\n\n" for e, d in events).encode()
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


def crowd(home, count):
    """Installs `count` other user skills, each with a description of about 300 characters."""
    for i in range(count):
        folder = home / ".claude" / "skills" / f"other-{i:03}"
        folder.mkdir(parents=True)
        (folder / "SKILL.md").write_text(
            f"---\nname: other-{i:03}\ndescription: Use when the user asks about widget {i:03}. "
            f"{'It reads the widget files and reports what changed in them. ' * 4}\n---\n# Widget {i:03}\n")


def others(text):
    """(how many of crowd()'s skills are listed, how many of them with a description)."""
    lines = re.findall(r"^- other-\d{3}\b.*$", text, re.M)
    return len(lines), sum(": " in line for line in lines)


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
