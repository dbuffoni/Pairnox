//! The form dialog: several fields in one window (text, check boxes,
//! buttons), instead of a chain of one-line questions.
//!
//! Keys (the same in the terminal and the window): Tab and Shift+Tab (or
//! Down and Up) move between the fields, Space or Enter flips a check box or
//! presses a button, Enter in a text field runs the form, Esc cancels. A
//! check box needs no key combination of its own. Ctrl+A asks the AI to fill
//! the form in, where the form has that (see [`FormDialog::ai`]).

use pnxr_config::Key;

use crate::input::{KeyPress, TextField};

/// What a field holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormKind {
    /// One line of text.
    Text {
        /// The text being edited.
        field: TextField,
        /// Shown as dots (a password).
        secret: bool,
    },
    /// A check box.
    Toggle(bool),
    /// One of a few options: Space, Enter, Right or a click go to the next,
    /// Left to the one before.
    Choice {
        /// What can be chosen.
        options: Vec<String>,
        /// The one chosen.
        index: usize,
    },
    /// A button: Enter or Space (or a click) presses it.
    Button,
}

/// One row of a form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormField {
    /// What the program calls it (stable, for lookups).
    pub id: &'static str,
    /// What the user reads beside it.
    pub label: String,
    /// What it holds.
    pub kind: FormKind,
    /// A short note shown after a text field (`regex`).
    pub badge: String,
    /// What is wrong with the value, shown under the field.
    pub error: Option<String>,
    /// The field starts a new group: a blank row is left above it.
    pub gap: bool,
}

impl FormField {
    /// A text field.
    pub fn text(id: &'static str, label: &str, value: &str) -> Self {
        FormField::new(id, label, FormKind::Text { field: TextField::new(value), secret: false })
    }

    /// A text field shown as dots.
    pub fn secret(id: &'static str, label: &str, value: &str) -> Self {
        FormField::new(id, label, FormKind::Text { field: TextField::new(value), secret: true })
    }

    /// A check box.
    pub fn toggle(id: &'static str, label: &str, on: bool) -> Self {
        FormField::new(id, label, FormKind::Toggle(on))
    }

    /// One of `options`, `index` first.
    pub fn choice(id: &'static str, label: &str, options: &[&str], index: usize) -> Self {
        FormField::new(
            id,
            label,
            FormKind::Choice {
                options: options.iter().map(|o| (*o).to_owned()).collect(),
                index: index.min(options.len().saturating_sub(1)),
            },
        )
    }

    /// A button.
    pub fn button(id: &'static str, label: &str) -> Self {
        FormField::new(id, label, FormKind::Button)
    }

    fn new(id: &'static str, label: &str, kind: FormKind) -> Self {
        FormField {
            id,
            label: label.to_owned(),
            kind,
            badge: String::new(),
            error: None,
            gap: false,
        }
    }

    /// Leaves a blank row above this field.
    pub fn gap(mut self) -> Self {
        self.gap = true;
        self
    }
}

/// What a key did to a form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormEvent {
    /// Nothing the caller needs to know.
    Nothing,
    /// A text field or a check box changed (its id).
    Changed(&'static str),
    /// Enter in a text field: run the form.
    Submit,
    /// A button was pressed (its id).
    Pressed(&'static str),
    /// Esc.
    Cancel,
    /// Ctrl+A, on a form with an AI action.
    Ai,
    /// Ctrl+S, on a form that can be saved.
    Save,
    /// F1.
    Help,
}

/// A window with several fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormDialog<P> {
    /// Window title.
    pub title: String,
    /// Lines above the fields.
    pub intro: Vec<String>,
    /// The fields, top to bottom.
    pub fields: Vec<FormField>,
    /// The field that has the keyboard.
    pub focus: usize,
    /// What the form is for.
    pub purpose: P,
    /// What is wrong with the form as a whole.
    pub error: Option<String>,
    /// Lines under the fields (what a mask matches), changed by the program.
    pub notes: Vec<String>,
    /// The keys of the form beyond the common ones, such as `Ctrl+S: save`
    /// (shown in the key row, between the common keys and help).
    pub extra_keys: Vec<String>,
    /// Ctrl+A asks the AI (the form shows the key).
    pub ai: bool,
    /// Ctrl+S saves (the form shows the key).
    pub can_save: bool,
    /// F1 has something to say.
    pub has_help: bool,
    /// What Enter does, for the key row (`search`).
    pub verb: String,
}

