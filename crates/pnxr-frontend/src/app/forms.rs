//! Forms: what each one asks and what happens when it is answered.

use super::*;
use crate::dialogs::{AiTarget, AppForm, FormPurpose};
use crate::form::{FormEvent, FormField};
use crate::searches::SearchForm;
use pnxr_ops::CaseChange;

impl App {
    // --------------------------------------------------------------- search

    /// Ctrl+F2: the search form, filled in from the last search.
    pub(super) fn open_search_form(&mut self) {
        let form = match &self.last_search {
            Some(search) => SearchForm::from_search(search),
            None => SearchForm { name: "*".into(), ..SearchForm::default() },
        };
        self.overlay = Some(Overlay::Form(search_form(&form)));
    }

    /// The fields of the search form as the program reads them.
    fn read_search_form(form: &AppForm) -> SearchForm {
        SearchForm {
            name: form.value("name").to_owned(),
            content: form.value("content").to_owned(),
            larger: form.value("larger").to_owned(),
            smaller: form.value("smaller").to_owned(),
            newer: form.value("newer").to_owned(),
            older: form.value("older").to_owned(),
            regex_name: form.on("regex_name"),
            regex_content: form.on("regex_content"),
            case_sensitive: form.on("case"),
            archives: form.on("archives"),
        }
    }

    /// Runs the search the form asks for; a mistake is shown under its field
    /// and the form stays open.
    fn run_search_form(&mut self, mut form: AppForm) -> Option<Overlay> {
        let read = Self::read_search_form(&form);
        match read.criteria(SystemTime::now()) {
            Ok(criteria) => {
                self.search_with(criteria, read.to_search());
                None
            }
            Err((id, message)) => {
                if let Some(field) = form.field_mut(id) {
                    field.error = Some(message);
                }
                if let Some(at) = form.fields.iter().position(|f| f.id == id) {
                    form.focus_on(at);
                }
                Some(Overlay::Form(form))
            }
        }
    }

    // ----------------------------------------------------- select by mask

    /// The `+` and `-` keys: the form that selects, unselects or keeps only
    /// the files matching a mask (`mode` 0 selects, 1 unselects).
    pub(super) fn open_mask_form(&mut self, mode: usize) {
        let last = if self.last_mask.is_empty() { "*".to_owned() } else { self.last_mask.clone() };
        let mut form = mask_form(&last, mode);
        self.refresh_mask_notes(&mut form);
        self.overlay = Some(Overlay::Form(form));
    }

    /// The mask the form asks for, as the program reads it (the toggles add
    /// the `re:` and `has:` words).
    fn mask_of(form: &AppForm) -> String {
        let text = form.value("mask").trim().to_owned();
        if form.on("regex") && !text.starts_with("re:") {
            format!("re:{text}")
        } else if form.on("has") && !text.starts_with("has:") {
            format!("has:{text}")
        } else {
            text
        }
    }

    fn refresh_mask_notes(&self, form: &mut AppForm) {
        form.notes = crate::masks::preview(self.workspace.active().entries(), &Self::mask_of(form));
    }

    /// Puts a ready-made mask in the form.
    pub(super) fn use_mask_preset(&mut self, form: &mut AppForm, mask: &str) {
        form.set_value("mask", mask);
        form.set_on("regex", false);
        form.set_on("has", false);
        form.focus_on(0);
        self.refresh_mask_notes(form);
    }

    fn run_mask_form(&mut self, mut form: AppForm) -> Option<Overlay> {
        let text = Self::mask_of(&form);
        match Mask::parse(&text) {
            Ok(mask) => {
                self.last_mask = text;
                let panel = self.workspace.active_mut();
                match form.chosen("action") {
                    0 => panel.select_mask(&mask, true, false),
                    1 => panel.select_mask(&mask, false, false),
                    _ => {
                        panel.clear_selection();
                        panel.select_mask(&mask, true, false);
                    }
                }
                None
            }
            Err(e) => {
                if let Some(field) = form.field_mut("mask") {
                    field.error = Some(format!("Not a valid mask: {}", e.reason));
                }
                form.focus_on(0);
                Some(Overlay::Form(form))
            }
        }
    }

    // --------------------------------------------------------- multi-rename

