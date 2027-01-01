//! A JSON Schema subset validator for `contracts/`, included by the tests that need it.
//!
//! Supported keywords: `$schema`, `$comment`, `title`, `description`, `x-vibe-compat`,
//! `$defs`, `$ref` (local `#/$defs/<name>` only), `type`, `const`, `enum`, `required`,
//! `properties`, `additionalProperties` (absent or true only), `items`, `minItems`, `maxItems`,
//! `minLength`, `minimum`, `pattern`. Any other keyword is an error of the schema: it must not
//! rely on something this validator would silently ignore. The workspace takes no regex crate,
//! so `pattern` knows the patterns the schemas use and refuses every other one.
#![allow(dead_code)]

use serde_json::Value;

const KEYWORDS: [&str; 19] = [
    "$schema",
    "$comment",
    "title",
    "description",
    "x-vibe-compat",
    "$defs",
    "$ref",
    "type",
    "const",
    "enum",
    "required",
    "properties",
    "additionalProperties",
    "items",
    "minItems",
    "maxItems",
    "minLength",
    "minimum",
    "pattern",
];

fn def<'a>(root: &'a Value, reference: &str) -> Option<&'a Value> {
    root.get("$defs")?.get(reference.strip_prefix("#/$defs/")?)
}

/// What is wrong with the schema itself; empty when it is usable.
pub fn check_schema(schema: &Value) -> Vec<String> {
    let mut errors = Vec::new();
    check_at(schema, "#", schema, &mut errors);
    errors
}

fn check_at(schema: &Value, at: &str, root: &Value, errors: &mut Vec<String>) {
    let Some(map) = schema.as_object() else {
        errors.push(format!("{at}: a schema must be an object"));
        return;
    };
    for key in map.keys().filter(|key| !KEYWORDS.contains(&key.as_str())) {
        errors.push(format!("{at}: unsupported keyword \"{key}\""));
    }
    if map.get("additionalProperties").is_some_and(|v| *v != true) {
        errors.push(format!(
            "{at}: additionalProperties must be absent or true (readers ignore unknown fields)"
        ));
    }
    if let Some(pattern) = map.get("pattern") {
        if pattern.as_str().and_then(|p| matches(p, "")).is_none() {
            errors.push(format!("{at}: unsupported pattern {pattern}"));
        }
    }
    if let Some(reference) = map.get("$ref") {
        let reference = reference.as_str().unwrap_or_default();
        if !reference.starts_with("#/$defs/") {
            errors.push(format!("{at}: $ref must be \"#/$defs/<name>\""));
        } else if def(root, reference).is_none() {
            errors.push(format!("{at}: unresolved $ref {reference}"));
        }
        let extra: Vec<&str> = map
            .keys()
            .map(String::as_str)
            .filter(|key| !["$ref", "$comment", "title", "description"].contains(key))
            .collect();
        if !extra.is_empty() {
            errors.push(format!(
                "{at}: keywords beside $ref are ignored: {}",
                extra.join(", ")
            ));
        }
    }
    for group in ["$defs", "properties"] {
        for (name, sub) in map
            .get(group)
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            check_at(sub, &format!("{at}/{group}/{name}"), root, errors);
        }
    }
    if let Some(items) = map.get("items") {
        check_at(items, &format!("{at}/items"), root, errors);
    }
}