impl<P> FormDialog<P> {
    /// A form with these fields; the first field has the keyboard.
    pub fn new(title: &str, purpose: P, fields: Vec<FormField>) -> Self {
        FormDialog {
            title: title.to_owned(),
            intro: Vec::new(),
            fields,
            focus: 0,
            purpose,
            error: None,
            notes: Vec::new(),
            extra_keys: Vec::new(),
            ai: false,
            can_save: false,
            has_help: false,
            verb: "OK".to_owned(),
        }
    }

    /// The field with this id.
    pub fn field(&self, id: &str) -> Option<&FormField> {
        self.fields.iter().find(|f| f.id == id)
    }

    /// The field with this id, to change.
    pub fn field_mut(&mut self, id: &str) -> Option<&mut FormField> {
        self.fields.iter_mut().find(|f| f.id == id)
    }

    /// The text of the field `id` (empty when it is not a text field).
    pub fn value(&self, id: &str) -> &str {
        match self.field(id).map(|f| &f.kind) {
            Some(FormKind::Text { field, .. }) => field.text(),
            _ => "",
        }
    }

    /// Puts `text` in the field `id`.
    pub fn set_value(&mut self, id: &str, text: &str) {
        if let Some(FormField { kind: FormKind::Text { field, .. }, .. }) = self.field_mut(id) {
            *field = TextField::new(text);
        }
    }

    /// The option chosen in the choice `id` (0 when it is not a choice).
    pub fn chosen(&self, id: &str) -> usize {
        match self.field(id).map(|f| &f.kind) {
            Some(FormKind::Choice { index, .. }) => *index,
            _ => 0,
        }
    }

    /// Whether the check box `id` is on.
    pub fn on(&self, id: &str) -> bool {
        matches!(self.field(id).map(|f| &f.kind), Some(FormKind::Toggle(true)))
    }

    /// Turns the check box `id` on or off.
    pub fn set_on(&mut self, id: &str, on: bool) {
        if let Some(FormField { kind: FormKind::Toggle(value), .. }) = self.field_mut(id) {
            *value = on;
        }
    }

    /// Moves the keyboard to field `index`.
    pub fn focus_on(&mut self, index: usize) {
        if index < self.fields.len() {
            self.focus = index;
        }
    }

    /// The id of the field that has the keyboard.
    pub fn focused(&self) -> Option<&'static str> {
        self.fields.get(self.focus).map(|f| f.id)
    }

    /// A click on field `index`: it takes the keyboard, and a check box
    /// flips or a button is pressed.
    pub fn click(&mut self, index: usize) -> FormEvent {
        if index >= self.fields.len() {
            return FormEvent::Nothing;
        }
        self.focus = index;
        self.activate()
    }

    /// Flips the focused check box or presses the focused button.
    fn activate(&mut self) -> FormEvent {
        let Some(field) = self.fields.get_mut(self.focus) else { return FormEvent::Nothing };
        match &mut field.kind {
            FormKind::Toggle(on) => {
                *on = !*on;
                FormEvent::Changed(field.id)
            }
            FormKind::Choice { options, index } => {
                *index = (*index + 1) % options.len().max(1);
                FormEvent::Changed(field.id)
            }
            FormKind::Button => FormEvent::Pressed(field.id),
            FormKind::Text { .. } => FormEvent::Nothing,
        }
    }

    fn step(&mut self, forward: bool) {
        let count = self.fields.len();
        if count == 0 {
            return;
        }
        self.focus =
            if forward { (self.focus + 1) % count } else { (self.focus + count - 1) % count };
    }

    /// Applies a key.
    pub fn key(&mut self, press: &KeyPress) -> FormEvent {
        let KeyPressParts { ctrl, shift, key } = KeyPressParts::of(press);
        if key == Key::Esc && !ctrl {
            return FormEvent::Cancel;
        }
        if ctrl && key == Key::Char('a') && self.ai {
            return FormEvent::Ai;
        }
        if ctrl && key == Key::Char('s') && self.can_save {
            return FormEvent::Save;
        }
        if key == Key::F(1) && self.has_help {
            return FormEvent::Help;
        }
        if key == Key::Tab {
            self.step(!shift);
            return FormEvent::Nothing;
        }
        let on_text =
            matches!(self.fields.get(self.focus).map(|f| &f.kind), Some(FormKind::Text { .. }));
        match key {
            Key::Down if !ctrl => {
                self.step(true);
                return FormEvent::Nothing;
            }
            Key::Up if !ctrl => {
                self.step(false);
                return FormEvent::Nothing;
            }
            Key::Left | Key::Right if !on_text => {
                if let Some(field) = self.fields.get_mut(self.focus)
                    && let FormKind::Choice { options, index } = &mut field.kind
                {
                    let count = options.len().max(1);
                    *index = if key == Key::Right {
                        (*index + 1) % count
                    } else {
                        (*index + count - 1) % count
                    };
                    return FormEvent::Changed(field.id);
                }
                return FormEvent::Nothing;
            }
            Key::Enter if on_text => return FormEvent::Submit,
            Key::Enter => return self.activate(),
            Key::Space if !on_text && !ctrl => return self.activate(),
            _ => {}
        }
        let Some(field) = self.fields.get_mut(self.focus) else { return FormEvent::Nothing };
        if let FormKind::Text { field: text, .. } = &mut field.kind
            && text.handle(press)
        {
            field.error = None;
            self.error = None;
            return FormEvent::Changed(field.id);
        }
        FormEvent::Nothing
    }

    /// The keys shown under the form.
    pub fn hint(&self) -> String {
        let mut parts = vec![format!("Enter: {}", self.verb), "Tab: next field".to_owned()];
        if self
            .fields
            .iter()
            .any(|f| matches!(f.kind, FormKind::Toggle(_) | FormKind::Choice { .. }))
        {
            parts.push("Space: toggle".to_owned());
        }
        if self.ai {
            parts.push("Ctrl+A: ask the AI".to_owned());
        }
        if self.can_save {
            parts.push("Ctrl+S: save".to_owned());
        }
        parts.extend(self.extra_keys.iter().cloned());
        if self.has_help {
            parts.push("F1: help".to_owned());
        }
        parts.push("Esc: cancel".to_owned());
        parts.join(crate::hints::SEP)
    }
}

