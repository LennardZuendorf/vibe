//! The files a shell command writes, read from its text.
//!
//! For warnings only: a path held in a variable or built at run time is not seen. What it does
//! see is the write itself, so a read, a search or a commit message that names a path is not a
//! write of it.

/// Every path `command` writes, moves or removes, as spelled: redirect targets, the operands of
/// the usual writing programs, and the string literals of an inline script that writes.
pub fn write_targets(command: &str) -> Vec<String> {
    marked_write_targets(command)
        .into_iter()
        .map(|(target, _)| target)
        .collect()
}

/// [`write_targets`], each with whether the command itself names it. A string literal of an inline
/// script is only a guess at what the script writes.
pub fn marked_write_targets(command: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    scan(command, 0, &mut out);
    out
}

/// Every simple command `command` runs, as its program name then its arguments, past wrappers and
/// into shell scripts. Redirects are left out, and a quoted command line stays one argument.
pub fn simple_commands(command: &str) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    collect(command, 0, &mut out);
    out
}

fn collect(command: &str, depth: u8, out: &mut Vec<Vec<String>>) {
    if depth > 3 {
        return;
    }
    let (text, docs) = split_heredocs(command);
    let mut words: Vec<String> = Vec::new();
    let mut redirected = false;
    for token in tokens(&text).into_iter().chain([Token::End]) {
        match token {
            Token::Word(word) => {
                if !std::mem::take(&mut redirected) {
                    words.push(word);
                }
            }
            Token::End => {
                redirected = false;
                if let Some((name, args)) = program(&words) {
                    match is_shell(name).then(|| shell_script(args)).flatten() {
                        Some(script) => collect(script, depth + 1, out),
                        None => out.push(
                            std::iter::once(name.to_string())
                                .chain(args.iter().cloned())
                                .collect(),
                        ),
                    }
                }
                words.clear();
            }
            Token::Write | Token::Read => redirected = true,
        }
    }
    for doc in docs {
        if doc.opener.split_whitespace().any(is_shell) {
            collect(&doc.body, depth + 1, out);
        }
    }
}

#[derive(Debug, PartialEq)]
enum Token {
    Word(String),
    /// A redirect that writes: `>`, `>>`, `>|`, `&>`.
    Write,
    /// `<`, `<<` and friends; the next word is read, not written.
    Read,
    /// `;`, `|`, `&`, `(`, `)` or a newline: the next word starts a command.
    End,
}

/// A here-document: the command line that opens it, and its body.
struct Heredoc {
    opener: String,
    body: String,
}

/// What surrounds a position in a command: quotes, `$( )` and `$(( ))`, across lines.
#[derive(Clone, Copy, PartialEq)]
enum Open {
    Single,
    Double,
    Sub,
    Arith,
}

/// The here-document delimiters `line` opens. `<<` in quotes, in a comment or in arithmetic is
/// none.
fn delimiters(line: &str, open: &mut Vec<Open>) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let mut names = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        let next = chars.get(at + 1).copied();
        match open.last() {
            Some(Open::Single) => {
                if c == '\'' {
                    open.pop();
                }
            }
            _ if c == '\\' => at += 1,
            _ if c == '$' && next == Some('(') => {
                let arithmetic = chars.get(at + 2) == Some(&'(');
                open.push(if arithmetic { Open::Arith } else { Open::Sub });
                at += if arithmetic { 2 } else { 1 };
            }
            Some(Open::Double) => {
                if c == '"' {
                    open.pop();
                }
            }
            Some(Open::Arith) => {
                if c == ')' && next == Some(')') {
                    open.pop();
                    at += 1;
                }
            }
            _ => match c {
                '\'' => open.push(Open::Single),
                '"' => open.push(Open::Double),
                '(' if next == Some('(') => {
                    open.push(Open::Arith);
                    at += 1;
                }
                '(' => open.push(Open::Sub),
                ')' => {
                    open.pop();
                }
                '#' if at == 0 || chars[at - 1].is_whitespace() => break,
                '<' if next == Some('<') => {
                    if chars.get(at + 2) == Some(&'<') {
                        at += 3;
                        continue;
                    }
                    let name: String = chars[at + 2..]
                        .iter()
                        .skip_while(|c| matches!(c, '-' | ' ' | '\t' | '\'' | '"' | '\\'))
                        .take_while(|c| c.is_alphanumeric() || **c == '_')
                        .collect();
                    if !name.is_empty() {
                        names.push(name);
                    }
                    // Past the delimiter and its quotes, which open nothing.
                    at += 2;
                    while chars
                        .get(at)
                        .is_some_and(|c| matches!(c, '-' | ' ' | '\t' | '\'' | '"' | '\\'))
                        || chars
                            .get(at)
                            .is_some_and(|c| c.is_alphanumeric() || *c == '_')
                    {
                        at += 1;
                    }
                    continue;
                }
                _ => {}
            },
        }
        at += 1;
    }
    names
}