fn type_of(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(n) if n.is_f64() => "number",
        Value::Number(_) => "integer",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// How `value` breaks `schema`; `root` resolves `$ref`. Empty when it conforms.
pub fn validate(root: &Value, schema: &Value, value: &Value) -> Vec<String> {
    let mut errors = Vec::new();
    validate_at(root, schema, value, "$", &mut errors);
    errors
}

fn validate_at(root: &Value, schema: &Value, value: &Value, at: &str, errors: &mut Vec<String>) {
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        match def(root, reference) {
            Some(target) => validate_at(root, target, value, at, errors),
            None => errors.push(format!("{at}: unresolved $ref {reference}")),
        }
        return;
    }
    if let Some(want) = schema.get("type") {
        let types: Vec<&str> = match want {
            Value::Array(list) => list.iter().filter_map(Value::as_str).collect(),
            one => one.as_str().into_iter().collect(),
        };
        let got = type_of(value);
        if !types
            .iter()
            .any(|t| *t == got || (*t == "number" && got == "integer"))
        {
            errors.push(format!("{at}: expected {}, got {got}", types.join("|")));
            return;
        }
    }
    if let Some(want) = schema.get("const").filter(|want| *want != value) {
        errors.push(format!("{at}: expected const {want}"));
    }
    if let Some(list) = schema.get("enum").and_then(Value::as_array)
        && !list.contains(value)
    {
        errors.push(format!("{at}: {value} is not one of {}", schema["enum"]));
    }
    let limit = |key: &str| schema.get(key).and_then(Value::as_u64);
    if let Some(text) = value.as_str() {
        if let Some(min) = limit("minLength").filter(|min| (text.chars().count() as u64) < *min) {
            errors.push(format!("{at}: shorter than {min}"));
        }
        if let Some(pattern) = schema.get("pattern").and_then(Value::as_str)
            && matches(pattern, text) != Some(true)
        {
            errors.push(format!("{at}: does not match {pattern}"));
        }
    }
    if let (Some(got), Some(min)) = (
        value.as_f64(),
        schema.get("minimum").and_then(Value::as_f64),
    ) && got < min
    {
        errors.push(format!("{at}: below minimum {min}"));
    }
    if let Some(list) = value.as_array() {
        if let Some(min) = limit("minItems").filter(|min| (list.len() as u64) < *min) {
            errors.push(format!("{at}: fewer than {min} items"));
        }
        if let Some(max) = limit("maxItems").filter(|max| (list.len() as u64) > *max) {
            errors.push(format!("{at}: more than {max} items"));
        }
        if let Some(items) = schema.get("items") {
            for (i, item) in list.iter().enumerate() {
                validate_at(root, items, item, &format!("{at}[{i}]"), errors);
            }
        }
    }
    if let Some(map) = value.as_object() {
        let required = schema.get("required").and_then(Value::as_array);
        for key in required.into_iter().flatten().filter_map(Value::as_str) {
            if !map.contains_key(key) {
                errors.push(format!("{at}: missing required \"{key}\""));
            }
        }
        let properties = schema.get("properties").and_then(Value::as_object);
        for (key, sub) in properties.into_iter().flatten() {
            if let Some(value) = map.get(key) {
                validate_at(root, sub, value, &format!("{at}.{key}"), errors);
            }
        }
    }
}

/// Whether `text` matches `pattern`; `None` for a pattern the schemas do not use.
fn matches(pattern: &str, text: &str) -> Option<bool> {
    let hex = |s: &str| s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    Some(match pattern {
        r"^(/|[A-Za-z]:[\\/]|\\\\)" => {
            let b = text.as_bytes();
            text.starts_with('/')
                || text.starts_with(r"\\")
                || (b.len() > 2
                    && b[0].is_ascii_alphabetic()
                    && b[1] == b':'
                    && matches!(b[2], b'\\' | b'/'))
        }
        "^(SF[0-9]+|I[0-9]+)$" => text
            .strip_prefix("SF")
            .or_else(|| text.strip_prefix('I'))
            .is_some_and(digits),
        "^[0-9a-f]{16}$" => text.len() == 16 && hex(text),
        "^([0-9a-f]{16})?$" => text.is_empty() || (text.len() == 16 && hex(text)),
        "^[0-9]{4}-[0-9]{2}-[0-9]{2}$" => {
            let parts: Vec<&str> = text.split('-').collect();
            parts.iter().map(|p| p.len()).eq([4, 2, 2]) && parts.iter().all(|p| digits(p))
        }
        "^[A-Za-z0-9._-]+$" => {
            !text.is_empty()
                && text
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        }
        "^[a-z0-9]([a-z0-9-]*[a-z0-9])?$" => {
            !text.is_empty()
                && !text.starts_with('-')
                && !text.ends_with('-')
                && text
                    .bytes()
                    .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
        }
        "^git-object:[0-9a-f]{40,64}$" => text
            .strip_prefix("git-object:")
            .is_some_and(|id| (40..=64).contains(&id.len()) && hex(id)),
        "^spec-fix-([a-f0-9]{40}|[a-f0-9]{64})$" => text
            .strip_prefix("spec-fix-")
            .is_some_and(|id| matches!(id.len(), 40 | 64) && hex(id)),
        "^spec-[a-f0-9]{32}$" => text
            .strip_prefix("spec-")
            .is_some_and(|id| id.len() == 32 && hex(id)),
        "^rev-[0-9a-f]{12}-[0-9]+$" => text
            .strip_prefix("rev-")
            .and_then(|rest| rest.split_once('-'))
            .is_some_and(|(id, n)| id.len() == 12 && hex(id) && digits(n)),
        _ => return None,
    })
}
