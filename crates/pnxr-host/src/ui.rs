//! How a script talks to the user: the dialogs of the API (`ui_*`).
//!
//! A script asks for a dialog of one of the families the interface already
//! has (message, decision, prompt, choice, form, results) and waits for the
//! answer. What draws it is the program that runs the script: the window and
//! the terminal show the real dialog; `pnxr run` and `pnxr test` answer from
//! a list ([`Scripted`]) so that scripts can be tested without a screen.

use std::collections::VecDeque;
use std::sync::Mutex;

use serde_json::{Value, json};

use crate::HostError;

/// A dialog a script asks for.
#[allow(missing_docs)] // the fields are named after the arguments of `ui_*`
#[derive(Debug, Clone, PartialEq)]
pub enum UiRequest {
    /// Shows a message (family "Message").
    Alert { text: String },
    /// Asks yes or no (family "Decision"). A destructive question never
    /// has "yes" as its default.
    Confirm { text: String, destructive: bool },
    /// Asks for a line of text (family "Prompt").
    Prompt { label: String, default: String, secret: bool },
    /// Asks to choose among `items` (family "Choice").
    Pick { title: String, items: Vec<String>, multi: bool },
    /// Asks to fill a form; `spec` is `{ title, fields: [...] }` (family "Form").
    Form { spec: Value },
    /// Says how far a long job is (the job window).
    Progress { done: f64, total: f64, label: String },
    /// Says what the script is doing (the status bar).
    Status { text: String },
    /// Puts text on the system clipboard.
    SetClipboard { text: String },
    /// Opens a folder in the active panel.
    Navigate { path: String },
    /// Selects entries of the active panel.
    Select { names: Vec<String> },
}

impl UiRequest {
    /// The request as JSON, for reports and for the window.
    pub fn to_json(&self) -> Value {
        match self {
            UiRequest::Alert { text } => json!({ "ui": "alert", "text": text }),
            UiRequest::Confirm { text, destructive } => {
                json!({ "ui": "confirm", "text": text, "destructive": destructive })
            }
            UiRequest::Prompt { label, default, secret } => {
                json!({ "ui": "prompt", "label": label, "default": default, "secret": secret })
            }
            UiRequest::Pick { title, items, multi } => {
                json!({ "ui": "pick", "title": title, "items": items, "multi": multi })
            }
            UiRequest::Form { spec } => json!({ "ui": "form", "spec": spec }),
            UiRequest::Progress { done, total, label } => {
                json!({ "ui": "progress", "done": done, "total": total, "label": label })
            }
            UiRequest::Status { text } => json!({ "ui": "status", "text": text }),
            UiRequest::SetClipboard { text } => json!({ "ui": "clipboard", "text": text }),
            UiRequest::Navigate { path } => json!({ "ui": "navigate", "path": path }),
            UiRequest::Select { names } => json!({ "ui": "select", "names": names }),
        }
    }
}

/// What shows dialogs for a script. The answer is JSON: `null` when the
/// user cancelled; `true`/`false` for a decision; text for a prompt; the
/// index (or list of indexes) for a choice; an object of values for a form.
pub trait Ui: Send + Sync {
    /// Shows `request` and waits for the answer.
    fn ask(&self, request: UiRequest) -> Result<Value, HostError>;
}

/// Answers from a list, in order, and remembers what was asked: the `Ui` of
/// `pnxr run` and `pnxr test` (`--answers`). Without an answer, it takes the
/// safe default: no to a decision, the proposed text, nothing chosen, the
/// fields' defaults in a form.
#[derive(Default)]
pub struct Scripted {
    answers: Mutex<VecDeque<Value>>,
    asked: Mutex<Vec<Value>>,
}

impl Scripted {
    /// A `Ui` that gives these answers in order.
    pub fn new(answers: impl IntoIterator<Item = Value>) -> Self {
        Scripted { answers: Mutex::new(answers.into_iter().collect()), asked: Mutex::default() }
    }

    /// The dialogs asked so far, as JSON.
    pub fn asked(&self) -> Vec<Value> {
        self.asked.lock().unwrap().clone()
    }
}

/// The value a form field starts with.
fn form_defaults(spec: &Value) -> Value {
    let mut values = serde_json::Map::new();
    for field in spec["fields"].as_array().into_iter().flatten() {
        if let Some(name) = field["name"].as_str() {
            let default = field.get("value").cloned().unwrap_or_else(|| {
                match field["type"].as_str().unwrap_or("text") {
                    "checkbox" => json!(false),
                    "number" => json!(0),
                    _ => json!(""),
                }
            });
            values.insert(name.to_owned(), default);
        }
    }
    Value::Object(values)
}

impl Ui for Scripted {
    fn ask(&self, request: UiRequest) -> Result<Value, HostError> {
        self.asked.lock().unwrap().push(request.to_json());
        let fixed = matches!(
            request,
            UiRequest::Alert { .. }
                | UiRequest::Progress { .. }
                | UiRequest::Status { .. }
                | UiRequest::SetClipboard { .. }
                | UiRequest::Navigate { .. }
                | UiRequest::Select { .. }
        );
        if fixed {
            return Ok(Value::Null);
        }
        if let Some(answer) = self.answers.lock().unwrap().pop_front() {
            return Ok(answer);
        }
        Ok(match request {
            UiRequest::Confirm { .. } => json!(false),
            UiRequest::Prompt { default, .. } => json!(default),
            UiRequest::Pick { .. } => Value::Null,
            UiRequest::Form { spec } => form_defaults(&spec),
            _ => Value::Null,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_come_in_order_and_defaults_are_safe() {
        let ui = Scripted::new([json!(true)]);
        let confirm = || UiRequest::Confirm { text: "Sure?".into(), destructive: true };
        assert_eq!(ui.ask(confirm()).unwrap(), json!(true));
        assert_eq!(ui.ask(confirm()).unwrap(), json!(false));
        let prompt = UiRequest::Prompt { label: "Name".into(), default: "x".into(), secret: false };
        assert_eq!(ui.ask(prompt).unwrap(), json!("x"));
        assert_eq!(ui.ask(UiRequest::Alert { text: "hi".into() }).unwrap(), Value::Null);
        assert_eq!(ui.asked().len(), 4);
        let form = UiRequest::Form {
            spec: json!({ "fields": [{ "name": "a", "type": "checkbox" }, { "name": "b", "value": "z" }] }),
        };
        assert_eq!(ui.ask(form).unwrap(), json!({ "a": false, "b": "z" }));
    }
}