/// The command without here-document bodies, and the bodies. A here-document that never ends
/// keeps its lines as command text: better a warning too many than a write unseen.
fn split_heredocs(command: &str) -> (String, Vec<Heredoc>) {
    let mut text = String::new();
    let mut docs = Vec::new();
    let mut open = Vec::new();
    let lines: Vec<&str> = command.split('\n').collect();
    let mut at = 0;
    while at < lines.len() {
        let line = lines[at];
        at += 1;
        text.push_str(line);
        text.push('\n');
        for name in delimiters(line, &mut open) {
            let Some(length) = lines[at..].iter().position(|l| l.trim() == name) else {
                continue;
            };
            docs.push(Heredoc {
                opener: line.to_string(),
                body: lines[at..at + length].join("\n"),
            });
            at += length + 1;
        }
    }
    (text, docs)
}

fn tokens(text: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut word: Option<String> = None;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                let w = word.get_or_insert_default();
                w.extend(chars.by_ref().take_while(|c| *c != '\''));
            }
            '"' => {
                let w = word.get_or_insert_default();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => match chars.next() {
                            Some(n @ ('"' | '\\' | '$' | '`')) => w.push(n),
                            Some(n) => w.extend(['\\', n]),
                            None => {}
                        },
                        c => w.push(c),
                    }
                }
            }
            '\\' => {
                if let Some(n) = chars.next().filter(|n| *n != '\n') {
                    word.get_or_insert_default().push(n);
                }
            }
            '#' if word.is_none() => while chars.next_if(|c| *c != '\n').is_some() {},
            '>' => {
                // `2>` is a redirect of that descriptor, not a word `2`.
                if word
                    .as_ref()
                    .is_some_and(|w| w.chars().all(|c| c.is_ascii_digit()))
                {
                    word = None;
                }
                out.extend(word.take().map(Token::Word));
                let _ = chars.next_if(|c| matches!(c, '>' | '|'));
                // `>&2` copies a descriptor; no file is written.
                if chars.next_if_eq(&'&').is_some() {
                    while chars.next_if(|c| c.is_ascii_digit() || *c == '-').is_some() {}
                } else {
                    out.push(Token::Write);
                }
            }
            '<' => {
                out.extend(word.take().map(Token::Word));
                while chars.next_if_eq(&'<').is_some() {}
                out.push(Token::Read);
            }
            '&' if chars.peek() == Some(&'>') => out.extend(word.take().map(Token::Word)),
            ';' | '|' | '&' | '(' | ')' | '\n' => {
                out.extend(word.take().map(Token::Word));
                out.push(Token::End);
            }
            c if c.is_whitespace() => out.extend(word.take().map(Token::Word)),
            c => word.get_or_insert_default().push(c),
        }
    }
    out.extend(word.map(Token::Word));
    out
}

/// The program a simple command runs, past `VAR=x`, shell keywords and wrappers such as `sudo`,
/// `timeout 5` or `xargs -n1`.
fn program(words: &[String]) -> Option<(&str, &[String])> {
    let mut at = 0;
    loop {
        let word = words.get(at)?;
        let name = word.rsplit('/').next()?;
        at += 1;
        match name {
            "then" | "do" | "else" | "elif" | "if" | "while" | "until" | "!" | "{" => {}
            "sudo" | "env" | "command" | "exec" | "nohup" | "time" | "timeout" | "nice"
            | "xargs" => {
                // Its options, and the value of those that take one; `timeout` takes a time.
                let valued: &[&str] = match name {
                    "sudo" => &["-u", "-g"],
                    "nice" => &["-n"],
                    "xargs" => &["-I", "-n", "-s"],
                    "timeout" => &["-s", "-k"],
                    _ => &[],
                };
                while let Some(option) = words.get(at).filter(|w| w.starts_with('-')) {
                    at += 1;
                    if valued.contains(&option.as_str()) {
                        at += 1;
                    }
                }
                if name == "timeout" {
                    at += 1;
                }
            }
            _ if word.contains('=') && !word.starts_with('-') => {}
            _ => return Some((name, words.get(at..)?)),
        }
    }
}

