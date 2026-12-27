//! Why arguments failed their tool schema, in words a caller can act on. Field
//! order comes from the `x-order` list that `input()` puts on each object.
use super::schema::validate;
use serde_json::{Map, Value};

pub(super) struct Problem {
    pub field: String,
    pub problem: &'static str,
    pub message: String,
}
impl Problem {
    fn new(field: &str, problem: &'static str, message: String) -> Self {
        Self {
            field: clip(field),
            problem,
            message,
        }
    }
}

/// The first reason `value` does not match `schema`. Call it only after `validate` said no.
pub(super) fn explain(schema: &Value, value: &Value) -> Option<Problem> {
    let object = value.as_object()?;
    let ops = schema["properties"]["op"]["enum"].as_array();
    let found = match (ops, schema["oneOf"].as_array()) {
        (Some(ops), Some(branches)) => {
            let legacy = || {
                branches.iter().find(|b| {
                    b["properties"].get("op").is_none()
                        && names(&b["required"]).all(|k| object.contains_key(k))
                        && object.keys().all(|k| b["properties"].get(k).is_some())
                })
            };
            match object.get("op") {
                Some(op) => match branches
                    .iter()
                    .find(|b| b["properties"]["op"]["const"] == *op)
                {
                    Some(branch) => in_object(branch, object, "", op.as_str()),
                    None => Some(Problem::new(
                        "op",
                        if op.is_string() {
                            "wrong_value"
                        } else {
                            "wrong_type"
                        },
                        format!(
                            "`op` must be one of {}. You sent {}.",
                            list(ops.iter().filter_map(Value::as_str)),
                            sent(op, !op.is_string())
                        ),
                    )),
                },
                None => match legacy() {
                    Some(branch) => in_object(branch, object, "", None),
                    None => Some(Problem::new(
                        "op",
                        "missing",
                        format!(
                            "Missing field `op`. It must be one of {}.",
                            list(ops.iter().filter_map(Value::as_str))
                        ),
                    )),
                },
            }
        }
        _ => in_object(schema, object, "", None).or_else(|| in_variants(schema, object)),
    };
    found.or_else(|| exclusive(schema, value))
}

/// An `anyOf` of whole argument shapes: explain the one the call is closest to.
fn in_variants(schema: &Value, object: &Map<String, Value>) -> Option<Problem> {
    let shared = |v: &&Value| {
        names(&v["required"])
            .filter(|k| object.contains_key(*k))
            .count()
    };
    let variant = schema["anyOf"]
        .as_array()?
        .iter()
        .rev()
        .max_by_key(shared)?;
    in_object(variant, object, "", None)
}

fn exclusive(schema: &Value, value: &Value) -> Option<Problem> {
    let not = schema.get("not").filter(|not| validate(not, value))?;
    let fields: Vec<&str> = names(&not["required"]).collect();
    Some(Problem::new(
        fields.first()?,
        "conflict",
        format!("Pass `{}`, not both.", fields.join("` or `")),
    ))
}

/// Unknown field, then missing field, then wrong type or value.
fn in_object(
    schema: &Value,
    object: &Map<String, Value>,
    prefix: &str,
    op: Option<&str>,
) -> Option<Problem> {
    let order = order(schema);
    let for_op = op.map(|op| format!(" for op `{op}`")).unwrap_or_default();
    if schema["additionalProperties"] == false
        && let Some(key) = object
            .keys()
            .find(|k| schema["properties"].get(k).is_none())
    {
        let field = format!("{prefix}{key}");
        let allowed = if order.is_empty() {
            "This tool takes no fields.".to_owned()
        } else {
            format!("Allowed: {}.", list(order.iter().copied()))
        };
        let message = format!("Unknown field `{}`{for_op}. {allowed}", clip(&field));
        return Some(Problem::new(&field, "unknown", message));
    }
    let required: Vec<&str> = order
        .iter()
        .copied()
        .filter(|k| names(&schema["required"]).any(|r| r == *k))
        .collect();
    if let Some(key) = required.iter().find(|k| !object.contains_key(**k)) {
        let field = format!("{prefix}{key}");
        let message = format!(
            "Missing field `{field}`{for_op}. Required: {}.",
            list(required.iter().copied())
        );
        return Some(Problem::new(&field, "missing", message));
    }
    order.iter().find_map(|key| {
        let value = object.get(*key)?;
        in_value(
            &schema["properties"][*key],
            value,
            &format!("{prefix}{key}"),
        )
    })
}

fn in_value(schema: &Value, value: &Value, field: &str) -> Option<Problem> {
    if validate(schema, value) {
        return None;
    }
    let right_type = has_type(schema, value);
    if let Some(object) = value.as_object()
        && let Some(found) = in_object_variants(schema, object, field)
    {
        return Some(found);
    }
    if right_type {
        if let Some(object) = value.as_object()
            && let Some(found) = in_object(schema, object, &format!("{field}."), None)
        {
            return Some(found);
        }
        if let Some(items) = value.as_array()
            && let Some(found) = items
                .iter()
                .enumerate()
                .find_map(|(i, v)| in_value(&schema["items"], v, &format!("{field}[{i}]")))
        {
            return Some(found);
        }
    }
    Some(Problem::new(
        field,
        if right_type {
            "wrong_value"
        } else {
            "wrong_type"
        },
        format!(
            "`{}` must be {}. You sent {}.",
            clip(field),
            expected(schema),
            sent(value, !right_type)
        ),
    ))
}

