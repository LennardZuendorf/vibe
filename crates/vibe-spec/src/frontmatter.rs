//! A YAML-subset frontmatter reader for the F17 checks: `key: value`
//! scalars, inline lists `[a, b]`, block lists (`key:` then `- item`
//! lines). Nested maps, comments and anything else are skipped. Values are
//! lossy UTF-8 with surrounding quotes removed.
use crate::text::{is_space, lines, lossy, trim_space, trim_start_space};

/// One frontmatter value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// `key: value`.
    Scalar(String),
    /// `key: [a, b]`.
    Inline(Vec<String>),
    /// `key:` followed by zero or more `- item` lines.
    Block(Vec<String>),
}

/// Parsed frontmatter, keys in file order.
#[derive(Debug, Default)]
pub struct Frontmatter {
    entries: Vec<(String, Value)>,
}

impl Frontmatter {
    /// The value of `key`.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// A scalar value.
    pub fn scalar(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Value::Scalar(s) => Some(s),
            _ => None,
        }
    }

    /// A list's items; a non-empty scalar is a one-item list.
    pub fn list(&self, key: &str) -> Vec<String> {
        match self.get(key) {
            Some(Value::Inline(v) | Value::Block(v)) => v.clone(),
            Some(Value::Scalar(s)) if !s.is_empty() => vec![s.clone()],
            _ => Vec::new(),
        }
    }

    /// The paths under `key`: list items, or a scalar split on `,` outside
    /// quotes. A list item is split only when it is itself a list of quoted
    /// paths. Unquoted, trimmed, empties dropped.
    pub fn paths(&self, key: &str) -> Vec<String> {
        let scalar = matches!(self.get(key), Some(Value::Scalar(_)));
        self.list(key)
            .iter()
            .flat_map(|item| {
                if scalar || quoted_list(item.as_bytes()) {
                    split_items(item.as_bytes())
                        .into_iter()
                        .map(unquote)
                        .collect()
                } else {
                    vec![item.clone()]
                }
            })
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    }
}

/// The lines after the frontmatter block; every line when there is none.
pub(crate) fn body_lines(text: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut all = lines(text).into_iter().peekable();
    if all.next_if(|l| trim_space(l) == b"---").is_some() {
        all.by_ref().find(|l| trim_space(l) == b"---");
    }
    all
}

fn unquote(s: &[u8]) -> String {
    let t = trim_space(s);
    let quoted = t.len() >= 2
        && !quoted_list(t)
        && matches!(
            (t.first(), t.last()),
            (Some(b'"'), Some(b'"')) | (Some(b'\''), Some(b'\''))
        );
    lossy(if quoted {
        t.get(1..t.len() - 1).unwrap_or_default()
    } else {
        t
    })
}

/// True for `"a", ...`: a quoted first item with a comma after it, so the
/// outer quotes of the whole value do not belong together.
fn quoted_list(s: &[u8]) -> bool {
    let Some((&quote @ (b'"' | b'\''), rest)) = s.split_first() else {
        return false;
    };
    rest.iter().position(|&c| c == quote).is_some_and(|end| {
        let after = rest.get(end + 1..).unwrap_or_default();
        trim_start_space(after).first() == Some(&b',')
    })
}

/// True when the byte at `i` can open a quoted token: the value start, or
/// right after `[`, `,` or blanks.
fn opens_token(s: &[u8], i: usize) -> bool {
    s.get(..i)
        .unwrap_or_default()
        .iter()
        .rev()
        .find(|&&c| !is_space(c))
        .is_none_or(|&c| c == b'[' || c == b',')
}

/// `s` up to a YAML comment: a `#` after whitespace, outside quotes.
fn cut_comment(s: &[u8]) -> &[u8] {
    let mut quote: Option<u8> = None;
    for (i, &c) in s.iter().enumerate() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                }
            }
            None if (c == b'"' || c == b'\'') && opens_token(s, i) => quote = Some(c),
            None if c == b'#' && i > 0 && s.get(i - 1).is_some_and(|&p| is_space(p)) => {
                return s.get(..i).unwrap_or_default();
            }
            None => {}
        }
    }
    s
}

/// `s` split on commas outside quotes.
fn split_items(s: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut quote: Option<u8> = None;
    let mut start = 0;
    for (i, &c) in s.iter().enumerate() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                }
            }
            None if (c == b'"' || c == b'\'') && opens_token(s, i) => quote = Some(c),
            None if c == b',' => {
                out.push(s.get(start..i).unwrap_or_default());
                start = i + 1;
            }
            None => {}
        }
    }
    out.push(s.get(start..).unwrap_or_default());
    out
}