/// `git rm` and `git mv` remove or move files; every other `git` command is left alone. A path is
/// spelled from the directory `-C` names.
fn git_targets(args: &[String]) -> Vec<String> {
    let mut dir = String::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "-C" => {
                if let Some(next) = rest.next() {
                    dir = from_dir(&dir, next);
                }
            }
            "-c" => {
                rest.next();
            }
            "rm" | "mv" => {
                return rest
                    .filter(|a| !a.starts_with('-'))
                    .map(|a| from_dir(&dir, a))
                    .collect();
            }
            a if a.starts_with('-') => {}
            _ => break,
        }
    }
    Vec::new()
}

/// `path` as seen from outside `dir`, the directory it was spelled in.
fn from_dir(dir: &str, path: &str) -> String {
    if matches!(dir, "" | ".") || path.starts_with(['/', '~', '$']) {
        path.to_string()
    } else {
        format!("{}/{path}", dir.trim_end_matches('/'))
    }
}

/// The files `sed -i` edits: its operands but the script, when no option gives one.
fn sed_files(args: &[String]) -> Vec<String> {
    let mut files = Vec::new();
    let mut scripted = false;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if matches!(arg.as_str(), "--expression" | "--file") {
            scripted = true;
            rest.next();
        } else if arg.starts_with("--expression=") || arg.starts_with("--file=") {
            scripted = true;
        } else if let Some(flags) = arg.strip_prefix('-') {
            // `-e`, `-f` and `-l` take the rest of the group, or the next argument; `-i` takes
            // only the rest of the group, as a suffix.
            let valued = flags
                .find(['e', 'f', 'l', 'i'])
                .filter(|_| !arg.starts_with("--"));
            if let Some(at) = valued.filter(|at| &flags[*at..=*at] != "i") {
                scripted |= &flags[at..=at] != "l";
                if at + 1 == flags.len() {
                    rest.next();
                }
            }
        } else if !arg.is_empty() {
            // BSD `sed -i ''` gives an empty suffix, which names no file.
            files.push(arg.clone());
        }
    }
    if !scripted && !files.is_empty() {
        files.remove(0);
    }
    files
}

/// The files `truncate` sizes, past the values of its size and reference options.
fn truncate_files(args: &[String]) -> Vec<String> {
    let mut files = Vec::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let group = arg.strip_prefix('-').filter(|g| !g.starts_with('-'));
        if matches!(arg.as_str(), "--size" | "--reference")
            || group.is_some_and(|g| g.find(['s', 'r']).is_some_and(|at| at + 1 == g.len()))
        {
            rest.next();
        } else if !arg.starts_with('-') {
            files.push(arg.clone());
        }
    }
    files
}

fn is_shell(name: &str) -> bool {
    matches!(name, "sh" | "bash" | "zsh" | "dash")
}

/// The command line a shell runs from `-c`, alone or with other flags as in `-lc`.
fn shell_script(args: &[String]) -> Option<&String> {
    let at = args.iter().position(|a| {
        // `-norc` and `-rcfile` are long options that bash takes with one dash.
        !matches!(a.as_str(), "-norc" | "-rcfile")
            && a.strip_prefix('-').is_some_and(|flags| {
                flags.contains('c') && flags.chars().all(|f| f.is_ascii_alphabetic())
            })
    })?;
    args.get(at + 1)
}

fn is_interpreter(name: &str) -> bool {
    name.starts_with("python") || matches!(name, "node" | "perl" | "ruby")
}

/// The script's string literals, when the script holds a call or a mode that writes.
fn script_targets(script: &str, out: &mut Vec<(String, bool)>) {
    const MARKS: [&str; 12] = [
        "write_text(",
        "write_bytes(",
        "writeFile",
        "appendFile",
        "File.write(",
        "'w'",
        "'a'",
        "'w+'",
        "'a+'",
        "'wb'",
        "'ab'",
        "'x'",
    ];
    let double = script.replace('"', "'");
    let perl_redirect = double.contains("'>");
    if !perl_redirect && !MARKS.iter().any(|m| double.contains(m)) {
        return;
    }
    out.extend(
        double
            .split('\'')
            .skip(1)
            .step_by(2)
            .map(|s| (s.trim_start_matches(['>', ' ']).to_string(), false)),
    );
}

