//! Which `code:` / `applies:` entry covers a path, and how specifically.

use std::cmp::Reverse;

use crate::glob::glob_match;

/// How specifically an entry covers a path. The smaller rank sorts first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Rank {
    /// The entry starts with `**`.
    pub any_depth: bool,
    /// Anything but the path itself: a folder prefix or a glob.
    pub prefix: bool,
    /// Leading segments without `*` or `?`.
    pub depth: Reverse<usize>,
}

fn bare(mut s: &str) -> &str {
    loop {
        let next = s.strip_prefix("./").unwrap_or(s);
        let next = next.trim_matches('/');
        if next == s {
            return if s == "." { "" } else { s };
        }
        s = next;
    }
}

/// `entry` is a file or folder prefix, or, with `*` or `?`, a
/// [`glob_match`] glob over the whole path; `x/**` also covers the folder `x`.
/// An empty entry covers nothing.
pub fn covers(entry: &str, path: &str) -> Option<Rank> {
    let (entry, path) = (bare(entry), bare(path));
    if entry.is_empty() {
        return None;
    }
    let glob = entry.contains(['*', '?']);
    let hit = if glob {
        glob_match(entry, path)
            || entry
                .strip_suffix("/**")
                .is_some_and(|folder| glob_match(folder, path))
    } else {
        path.strip_prefix(entry)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    hit.then(|| Rank {
        any_depth: entry.starts_with("**"),
        prefix: glob || path != entry,
        depth: Reverse(
            entry
                .split('/')
                .take_while(|segment| !segment.contains(['*', '?']))
                .count(),
        ),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::covers;

    #[test]
    fn a_plain_entry_is_a_file_or_a_folder_prefix() {
        assert!(covers("src/billing", "src/billing/a/b.rs").unwrap().prefix);
        assert_eq!(covers("src/bill", "src/billing/x.rs"), None);
        assert!(!covers("src/a.rs", "src/a.rs").unwrap().prefix);
    }

    #[test]
    fn a_glob_covers_the_whole_path() {
        assert_eq!(covers("src/*.rs", "src/a/b.rs"), None);
        assert!(covers("**/*.rs", "src/a/b.rs").unwrap().any_depth);
        assert!(!covers("src/*.rs", "src/a.rs").unwrap().any_depth);
    }

    #[test]
    fn a_folder_glob_covers_its_folder() {
        assert!(covers("src/billing/**", "src/billing").unwrap().prefix);
        assert_eq!(
            covers("src/billing/**", "src/billing/"),
            covers("src/billing/**", "src/billing")
        );
        assert!(covers("**/billing/**", "src/billing").unwrap().any_depth);
        assert!(covers("src/*/**", "src/billing").is_some());
        assert_eq!(covers("src/billing/**", "src/bill"), None);
        assert_eq!(covers("src/billing/*", "src/billing"), None);
        assert_eq!(covers("src/billing/**/*.rs", "src/billing"), None);
    }

    #[test]
    fn exact_then_longer_prefix_then_any_depth() {
        let path = "src/billing/a.rs";
        let ranks: Vec<_> = [path, "src/billing", "src", "**/*.rs"]
            .iter()
            .map(|entry| covers(entry, path).unwrap())
            .collect();
        assert!(ranks.windows(2).all(|w| w[0] < w[1]), "{ranks:?}");
        assert!(covers("src/billing/*.rs", path) < covers("src/*/a.rs", path));
    }

    #[test]
    fn leading_and_trailing_separators_change_nothing() {
        let plain = covers("src/billing", "src/billing/a.rs");
        assert!(plain.is_some());
        for (entry, path) in [
            ("./src/billing/", "src/billing/a.rs"),
            ("/src/billing", "./src/billing/a.rs"),
            ("src/billing", "/src/billing/a.rs/"),
        ] {
            assert_eq!(covers(entry, path), plain, "{entry} {path}");
        }
        for empty in ["", ".", "./", "/"] {
            assert_eq!(covers(empty, "src/a.rs"), None, "{empty:?}");
        }
    }

    #[test]
    fn a_hostile_glob_finishes_quickly() {
        let start = std::time::Instant::now();
        assert_eq!(covers("**/**/**/**/x", &"a/".repeat(200)), None);
        assert!(start.elapsed().as_secs() < 2);
    }
}