/// Edits intentionally accept a smaller subset than the compatibility reader.
pub(crate) fn check_edit_subset(contents: &[u8]) -> Result<(), String> {
    use std::collections::BTreeSet;

    let invalid = || "frontmatter is outside the editable scalar and list grammar".to_string();
    let mut keys = BTreeSet::new();
    let mut block: Option<Option<usize>> = None;
    for raw in lines(contents) {
        let raw = raw.strip_suffix(b"\r").unwrap_or(raw);
        if raw.iter().any(u8::is_ascii_control) {
            return Err(invalid());
        }
        let line = trim_space(raw);
        if line.is_empty() || line.starts_with(b"#") {
            continue;
        }
        if let Some(item) = line.strip_prefix(b"- ") {
            let indent = raw.len() - trim_start_space(raw).len();
            let previous = block.as_mut().ok_or_else(invalid)?;
            if *previous.get_or_insert(indent) != indent || !editable_scalar(cut_comment(item)) {
                return Err(invalid());
            }
            continue;
        }
        if trim_start_space(raw) != raw {
            return Err(invalid());
        }
        let colon = raw.iter().position(|&b| b == b':').ok_or_else(invalid)?;
        let key = &raw[..colon];
        let value = &raw[colon + 1..];
        if !key.first().is_some_and(|b| b.is_ascii_alphabetic())
            || !key
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            || (!value.is_empty() && !value.starts_with(b" "))
        {
            return Err(invalid());
        }
        if !keys.insert(key) {
            return Err("duplicate frontmatter key".into());
        }

        let value = trim_space(value);
        let value = if value.starts_with(b"#") {
            b""
        } else {
            trim_space(cut_comment(value))
        };
        block = value.is_empty().then_some(None);
        if let Some(inner) = value
            .strip_prefix(b"[")
            .and_then(|value| value.strip_suffix(b"]"))
        {
            let mut items = split_items(inner);
            if items.last().is_some_and(|item| trim_space(item).is_empty()) {
                items.pop();
            }
            if !items.into_iter().all(editable_scalar) {
                return Err(invalid());
            }
        } else if block.is_none() && !editable_scalar(value) {
            return Err(invalid());
        }
    }
    if keys.is_empty() {
        return Err(invalid());
    }
    Ok(())
}

fn editable_scalar(bytes: &[u8]) -> bool {
    let bytes = trim_space(bytes);
    let Some((&first, rest)) = bytes.split_first() else {
        return false;
    };
    if matches!(first, b'\'' | b'"') {
        return rest.strip_suffix(&[first]).is_some_and(|inner| {
            !inner.iter().any(|b| *b == first || b.is_ascii_control())
                && (first == b'\'' || !inner.contains(&b'\\'))
        });
    }
    let reserved_start = b"[]{}&*!|>@`%#,".contains(&first)
        || (matches!(first, b':' | b'?' | b'-')
            && rest.first().is_none_or(u8::is_ascii_whitespace));
    let mapping_separator = bytes.ends_with(b":")
        || bytes
            .windows(2)
            .any(|pair| pair[0] == b':' && pair[1].is_ascii_whitespace());
    let collection_or_control = bytes
        .iter()
        .any(|b| b"[]{}".contains(b) || b.is_ascii_control());
    !(reserved_start || mapping_separator || collection_or_control)
}