fn simple_command(words: &[String], depth: u8, out: &mut Vec<(String, bool)>) {
    let Some((name, args)) = program(words) else {
        return;
    };
    let operands = || args.iter().filter(|a| !a.starts_with('-')).cloned();
    let mut named: Vec<String> = Vec::new();
    match name {
        "tee" | "rm" | "mv" => named.extend(operands()),
        "truncate" => named.extend(truncate_files(args)),
        "git" => named.extend(git_targets(args)),
        "cp" | "install" | "ln" | "rsync" => named.extend(operands().next_back()),
        "sed"
            if args
                .iter()
                .any(|a| a.starts_with("-i") || a == "--in-place") =>
        {
            named.extend(sed_files(args));
        }
        "dd" => named.extend(
            args.iter()
                .filter_map(|a| a.strip_prefix("of="))
                .map(str::to_string),
        ),
        _ if is_shell(name) => {
            if let Some(script) = shell_script(args) {
                scan(script, depth + 1, out);
            }
        }
        _ if is_interpreter(name) => {
            let inline = args
                .iter()
                .position(|a| matches!(a.as_str(), "-c" | "-e"))
                .and_then(|at| args.get(at + 1));
            if let Some(script) = inline {
                script_targets(script, out);
            }
        }
        _ => {}
    }
    out.extend(named.into_iter().map(|target| (target, true)));
}

