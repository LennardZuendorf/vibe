#!/usr/bin/env bash
# The status screen in a pseudo-terminal: what `vibe` draws, how it answers keys, resizes and
# changes on disk, and that it always gives the terminal back.
#
# usage: status-screen.test.sh [name of one test]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
BIN="${CARGO_TARGET_DIR:-$ROOT/target}/debug/vibe"
[ -x "$BIN" ] || cargo build --locked -q -p vibe --manifest-path "$ROOT/Cargo.toml"

TMP="$(mktemp -d "${TMPDIR:-/tmp}/status-screen.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT

python3 -I - "$BIN" "$TMP" "${1:-}" <<'PY'
import codecs, fcntl, json, os, pty, re, select, shutil, signal, struct, subprocess, sys
import termios, time, traceback

BIN, TMP, ONLY = sys.argv[1], os.path.realpath(sys.argv[2]), sys.argv[3]

ENTER_SCREEN, LEAVE_SCREEN = b"\x1b[?1049h", b"\x1b[?1049l"
HIDE_CURSOR, SHOW_CURSOR = b"\x1b[?25l", b"\x1b[?25h"
DOWN, ENTER, ESC, CTRL_C = b"\x1b[B", b"\r", b"\x1b", b"\x03"
LOGO = "\u2588\u2588      \u2588\u2588"
SELECTED = "\u203a"


# The XNU flag for input that has to be read again.
PENDIN = 0x20000000


def terminal_settings(text):
    """`stty -g` as named fields. Darwin prints `gfmt1:name=value:...`, Linux four words of flags
    and then the control characters."""
    words = text.split(":")
    if words[0] == "gfmt1":
        fields = dict(word.split("=", 1) for word in words[1:])
    else:
        names = ["iflag", "oflag", "cflag", "lflag"]
        names += ["cc%d" % index for index in range(len(words) - len(names))]
        fields = dict(zip(names, words))
    if sys.platform == "darwin":
        # State of the kernel, not a setting: set when canonical mode comes back, cleared by
        # the next read.
        fields["lflag"] = "%x" % (int(fields["lflag"], 16) & ~PENDIN)
    return fields


class Screen:
    """What a terminal would show: cursor moves, erasing and text."""

    CSI = re.compile(r"\x1b\[([?0-9;]*)([@-~])")

    def __init__(self, columns, rows):
        self.pending = ""
        self.resize(columns, rows)

    def resize(self, columns, rows):
        self.columns, self.rows = columns, rows
        self.clear()

    def clear(self):
        self.cells = [[" "] * self.columns for _ in range(self.rows)]
        self.x = self.y = 0

    def feed(self, text):
        text, self.pending, i = self.pending + text, "", 0
        while i < len(text):
            char = text[i]
            if char == "\x1b":
                match = self.CSI.match(text, i)
                if not match:
                    if len(text) - i < 16:
                        self.pending = text[i:]
                        return
                    i += 2
                    continue
                self.control(match.group(1), match.group(2))
                i = match.end()
                continue
            if char == "\r":
                self.x = 0
            elif char == "\n":
                self.y += 1
            elif char >= " ":
                if self.y < self.rows and self.x < self.columns:
                    self.cells[self.y][self.x] = char
                self.x += 1
            i += 1

    def control(self, params, final):
        if params.startswith("?"):
            if params == "?1049" and final == "h":
                self.clear()
            return
        numbers = [int(n) if n else 0 for n in params.split(";")]
        if final == "H":
            self.y = max(numbers[0], 1) - 1
            self.x = max(numbers[1] if len(numbers) > 1 else 1, 1) - 1
        elif final == "J" and numbers[0] == 2:
            self.clear()
        elif final in "JK" and self.y < self.rows:
            self.cells[self.y][self.x:] = [" "] * max(self.columns - self.x, 0)
            if final == "J":
                for row in self.cells[self.y + 1 :]:
                    row[:] = [" "] * self.columns

    def lines(self):
        return ["".join(row).rstrip() for row in self.cells]

    def text(self):
        return "\n".join(self.lines())


