//! Runs literal transcripts: what a command prints, how it exits and which files it leaves.
//!
//! ```text
//! === name of the case
//! @like <case>             start from the files of an earlier case
//! @cwd <dir>               run below the project root
//! @file <path>             a file; its lines follow, each after `|`
//! @copy <repo file> <path> a file this repository ships
//! @link <path> -> <target> | @dir <path>/ | @rm <path>
//! $ ["arg", "arg"]         one run, in a fresh copy of the tree beside an empty `.git/`
//! <stdin   exit N   >stdout   !stderr
//! + <path>                 a file the run wrote, its lines after `|`
//! - <path>                 a file the run removed
//! ```
//!
//! Everything the run does is compared, so a line that is not in the transcript fails it.
//! `\\`, `\t` and `\xNN` escape bytes; a last line without a newline ends in one `\`.
//! `{root}` stands for the project directory and `{now}` for a UTC timestamp.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Clone, PartialEq)]
enum Node {
    File(Vec<u8>),
    Link(String),
    Dir,
}

type Tree = BTreeMap<String, Node>;

/// Runs every case of `text` with `binary`; panics with all differences. Returns the run count.
pub fn check(binary: &str, repo: &Path, text: &str) -> usize {
    let mut trees: BTreeMap<&str, Tree> = BTreeMap::new();
    let (mut runs, mut failures) = (0, String::new());
    for case in text.split("\n=== ").skip(1) {
        let mut parts = case.split("\n$ ");
        let head = parts.next().unwrap();
        let (name, setup) = head.split_once('\n').unwrap_or((head, ""));
        let (tree, cwd) = tree_of(name, setup, repo, &trees);
        for run in parts {
            let run = run.trim_end_matches('\n');
            let (args, rest) = run.split_once('\n').unwrap();
            let stdin: Vec<&str> = rest.lines().take_while(|l| l.starts_with('<')).collect();
            let want: Vec<&str> = rest.lines().skip(stdin.len()).collect();
            let got = transcript(binary, name, &tree, &cwd, args, &unescape(&stdin));
            if got.lines().ne(want.iter().copied()) {
                writeln!(
                    failures,
                    "=== {name}\n$ {args}\n--- want\n{}\n--- got\n{got}",
                    want.join("\n")
                )
                .unwrap();
            }
            runs += 1;
        }
        assert!(
            trees.insert(name, tree).is_none(),
            "two cases are called {name}"
        );
    }
    assert!(failures.is_empty(), "{failures}");
    runs
}

fn tree_of(name: &str, setup: &str, repo: &Path, trees: &BTreeMap<&str, Tree>) -> (Tree, String) {
    let (mut tree, mut cwd) = (Tree::new(), String::new());
    let mut lines = setup.lines().peekable();
    while let Some(line) = lines.next() {
        if line.is_empty() {
            continue;
        }
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        match key {
            "@like" => tree = trees[value].clone(),
            "@cwd" => cwd = value.to_string(),
            "@rm" => assert!(tree.remove(value).is_some(), "{name}: {line}"),
            "@dir" => {
                tree.insert(value.to_string(), Node::Dir);
            }
            "@link" => {
                let (path, target) = value.split_once(" -> ").unwrap();
                tree.insert(path.to_string(), Node::Link(target.to_string()));
            }
            "@copy" => {
                let (from, path) = value.split_once(' ').unwrap();
                let bytes = fs::read(repo.join(from)).unwrap_or_else(|e| panic!("{from}: {e}"));
                tree.insert(path.to_string(), Node::File(bytes));
            }
            "@file" => {
                let mut body = Vec::new();
                while let Some(line) = lines.next_if(|line| line.starts_with('|')) {
                    body.push(line);
                }
                tree.insert(value.to_string(), Node::File(unescape(&body)));
            }
            _ => panic!("{name}: cannot read {line:?}"),
        }
    }
    (tree, cwd)
}

