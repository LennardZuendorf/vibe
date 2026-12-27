#![allow(clippy::unwrap_used, clippy::expect_used)]
//! What a reviewer says a change does, and the diagram it draws, limited and
//! made safe to show.
use serde_json::{Value, json};
use vibe_flow::review::summary::{
    Diagram, DiagramEntry, Message, Part, Summary, answer_diagram, clean, mermaid, parse_diagram,
    parse_summary, parse_unrelated, read_diagrams, read_parts,
};

fn two(a: &str, b: &str, text: &str) -> Value {
    json!({"participants": [a, b], "messages": [{"from": a, "to": b, "text": text}]})
}

fn allowed(c: char) -> bool {
    c.is_ascii_alphanumeric() || " ._,()/:-".contains(c)
}

#[test]
fn summary_is_cut_and_extra_points_dropped() {
    let long = "é".repeat(400);
    let got = parse_summary(&json!({
        "did": long, "points": ["", "\u{200B}", long, "b", "c", "d", "e"]
    }))
    .unwrap();
    assert_eq!(got.did, "é".repeat(300));
    assert_eq!(got.points, ["é".repeat(200).as_str(), "b", "c", "d"]);

    for object in [json!({"did": "x"}), json!({"did": "x", "points": null})] {
        assert_eq!(parse_summary(&object).unwrap().points, Vec::<String>::new());
    }
}

#[test]
fn summary_malformed_is_left_out() {
    for object in [
        json!({}),
        json!({"did": 5}),
        json!({"did": ""}),
        json!({"did": "\u{200B}"}),
        json!({"did": "x", "points": "x"}),
        json!({"did": "x", "points": [1]}),
    ] {
        assert_eq!(parse_summary(&object), None, "{object}");
    }
}

#[test]
fn unrelated_tells_empty_from_absent() {
    assert_eq!(parse_unrelated(None), None);
    for bad in [json!(null), json!("x"), json!(["x", 1])] {
        assert_eq!(parse_unrelated(Some(&bad)), None, "{bad}");
    }
    assert_eq!(parse_unrelated(Some(&json!([]))), Some(vec![]));
    let long = "u".repeat(300);
    assert_eq!(
        parse_unrelated(Some(&json!(["", long, "b", "c", "d", "e"]))),
        Some(vec!["u".repeat(200), "b".into(), "c".into(), "d".into()])
    );
}

#[test]
fn clean_removes_control_and_invisible_characters() {
    assert_eq!(
        clean("a\u{1b}[31m\nb\u{202E}c\u{E0041}\u{2028}d"),
        "a[31m bc d"
    );
    assert_eq!(clean("  a \t\u{180E} \u{2029} b\u{E007F} "), "a b");
}

#[test]
fn diagram_outside_limits_is_dropped_whole() {
    const SHAPE: &str = "not an object with participants and messages";
    const COUNT: &str = "needs 2 to 8 distinct participants";
    const NAME: &str = "a name has 1 to 40 characters";
    const ALIKE: &str = "names are equal or hold no letter or digit";
    const MESSAGES: &str = "needs 1 to 15 messages";
    const TEXT: &str = "a message text has 1 to 80 characters";
    const UNKNOWN: &str = "a message names an unknown participant";

    let message = json!({"from": "a", "to": "b", "text": "t"});
    let with = |participants: Value| json!({"participants": participants, "messages": [message]});
    let messages = |m: Value| json!({"participants": ["a", "b"], "messages": m});
    let nine: Vec<String> = ('a'..='i').map(String::from).collect();
    let cases = [
        (json!("x"), SHAPE),
        (json!({"participants": ["a", "b"]}), SHAPE),
        (with(json!(["a"])), COUNT),
        (with(json!(nine)), COUNT),
        (with(json!(["a", " a "])), COUNT),
        (with(json!(["a", ""])), NAME),
        (with(json!(["a", "n".repeat(41)])), NAME),
        (with(json!(["a", 1])), NAME),
        (with(json!(["a<", "a>"])), ALIKE),
        (with(json!(["x", "<>"])), ALIKE),
        (messages(json!([])), MESSAGES),
        (messages(json!(vec![message.clone(); 16])), MESSAGES),
        (two("a", "b", ""), TEXT),
        (two("a", "b", &"t".repeat(81)), TEXT),
        (messages(json!([{"from": "a", "to": "b"}])), TEXT),
        (
            messages(json!([{"from": "a", "to": "nobody", "text": "t"}])),
            UNKNOWN,
        ),
        (messages(json!([{"to": "b", "text": "t"}])), UNKNOWN),
    ];
    for (value, why) in cases {
        assert_eq!(parse_diagram(&value), Err(why), "{value}");
    }

    let (name, text) = ("n".repeat(40), "t".repeat(80));
    let eight: Vec<String> = ('a'..='h').map(String::from).collect();
    assert!(parse_diagram(&two(&name, "b", &text)).is_ok());
    assert!(parse_diagram(&with(json!(eight))).is_ok());
    assert!(parse_diagram(&messages(json!(vec![message.clone(); 15]))).is_ok());
    let spaced = messages(json!([{"from": " a", "to": "b\n", "text": "t"}]));
    assert_eq!(parse_diagram(&spaced).unwrap().messages[0].to, "b");
}