/// An object where an `anyOf` allows one: explain it against the variant that
/// shares a key with it, else name the key that no variant takes.
fn in_object_variants(schema: &Value, object: &Map<String, Value>, field: &str) -> Option<Problem> {
    let variants = object_variants(schema);
    let prefix = format!("{field}.");
    if let Some(variant) = variants
        .iter()
        .find(|v| object.keys().any(|k| v["properties"].get(k).is_some()))
    {
        return in_object(variant, object, &prefix, None);
    }
    let allowed: Vec<&str> = variants.iter().flat_map(|v| order(v)).collect();
    let key = object.keys().next().filter(|_| !allowed.is_empty())?;
    let unknown = format!("{prefix}{key}");
    let message = format!(
        "Unknown field `{}`. Allowed: {}.",
        clip(&unknown),
        list(allowed.into_iter())
    );
    Some(Problem::new(&unknown, "unknown", message))
}

fn object_variants(schema: &Value) -> Vec<&Value> {
    schema["anyOf"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|v| v["type"] == "object")
        .collect()
}

fn has_type(schema: &Value, value: &Value) -> bool {
    if let Some(variants) = schema["anyOf"].as_array() {
        return variants.iter().any(|v| has_type(v, value));
    }
    if let Some(c) = schema.get("const") {
        return kind(c) == kind(value);
    }
    if let Some(xs) = schema["enum"].as_array() {
        return xs.iter().any(|x| kind(x) == kind(value));
    }
    match schema["type"].as_str() {
        Some("integer") => value.is_i64() || value.is_u64(),
        Some(expected) => expected == kind(value),
        None => true,
    }
}

fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn expected(schema: &Value) -> String {
    if let Some(variants) = schema["anyOf"].as_array() {
        let keys: Vec<String> = object_variants(schema)
            .iter()
            .flat_map(|v| order(v))
            .map(|k| format!("`{k}`"))
            .collect();
        let mut all: Vec<String> = variants
            .iter()
            .filter(|v| v["type"] != "object")
            .map(expected)
            .collect();
        if !keys.is_empty() {
            all.push(format!("an object with {}", keys.join(" or ")));
        }
        return all.join(" or ");
    }
    if let Some(c) = schema.get("const") {
        return c.to_string();
    }
    if let Some(xs) = schema["enum"].as_array() {
        return format!("one of {}", list(xs.iter().filter_map(Value::as_str)));
    }
    let at_least = |key: &str| schema[key].as_u64().is_some_and(|n| n > 0);
    match schema["type"].as_str() {
        Some("string") if at_least("minLength") => "a non-empty string",
        Some("string") => "a string",
        Some("boolean") => "true or false",
        Some("array") if at_least("minItems") => "a non-empty array",
        Some("array") => "an array",
        Some("object") => "an object",
        Some("integer") => {
            return match (schema["minimum"].as_i64(), schema["maximum"].as_i64()) {
                (Some(low), Some(high)) => format!("a whole number from {low} to {high}"),
                (Some(low), None) => format!("a whole number, {low} or higher"),
                _ => "a whole number".to_owned(),
            };
        }
        _ => "null",
    }
    .to_owned()
}

/// What the caller sent, cut to 60 characters; `typed` names its JSON type.
pub(super) fn sent(value: &Value, typed: bool) -> String {
    let shown = match value {
        Value::Array(_) if typed => return "an array".to_owned(),
        Value::Object(_) if typed => return "an object".to_owned(),
        Value::String(s) => Value::String(clip(s)).to_string(),
        other => clip(&other.to_string()),
    };
    match value {
        Value::String(_) if typed => format!("the string {shown}"),
        Value::Number(_) if typed => format!("the number {shown}"),
        Value::Bool(_) if typed => format!("the boolean {shown}"),
        _ => shown,
    }
}

pub(super) fn clip(text: &str) -> String {
    match text.char_indices().nth(60) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

fn names(array: &Value) -> impl Iterator<Item = &str> {
    array
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}

/// `x-order`, or for an `anyOf` shape without one: required, then the rest.
fn order(schema: &Value) -> Vec<&str> {
    let mut order: Vec<&str> = names(&schema["x-order"]).collect();
    if order.is_empty() {
        order = names(&schema["required"]).collect();
        for key in schema["properties"]
            .as_object()
            .into_iter()
            .flat_map(Map::keys)
        {
            if !order.contains(&key.as_str()) {
                order.push(key);
            }
        }
    }
    order
}

fn list<'a>(items: impl Iterator<Item = &'a str>) -> String {
    items.collect::<Vec<_>>().join(", ")
}
