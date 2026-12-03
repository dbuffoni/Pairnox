//! The dialogs a script or plugin asks for (`alert`, `confirm`, `prompt`,
//! `pick`, `form`, `progress`, `status`; ADR 0068).
//!
//! The script runs on a thread of its own and waits for the answer. Each
//! request reaches the interface as [`AppEvent::PluginAsk`] and becomes the
//! dialog of its family (Message, Decision, Prompt, Choice, Form), the same
//! the program uses for itself, with the keys and the footer of the family.
//! Requests that arrive while another window is open wait their turn (a
//! handler that asks several things never covers what the user is doing).
//! A dialog closed without an answer cancels: `null` for the script.

use std::sync::Mutex;

use serde_json::{Value, json};

use super::App;
#[cfg(feature = "scripting")]
use super::AppEvent;
use crate::dialogs::{
    ChooseDialog, ChoosePurpose, ConfirmDialog, ConfirmPurpose, FormDialog, FormPurpose,
    InputDialog, InputPurpose, MessageDialog, Overlay, PluginField, PluginReply,
};
use crate::form::{Control, Form, FormEvent};
use crate::input::KeyPress;

/// The most requests waiting for their turn; more are cancelled.
const MAX_WAITING: usize = 32;

/// Control ids must live as long as the program: the names a plugin gives
/// its fields are kept once each.
fn interned(name: &str) -> &'static str {
    static NAMES: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut names = NAMES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(found) = names.iter().find(|n| **n == name) {
        return found;
    }
    let leaked: &'static str = Box::leak(name.to_owned().into_boxed_str());
    names.push(leaked);
    leaked
}

/// The `Ui` of the interface: sends each request to the application and
/// waits for the answer.
#[cfg(feature = "scripting")]
pub struct AppUi {
    events: tokio::sync::mpsc::UnboundedSender<AppEvent>,
    /// Who asks: the plugin's or script's name, shown in the title of each
    /// dialog so that no plugin can ask in the program's own voice.
    who: String,
}

#[cfg(feature = "scripting")]
impl AppUi {
    /// A `Ui` that talks to the application through `events`.
    pub fn new(events: tokio::sync::mpsc::UnboundedSender<AppEvent>, who: &str) -> Self {
        AppUi { events, who: who.to_owned() }
    }
}

#[cfg(feature = "scripting")]
impl pnxr_script::Ui for AppUi {
    fn ask(&self, request: pnxr_script::UiRequest) -> Result<Value, pnxr_script::HostError> {
        let (sender, receiver) = std::sync::mpsc::channel();
        let mut request = request.to_json();
        request["who"] = Value::String(self.who.clone());
        let event = match request["ui"].as_str() {
            Some("progress" | "status") => AppEvent::PluginSay(PluginReply::new(sender), request),
            _ => AppEvent::PluginAsk { request, reply: PluginReply::new(sender) },
        };
        self.events
            .send(event)
            .map_err(|_| pnxr_script::HostError::new("Cancelled", "the program is closing"))?;
        receiver.recv().map_err(|_| pnxr_script::HostError::new("Cancelled", "no answer"))
    }
}

/// Runs the copy, move and delete of a script as jobs of the queue.
#[cfg(feature = "scripting")]
pub struct AppJobs {
    events: tokio::sync::mpsc::UnboundedSender<AppEvent>,
}

#[cfg(feature = "scripting")]
impl AppJobs {
    /// Jobs that go through the application's queue.
    pub fn new(events: tokio::sync::mpsc::UnboundedSender<AppEvent>) -> Self {
        AppJobs { events }
    }
}