#[test]
fn diagram_note_says_why() {
    let note = |answer: Value| answer_diagram(&answer).unwrap_err();
    assert_eq!(note(json!({})), "the diagram agent gave no diagram");
    assert_eq!(
        note(json!({"diagram": null})),
        "the diagram agent found no flow to show"
    );
    assert_eq!(
        note(json!({"diagram": two("secret", "b", "")})),
        "the diagram agent's drawing was dropped: a message text has 1 to 80 characters"
    );
    assert!(answer_diagram(&json!({"diagram": two("a", "b", "t")})).is_ok());
}

#[test]
fn mermaid_draws_generated_ids() {
    let d = Diagram {
        participants: vec!["vibe hook".into(), "flow policy".into()],
        messages: vec![Message {
            from: "vibe hook".into(),
            to: "flow policy".into(),
            text: "pre-tool check".into(),
        }],
    };
    assert_eq!(
        mermaid(&d),
        "sequenceDiagram\n  participant P1 as vibe hook\n  participant P2 as flow policy\n  P1->>P2: pre-tool check\n"
    );
}

#[test]
fn mermaid_drops_the_wrap_command() {
    for (said, drawn) in [
        ("wrap:a", "wrap_a"),
        ("NoWrap:a", "NoWrap_a"),
        (":wrap:a", ":wrap_a"),
        ("  wrap:a", "wrap_a"),
        ("a wrap:", "a wrap:"),
    ] {
        let d = parse_diagram(&two(said, "b", said)).unwrap();
        assert_eq!(
            mermaid(&d),
            format!(
                "sequenceDiagram\n  participant P1 as {drawn}\n  participant P2 as b\n  P1->>P2: {drawn}\n"
            )
        );
    }
}

#[test]
fn mermaid_escapes_every_character_outside_the_allow_list() {
    let mut accepted = 0;
    for c in ('\0'..='\u{3000}').chain(['\u{E0041}']) {
        let text = format!("x{c}y");
        let Ok(d) = parse_diagram(&two(&text, "b", &text)) else {
            continue;
        };
        accepted += 1;
        let drawn = mermaid(&d);
        let lines: Vec<&str> = drawn.lines().collect();
        assert_eq!(lines.len(), 4, "{c:?}");
        for said in [
            lines[1].strip_prefix("  participant P1 as ").unwrap(),
            lines[3].strip_prefix("  P1->>P2: ").unwrap(),
        ] {
            assert!(said.chars().all(allowed), "{c:?} drew {said:?}");
        }
    }
    assert!(accepted > 0x3000, "{accepted}");
}

#[test]
fn entries_are_written_and_read_back() {
    let part = Part {
        worktree: "vibe".into(),
        summary: Summary {
            did: "Fixes hooks.".into(),
            points: vec!["One.".into()],
        },
    };
    let drawn = DiagramEntry {
        worktree: "vibe".into(),
        commit: Some("a".repeat(40)),
        drawing: parse_diagram(&two("a", "b", "t")).map_err(String::from),
    };
    let none = DiagramEntry {
        worktree: "other".into(),
        commit: None,
        drawing: Err("the diagram agent gave no diagram".into()),
    };
    assert_eq!(
        drawn.to_value(),
        json!({"worktree": "vibe", "commit": "a".repeat(40), "participants": ["a", "b"],
               "messages": [{"from": "a", "to": "b", "text": "t"}]})
    );
    assert_eq!(
        none.to_value(),
        json!({"worktree": "other", "note": "the diagram agent gave no diagram"})
    );
    let result = json!({
        "parts": [part.to_value()],
        "diagrams": [drawn.to_value(), none.to_value()],
    });
    assert_eq!(read_parts(&result), [part]);
    assert_eq!(read_diagrams(&result), Some(vec![drawn, none]));
    assert_eq!(read_parts(&json!({})), []);
    assert_eq!(read_diagrams(&json!({})), None);
    assert_eq!(read_diagrams(&json!({"diagrams": []})), Some(vec![]));
}

#[test]
fn stored_entries_pass_the_limits_again() {
    let nine: Vec<String> = ('a'..='i').map(String::from).collect();
    let mut entry = two("a", "b", "t");
    entry["worktree"] = json!("w");
    let result = json!({
        "parts": [
            {"worktree": "w", "did": "d".repeat(400)},
            {"worktree": "w", "did": ""},
            {"did": "no worktree"},
        ],
        "diagrams": [
            entry,
            {"worktree": "w", "commit": "); x", "participants": nine,
             "messages": [{"from": "a", "to": "b", "text": "t"}]},
            {"worktree": "w", "note": format!("a\n{}", "n".repeat(300))},
            {"note": "no worktree"},
        ],
    });
    let parts = read_parts(&result);
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].summary.did, "d".repeat(300));

    let diagrams = read_diagrams(&result).unwrap();
    assert_eq!(diagrams.len(), 3);
    assert_eq!(diagrams[1].commit, None);
    assert_eq!(
        diagrams[1].drawing,
        Err("the diagram agent's drawing was dropped: needs 2 to 8 distinct participants".into())
    );
    assert_eq!(diagrams[2].drawing, Err(format!("a {}", "n".repeat(198))));

    for (commit, kept) in [
        ("0f".repeat(20), true),
        ("0f".repeat(32), true),
        ("0F".repeat(20), false),
        ("0f".repeat(21), false),
    ] {
        entry["commit"] = json!(commit);
        let got = read_diagrams(&json!({"diagrams": [entry]})).unwrap();
        assert_eq!(got[0].commit, kept.then_some(commit));
    }
}