/// The frontmatter between a first line `---` and the next `---` line
/// (`\r` and blanks around the dashes ignored). `None` without one, or when
/// it never closes.
pub fn parse(text: &[u8]) -> Option<Frontmatter> {
    let all = lines(text);
    let mut it = all.iter();
    if trim_space(it.next()?) != b"---" {
        return None;
    }
    let mut fm = Frontmatter::default();
    for raw in it {
        let line = raw.strip_suffix(b"\r").unwrap_or(raw);
        if trim_space(line) == b"---" {
            return Some(fm);
        }
        let t = trim_start_space(line);
        if let Some(rest) = t
            .strip_prefix(b"- ")
            .or_else(|| (t == b"-").then_some(&b""[..]))
        {
            if let Some((_, Value::Block(items))) = fm.entries.last_mut() {
                items.push(unquote(rest));
            }
            continue;
        }
        if line.first().is_none_or(|&c| is_space(c) || c == b'#') {
            continue;
        }
        let Some(colon) = line.iter().position(|&c| c == b':') else {
            continue;
        };
        let key = lossy(trim_space(line.get(..colon).unwrap_or_default()));
        let rest = trim_space(cut_comment(line.get(colon + 1..).unwrap_or_default()));
        let value = if rest.is_empty() {
            Value::Block(Vec::new())
        } else if rest.len() >= 2 && rest.first() == Some(&b'[') && rest.last() == Some(&b']') {
            let inner = rest.get(1..rest.len() - 1).unwrap_or_default();
            Value::Inline(
                split_items(inner)
                    .into_iter()
                    .map(unquote)
                    .filter(|s| !s.is_empty())
                    .collect(),
            )
        } else {
            Value::Scalar(unquote(rest))
        };
        fm.entries.push((key, value));
    }
    None
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn scalars_lists_and_blocks() {
        let fm = parse(b"---\r\ntype: \"entrypoint\"\r\nchildren: [a.md, 'b.md', ]\nscope: product\ncode:\n  - src/a.rs\n- src/b.rs\ntypography:\n  body: Inter\n# comment\nempty:\nupdated: 2026-01-15\n---\nbody: no\n").unwrap();
        assert_eq!(fm.scalar("type"), Some("entrypoint"));
        assert_eq!(
            fm.get("children"),
            Some(&Value::Inline(vec!["a.md".into(), "b.md".into()]))
        );
        assert_eq!(fm.list("code"), ["src/a.rs", "src/b.rs"]);
        assert_eq!(fm.get("typography"), Some(&Value::Block(Vec::new())));
        assert_eq!(fm.list("empty"), Vec::<String>::new());
        assert_eq!(fm.list("scope"), ["product"]);
        assert_eq!(fm.scalar("body"), None);
        assert_eq!(fm.scalar("updated"), Some("2026-01-15"));
    }

    #[test]
    fn no_or_unclosed_frontmatter_is_none() {
        assert!(parse(b"# title\n").is_none());
        assert!(parse(b"---\ntype: x\n").is_none());
        assert!(parse(b"").is_none());
        assert!(parse(b"---\n---\n").is_some());
    }

    #[test]
    fn inline_lists_split_outside_quotes() {
        let fm = parse(b"---\nchildren: [\"a,b.md\", c.md, 'd,e.md']\n---\n").unwrap();
        assert_eq!(fm.list("children"), ["a,b.md", "c.md", "d,e.md"]);
    }

    #[test]
    fn scalars_drop_trailing_comments() {
        let fm =
            parse(b"---\nupdated: 2026-01-15 # bumped\nq: \"a # b\" # c\nh: a#b\n---\n").unwrap();
        assert_eq!(fm.scalar("updated"), Some("2026-01-15"));
        assert_eq!(fm.scalar("q"), Some("a # b"));
        assert_eq!(fm.scalar("h"), Some("a#b"));
        let fm = parse(b"---\nchildren: # kids\n- a.md\nupdated:  # c\n---\n").unwrap();
        assert_eq!(fm.list("children"), vec!["a.md"]);
        assert_eq!(fm.scalar("updated"), None);
    }

    #[test]
    fn paths_splits_a_comma_scalar() {
        let fm = parse(b"---\ncode: a/, b,\nlist: [c, d]\nempty:\n---\n").unwrap();
        assert_eq!(fm.paths("code"), ["a/", "b"]);
        assert_eq!(fm.paths("list"), ["c", "d"]);
        assert_eq!(fm.paths("empty"), Vec::<String>::new());
        assert_eq!(fm.paths("none"), Vec::<String>::new());
    }

    #[test]
    fn paths_reads_every_quoting_form() {
        for line in [
            r#"code: "a/**", "b,c""#,
            r#"code: 'a/**', 'b,c' # why"#,
            r#"code: "a/**",'b,c'"#,
            r#"code: ["a/**", 'b,c']"#,
            "code:\n  - \"a/**\"\n  - 'b,c'",
            "code:\n  - \"a/**\", 'b,c'",
        ] {
            let fm = parse(format!("---\n{line}\n---\n").as_bytes()).unwrap();
            assert_eq!(fm.paths("code"), ["a/**", "b,c"], "{line}");
        }
        for line in [
            r#"code: a/**, "b""#,
            r#"code: "a/**", b"#,
            r#"code: "a/**, b""#,
            r#"code: 'a/**, b'"#,
            "code:\n  - a/**\n  - 'b'",
        ] {
            let fm = parse(format!("---\n{line}\n---\n").as_bytes()).unwrap();
            assert_eq!(fm.paths("code"), ["a/**", "b"], "{line}");
        }
    }

    #[test]
    fn a_quoted_scalar_with_an_escaped_quote_loses_its_outer_quotes() {
        let fm = parse(b"---\nt: \"Say \\\"hi\\\", then go\"\n---\n").unwrap();
        assert_eq!(fm.scalar("t"), Some("Say \\\"hi\\\", then go"));
    }
}