#[cfg(feature = "scripting")]
impl pnxr_script::Jobs for AppJobs {
    fn run(
        &self,
        request: pnxr_script::JobRequest,
    ) -> Result<pnxr_script::JobReport, pnxr_script::HostError> {
        use pnxr_script::HostError;
        let (sender, receiver) = std::sync::mpsc::channel();
        self.events
            .send(AppEvent::PluginJob {
                spec: request.spec(),
                password: request.password.clone(),
                reply: PluginReply::new(sender),
            })
            .map_err(|_| HostError::new("Cancelled", "the program is closing"))?;
        let answer = receiver.recv().map_err(|_| HostError::new("Cancelled", "no answer"))?;
        let state = answer["state"].as_str();
        match state {
            Some("Completed") | Some("Failed") => {
                let report: pnxr_transfer::JobReport =
                    serde_json::from_value(answer["report"].clone()).unwrap_or_default();
                Ok(report.into())
            }
            Some("Cancelled") | None => {
                Err(HostError::new("Cancelled", "the job was cancelled in the jobs window"))
            }
            Some(other) => Err(HostError::new(
                "Failed",
                format!("the job {}: see the jobs window", other.to_lowercase()),
            )),
        }
    }
}

impl App {
    /// A job of a script: it joins the queue, and the script waits for it.
    /// The script may only be more cautious than the user's conflict
    /// setting, never less: of the two policies the less destructive runs.
    pub(super) fn plugin_job(
        &mut self,
        mut spec: pnxr_transfer::JobSpec,
        password: Option<String>,
        reply: PluginReply,
    ) {
        let user = self.context.config.transfers.conflict;
        let options = self.context.job_options_to(None, spec.destination.as_ref());
        spec.options = pnxr_transfer::JobOptions {
            conflict: user.at_most_as_destructive_as(spec.options.conflict),
            trash: spec.options.trash,
            ..options
        };
        spec.immediate = spec.immediate
            && spec.options.trash
            && spec.sources.len() < self.context.config.transfers.trash_instant_below;
        let title = spec.title();
        match self.manager.submit_with_password(spec, password) {
            Ok(id) => {
                self.set_status(format!("Queued: {title}"));
                self.plugin_jobs.insert(id, reply);
            }
            Err(e) => {
                self.set_error(e.to_string());
                reply.send(serde_json::json!({ "state": "Failed" }));
            }
        }
        self.refresh_jobs();
    }

    /// A job ended: the script that queued it goes on.
    pub(super) fn plugin_job_ended(&mut self, id: pnxr_transfer::JobId, state: &str) {
        if let Some(reply) = self.plugin_jobs.remove(&id) {
            let report = self.manager.report(id).unwrap_or_default();
            reply.send(serde_json::json!({ "state": state, "report": report }));
        }
    }

    /// A request of a plugin arrived: now, or when the open window is gone.
    pub(super) fn plugin_asked(&mut self, request: Value, reply: PluginReply) {
        // What touches the panels or the clipboard needs no window.
        match request["ui"].as_str() {
            Some("clipboard") => {
                self.clipboard = Some(request["text"].as_str().unwrap_or_default().to_owned());
                self.set_status("Copied to the clipboard");
                return reply.send(Value::Null);
            }
            Some("navigate") => {
                let here = self.workspace.active().location().clone();
                let text = request["path"].as_str().unwrap_or_default();
                match super::resolve_location(text, &here) {
                    Ok(path) => {
                        let request = self.workspace.active_mut().navigate(path);
                        self.load(request);
                    }
                    Err(e) => self.set_error(e),
                }
                return reply.send(Value::Null);
            }
            Some("select") => {
                let names: Vec<String> = request["names"]
                    .as_array()
                    .map(|n| {
                        n.iter()
                            .filter_map(|v| v.as_str())
                            .map(|v| v.rsplit('/').next().unwrap_or(v).to_owned())
                            .collect()
                    })
                    .unwrap_or_default();
                let panel = self.workspace.active_mut();
                panel.clear_selection();
                for name in &names {
                    panel.set_selected(name, true);
                }
                return reply.send(Value::Null);
            }
            _ => {}
        }
        if self.plugin_asks.len() >= MAX_WAITING {
            return; // dropping the reply cancels it
        }
        self.plugin_asks.push_back((request, reply));
        self.show_next_plugin_ask();
    }

