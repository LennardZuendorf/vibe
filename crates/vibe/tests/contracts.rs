// vibe-spec: literal-file
//! The files under `contracts/`: every schema is usable and states the compatibility rule,
//! every golden under `fixtures/<schema>/<def>/` validates (`valid/`) or fails (`invalid/`),
//! and the parts readers depend on are pinned here. Each planted defect fails by its message.
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "../../../contracts/schema.rs"]
mod schema;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use schema::{check_schema, validate};
use serde_json::{Value, json};

const COMPAT: &str = "additive-within-major; readers-ignore-unknown-fields";

/// Required fields per def. They are part of the v1 contract: dropping one breaks readers.
/// `*` marks a def with goldens: `v` is const 1 (but for `mcp`, the user's own mcp.json).
const REQUIRED: [(&str, &[(&str, &str)]); 4] = [
    (
        "spec-json",
        &[
            ("*root", "root source v"),
            ("*lessons-for", "lessons tags v"),
            ("*for", "notes paths unowned v"),
            ("for-note", "matched path title"),
            ("*memory-for", "lessons v"),
            ("memory-lesson", "file id level title"),
            ("*memory-learn", "file id v"),
            ("*tidy", "dead duplicates folders root superseded tiny v"),
            ("tidy-folder", "files folder"),
            ("tidy-duplicate", "files what"),
            ("tidy-dead", "entry key note"),
            ("diagnostic", "code message"),
            ("lesson", "rule tags title"),
            ("*plan", "feature rows v"),
            ("plan-row", "id status"),
            ("*feature", "docs feature layer v"),
            ("*trace", "cited history orphans uncited units v"),
            ("orphan", "source unit"),
            ("*check-drift", "errors findings pre_merge root v warnings"),
            ("drift-feature", "name status"),
            ("drift-finding", "message severity"),
            ("*promote", "artifacts deleted dry_run feature v"),
            ("promote-change", "applied name op"),
            ("promote-item", "target what"),
            ("*openspec", "dir direction v written"),
            ("*setup", "skipped v written"),
            ("*init", "created root skipped v"),
            (
                "*migrate",
                "created dry_run from markers moves rewrites to v",
            ),
            ("migrate-move", "from to"),
            ("migrate-rewrite", "file line new old"),
            ("doc", "kind path"),
            (
                "*validate",
                "checks errors examined findings layout root strict v warnings",
            ),
            ("check-level", "id level"),
            ("finding", "check message severity"),
        ],
    ),
    (
        "spec-validate-pre-merge",
        &[("*pre-merge", "diagnostics drift outcome profile v validate")],
    ),
    (
        "vibe-store",
        &[
            ("*store", "v"),
            ("*mcp", "mcpServers"),
            ("*state", "owned store_hash targets v"),
            ("*sync", "changes dry_run failed notes v"),
        ],
    ),
    (
        "review",
        &[
            ("*review", "candidate findings host run_id stages v verdict"),
            ("review-candidate", "base digest"),
            ("review-stage", "id outcome"),
            (
                "review-finding",
                "category evidence id severity stage summary verdict",
            ),
            ("review-evidence", "file line"),
            ("review-part", "did worktree"),
            ("review-diagram", "worktree"),
            ("review-message", "from text to"),
        ],
    ),
];

/// Enums whose members, and for the discovery order their sequence, are the contract.
const ENUMS: [(&str, &str, &str); 4] = [
    (
        "spec-json",
        "/$defs/root/properties/source/enum",
        "flag env config docs-spec dot-spec",
    ),
    (
        "spec-validate-pre-merge",
        "/$defs/pre-merge/properties/outcome/enum",
        "passed failed incomplete",
    ),
    (
        "review",
        "/$defs/review-finding/properties/severity/enum",
        "must_fix should_fix could_fix",
    ),
    (
        "review",
        "/$defs/review/properties/verdict/enum",
        "passed gaps_found human_needed",
    ),
];

const EXIT_CODES: [(&str, &str); 4] = [
    ("cli", "0 1 2"),
    ("vibe-spec-query", "3"),
    ("hook", "0 2"),
    ("review", "0 1 2 3"),
];

/// Path below `contracts/` to parsed content.
type Files = BTreeMap<String, Value>;

fn load() -> Files {
    fn walk(root: &Path, dir: &Path, files: &mut Files) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, files);
            } else if path.extension().is_some_and(|e| e == "json") {
                let name = path.strip_prefix(root).unwrap().to_str().unwrap();
                let value = serde_json::from_slice(&fs::read(&path).unwrap())
                    .unwrap_or_else(|e| panic!("{name}: {e}"));
                files.insert(name.replace('\\', "/"), value);
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../contracts");
    let mut files = Files::new();
    walk(&root, &root, &mut files);
    files
}