def set_size(fd, columns, rows):
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, columns, 0, 0))


class Term:
    """A program in a pseudo-terminal of its own, as its session leader."""

    def __init__(self, argv, cwd, env, columns=80, rows=24, ignore_hangup=False):
        self.master, slave = os.openpty()
        set_size(self.master, columns, rows)
        self.screen = Screen(columns, rows)
        self.raw = b""
        self.decoder = codecs.getincrementaldecoder("utf-8")("replace")

        def own_terminal():
            os.setsid()
            fcntl.ioctl(0, getattr(termios, "TIOCSCTTY", 0x20007461), 0)
            if ignore_hangup:
                signal.signal(signal.SIGHUP, signal.SIG_IGN)

        self.started = time.monotonic()
        self.child = subprocess.Popen(
            argv, cwd=cwd, env=env, stdin=slave, stdout=slave, stderr=slave,
            preexec_fn=own_terminal, close_fds=True,
        )
        os.close(slave)

    def read(self, limit=0.02):
        if self.master is None or not select.select([self.master], [], [], limit)[0]:
            return
        try:
            data = os.read(self.master, 65536)
        except OSError:
            data = b""
        if not data:
            time.sleep(limit)
            return
        self.raw += data
        self.screen.feed(self.decoder.decode(data))

    def wait(self, what, check, limit=10.0):
        deadline = time.monotonic() + limit
        while True:
            self.read()
            if check(self.screen):
                return
            if time.monotonic() > deadline:
                raise AssertionError(
                    "no %s after %ss; the screen:\n%s" % (what, limit, self.screen.text())
                )

    def idle(self, seconds):
        """Reads what the program draws for a while."""
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            self.read()

    def see(self, text, limit=10.0):
        self.wait(repr(text), lambda s: text in s.text(), limit)

    def send(self, data):
        os.write(self.master, data)

    def resize(self, columns, rows):
        set_size(self.master, columns, rows)
        self.screen.resize(columns, rows)

    def exit_code(self, limit=5.0):
        deadline = time.monotonic() + limit
        while self.child.poll() is None:
            self.read()
            if time.monotonic() > deadline:
                raise AssertionError("still running after %ss:\n%s" % (limit, self.screen.text()))
        for _ in range(10):
            self.read(0.01)
        return self.child.returncode

    def hang_up(self):
        os.close(self.master)
        self.master = None

    def close(self):
        try:
            os.killpg(self.child.pid, signal.SIGKILL)
        except OSError:
            pass
        # On macOS a process with unread output can stay until the other end is closed.
        if self.master is not None:
            self.hang_up()
        self.child.wait()


def put(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as file:
        file.write(text)


def rfc3339(at):
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(at))


PLAN = "docs/superpowers/plans/2026-12-20-login.md"


def plan(second):
    return (
        "# Login\n\n### Task 1: Parse the form\n- [x] do\n\n"
        "### Task 2: Store the session\n- [%s] do\n" % second
    )