/// One run written the way the transcript writes it, from `exit` on.
fn transcript(
    binary: &str,
    name: &str,
    tree: &Tree,
    cwd: &str,
    args: &str,
    stdin: &[u8],
) -> String {
    let scratch = vibe_core::testscratch::scratch("vibe-behaviour", &name.replace('/', "-"));
    let (root, home) = (scratch.join("p"), scratch.join("ph"));
    for dir in [root.join(".git"), home.clone()] {
        fs::create_dir_all(dir).unwrap();
    }
    for (path, node) in tree {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        match node {
            Node::File(bytes) => fs::write(path, bytes).unwrap(),
            Node::Link(target) => std::os::unix::fs::symlink(target, path).unwrap(),
            Node::Dir => fs::create_dir_all(path).unwrap(),
        }
    }
    let args: Vec<String> = serde_json::from_str(args).unwrap();
    let mut child = Command::new(binary)
        .args(&args)
        .current_dir(root.join(cwd))
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", &home)
        .env("LC_ALL", "C")
        .env("TZ", "UTC")
        .env("GIT_CEILING_DIRECTORIES", scratch.as_os_str())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // A command that reads no stdin may be gone already.
    let _ = child.stdin.take().unwrap().write_all(stdin);
    let out = child.wait_with_output().unwrap();
    let code = out
        .status
        .code()
        .map_or("signal".to_string(), |code| code.to_string());
    let root_text = root.to_str().unwrap();
    let mut got = format!("exit {code}\n");
    got += &escape('>', &normalise(&out.stdout, root_text));
    got += &escape('!', &normalise(&out.stderr, root_text));
    let mut after = Tree::new();
    read_tree(&root, "", &mut after);
    let paths: std::collections::BTreeSet<&String> = tree.keys().chain(after.keys()).collect();
    for path in paths {
        match after.get(path) {
            None => writeln!(got, "- {path}").unwrap(),
            Some(node) if tree.get(path) != Some(node) => {
                writeln!(got, "+ {path}").unwrap();
                got += &match node {
                    Node::File(bytes) => escape('|', &normalise(bytes, root_text)),
                    Node::Link(target) => escape('|', target.as_bytes()),
                    Node::Dir => String::new(),
                };
            }
            Some(_) => {}
        }
    }
    got
}

fn read_tree(dir: &Path, prefix: &str, tree: &mut Tree) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = format!("{prefix}{}", path.file_name().unwrap().to_str().unwrap());
        if name == ".git" {
            continue;
        }
        if let Ok(target) = fs::read_link(&path) {
            tree.insert(name, Node::Link(target.to_str().unwrap().to_string()));
        } else if path.is_dir() {
            let below = tree.len();
            read_tree(&path, &format!("{name}/"), tree);
            if tree.len() == below {
                tree.insert(format!("{name}/"), Node::Dir);
            }
        } else {
            tree.insert(name, Node::File(fs::read(&path).unwrap()));
        }
    }
}

fn normalise(bytes: &[u8], root: &str) -> Vec<u8> {
    let root = root.as_bytes();
    let (mut out, mut rest) = (Vec::new(), bytes);
    while let Some(first) = rest.first() {
        if rest.starts_with(root) {
            out.extend(b"{root}");
            rest = &rest[root.len()..];
        } else if rest.len() >= 20
            && rest.iter().zip(b"0000-00-00T00:00:00Z").all(|(got, form)| {
                if *form == b'0' {
                    got.is_ascii_digit()
                } else {
                    got == form
                }
            })
        {
            out.extend(b"{now}");
            rest = &rest[20..];
        } else {
            out.push(*first);
            rest = &rest[1..];
        }
    }
    out
}

fn escape(prefix: char, bytes: &[u8]) -> String {
    let mut out = String::new();
    for line in bytes.split_inclusive(|b| *b == b'\n') {
        let (line, end) = match line.strip_suffix(b"\n") {
            Some(line) => (line, "\n"),
            None => (line, "\\\n"),
        };
        out.push(prefix);
        for chunk in line.utf8_chunks() {
            for c in chunk.valid().chars() {
                match c {
                    '\\' => out.push_str("\\\\"),
                    '\t' => out.push_str("\\t"),
                    c if c.is_ascii_control() => write!(out, "\\x{:02x}", u32::from(c)).unwrap(),
                    c => out.push(c),
                }
            }
            for byte in chunk.invalid() {
                write!(out, "\\x{byte:02x}").unwrap();
            }
        }
        out.push_str(end);
    }
    out
}

/// The bytes of transcript `lines`, each without its one-character prefix.
fn unescape(lines: &[&str]) -> Vec<u8> {
    let mut out = Vec::new();
    for line in lines {
        let mut rest = &line.as_bytes()[1..];
        let mut newline = true;
        while let Some((first, tail)) = rest.split_first() {
            rest = match (first, tail) {
                (b'\\', []) => {
                    newline = false;
                    tail
                }
                (b'\\', [b'\\', tail @ ..]) => {
                    out.push(b'\\');
                    tail
                }
                (b'\\', [b't', tail @ ..]) => {
                    out.push(b'\t');
                    tail
                }
                (b'\\', [b'x', high, low, tail @ ..]) => {
                    let hex = |b: &u8| char::from(*b).to_digit(16).unwrap() as u8;
                    out.push(hex(high) * 16 + hex(low));
                    tail
                }
                _ => {
                    out.push(*first);
                    tail
                }
            };
        }
        if newline {
            out.push(b'\n');
        }
    }
    out
}