fn words(list: Option<&Value>, sort: bool) -> String {
    let mut words: Vec<&str> = list
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    if sort {
        words.sort_unstable();
    }
    words.join(" ")
}

fn check(files: &Files) -> Vec<String> {
    let mut errors = Vec::new();
    for (name, schema) in files
        .iter()
        .filter(|(name, _)| name.ends_with(".schema.json"))
    {
        errors.extend(
            check_schema(schema)
                .into_iter()
                .map(|e| format!("{name}: {e}")),
        );
        if schema["x-vibe-compat"] != COMPAT {
            errors.push(format!("{name}: x-vibe-compat must be {COMPAT:?}"));
        }
    }
    for (name, defs) in REQUIRED {
        let Some(root) = files.get(&format!("{name}.schema.json")) else {
            errors.push(format!("{name}.schema.json missing"));
            continue;
        };
        for (def, want) in defs {
            let (def, goldens) = def.strip_prefix('*').map_or((*def, false), |d| (d, true));
            let Some(schema) = root.pointer(&format!("/$defs/{def}")) else {
                errors.push(format!("{name}: $defs.{def} missing"));
                continue;
            };
            let got = words(schema.get("required"), true);
            if got != *want {
                errors.push(format!(
                    "{name}: {def} requires {got}, the contract pins {want}"
                ));
            }
            if goldens {
                if def != "mcp" && schema.pointer("/properties/v/const") != Some(&json!(1)) {
                    errors.push(format!("{name}: {def} must have \"v\" with const 1"));
                }
                check_goldens(files, name, def, root, schema, &mut errors);
            }
        }
    }
    for (name, at, want) in ENUMS {
        let got = words(
            files
                .get(&format!("{name}.schema.json"))
                .and_then(|s| s.pointer(at)),
            false,
        );
        if got != want {
            errors.push(format!("{name}: {at} is {got}, the contract pins {want}"));
        }
    }
    match (
        files.get("exit-codes.schema.json"),
        files.get("exit-codes.json"),
    ) {
        (Some(schema), Some(codes)) => {
            errors.extend(validate(schema, schema, codes));
            for (context, want) in EXIT_CODES {
                let mut got: Vec<&str> = codes["contexts"][context]
                    .as_object()
                    .into_iter()
                    .flat_map(|map| map.keys().map(String::as_str))
                    .collect();
                got.sort_unstable();
                if got.join(" ") != want {
                    errors.push(format!(
                        "exit-codes.json: {context} has {got:?}, want {want}"
                    ));
                }
            }
        }
        _ => errors.push("exit-codes.json or exit-codes.schema.json missing".to_string()),
    }
    errors
}

fn check_goldens(
    files: &Files,
    name: &str,
    def: &str,
    root: &Value,
    schema: &Value,
    errors: &mut Vec<String>,
) {
    for kind in ["valid", "invalid"] {
        let base = format!("fixtures/{name}/{def}/{kind}/");
        let goldens: Vec<_> = files
            .iter()
            .filter(|(path, _)| path.starts_with(&base))
            .collect();
        if goldens.len() < 2 {
            errors.push(format!(
                "{base}: {} golden(s), want at least 2",
                goldens.len()
            ));
        }
        for (path, value) in goldens {
            let found = validate(root, schema, value);
            if kind == "valid" && !found.is_empty() {
                errors.push(format!("{path}: {}", found.join("; ")));
            }
            if kind == "invalid" && found.is_empty() {
                errors.push(format!("{path}: validates, but must fail"));
            }
        }
    }
    let path = format!("fixtures/{name}/{def}/valid/unknown-field.json");
    let known = &schema["properties"];
    let unknown = files
        .get(&path)
        .and_then(Value::as_object)
        .is_some_and(|map| map.keys().any(|key| known.get(key).is_none()));
    if !unknown {
        errors.push(format!("{path}: holds no field outside the schema"));
    }
}

#[test]
fn the_repair_proposal_fixture_uses_the_additive_shape() {
    let files = load();
    let schema = &files["spec-repair-proposal.schema.json"];
    let mut proposal = files["fixtures/spec-repair-proposal/paragraph-reflow.json"].clone();
    assert!(validate(schema, schema, &proposal).is_empty());
    proposal["proposal"]["future"] = json!(true);
    assert!(validate(schema, schema, &proposal).is_empty());
    let mut bad = proposal.clone();
    bad["proposal"]["review"] = json!("spec-abc");
    assert!(!validate(schema, schema, &bad).is_empty());
    proposal["proposal"]["findings"] = json!(vec![json!({}); 9]);
    assert!(!validate(schema, schema, &proposal).is_empty());
}