    /// Shift+F2: the multi-rename form for `paths`, filled in from `rule`.
    pub(super) fn open_multi_rename(&mut self, paths: Vec<VfsPath>, rule: &RenameRule) {
        let mut form = rename_form(paths, rule);
        refresh_rename_notes(&mut form);
        self.overlay = Some(Overlay::Form(form));
    }

    /// Puts a ready-made rule (written as in the template field) in the form.
    pub(super) fn use_rename_preset(&mut self, form: &mut AppForm, text: &str) {
        if let Ok(rule) = crate::renames::parse_rule(text) {
            fill_rename_form(form, &rule);
            form.focus_on(0);
            refresh_rename_notes(form);
        }
    }

    fn run_rename_form(&mut self, mut form: AppForm) -> Option<Overlay> {
        let FormPurpose::MultiRename(paths) = form.purpose.clone() else {
            return Some(Overlay::Form(form));
        };
        match rename_rule_of(&form) {
            Ok(rule) => {
                self.confirm_renames(paths, &rule, None);
                None
            }
            Err((id, message)) => {
                if let Some(field) = form.field_mut(id) {
                    field.error = Some(message);
                }
                if let Some(at) = form.fields.iter().position(|f| f.id == id) {
                    form.focus_on(at);
                }
                Some(Overlay::Form(form))
            }
        }
    }

    // ------------------------------------------------------------- the keys

    /// A key for an open form.
    pub(super) fn form_key(&mut self, mut form: AppForm, press: KeyPress) -> Option<Overlay> {
        let event = form.key(&press);
        self.form_event(form, event)
    }

    /// A click on field `index` of the open form.
    pub(super) fn form_click(&mut self, index: usize) {
        let Some(Overlay::Form(mut form)) = self.overlay.take() else { return };
        let event = form.click(index);
        let keep = self.form_event(form, event);
        if self.overlay.is_none() {
            self.overlay = keep;
        }
    }

    fn form_event(&mut self, mut form: AppForm, event: FormEvent) -> Option<Overlay> {
        match (&form.purpose, event) {
            (FormPurpose::AiPrompt(_), FormEvent::Cancel) => self.ai_prompt_cancelled(form),
            (FormPurpose::ScriptEdit(_), FormEvent::Cancel) => {
                self.open_scripts();
                None
            }
            (_, FormEvent::Cancel) => None,
            (FormPurpose::SelectMask, FormEvent::Changed(_)) => {
                self.refresh_mask_notes(&mut form);
                Some(Overlay::Form(form))
            }
            (FormPurpose::SelectMask, FormEvent::Submit) => self.run_mask_form(form),
            (FormPurpose::SelectMask, FormEvent::Pressed("presets")) => {
                let rows = crate::masks::PRESETS
                    .iter()
                    .map(|(name, mask)| format!("{name:<28} {mask}"))
                    .collect();
                Some(Overlay::Choose(ChooseDialog::new(
                    "Ready-made masks",
                    rows,
                    ChoosePurpose::MaskPresets(Box::new(form)),
                )))
            }
            (FormPurpose::SelectMask, FormEvent::Help) => {
                let mut help = MessageDialog::new("Select by mask", crate::masks::help_lines());
                help.then_form = Some(Box::new(form));
                help.back = true;
                Some(Overlay::Message(help))
            }
            (FormPurpose::MultiRename(_), FormEvent::Changed(_)) => {
                refresh_rename_notes(&mut form);
                Some(Overlay::Form(form))
            }
            (FormPurpose::MultiRename(_), FormEvent::Submit) => self.run_rename_form(form),
            (FormPurpose::MultiRename(_), FormEvent::Pressed("presets")) => {
                let rows = crate::renames::PRESETS
                    .iter()
                    .map(|(name, rule)| format!("{name:<36} {rule}"))
                    .collect();
                Some(Overlay::Choose(ChooseDialog::new(
                    "Ready-made rename rules",
                    rows,
                    ChoosePurpose::RenamePresets(Box::new(form)),
                )))
            }
            (FormPurpose::MultiRename(paths), FormEvent::Ai) => {
                let target = AiTarget::Rename { paths: paths.clone(), back: Box::new(form) };
                self.open_ai_prompt(target);
                None
            }
            (FormPurpose::MultiRename(_), FormEvent::Help) => {
                let mut help = MessageDialog::new("Multi-rename", crate::renames::help_lines());
                help.then_form = Some(Box::new(form));
                help.back = true;
                Some(Overlay::Message(help))
            }
            (FormPurpose::AiPrompt(_), FormEvent::Submit) => self.ai_prompt_submitted(form),
            (FormPurpose::AiPrompt(_), FormEvent::Help) => Some(self.ai_prompt_help(form)),
            (FormPurpose::ScriptEdit(_), event) => self.script_form_event(form, event),
            (FormPurpose::PluginPrompt, event) => self.plugin_prompt_event(form, event),
            (FormPurpose::Search, FormEvent::Changed(id)) => {
                refresh_search_badges(&mut form, id);
                Some(Overlay::Form(form))
            }
            (FormPurpose::Search, FormEvent::Submit) => self.run_search_form(form),
            (FormPurpose::Search, FormEvent::Save) => {
                let read = Self::read_search_form(&form);
                match read.criteria(SystemTime::now()) {
                    Ok(_) => {
                        self.last_search = Some(read.to_search());
                        self.ask(
                            "Save search",
                            "Name for this search (it appears in the command list):",
                            "",
                            InputPurpose::NameSearch,
                        );
                        None
                    }
                    Err((id, message)) => {
                        if let Some(field) = form.field_mut(id) {
                            field.error = Some(message);
                        }
                        Some(Overlay::Form(form))
                    }
                }
            }
            _ => Some(Overlay::Form(form)),
        }
    }
}