struct KeyPressParts {
    ctrl: bool,
    shift: bool,
    key: Key,
}

impl KeyPressParts {
    fn of(press: &KeyPress) -> Self {
        KeyPressParts { ctrl: press.chord.ctrl, shift: press.chord.shift, key: press.chord.key }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form() -> FormDialog<()> {
        let mut form = FormDialog::new(
            "Test",
            (),
            vec![
                FormField::text("name", "Name", "*"),
                FormField::toggle("regex", "Regex", false),
                FormField::button("go", "Go"),
            ],
        );
        form.ai = true;
        form
    }

    #[test]
    fn tab_moves_and_space_flips_a_check_box_without_a_combination() {
        let mut form = form();
        assert_eq!(form.focused(), Some("name"));
        form.key(&KeyPress::key(Key::Tab));
        assert_eq!(form.focused(), Some("regex"));
        assert_eq!(form.key(&KeyPress::char(' ')), FormEvent::Changed("regex"));
        assert!(form.on("regex"));
        assert_eq!(form.key(&KeyPress::key(Key::Enter)), FormEvent::Changed("regex"));
        assert!(!form.on("regex"));
        form.key(&KeyPress::key(Key::Tab));
        assert_eq!(form.key(&KeyPress::key(Key::Space)), FormEvent::Pressed("go"));
        // Wraps around, and Shift+Tab goes back.
        form.key(&KeyPress::key(Key::Tab));
        assert_eq!(form.focused(), Some("name"));
        form.key(&KeyPress::chord("Shift+Tab"));
        assert_eq!(form.focused(), Some("go"));
    }

    #[test]
    fn typing_goes_to_the_text_field_and_enter_submits() {
        let mut form = form();
        assert_eq!(form.key(&KeyPress::char('x')), FormEvent::Changed("name"));
        assert_eq!(form.value("name"), "*x");
        assert_eq!(form.key(&KeyPress::key(Key::Enter)), FormEvent::Submit);
        assert_eq!(form.key(&KeyPress::key(Key::Esc)), FormEvent::Cancel);
    }

    #[test]
    fn ctrl_a_is_the_ai_key_only_where_the_form_has_one() {
        let mut form = form();
        assert_eq!(form.key(&KeyPress::chord("Ctrl+A")), FormEvent::Ai);
        form.ai = false;
        assert_eq!(form.key(&KeyPress::chord("Ctrl+A")), FormEvent::Nothing);
    }

    #[test]
    fn a_click_flips_a_check_box_and_takes_the_keyboard() {
        let mut form = form();
        assert_eq!(form.click(1), FormEvent::Changed("regex"));
        assert!(form.on("regex"));
        assert_eq!(form.focused(), Some("regex"));
        assert_eq!(form.click(9), FormEvent::Nothing);
    }

    #[test]
    fn the_key_row_lists_navigation_not_one_key_per_check_box() {
        let mut form = form();
        form.verb = "search".into();
        form.can_save = true;
        let hint = form.hint();
        assert!(crate::hints::check(&hint).is_ok(), "{hint}");
        assert!(hint.contains("Tab: next field") && hint.contains("Space: toggle"));
        assert!(hint.contains("Ctrl+A: ask the AI"));
    }
}