#[test]
fn the_contracts_hold() {
    let files = load();
    assert_eq!(check(&files), Vec::<String>::new());
    let schemas = files
        .keys()
        .filter(|name| name.ends_with(".schema.json"))
        .count();
    let goldens = files
        .keys()
        .filter(|name| name.starts_with("fixtures/"))
        .count();
    assert!(
        schemas >= 4 && goldens >= 80,
        "examined {schemas} schemas, {goldens} goldens"
    );
}

#[test]
fn every_planted_defect_is_named() {
    const SPEC: &str = "spec-json.schema.json";
    const STORE: &str = "vibe-store.schema.json";
    const REVIEW: &str = "review.schema.json";
    type Plant = fn(&mut Files);
    fn at<'a>(files: &'a mut Files, file: &str, pointer: &str) -> &'a mut Value {
        files.get_mut(file).unwrap().pointer_mut(pointer).unwrap()
    }
    fn drop_key(files: &mut Files, file: &str, pointer: &str, key: &str) {
        at(files, file, pointer)
            .as_object_mut()
            .unwrap()
            .remove(key)
            .unwrap();
    }
    fn drop_item(files: &mut Files, file: &str, pointer: &str, item: &str) {
        at(files, file, pointer)
            .as_array_mut()
            .unwrap()
            .retain(|v| v != item);
    }
    fn copy(files: &mut Files, from: &str, to: &str) {
        let value = files[from].clone();
        assert!(files.insert(to.to_string(), value).is_some(), "{to} is new");
    }
    let plants: Vec<(Plant, &str)> = vec![
        (
            |f| drop_key(f, "fixtures/spec-json/root/valid/dot-spec.json", "", "v"),
            "missing required \"v\"",
        ),
        (
            |f| at(f, SPEC, "/$defs/plan")["additionalProperties"] = json!(false),
            "additionalProperties must be absent or true",
        ),
        (
            |f| at(f, SPEC, "/$defs/root")["oneOf"] = json!([]),
            "unsupported keyword \"oneOf\"",
        ),
        (
            |f| drop_key(f, "exit-codes.schema.json", "", "x-vibe-compat"),
            "x-vibe-compat must be",
        ),
        (
            |f| {
                copy(
                    f,
                    "fixtures/vibe-store/state/valid/full.json",
                    "fixtures/vibe-store/state/invalid/v2.json",
                );
            },
            "state/invalid/v2.json: validates, but must fail",
        ),
        (
            |f| {
                f.retain(|name, _| {
                    !name.starts_with("fixtures/review/review/invalid/")
                        || name.ends_with("/v2.json")
                });
            },
            "review/invalid/: 1 golden(s)",
        ),
        (
            |f| {
                copy(
                    f,
                    "fixtures/review/review/valid/minimal.json",
                    "fixtures/review/review/valid/unknown-field.json",
                );
            },
            "review/valid/unknown-field.json: holds no field outside",
        ),
        (
            |f| {
                at(f, SPEC, "/$defs/root/properties/source/enum")
                    .as_array_mut()
                    .unwrap()
                    .reverse()
            },
            "source/enum is dot-spec docs-spec",
        ),
        (
            |f| {
                at(f, REVIEW, "/$defs/review-finding/properties/severity/enum")
                    .as_array_mut()
                    .unwrap()
                    .push(json!("blocker"))
            },
            "severity/enum is",
        ),
        (
            |f| at(f, "exit-codes.json", "/contexts/cli")["4"] = json!("new"),
            "cli has",
        ),
        (
            |f| drop_key(f, "exit-codes.json", "/contexts/review", "3"),
            "review has",
        ),
        (
            |f| drop_key(f, SPEC, "/$defs", "feature"),
            "$defs.feature missing",
        ),
        (
            |f| drop_item(f, SPEC, "/$defs/root/required", "root"),
            "root requires",
        ),
        (
            |f| drop_item(f, STORE, "/$defs/state/required", "store_hash"),
            "state requires",
        ),
        (
            |f| drop_item(f, REVIEW, "/$defs/review-finding/required", "evidence"),
            "review-finding requires",
        ),
        (
            |f| {
                drop_key(
                    f,
                    REVIEW,
                    "/$defs/review-finding/properties/evidence",
                    "minItems",
                )
            },
            "finding-without-evidence.json: validates, but must fail",
        ),
        (
            |f| at(f, STORE, "/$defs/sync/properties/v")["const"] = json!(2),
            "sync must have \"v\" with const 1",
        ),
        (
            |f| {
                f.remove(STORE);
            },
            "vibe-store.schema.json missing",
        ),
        (
            |f| {
                at(f, STORE, "/$defs/state/properties/store_hash")["pattern"] =
                    json!("^[0-9a-f]{16}$");
            },
            "state/valid/empty-store-hash.json",
        ),
        (
            |f| at(f, STORE, "/$defs/state/properties/store_hash")["pattern"] = json!("^x$"),
            "unsupported pattern \"^x$\"",
        ),
    ];
    let files = load();
    for (plant, want) in plants {
        let mut planted = files.clone();
        plant(&mut planted);
        let errors = check(&planted);
        assert!(
            errors.iter().any(|e| e.contains(want)),
            "{want:?} is not in {errors:#?}"
        );
    }
}