/// The select-by-mask form with `mask` in it.
pub(crate) fn mask_form(mask: &str, mode: usize) -> AppForm {
    let (text, regex, has) = match (mask.strip_prefix("re:"), mask.strip_prefix("has:")) {
        (Some(rest), _) => (rest, true, false),
        (_, Some(rest)) => (rest, false, true),
        _ => (mask, false, false),
    };
    let mut form = AppForm::new(
        "Select by mask",
        FormPurpose::SelectMask,
        vec![
            FormField::text("mask", "Mask", text),
            FormField::choice(
                "action",
                "Do",
                &["Select", "Unselect", "Keep only the matches"],
                mode,
            ),
            FormField::toggle("regex", "Regular expression", regex).gap(),
            FormField::toggle("has", "Names containing the text", has),
            FormField::button("presets", "Ready-made masks…").gap(),
        ],
    );
    form.intro = vec!["A mask such as *.jpg;*.png, or ones that leave out: *.log;!old*".into()];
    form.verb = "do it".into();
    form.has_help = true;
    form
}

/// The text of a field that can be checked (`regex` beside the name).
fn refresh_search_badges(form: &mut AppForm, _changed: &str) {
    let name = form.on("regex_name");
    let content = form.on("regex_content");
    let badge = |on: bool| if on { "regex".to_owned() } else { String::new() };
    if let Some(field) = form.field_mut("name") {
        field.badge = badge(name);
    }
    if let Some(field) = form.field_mut("content") {
        field.badge = badge(content);
    }
}

/// The search form with `search` in it.
pub(crate) fn search_form(search: &SearchForm) -> AppForm {
    let mut form = AppForm::new(
        "Search",
        FormPurpose::Search,
        vec![
            FormField::text("name", "Name", &search.name),
            FormField::text("content", "Containing text", &search.content),
            FormField::text("larger", "Larger than", &search.larger).gap(),
            FormField::text("smaller", "Smaller than", &search.smaller),
            FormField::text("newer", "Newer than", &search.newer),
            FormField::text("older", "Older than", &search.older),
            FormField::toggle("regex_name", "Regular expression in the name", search.regex_name)
                .gap(),
            FormField::toggle(
                "regex_content",
                "Regular expression in the text",
                search.regex_content,
            ),
            FormField::toggle("case", "Case sensitive", search.case_sensitive),
            FormField::toggle("archives", "Search inside archives", search.archives),
        ],
    );
    form.intro = vec![
        "Names: a mask such as *.rs;*.toml. Sizes: 10k, 5M, 1G. Ages: 12h, 7d, 2w, 3m, 1y.".into(),
    ];
    form.verb = "search".into();
    form.can_save = true;
    refresh_search_badges(&mut form, "");
    form
}