    /// A progress or status line of a plugin: it never waits.
    pub(super) fn plugin_said(&mut self, reply: PluginReply, request: Value) {
        match request["ui"].as_str() {
            Some("status") => {
                let text = request["text"].as_str().unwrap_or_default().to_owned();
                self.set_status(text);
            }
            _ => {
                let done = request["done"].as_f64().unwrap_or(0.0);
                let total = request["total"].as_f64().unwrap_or(0.0);
                let label = request["label"].as_str().unwrap_or_default();
                let percent =
                    if total > 0.0 { (done / total * 100.0).clamp(0.0, 100.0) } else { 0.0 };
                let text = if label.is_empty() {
                    format!("{percent:.0}%")
                } else {
                    format!("{label}: {percent:.0}%")
                };
                self.set_status(text);
            }
        }
        reply.send(Value::Null);
    }

    /// Shows the oldest waiting request when no window is open.
    pub(super) fn show_next_plugin_ask(&mut self) {
        if self.overlay.is_some() {
            return;
        }
        while let Some((request, reply)) = self.plugin_asks.pop_front() {
            if let Some(overlay) = Self::plugin_overlay(&request, reply) {
                self.overlay = Some(overlay);
                return;
            }
        }
    }

    /// The window for a request; `None` for one that is not understood
    /// (its reply is dropped: the script sees a cancelled dialog).
    fn plugin_overlay(request: &Value, reply: PluginReply) -> Option<Overlay> {
        let lines = |text: &str| -> Vec<String> {
            let lines: Vec<String> = text.lines().map(str::to_owned).collect();
            if lines.is_empty() { vec![String::new()] } else { lines }
        };
        let text = request["text"].as_str().unwrap_or_default();
        let who = request["who"].as_str().unwrap_or_default();
        let titled = |base: &str| {
            if who.is_empty() { base.to_owned() } else { format!("{who}: {base}") }
        };
        Some(match request["ui"].as_str()? {
            "alert" => Overlay::Message(
                MessageDialog::new(&titled("Message"), lines(text)).waited_by(reply),
            ),
            "confirm" => {
                let destructive = request["destructive"].as_bool().unwrap_or(false);
                Overlay::Confirm(ConfirmDialog {
                    title: titled("Question"),
                    lines: lines(text),
                    purpose: ConfirmPurpose::PluginAsk(reply, destructive),
                })
            }
            "prompt" => {
                let label = request["label"].as_str().unwrap_or_default();
                let initial = request["default"].as_str().unwrap_or_default();
                let mut dialog = InputDialog::new(
                    &titled("Question"),
                    label,
                    initial,
                    InputPurpose::PluginAsk(reply),
                );
                dialog.secret = request["secret"].as_bool().unwrap_or(false);
                Overlay::Input(dialog)
            }
            "pick" => {
                let items: Vec<String> = request["items"]
                    .as_array()?
                    .iter()
                    .map(|i| i.as_str().unwrap_or_default().to_owned())
                    .collect();
                let title = titled(request["title"].as_str().unwrap_or("Choose"));
                let title = title.as_str();
                if request["multi"].as_bool().unwrap_or(false) {
                    return Some(Self::plugin_multi_pick(title, &items, reply));
                }
                let mut dialog = ChooseDialog::new(title, items, ChoosePurpose::PluginAsk(reply));
                dialog.footer = crate::hints::pick(true, "cancel");
                dialog.query = Some(String::new());
                Overlay::Choose(dialog)
            }
            "form" => return Self::plugin_form(&request["spec"], who, reply),
            _ => return None,
        })
    }

    /// Several of `items`: a form with a box for each; the answer is the
    /// list of places that were ticked.
    fn plugin_multi_pick(title: &str, items: &[String], reply: PluginReply) -> Overlay {
        let fields: Vec<PluginField> = (0..items.len())
            .map(|i| PluginField {
                name: i.to_string(),
                id: interned(&format!("pick{i}")),
                kind: "pick".into(),
            })
            .collect();
        let controls: Vec<Control> = items
            .iter()
            .zip(&fields)
            .map(|(item, field)| Control::check(field.id, item, false))
            .collect();
        let form = Form::new(title, "OK", controls);
        Overlay::Form(FormDialog { form, purpose: FormPurpose::Plugin(reply, fields) })
    }

