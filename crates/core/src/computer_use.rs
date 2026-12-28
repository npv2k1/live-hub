//! Model plans are untrusted data. The executor receives one validated action at a time.
use serde::{Deserialize, Serialize};

pub const MAX_TEXT: usize = 500;
pub const COORDINATE_MAX: u16 = 999;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Click { x: u16, y: u16 },
    Scroll { x: u16, y: u16, lines: i16 },
    ReplaceText { text: String },
    Done,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub summary: String,
    pub action: Action,
}

pub fn parse(raw: &str) -> Result<Decision, &'static str> {
    if raw.len() > 8192 {
        return Err("Plan exceeds size limit");
    }
    let plan: Decision = serde_json::from_str(raw).map_err(|_| "Invalid plan JSON")?;
    if plan.summary.trim().is_empty() || plan.summary.chars().count() > 240 {
        return Err("Invalid summary");
    }
    match &plan.action {
        Action::Click { x, y } | Action::Scroll { x, y, .. }
            if *x > COORDINATE_MAX || *y > COORDINATE_MAX =>
        {
            return Err("Coordinates outside screenshot");
        }
        Action::Scroll { lines, .. } if *lines == 0 || !(-8..=8).contains(lines) => {
            return Err("Scroll outside safe range");
        }
        Action::ReplaceText { text }
            if text.is_empty()
                || text.chars().count() > MAX_TEXT
                || text.chars().any(char::is_control) =>
        {
            return Err("Invalid text");
        }
        _ => {}
    }
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unknown_invalid_and_extra_actions() {
        for action in [
            r#"{"kind":"shell","cmd":"ls"}"#,
            r#"{"kind":"click","x":1000,"y":3}"#,
            r#"{"kind":"click","x":2,"y":3,"confirmed":true}"#,
            r#"{"kind":"scroll","x":2,"y":3,"lines":0}"#,
            r#"{"kind":"scroll","x":2,"y":3,"lines":9}"#,
            r#"{"kind":"replace_text","text":"a\nb"}"#,
        ] {
            assert!(parse(&format!(r#"{{"summary":"test","action":{action}}}"#)).is_err());
        }
        assert!(parse(r#"{"summary":"test","action":{"kind":"click","x":4,"y":9}}"#).is_ok());
        assert!(parse(r#"{"summary":"test","action":{"kind":"done"}}"#).is_ok());
    }
}
