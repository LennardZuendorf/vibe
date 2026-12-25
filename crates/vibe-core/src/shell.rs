//! The files a shell command writes, read from its text.
//!
//! For warnings only: a path held in a variable or built at run time is not seen. What it does
//! see is the write itself, so a read, a search or a commit message that names a path is not a
//! write of it.

/// Every path `command` writes, moves or removes, as spelled: redirect targets, the operands of
/// the usual writing programs, and the string literals of an inline script that writes.
pub fn write_targets(command: &str) -> Vec<String> {
    let mut out = Vec::new();
    scan(command, 0, &mut out);
    out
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

/// The command without here-document bodies, and the bodies.
fn split_heredocs(command: &str) -> (String, Vec<Heredoc>) {
    let mut text = String::new();
    let mut docs = Vec::new();
    let mut lines = command.split('\n');
    while let Some(line) = lines.next() {
        text.push_str(line);
        text.push('\n');
        let mut rest = line;
        while let Some(at) = rest.find("<<") {
            rest = &rest[at + 2..];
            if rest.starts_with('<') {
                rest = &rest[1..];
                continue;
            }
            let name: String = rest
                .trim_start_matches('-')
                .trim_start()
                .trim_start_matches(['\'', '"', '\\'])
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) {
                continue;
            }
            let body: Vec<&str> = lines.by_ref().take_while(|l| l.trim() != name).collect();
            docs.push(Heredoc {
                opener: line.to_string(),
                body: body.join("\n"),
            });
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

/// The program a simple command runs, past `VAR=x`, `sudo`, `env` and the like.
fn program(words: &[String]) -> Option<(&str, &[String])> {
    let at = words.iter().position(|w| {
        (!w.contains('=') || w.starts_with('-'))
            && !matches!(
                w.as_str(),
                "sudo" | "env" | "command" | "exec" | "nohup" | "time" | "then" | "do" | "else"
            )
    })?;
    let name = words[at].rsplit('/').next()?;
    Some((name, &words[at + 1..]))
}

fn is_shell(name: &str) -> bool {
    matches!(name, "sh" | "bash" | "zsh" | "dash")
}

fn is_interpreter(name: &str) -> bool {
    name.starts_with("python") || matches!(name, "node" | "perl" | "ruby")
}

/// The script's string literals, when the script holds a call or a mode that writes.
fn script_targets(script: &str, out: &mut Vec<String>) {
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
            .map(|s| s.trim_start_matches(['>', ' ']).to_string()),
    );
}

fn simple_command(words: &[String], depth: u8, out: &mut Vec<String>) {
    let Some((name, args)) = program(words) else {
        return;
    };
    let operands = || args.iter().filter(|a| !a.starts_with('-')).cloned();
    match name {
        "tee" | "rm" | "truncate" | "mv" => out.extend(operands()),
        "cp" | "install" | "ln" | "rsync" => out.extend(operands().next_back()),
        "sed"
            if args
                .iter()
                .any(|a| a.starts_with("-i") || a == "--in-place") =>
        {
            out.extend(operands());
        }
        "dd" => out.extend(
            args.iter()
                .filter_map(|a| a.strip_prefix("of="))
                .map(str::to_string),
        ),
        _ if is_shell(name) || is_interpreter(name) => {
            let inline = args
                .iter()
                .position(|a| matches!(a.as_str(), "-c" | "-e"))
                .and_then(|at| args.get(at + 1));
            match inline {
                Some(script) if is_shell(name) => scan(script, depth + 1, out),
                Some(script) => script_targets(script, out),
                None => {}
            }
        }
        _ => {}
    }
}

fn scan(command: &str, depth: u8, out: &mut Vec<String>) {
    if depth > 3 {
        return;
    }
    let (text, docs) = split_heredocs(command);
    let mut words: Vec<String> = Vec::new();
    let mut redirect: Option<Token> = None;
    for token in tokens(&text) {
        match token {
            Token::Word(word) => match redirect.take() {
                Some(Token::Write) => out.push(word),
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
    use super::write_targets;

    const L: &str = "docs/spec/lessons.md";

    fn writes(command: &str) -> bool {
        write_targets(command).iter().any(|t| t.ends_with(L))
    }

    #[test]
    fn a_real_write_is_seen_however_it_is_made() {
        for command in [
            "echo x >> docs/spec/lessons.md",
            "echo x > \"docs/spec/lessons.md\"",
            "printf x 2>docs/spec/lessons.md",
            "echo x &> docs/spec/lessons.md",
            "cat > docs/spec/lessons.md <<'EOF'\ntext\nEOF",
            "echo x | tee -a docs/spec/lessons.md",
            "cp /tmp/a docs/spec/lessons.md",
            "mv docs/spec/lessons.md /tmp/a",
            "rm -f docs/spec/lessons.md",
            "sed -i s/a/b/ docs/spec/lessons.md",
            "cd . && sudo rm docs/spec/lessons.md",
            "bash -c 'echo x >> docs/spec/lessons.md'",
            "bash <<EOF\necho x >> docs/spec/lessons.md\nEOF",
            "python3 -c \"open('docs/spec/lessons.md','a').write('x')\"",
            "python3 - <<'EOF'\nimport pathlib\npathlib.Path(\"docs/spec/lessons.md\").write_text(\"x\")\nEOF",
            "node -e \"require('fs').appendFileSync('docs/spec/lessons.md','x')\"",
            "perl -e 'open F, \">>docs/spec/lessons.md\"'",
        ] {
            assert!(writes(command), "{command}");
        }
    }

    #[test]
    fn a_read_or_a_mention_is_not_a_write() {
        for command in [
            "cat docs/spec/lessons.md",
            "grep -n x docs/spec/lessons.md > /tmp/hits",
            "cat docs/spec/lessons.md 2>&1 | head",
            "cp docs/spec/lessons.md /tmp/copy",
            "sed -n 1,5p docs/spec/lessons.md",
            "wc -l < docs/spec/lessons.md",
            "git commit -m 'docs: rm > docs/spec/lessons.md'",
            "git commit -m \"$(cat <<'EOF'\nfix: tee docs/spec/lessons.md > x\nEOF\n)\"",
            "cat > /tmp/note <<EOF\necho >> docs/spec/lessons.md\nEOF",
            "python3 -c \"print(open('docs/spec/lessons.md').read())\"",
            "python3 - <<'EOF'\nprint(open(\"docs/spec/lessons.md\").read())\nEOF",
            "echo ok # > docs/spec/lessons.md",
            "diff a b >&2 docs/spec/lessons.md",
        ] {
            assert!(!writes(command), "{command}: {:?}", write_targets(command));
        }
    }
}