    /// A form from `{ title, fields: [{ name, type, label, value, options }] }`.
    fn plugin_form(spec: &Value, who: &str, reply: PluginReply) -> Option<Overlay> {
        let mut controls = Vec::new();
        let mut fields = Vec::new();
        for field in spec["fields"].as_array()? {
            let name = field["name"].as_str().unwrap_or_default();
            let id = interned(&format!("f:{name}"));
            let label = field["label"].as_str().unwrap_or(name);
            let kind = field["type"].as_str().unwrap_or("text");
            let value = &field["value"];
            let text = match value {
                Value::String(s) => s.clone(),
                Value::Null => String::new(),
                other => other.to_string(),
            };
            let control = match kind {
                "password" => Control::password(id, label),
                "checkbox" => Control::check(id, label, value.as_bool().unwrap_or(false)),
                "select" => {
                    let options: Vec<String> = field["options"]
                        .as_array()
                        .map(|o| {
                            o.iter().map(|v| v.as_str().unwrap_or_default().to_owned()).collect()
                        })
                        .unwrap_or_default();
                    let at = options.iter().position(|o| *o == text).unwrap_or(0);
                    let refs: Vec<&str> = options.iter().map(String::as_str).collect();
                    Control::option(id, label, &refs, at)
                }
                "note" => Control::read_only(id, label, &text),
                _ => Control::text(id, label, &text),
            };
            controls.push(control);
            fields.push(PluginField { name: name.to_owned(), id, kind: kind.to_owned() });
        }
        let title = spec["title"].as_str().unwrap_or("Form");
        let title = if who.is_empty() { title.to_owned() } else { format!("{who}: {title}") };
        let form = Form::new(&title, "OK", controls);
        Some(Overlay::Form(FormDialog { form, purpose: FormPurpose::Plugin(reply, fields) }))
    }

    /// A key in a form a plugin asked for.
    pub(super) fn plugin_form_key(
        &mut self,
        mut dialog: FormDialog,
        reply: PluginReply,
        fields: Vec<PluginField>,
        press: KeyPress,
    ) -> Option<Overlay> {
        match dialog.form.key(&press) {
            FormEvent::Cancel => return None, // the reply is dropped: cancelled
            FormEvent::Submit => {
                let mut values = serde_json::Map::new();
                let mut picked = Vec::new();
                for (index, field) in fields.iter().enumerate() {
                    let Some(control) = dialog.form.control(field.id) else { continue };
                    match field.kind.as_str() {
                        "pick" => {
                            if control.checked {
                                picked.push(json!(index));
                            }
                        }
                        "note" => {}
                        "checkbox" => {
                            values.insert(field.name.clone(), json!(control.checked));
                        }
                        "number" => {
                            let text = control.value();
                            let number = text.trim().parse::<f64>();
                            match number {
                                Ok(n) => {
                                    values.insert(field.name.clone(), json!(n));
                                }
                                Err(_) => {
                                    let id = field.id;
                                    dialog.form.set_error(id, Some("Type a number".into()));
                                    return Some(Overlay::Form(FormDialog {
                                        purpose: FormPurpose::Plugin(reply, fields),
                                        ..dialog
                                    }));
                                }
                            }
                        }
                        _ => {
                            values.insert(field.name.clone(), json!(control.value()));
                        }
                    }
                }
                let multi = fields.first().is_some_and(|f| f.kind == "pick");
                reply.send(if multi { Value::Array(picked) } else { Value::Object(values) });
                return None;
            }
            FormEvent::Help | FormEvent::Changed | FormEvent::None | FormEvent::Key(_) => {}
        }
        Some(Overlay::Form(FormDialog { purpose: FormPurpose::Plugin(reply, fields), ..dialog }))
    }
}