fn scan(command: &str, depth: u8, out: &mut Vec<(String, bool)>) {
    if depth > 3 {
        return;
    }
    let (text, docs) = split_heredocs(command);
    let mut words: Vec<String> = Vec::new();
    let mut redirect: Option<Token> = None;
    for token in tokens(&text) {
        match token {
            Token::Word(word) => match redirect.take() {
                Some(Token::Write) => out.push((word, true)),
                Some(_) => {}
                None => words.push(word),
            },
            Token::End => {
                simple_command(&words, depth, out);
                words.clear();
                redirect = None;
            }
            other => redirect = Some(other),
        }
    }
    simple_command(&words, depth, out);
    for doc in docs {
        let opener: Vec<String> = tokens(&doc.opener)
            .into_iter()
            .filter_map(|t| match t {
                Token::Word(w) => Some(w),
                _ => None,
            })
            .collect();
        if opener.iter().any(|w| is_shell(w)) {
            scan(&doc.body, depth + 1, out);
        } else if opener.iter().any(|w| is_interpreter(w)) {
            script_targets(&doc.body, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{simple_commands, write_targets};

    const L: &str = "data/notes.md";

    fn writes(command: &str) -> bool {
        write_targets(command).iter().any(|t| t.ends_with(L))
    }

    #[test]
    fn a_real_write_is_seen_however_it_is_made() {
        for command in [
            "echo x >> data/notes.md",
            "echo x > \"data/notes.md\"",
            "printf x 2>data/notes.md",
            "echo x &> data/notes.md",
            "cat > data/notes.md <<'EOF'\ntext\nEOF",
            "echo x | tee -a data/notes.md",
            "cp /tmp/a data/notes.md",
            "mv data/notes.md /tmp/a",
            "rm -f data/notes.md",
            "sed -i s/a/b/ data/notes.md",
            "cd . && sudo rm data/notes.md",
            "bash -c 'echo x >> data/notes.md'",
            "bash <<EOF\necho x >> data/notes.md\nEOF",
            "git rm data/notes.md",
            "git mv data/notes.md /tmp/a",
            "git -C . rm data/notes.md",
            "timeout 5 rm data/notes.md",
            "sudo -u me tee data/notes.md",
            "sudo -n rm data/notes.md",
            "ls | xargs -n1 rm data/notes.md",
            "if cp a data/notes.md; then true; fi",
            "{ rm data/notes.md; }",
            "echo $((1 << n))\nrm data/notes.md",
            "git commit -m 'a << b'\nrm data/notes.md",
            "git commit -m 'one\nsee << b'\nrm data/notes.md",
            "echo \"x << y\" # << z\nrm data/notes.md",
            "cat <<NEVER\nrm data/notes.md",
            "python3 -c \"open('data/notes.md','a').write('x')\"",
            "python3 - <<'EOF'\nimport pathlib\npathlib.Path(\"data/notes.md\").write_text(\"x\")\nEOF",
            "node -e \"require('fs').appendFileSync('data/notes.md','x')\"",
            "perl -e 'open F, \">>data/notes.md\"'",
        ] {
            assert!(writes(command), "{command}");
        }
    }

    #[test]
    fn a_long_option_with_one_dash_is_not_the_command_flag() {
        for command in [
            "bash -norc -c 'rm data/notes.md'",
            "bash -rcfile x -c 'rm data/notes.md'",
        ] {
            assert!(writes(command), "{command}: {:?}", write_targets(command));
        }
    }

    #[test]
    fn a_read_or_a_mention_is_not_a_write() {
        for command in [
            "cat data/notes.md",
            "grep -n x data/notes.md > /tmp/hits",
            "cat data/notes.md 2>&1 | head",
            "cp data/notes.md /tmp/copy",
            "sed -n 1,5p data/notes.md",
            "wc -l < data/notes.md",
            "git commit -m 'docs: rm > data/notes.md'",
            "git commit -m \"$(cat <<'EOF'\nfix: tee data/notes.md > x\nEOF\n)\"",
            "cat > /tmp/note <<EOF\necho >> data/notes.md\nEOF",
            "python3 -c \"print(open('data/notes.md').read())\"",
            "python3 - <<'EOF'\nprint(open(\"data/notes.md\").read())\nEOF",
            "echo ok # > data/notes.md",
            "diff a b >&2 data/notes.md",
        ] {
            assert!(!writes(command), "{command}: {:?}", write_targets(command));
        }
    }

    #[test]
    fn a_script_or_a_size_is_not_a_file_written() {
        for command in [
            "sed -i 's/a/b/' f",
            "sed -i.bak 's/a/b/' f",
            "sed -i '' 's/a/b/' f",
            "sed -i -e 's/a/b/' -e s/c/d/ f",
            "sed -i -es/a/b/ f",
            "sed -i --expression 's/a/b/' f",
            "sed -i --expression=s/a/b/ f",
            "sed -i -f fix.sed f",
            "sed -i -nf fix.sed f",
            "sed -i --file=fix.sed f",
            "truncate -s 0 f",
            "truncate --size 0 f",
            "truncate -r other f",
            "perl -i -e 's/a/b/' f",
            "perl -i -pe 's/a/b/' f",
        ] {
            let targets = write_targets(command);
            assert!(targets.iter().all(|t| t == "f"), "{command}: {targets:?}");
            if !command.starts_with("perl") {
                assert_eq!(targets, ["f"], "{command}");
            }
        }
    }

    #[test]
    fn a_git_path_is_spelled_from_the_directory_of_git() {
        assert_eq!(
            write_targets("git -C /w/repo mv a b"),
            ["/w/repo/a", "/w/repo/b"]
        );
        assert_eq!(
            write_targets("git -C /w -C repo/ rm a /x/b"),
            ["/w/repo/a", "/x/b"]
        );
        assert_eq!(write_targets("git -C . -c k=v rm a"), ["a"]);
        assert_eq!(write_targets("git -C \"$D\" rm a"), ["$D/a"]);
    }

    #[test]
    fn a_command_is_split_into_what_it_runs_not_what_it_mentions() {
        let ran = |command: &str| {
            simple_commands(command)
                .iter()
                .map(|words| words.join(" "))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ran("cd a && timeout 5 /usr/bin/tool list > out; tool start x"),
            ["cd a", "tool list", "tool start x"]
        );
        assert_eq!(
            ran("git commit -m 'run tool start'"),
            ["git commit -m run tool start"]
        );
        assert_eq!(ran("bash -c 'tool start x'"), ["tool start x"]);
        for command in ["bash -lc 'tool start x'", "sh -ec 'tool start x'"] {
            assert_eq!(ran(command), ["tool start x"], "{command}");
        }
        assert!(write_targets("bash -lc 'rm a'").contains(&"a".to_string()));
        assert_eq!(ran("sh <<'EOF'\ntool start x\nEOF"), ["sh", "tool start x"]);
    }
}
