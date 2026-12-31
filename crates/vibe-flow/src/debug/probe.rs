//! The block that `vibe debug probe` prints. It only adds lines, so that
//! removing it restores the file, and it never fails the program it sits in.
//! Each language appends one event to `$VIBE_DEBUG_EVENTS`.

use crate::debug::markers::WORD;

pub const LANGS: [&str; 4] = ["sh", "py", "js", "other"];

/// The marked block of one probe. `hypothesis` goes into code as it is, so the
/// caller has checked it.
pub fn block(lang: &str, id: &str, probe: &str, hypothesis: &str) -> Result<String, String> {
    let (open, body) = match lang {
        "sh" => (
            "#",
            format!(
                r#"( [ -n "${{VIBE_DEBUG_EVENTS:-}}" ] && printf '{{"v":1,"p":"{probe}","h":"{hypothesis}","at":%s,"msg":"%s","data":"%s"}}\n' "$(date +%s)" "MESSAGE" "" >>"$VIBE_DEBUG_EVENTS" ) 2>/dev/null || true"#
            ),
        ),
        "py" => (
            "#",
            format!(
                r#"try:
    import json as _vj, os as _vo, time as _vt
    with open(_vo.environ["VIBE_DEBUG_EVENTS"], "a") as _vf:
        _vf.write(_vj.dumps({{"v": 1, "p": "{probe}", "h": "{hypothesis}", "at": _vt.time(), "msg": "MESSAGE", "data": {{}}}}, default=repr) + "\n")
except Exception:
    pass"#
            ),
        ),
        "js" => (
            "//",
            format!(
                r#"try {{ (globalThis.process?.getBuiltinModule?.("fs") ?? require("fs")).appendFileSync(process.env.VIBE_DEBUG_EVENTS, JSON.stringify({{ v: 1, p: "{probe}", h: "{hypothesis}", at: Date.now() / 1000, msg: "MESSAGE", data: {{}} }}) + "\n"); }} catch {{}}"#
            ),
        ),
        "other" => (
            "//",
            format!(
                r#"// Use this language's comment opener on all three lines (//, #, --, /*, <!--).
// Append to the file in $VIBE_DEBUG_EVENTS, ignoring every error, one line:
// {{"v":1,"p":"{probe}","h":"{hypothesis}","at":<unix seconds>,"msg":"...","data":{{}}}}"#
            ),
        ),
        _ => return Err(format!("--lang is one of {}", LANGS.join(" "))),
    };
    Ok(format!(
        "{open} {WORD}begin {id} {probe}\n{body}\n{open} {WORD}end {id} {probe}\n"
    ))
}