class World:
    """A scratch home with its own store and state, and the folders in it."""

    def __init__(self, name):
        self.base = os.path.join(TMP, name)
        self.plain = os.path.join(self.base, "plain")
        os.makedirs(self.plain)
        os.makedirs(os.path.join(self.base, "home"))
        self.env = {
            "PATH": os.environ["PATH"],
            "HOME": os.path.join(self.base, "home"),
            "VIBE_STORE": os.path.join(self.base, "store"),
            "VIBE_STATE": os.path.join(self.base, "state"),
            "TERM": "xterm-256color",
            "LANG": "C.UTF-8",
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_AUTHOR_NAME": "t",
            "GIT_AUTHOR_EMAIL": "t@example.invalid",
            "GIT_COMMITTER_NAME": "t",
            "GIT_COMMITTER_EMAIL": "t@example.invalid",
        }
        self.terms = []

    def git(self, cwd, *args, **env):
        subprocess.run(
            ["git"] + list(args), cwd=cwd, env=dict(self.env, **env), check=True,
            stdout=subprocess.DEVNULL,
        )

    def repo(self, name, committed=None):
        """A repository that vibe remembers, because a flow moved in it."""
        path = os.path.join(self.base, name)
        os.makedirs(path)
        self.git(path, "init", "-q", "-b", "main")
        dates = {}
        if committed:
            dates = {"GIT_COMMITTER_DATE": "@%d +0000" % committed}
        put(os.path.join(path, "README.md"), name + "\n")
        self.git(path, "add", "README.md")
        self.git(path, "commit", "-q", "-m", "start", **dates)
        subprocess.run(
            [BIN, "flow", "state", "set", "quick.triage", name], cwd=path, env=self.env,
            check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        return path

    def cursor(self, path, flow, phase, feature, updated=None):
        value = {"flow": flow, "phase": phase, "feature": feature,
                 "updated": rfc3339(updated or time.time())}
        put(os.path.join(path, ".vibe/run/flow/state.json"), json.dumps(value))

    def two_tasks(self):
        """`typo` is being fixed; `login` has a half done plan and is quiet for two days."""
        then = time.time() - 2 * 86400
        login = self.repo("login-repo", committed=then)
        self.cursor(login, "feature", "impl", "login", then)
        put(os.path.join(login, PLAN), plan(" "))
        for top, folders, files in os.walk(login):
            folders[:] = [f for f in folders if f != ".git"]
            for name in folders + files:
                os.utime(os.path.join(top, name), (then, then))
        typo = self.repo("typo-repo")
        self.cursor(typo, "quick", "fix", "typo")
        return login, typo

    def shim(self, script):
        """Puts a `git` before the real one; `$REAL` in `script` is the real one."""
        folder = os.path.join(self.base, "shim")
        put(os.path.join(folder, "git"),
            "#!/bin/sh\nREAL='%s'\n%s\n" % (shutil.which("git"), script))
        os.chmod(os.path.join(folder, "git"), 0o755)
        self.env["PATH"] = folder + os.pathsep + self.env["PATH"]

    def open(self, *args, **options):
        cwd = options.pop("cwd", self.plain)
        term = Term([BIN] + list(args), cwd, self.env, **options)
        self.terms.append(term)
        return term

    def open_checked(self, *args):
        """`vibe` between two reads of the terminal settings, so that they can be compared."""
        script = ('stty -g >"$1/before"; shift; "$@"; code=$?; stty -g >"$0/after"; '
                  'echo "$code" >"$0/code"')
        argv = ["sh", "-c", script, self.base, self.base, BIN] + list(args)
        term = Term(argv, self.plain, self.env)
        self.terms.append(term)
        return term

    def assert_given_back(self, term):
        term.exit_code()

        def read(name):
            with open(os.path.join(self.base, name)) as file:
                return file.read().strip()

        assert read("code") == "0", "exit code %s\n%r" % (read("code"), term.raw[-400:])
        before, after = read("before"), read("after")
        was, now = terminal_settings(before), terminal_settings(after)
        changed = sorted(name for name in set(was) | set(now) if was.get(name) != now.get(name))
        assert not changed, "the terminal settings changed: %s\nbefore %s\nafter  %s" % (
            ", ".join(changed), before, after)
        assert term.raw.rfind(LEAVE_SCREEN) > term.raw.rfind(ENTER_SCREEN) >= 0, "alternate screen"
        assert term.raw.rfind(SHOW_CURSOR) > term.raw.rfind(HIDE_CURSOR), "hidden cursor"


def row(screen, name):
    """The line of the list that shows the task `name`."""
    for line in screen.lines():
        words = line.replace(SELECTED, " ").split()
        if words and words[0] == name and "." in line:
            return line
    return ""


def both_rows(screen):
    return bool(row(screen, "typo")) and "Quiet" in row(screen, "login")


def opens_moves_shows_details_and_quits(world):
    world.two_tasks()
    term = world.open_checked()
    term.wait("the alternate screen", lambda s: ENTER_SCREEN in term.raw)
    term.wait("both tasks", both_rows)
    assert SELECTED in row(term.screen, "typo"), term.screen.text()
    term.send(DOWN)
    term.wait("the second task selected", lambda s: SELECTED in row(s, "login"))
    term.send(ENTER)
    term.wait("the details", lambda s: "Esc Back" in s.text() and "Store the session" in s.text())
    term.send(ESC)
    term.wait("the list again", lambda s: "Tasks " in s.text() and "Esc Back" not in s.text())
    term.send(b"?")
    term.see("Esc")
    term.send(ESC)
    term.send(b"q")
    world.assert_given_back(term)


def the_status_command_opens_the_screen_too(world):
    world.two_tasks()
    term = world.open("status")
    term.wait("both tasks", both_rows)
    assert ENTER_SCREEN in term.raw
    term.send(b"q")
    assert term.exit_code() == 0


def ctrl_c_gives_the_terminal_back(world):
    world.two_tasks()
    term = world.open_checked()
    term.wait("both tasks", both_rows)
    term.send(CTRL_C)
    world.assert_given_back(term)


def a_resize_redraws_without_the_logo(world):
    world.two_tasks()
    term = world.open()
    term.wait("both tasks", both_rows)
    assert LOGO in term.screen.text(), term.screen.text()
    term.resize(48, 18)
    term.wait("the narrow screen", lambda s: "typo" in s.text() and LOGO not in s.text(), 3)
    term.send(b"q")
    assert term.exit_code() == 0


def a_ticked_box_changes_the_count_without_a_key(world):
    login, _ = world.two_tasks()
    term = world.open()
    term.wait("half done", lambda s: "1/2" in row(s, "login") and "unsaved file" in s.text())
    # The worktrees are found by now: only the reread every two seconds can see the change.
    term.idle(1)
    put(os.path.join(login, PLAN), plan("x"))
    term.wait("done", lambda s: "2/2" in row(s, "login"), 5)


def refresh_reads_git_at_once(world):
    _, typo = world.two_tasks()
    term = world.open()
    term.wait("git facts", lambda s: "unsaved file" in s.text())
    for name in ("a", "b", "c", "d", "e", "f", "g"):
        put(os.path.join(typo, name), name)
    term.send(b"r")
    term.wait("the new files", lambda s: re.search(r"[89] unsaved files", s.text()), 4)


def idle_folders_show_on_request(world):
    world.two_tasks()
    notes = world.repo("notes-repo")
    os.remove(os.path.join(notes, ".vibe/run/flow/state.json"))
    world.git(notes, "checkout", "-q", "-b", "spare")
    term = world.open()
    term.wait("both tasks", both_rows)
    term.see("Show idle (1)")
    assert "spare" not in term.screen.text()
    term.send(b"a")
    term.wait("the idle folder with its branch", lambda s: "spare" in s.text(), 5)


def a_worktree_made_by_hand_appears(world):
    _, typo = world.two_tasks()
    side = os.path.join(world.base, "side")
    world.git(typo, "worktree", "add", "-q", "-b", "side", side)
    world.cursor(side, "quick", "fix", "aside")
    term = world.open()
    term.wait("the worktree", lambda s: "quick.fix" in row(s, "aside"), 5)
    assert ENTER_SCREEN in term.raw


def a_worktree_stays_while_git_hangs(world):
    _, typo = world.two_tasks()
    side = os.path.join(world.base, "side")
    world.git(typo, "worktree", "add", "-q", "-b", "side", side)
    world.cursor(side, "quick", "fix", "aside")
    hung, listed = os.path.join(world.base, "hung"), os.path.join(world.base, "listed")
    world.shim('if [ -e \'%s\' ]; then\n'
               'case "$*" in *"worktree list"*) echo x >>\'%s\';; esac\n'
               'exec sleep 30\nfi\nexec "$REAL" "$@"' % (hung, listed))
    term = world.open()
    term.wait("the worktree with its Git facts",
              lambda s: "quick.fix" in row(s, "aside") and "unsaved file" in s.text(), 6)
    put(hung, "")
    term.send(b"r")
    term.wait("the look for worktrees", lambda s: os.path.exists(listed), 20)
    # The call is given up after five seconds, and the files are read every two.
    term.idle(8)
    assert "quick.fix" in row(term.screen, "aside"), term.screen.text()
    term.send(b"q")
    assert term.exit_code() == 0


def a_hanging_git_delays_neither_the_first_frame_nor_quit(world):
    world.two_tasks()
    world.shim("exec sleep 30")
    term = world.open_checked()
    term.wait("both tasks", lambda s: row(s, "typo") and row(s, "login"), 5)
    took = time.monotonic() - term.started
    assert took < 1.0, "the first frame took %.2fs" % took
    started = time.monotonic()
    term.send(b"q")
    world.assert_given_back(term)
    assert time.monotonic() - started < 2.0, "quit waited for git"


def git_rounds_never_overlap(world):
    world.two_tasks()
    calls = os.path.join(world.base, "calls")
    world.shim('case "$*" in *" status "*) echo x >>\'%s\';; esac\nexec sleep 30' % calls)
    term = world.open()
    term.wait("both tasks", lambda s: row(s, "typo") and row(s, "login"), 5)
    for _ in range(15):
        term.send(b"r")
        term.idle(0.2)
    with open(calls) as file:
        assert len(file.readlines()) == 2, "one status call for each task"


def a_closed_terminal_ends_the_process(world):
    world.two_tasks()
    for ignore_hangup in (False, True):
        term = world.open(ignore_hangup=ignore_hangup)
        term.wait("both tasks", both_rows)
        assert ENTER_SCREEN in term.raw
        term.hang_up()
        try:
            term.child.wait(timeout=3)
        except subprocess.TimeoutExpired:
            raise AssertionError("still running, hangup ignored: %s" % ignore_hangup)
        if ignore_hangup:
            assert term.child.returncode == 1, "exit code %s" % term.child.returncode


def a_dumb_terminal_and_plain_get_the_table(world):
    world.two_tasks()
    for args, term_name in ((["status", "--plain"], "xterm"), ([], "dumb")):
        world.env["TERM"] = term_name
        term = world.open(*args)
        assert term.exit_code() == 0
        assert b"TASK" in term.raw and ENTER_SCREEN not in term.raw, term.raw


def pasted_text_presses_no_key(world):
    world.two_tasks()
    term = world.open_checked()
    term.wait("both tasks", both_rows)
    assert b"\x1b[?2004h" in term.raw, "bracketed paste is off"
    term.send(b"\x1b[200~q\x1b[201~")
    term.idle(0.5)
    assert term.child.poll() is None, "a pasted q quit"
    term.send(b"q")
    world.assert_given_back(term)
    assert term.raw.rfind(b"\x1b[?2004l") > term.raw.rfind(b"\x1b[?2004h")


def stuck_folder(world):
    """A remembered folder whose `.git` is a pipe that nobody writes: a read of it never ends."""
    world.two_tasks()
    stuck = world.repo("stuck-repo")
    shutil.rmtree(os.path.join(stuck, ".git"))
    os.mkfifo(os.path.join(stuck, ".git"))


def a_folder_that_does_not_answer_is_named_in_the_table(world):
    stuck_folder(world)
    started = time.monotonic()
    term = world.open("status", "--plain")
    assert term.exit_code(8) == 0, term.screen.text()
    assert time.monotonic() - started < 6, "vibe status waited too long"
    text = term.screen.text()
    assert "login" in text and "typo" in text, text
    assert "stuck-repo: the folder does not answer" in text, text


def a_folder_that_does_not_answer_holds_no_other_row_back(world):
    stuck_folder(world)
    term = world.open()
    term.wait("the other tasks", lambda s: row(s, "typo") and row(s, "login"), 6)
    term.wait("the stuck folder", lambda s: re.search("stuck-repo .*No answer", s.text()), 3)
    put(os.path.join(world.base, "login-repo", PLAN), plan("x"))
    term.wait("a reread", lambda s: "2/2" in row(s, "login"), 6)
    term.send(b"q")
    assert term.exit_code() == 0


def a_folder_that_stops_answering_is_not_shown_as_before(world):
    world.two_tasks()
    stuck = world.repo("stuck-repo")
    world.cursor(stuck, "feature", "verify", "ship")
    put(os.path.join(world.base, "calls"), "")
    calls = os.path.join(world.base, "calls")
    world.shim('echo "$*" >>\'%s\'\nexec "$REAL" "$@"' % calls)
    term = world.open()
    term.wait("git facts", lambda s: "quick" in row(s, "typo") and row(s, "ship"), 6)
    shutil.rmtree(os.path.join(stuck, ".git"))
    os.mkfifo(os.path.join(stuck, ".git"))
    term.wait("no answer", lambda s: "No answer" in row(s, "ship"), 10)
    assert "needs you" in term.screen.text(), term.screen.text()
    term.idle(1)
    put(calls, "")
    for _ in range(3):
        term.send(b"r")
        term.idle(1)
    with open(calls) as file:
        asked = file.read()
    assert "typo-repo" in asked, "no git round ran: %r" % asked
    assert "stuck-repo" not in asked, asked
    term.send(b"q")
    assert term.exit_code() == 0


def no_known_folder_gets_the_help(world):
    term = world.open()
    assert term.exit_code() == 2, term.screen.text()
    assert b"USAGE" in term.raw and ENTER_SCREEN not in term.raw, term.raw


TESTS = [
    opens_moves_shows_details_and_quits,
    the_status_command_opens_the_screen_too,
    ctrl_c_gives_the_terminal_back,
    a_resize_redraws_without_the_logo,
    a_ticked_box_changes_the_count_without_a_key,
    refresh_reads_git_at_once,
    idle_folders_show_on_request,
    a_worktree_made_by_hand_appears,
    a_worktree_stays_while_git_hangs,
    a_hanging_git_delays_neither_the_first_frame_nor_quit,
    git_rounds_never_overlap,
    a_closed_terminal_ends_the_process,
    a_dumb_terminal_and_plain_get_the_table,
    pasted_text_presses_no_key,
    a_folder_that_does_not_answer_is_named_in_the_table,
    a_folder_that_does_not_answer_holds_no_other_row_back,
    a_folder_that_stops_answering_is_not_shown_as_before,
    no_known_folder_gets_the_help,
]

# A test that hangs where no deadline looks must not hang the job.
SUITE_LIMIT = 120
running = []


def give_up(*_):
    name, world = running[-1]
    print("FAIL %s: hung; the suite has %ss" % (name, SUITE_LIMIT), flush=True)
    for term in world.terms:
        try:
            os.killpg(term.child.pid, signal.SIGKILL)
        except OSError:
            pass
    os._exit(1)


signal.signal(signal.SIGALRM, give_up)
signal.alarm(SUITE_LIMIT)

failed = 0
for test in TESTS:
    if ONLY and test.__name__ != ONLY:
        continue
    world = World(test.__name__)
    running.append((test.__name__, world))
    began = time.monotonic()
    try:
        test(world)
        print("ok   %s (%.1fs)" % (test.__name__, time.monotonic() - began))
    except Exception:
        failed += 1
        print("FAIL %s" % test.__name__)
        traceback.print_exc(file=sys.stdout)
    finally:
        for term in world.terms:
            term.close()
    sys.stdout.flush()
if failed:
    sys.exit("status-screen: %d failed" % failed)
PY