#[test]
fn the_validator_judges_values() {
    let root = json!({
        "$defs": {"item": {"type": "object", "required": ["id"], "properties": {"id": {"type": "string", "minLength": 2}}}},
        "type": "object",
        "required": ["v", "items"],
        "properties": {
            "v": {"const": 1},
            "kind": {"enum": ["a", "b"]},
            "count": {"type": "integer", "minimum": 0},
            "ratio": {"type": ["number", "null"]},
            "date": {"type": "string", "pattern": "^[0-9]{4}-[0-9]{2}-[0-9]{2}$"},
            "items": {"type": "array", "minItems": 1, "items": {"$ref": "#/$defs/item"}},
        },
    });
    assert_eq!(check_schema(&root), Vec::<String>::new());
    let good = json!({"v": 1, "kind": "a", "count": 0, "ratio": 1, "date": "2026-10-14", "items": [{"id": "xy", "extra": true}], "future": {}});
    assert_eq!(validate(&root, &root, &good), Vec::<String>::new());
    for (key, value, want) in [
        ("v", json!(2), "$.v: expected const 1"),
        (
            "kind",
            json!("c"),
            "$.kind: \"c\" is not one of [\"a\",\"b\"]",
        ),
        ("count", json!(1.5), "$.count: expected integer, got number"),
        ("count", json!(-1), "$.count: below minimum 0"),
        (
            "ratio",
            json!("x"),
            "$.ratio: expected number|null, got string",
        ),
        ("date", json!("14.10.2026"), "$.date: does not match"),
        ("items", json!([]), "$.items: fewer than 1 items"),
        // One character of four bytes: the length counts characters.
        (
            "items",
            json!([{"id": "\u{1F600}"}]),
            "$.items[0].id: shorter than 2",
        ),
        ("items", json!([{}]), "$.items[0]: missing required \"id\""),
    ] {
        let mut bad = good.clone();
        bad[key] = value;
        let errors = validate(&root, &root, &bad);
        assert!(
            errors.len() == 1 && errors[0].starts_with(want),
            "{want:?}: {errors:?}"
        );
    }
    for (schema, want) in [
        (
            json!({"$ref": "https://example.com/x.json"}),
            "#: $ref must be",
        ),
        (
            json!({"properties": {"a": {"$ref": "#/$defs/no"}}}),
            "#/properties/a: unresolved $ref #/$defs/no",
        ),
        (
            json!({"$defs": {"i": {}}, "items": {"$ref": "#/$defs/i", "minLength": 5}}),
            "#/items: keywords beside $ref are ignored: minLength",
        ),
        (
            json!({"$defs": {"d": {"additionalProperties": false}}}),
            "#/$defs/d: additionalProperties",
        ),
    ] {
        let errors = check_schema(&schema);
        assert!(
            errors.len() == 1 && errors[0].starts_with(want),
            "{want:?}: {errors:?}"
        );
    }
}

#[test]
fn the_patterns_of_the_schemas_match_as_written() {
    let files = load();
    let judge = |file: &str, pointer: &str, value: &str| {
        let schema = files[file].pointer(pointer).unwrap();
        validate(&files[file], schema, &json!(value)).is_empty()
    };
    let root = "/$defs/root/properties/root";
    for (file, pointer, good, bad) in [
        (
            "spec-json.schema.json",
            root,
            vec![
                "/a/.spec",
                r"C:\app\.spec",
                "C:/app/.spec",
                r"\\server\share",
                r"\\?\C:\app",
            ],
            vec!["docs/spec", ".spec", "C:app", r"\app\.spec", ""],
        ),
        (
            "vibe-store.schema.json",
            "/$defs/state/properties/store_hash",
            vec!["", "0123456789abcdef"],
            vec!["0123456789abcde", "0123456789ABCDEF", "0123456789abcdef0"],
        ),
        (
            "review.schema.json",
            "/$defs/review/properties/run_id",
            vec!["rev-0123456789ab-1"],
            vec!["rev-0123456789ab-", "rev-0123456789a-1", "0123456789ab-1"],
        ),
        (
            "review.schema.json",
            "/$defs/review-candidate/properties/digest",
            vec!["git-object:0123456789012345678901234567890123456789"],
            vec![
                "git-object:0123",
                "0123456789012345678901234567890123456789",
            ],
        ),
    ] {
        for (values, want) in [(good, true), (bad, false)] {
            for value in values {
                assert_eq!(judge(file, pointer, value), want, "{pointer} {value:?}");
            }
        }
    }
}