// ------------------------------------------------------- multi-rename form

const CASES: [&str; 4] = ["Keep", "lower case", "UPPER CASE", "Title Case"];

fn case_index(case: CaseChange) -> usize {
    match case {
        CaseChange::Unchanged => 0,
        CaseChange::Lower => 1,
        CaseChange::Upper => 2,
        CaseChange::Title => 3,
    }
}

/// The multi-rename form for `paths` with `rule` in it.
pub(super) fn rename_form(paths: Vec<VfsPath>, rule: &RenameRule) -> AppForm {
    let mut form = AppForm::new(
        "Multi-rename",
        FormPurpose::MultiRename(paths),
        vec![
            FormField::text("template", "Template", &rule.template),
            FormField::text("find", "Find", &rule.find).gap(),
            FormField::text("replace", "Replace with", &rule.replace),
            FormField::toggle("regex", "Find is a regular expression", rule.regex),
            FormField::choice("case", "Letter case", &CASES, case_index(rule.case)),
            FormField::text("start", "Counter starts at", &rule.counter_start.to_string()).gap(),
            FormField::text("step", "Counter step", &rule.counter_step.to_string()),
            FormField::text("width", "Counter digits", &rule.counter_width.to_string()),
            FormField::button("presets", "Ready-made rules…").gap(),
        ],
    );
    form.intro = vec![
        "Template: [N] name, [E] extension, [X] extension with the dot, [C] counter, [P] folder."
            .into(),
    ];
    form.verb = "rename".into();
    form.ai = true;
    form.has_help = true;
    form
}

fn fill_rename_form(form: &mut AppForm, rule: &RenameRule) {
    form.set_value("template", &rule.template);
    form.set_value("find", &rule.find);
    form.set_value("replace", &rule.replace);
    form.set_on("regex", rule.regex);
    if let Some(field) = form.field_mut("case") {
        field.kind = crate::form::FormKind::Choice {
            options: CASES.iter().map(|s| (*s).to_owned()).collect(),
            index: case_index(rule.case),
        };
    }
    form.set_value("start", &rule.counter_start.to_string());
    form.set_value("step", &rule.counter_step.to_string());
    form.set_value("width", &rule.counter_width.to_string());
}

/// The rule the form asks for, or the field that is wrong and why. The
/// template field may still carry options after a `|`, as before.
pub(super) fn rename_rule_of(form: &AppForm) -> Result<RenameRule, (&'static str, String)> {
    let mut rule =
        crate::renames::parse_rule(form.value("template")).map_err(|e| ("template", e))?;
    if !form.value("find").is_empty() {
        rule.find = form.value("find").to_owned();
        rule.replace = form.value("replace").to_owned();
        rule.regex = form.on("regex");
    }
    rule.case = match form.chosen("case") {
        1 => CaseChange::Lower,
        2 => CaseChange::Upper,
        3 => CaseChange::Title,
        _ => rule.case,
    };
    // A counter field that still has its usual value leaves what the
    // template says (`| width=3`) alone.
    let defaults = RenameRule::default();
    let number = |id: &'static str,
                  what: &str,
                  usual: u64,
                  current: u64|
     -> Result<u64, (&'static str, String)> {
        let text = form.value(id).trim();
        if text.is_empty() {
            return Ok(current);
        }
        let typed: u64 = text.parse().map_err(|_| (id, format!("{what} must be a number")))?;
        Ok(if typed == usual { current } else { typed })
    };
    rule.counter_start = number("start", "The start", defaults.counter_start, rule.counter_start)?;
    rule.counter_step = number("step", "The step", defaults.counter_step, rule.counter_step)?;
    rule.counter_width =
        number("width", "The digits", defaults.counter_width as u64, rule.counter_width as u64)?
            as usize;
    Ok(rule)
}

pub(super) fn refresh_rename_notes(form: &mut AppForm) {
    let FormPurpose::MultiRename(paths) = &form.purpose else { return };
    let paths = paths.clone();
    form.notes = match rename_rule_of(form) {
        Ok(rule) => rule_preview(&paths, &rule),
        Err((_, message)) => vec![format!("  {message}")],
    };
}
