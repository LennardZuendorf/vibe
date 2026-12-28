//! The check rows that ship as `checks.md` beside each skill.

/// Who answers a check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    Code,
    Model,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub id: String,
    pub text: String,
    pub when: String,
    pub by: By,
}

/// The skills that carry a `checks.md`, with the ID prefix of their rows.
const FILES: &[(&str, &str)] = &[
    ("strategy", "strategy."),
    ("quick", "quick."),
    ("task", "task."),
    ("config", "config."),
    ("flow", "flow."),
    ("vibe", "vibe."),
];

/// Every row of every embedded check file.
pub fn all() -> Result<Vec<Check>, String> {
    let mut checks = Vec::new();
    for (skill, _) in FILES {
        checks.extend(load(skill)?);
    }
    Ok(checks)
}

fn load(skill: &str) -> Result<Vec<Check>, String> {
    let path = format!("{skill}/checks.md");
    let bytes = crate::payload::skill_asset(&path)
        .ok_or_else(|| format!("embedded skill file {path} is missing"))?;
    let text = std::str::from_utf8(bytes).map_err(|e| format!("{path}: {e}"))?;
    parse(text).map_err(|e| format!("{path}: {e}"))
}

fn parse(text: &str) -> Result<Vec<Check>, String> {
    let mut rows = text.lines().filter(|line| line.starts_with('|'));
    if rows.next() != Some("| ID | Check | Applies when | By |") {
        return Err("no `| ID | Check | Applies when | By |` table".to_string());
    }
    if !rows.next().is_some_and(|line| line.starts_with("|---")) {
        return Err("no `|---` line under the table header".to_string());
    }
    rows.map(row).collect()
}

fn row(line: &str) -> Result<Check, String> {
    let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
    let [id, text, when, by] = cells[..] else {
        return Err(format!("a row needs four cells: {line}"));
    };
    let by = match by {
        "code" => By::Code,
        "model" => By::Model,
        other => return Err(format!("{id}: `By` is `code` or `model`, not `{other}`")),
    };
    Ok(Check {
        id: id.trim_matches('`').to_string(),
        text: text.to_string(),
        when: when.to_string(),
        by,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_embedded_check_file_parses_and_ids_are_unique() {
        let checks = all().unwrap();
        assert_eq!(checks.len(), 18);
        assert_eq!(checks.iter().filter(|c| c.by == By::Code).count(), 11);
        assert_eq!(checks.iter().filter(|c| c.by == By::Model).count(), 7);
        let ids: BTreeSet<&str> = checks.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids.len(), checks.len());
        for (skill, prefix) in FILES {
            let rows = load(skill).unwrap();
            assert!(!rows.is_empty(), "{skill}");
            for row in rows {
                assert!(row.id.starts_with(prefix), "{skill}: {}", row.id);
            }
        }
    }

    #[test]
    fn a_row_with_an_unknown_answerer_is_an_error() {
        let text = "| ID | Check | Applies when | By |\n|---|---|---|---|\n| `vibe.x` | X | always | person |\n";
        let error = parse(text).unwrap_err();
        assert!(error.contains("person"), "{error}");
    }

    #[test]
    fn a_table_without_a_separator_line_is_an_error() {
        let text = "| ID | Check | Applies when | By |\n| `vibe.x` | X | always | code |\n| `vibe.y` | Y | always | code |\n";
        let error = parse(text).unwrap_err();
        assert!(error.contains("|---"), "{error}");
    }
}
