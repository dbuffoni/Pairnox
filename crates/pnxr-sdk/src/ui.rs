//! Dialogs: the plugin picks a family, the program draws it.

use serde_json::{Value, json};

use crate::{Result, call};

/// Shows a message.
pub fn alert(text: &str) -> Result<()> {
    call("pnxr-op/alert", json!([text])).map(drop)
}

/// Asks yes or no. A destructive question never has yes as its default.
pub fn confirm(text: &str, destructive: bool) -> Result<bool> {
    Ok(call("pnxr-op/confirm", json!([text, { "destructive": destructive }]))?
        .as_bool()
        .unwrap_or(false))
}

/// Asks for a line of text; `None` when the user cancels.
pub fn prompt(label: &str, initial: &str) -> Result<Option<String>> {
    Ok(call("pnxr-op/prompt", json!([label, { "initial": initial }]))?
        .as_str()
        .map(str::to_owned))
}

/// Asks to choose one of `items`; `None` when the user cancels.
pub fn pick(title: &str, items: &[&str]) -> Result<Option<String>> {
    Ok(call("pnxr-op/pick", json!([title, items]))?.as_str().map(str::to_owned))
}

/// Asks to fill a form (`{ "title": .., "fields": [..] }`); the values by
/// field name, or `None` when the user cancels.
pub fn form(spec: &Value) -> Result<Option<Value>> {
    match call("pnxr-op/form", json!([spec]))? {
        Value::Null => Ok(None),
        values => Ok(Some(values)),
    }
}

/// Says how far a long job is.
pub fn progress(done: f64, total: f64, label: &str) -> Result<()> {
    call("pnxr-op/progress", json!([done, total, label])).map(drop)
}

/// Says what the plugin is doing.
pub fn status(text: &str) -> Result<()> {
    call("pnxr-op/status", json!([text])).map(drop)
}
