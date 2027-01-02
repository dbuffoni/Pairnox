//! Keys: what a key press does in each window and in the panels.

use super::*;

/// The title of the help window of a copy conflict.
const CONFLICT_HELP: &str = "Copy conflict";

impl App {
    // ---------------------------------------------------------------- keys

    /// Handles one key press.
    pub fn handle_key(&mut self, press: KeyPress) {
        self.handle_key_inner(press);
        self.sync_column_focus();
    }

    fn handle_key_inner(&mut self, press: KeyPress) {
        if !self.conflicts.is_empty() && !self.conflict_help {
            self.conflict_key(press);
            return;
        }
        // Text selected in the quick view is what Ctrl+C takes first.
        if self.overlay.is_none()
            && press.chord.ctrl
            && !press.chord.alt
            && !press.chord.shift
            && press.chord.key == Key::Char('c')
            && matches!(&self.quick_view, Some(Some(v)) if v.has_selection())
        {
            self.status = None;
            self.copy_quick_view_selection();
            return;
        }
        self.status = None;
        match self.overlay.take() {
            None if self.filter_bar_key(&press) => {}
            None => {
                self.history.clear();
                self.normal_key(press)
            }
            Some(overlay) => {
                if let Some(scroll) =
                    scrolled_dialog(&overlay, &press, self.dialog_scroll, self.graphical)
                {
                    self.dialog_scroll = scroll;
                    self.overlay = Some(overlay);
                    return;
                }
                self.dialog_scroll = 0;
                // Shift+Tab goes back to the question before this one.
                if press.chord.shift
                    && !press.chord.ctrl
                    && !press.chord.alt
                    && press.chord.key == Key::Tab
                    && step_of(&overlay).is_some()
                    && let Some(previous) = self.history.pop()
                {
                    self.overlay = Some(previous);
                    self.update_quick_view();
                    return;
                }
                let before = snapshot(&overlay);
                let keep = self.overlay_key(overlay, press);
                // An action may have opened another window; it wins.
                if self.overlay.is_none() {
                    self.overlay = keep;
                }
                self.remember_step(before);
                self.show_next_plugin_ask();
            }
        }
        if self.conflict_help
            && !matches!(&self.overlay, Some(Overlay::Message(m)) if m.title == CONFLICT_HELP)
        {
            self.conflict_help = false;
        }
        self.update_quick_view();
    }

    /// After a key: when the window on screen is the next question of a
    /// series, the one before it is kept for Shift+Tab; when the series
    /// is over, it is forgotten.
    pub(super) fn remember_step(&mut self, before: Option<Overlay>) {
        let now = self.overlay.as_ref().and_then(step_of);
        match (before, now) {
            (Some(before), Some(now)) if step_of(&before).as_ref() != Some(&now) => {
                self.history.push(before);
            }
            (_, Some(_)) => {}
            (_, None) => self.history.clear(),
        }
    }

    /// Whether Shift+Tab would go back to an earlier question.
    pub fn can_go_back(&self) -> bool {
        !self.history.is_empty()
    }

    /// `hint` with the key for going back added, when there is one.
    pub fn with_back(&self, hint: String) -> String {
        match (self.can_go_back(), hint.is_empty()) {
            (false, _) => hint,
            (true, true) => "Shift+Tab: back".into(),
            (true, false) => crate::hints::with_back(&hint),
        }
    }

    /// Text pasted from the system clipboard (Ctrl+V in the window, the
    /// terminal's own paste in the text UI). It goes where typing would:
    /// the field of a question, the filter of a list or the command search.
    /// Anywhere else it is ignored, so pasted text never runs commands.
    /// Only the first line is used; the questions are one line.
    pub fn paste(&mut self, text: &str) {
        if let Some(Overlay::Text(w)) = &mut self.overlay {
            w.paste(text);
            return;
        }
        if let Some(Overlay::Form(dialog)) = &mut self.overlay
            && dialog.form.paste_code(text)
        {
            return;
        }
        // In the panels, with no text field open, Ctrl+V pastes files.
        if self.overlay.is_none() && self.filter_bar().is_none() {
            return self.perform(Action::Paste);
        }
        let accepts = match &self.overlay {
            Some(Overlay::Input(_)) => true,
            None => self.filter_bar().is_some(),
            Some(Overlay::Choose(dialog)) => dialog.query.is_some(),
            Some(Overlay::Commands(palette)) => !palette.recording,
            // A field of a form takes it; a list or a button does not.
            Some(Overlay::Form(dialog)) => {
                dialog.form.controls.get(dialog.form.focus).is_some_and(|c| {
                    matches!(c.kind, crate::form::Kind::Text | crate::form::Kind::Password)
                })
            }
            _ => false,
        };
        if !accepts || !self.conflicts.is_empty() {
            return;
        }
        let line = text.lines().next().unwrap_or_default();
        // Pasted braces are text, not the key that opens the insert list.
        self.pasting = true;
        for c in line.chars().filter(|c| !c.is_control()) {
            self.handle_key(KeyPress::char(c));
        }
        self.pasting = false;
    }

    /// Which of Ctrl, Alt and Shift are held. Front ends call it when one is
    /// pressed or released; the function key bar then shows the commands of
    /// those combinations (`Shift+F5` shows what it does where `F5` copies).
    pub fn set_modifiers(&mut self, ctrl: bool, alt: bool, shift: bool) {
        self.held = (ctrl, alt, shift);
    }

    /// The modifiers held, as set by [`set_modifiers`](Self::set_modifiers).
    pub fn modifiers(&self) -> (bool, bool, bool) {
        let (ctrl, alt, shift) = self.held;
        (ctrl || self.bar_row == 2, alt, shift || self.bar_row == 1)
    }

    /// The function key bar shows its next row: plain, Shift, Ctrl, plain...
    pub fn next_bar_row(&mut self) {
        self.bar_row = (self.bar_row + 1) % 3;
    }

    /// The row of the function key bar chosen with its key (0, 1 or 2).
    pub fn bar_row(&self) -> u8 {
        self.bar_row
    }

    pub(super) fn normal_key(&mut self, press: KeyPress) {
        let press = self.number_as_function_key(press);
        if self.quick_view_key(&press) {
            return;
        }
        let page = self.page.max(1) as isize;
        let chord = press.chord;
        // A key with Ctrl that is a command (Ctrl+Shift+Up opens a new panel)
        // is that command, not a selection.
        let command = chord.ctrl && self.context.keymap.action_for(&chord).is_some();
        let columns_on =
            self.column_session[crate::app::side_index(self.workspace.active_side())].is_some();
        let panel = self.workspace.active_mut();
        // Shift+arrows (also with Ctrl) select as the cursor moves.
        if chord.shift && !chord.alt && !command {
            match chord.key {
                Key::Up => return panel.extend_selection(-1),
                Key::Down => return panel.extend_selection(1),
                Key::PageUp => return panel.extend_selection(-page),
                Key::PageDown => return panel.extend_selection(page),
                Key::Home => return panel.extend_selection(isize::MIN / 2),
                Key::End => return panel.extend_selection(isize::MAX / 2),
                _ => {}
            }
        }
        match press.plain() {
            Some(Key::Up) => return panel.move_cursor(-1),
            Some(Key::Down) => return panel.move_cursor(1),
            Some(Key::PageUp) => return panel.move_cursor(-page),
            Some(Key::PageDown) => return panel.move_cursor(page),
            // Home is the command "Go to home folder"; Ctrl+Home is the top.
            None if chord.ctrl && !chord.alt && !chord.shift && chord.key == Key::Home => {
                return panel.set_cursor(0);
            }
            Some(Key::End) => return panel.set_cursor(usize::MAX),
            Some(Key::Esc) if panel.filter_active() => return panel.clear_filter(),
            Some(Key::Esc) if columns_on => {
                self.end_column_session();
                return;
            }
            // The differences marked by Compare go away with Esc, in both
            // panels; any other selection only in the active one.
            Some(Key::Esc) if self.compare_marks => {
                self.compare_marks = false;
                self.workspace.active_mut().clear_selection();
                self.workspace.inactive_mut().clear_selection();
                return self.set_status("Comparison cleared");
            }
            Some(Key::Esc)
                if panel.selection_summary().files + panel.selection_summary().dirs > 0 =>
            {
                return panel.clear_selection();
            }
            // Pick mode: Esc, with nothing left to clear, cancels.
            Some(Key::Esc) if self.picker.is_some() => {
                self.running = false;
                return;
            }
            Some(Key::Left) if self.context.config.panels.arrow_navigation => {
                let request = panel.parent();
                return self.load_opt(request);
            }
            Some(Key::Right) if self.context.config.panels.arrow_navigation => {
                if let Some(request) = panel.enter() {
                    self.load(request);
                }
                return;
            }
            _ => {}
        }
        if let Some(action) = self.context.keymap.action_for(&press.chord) {
            self.perform(action);
        } else if let Some(id) = self.context.keymap.extra_for(&press.chord).map(str::to_owned)
            && !self.run_command(&id)
        {
            self.set_error(format!("{id}: no such plugin command or script"));
        }
    }

    /// SC-406: with the setting on, a number key in the file panels is the
    /// function key of the same place on the bar (1 is F1, 0 is F10), unless
    /// the user bound that number to something. Only the panels call this:
    /// every window with a text field gets its keys as typed.
    pub(super) fn number_as_function_key(&self, press: KeyPress) -> KeyPress {
        if !self.context.config.panels.number_keys_as_function_keys {
            return press;
        }
        let Some(Key::Char(c @ '0'..='9')) = press.plain() else { return press };
        let keymap = &self.context.keymap;
        if keymap.action_for(&press.chord).is_some() || keymap.extra_for(&press.chord).is_some() {
            return press;
        }
        let number = if c == '0' { 10 } else { c as u8 - b'0' };
        KeyPress::key(Key::F(number))
    }

    pub(super) fn conflict_key(&mut self, press: KeyPress) {
        if press.plain() == Some(Key::F(1)) {
            // The question waits behind its help; what was open stays aside.
            let mut help = MessageDialog::help(CONFLICT_HELP, crate::help::conflict_lines());
            help.back_stash = true;
            self.stash = self.overlay.take();
            self.overlay = Some(Overlay::Message(help));
            self.conflict_help = true;
            return;
        }
        let Some(c) = press.text.or(match press.plain() {
            Some(Key::Esc) => Some('a'),
            _ => None,
        }) else {
            return;
        };
        let apply_to_all = c.is_uppercase();
        let action = match c.to_ascii_lowercase() {
            'o' => ConflictAction::Overwrite,
            's' => ConflictAction::Skip,
            // The executor picks a free name when this one is taken.
            'r' => {
                let name = self.conflicts[0].conflict.destination.file_name().unwrap_or("file");
                ConflictAction::RenameTo(name.to_owned())
            }
            'a' => ConflictAction::Abort,
            _ => return,
        };
        if let Some(pending) = self.conflicts.pop_front() {
            let _ = pending.reply.send(Resolution { action, apply_to_all });
        }
    }

    /// Handles a key for `overlay`; returns the overlay to keep open.
    pub(super) fn overlay_key(&mut self, overlay: Overlay, press: KeyPress) -> Option<Overlay> {
        let key = press.plain();
        let is_esc = key == Some(Key::Esc);
        match overlay {
            Overlay::Help => None,
            Overlay::Commands(palette) => self.palette_key(palette, press),
            Overlay::Input(mut dialog) => {
                if let InputPurpose::PropsEdit { row, state } = &dialog.purpose {
                    let (row, state) = (*row, (**state).clone());
                    if is_esc {
                        self.overlay = Some(Overlay::Choose(Self::properties_dialog(state, 0)));
                        return self.overlay.take();
                    }
                    if key == Some(Key::Enter) {
                        let text = dialog.field.text().to_owned();
                        self.properties_typed(row, state, &text);
                        return self.overlay.take();
                    }
                }
                let back = dialog.purpose.settings_screen().cloned().map(Overlay::Settings);
                if is_esc {
                    if let InputPurpose::ArchivePassword(container) = &dialog.purpose {
                        self.password_declined.insert(container.to_string());
                    }
                    return back;
                }
                if key == Some(Key::Enter) {
                    self.submit_input(dialog);
                    return back;
                }
                if let InputPurpose::PackInto(paths) = &dialog.purpose
                    && press.chord.ctrl
                    && press.chord.key == Key::Char('o')
                {
                    // The advanced options: the typed name picks the format.
                    self.ask_pack_form(paths.clone(), dialog.field.text());
                    return self.overlay.take();
                }
                if matches!(dialog.purpose, InputPurpose::CopyTo(_) | InputPurpose::MoveTo(_))
                    && press.chord.ctrl
                    && press.chord.key == Key::Char('n')
                    && dialog.destinations.0 > 1
                {
                    self.next_destination(&mut dialog);
                    return Some(Overlay::Input(dialog));
                }
                if key == Some(Key::F(1))
                    && let Some((title, text)) = crate::help::input_help(&dialog.purpose)
                {
                    let mut help = MessageDialog::help(&title, text);
                    help.then = Some(dialog);
                    help.back = true;
                    return Some(Overlay::Message(help));
                }
                if dialog.purpose == InputPurpose::InstallServe {
                    if press.chord.ctrl && press.chord.key == Key::Char('t') {
                        self.test_install(dialog);
                        return None;
                    }
                    if press.chord.key == Key::F(1) {
                        self.explain_install(dialog);
                        return None;
                    }
                }
                if dialog.field.handle(&press) && dialog.purpose == InputPurpose::InstallServe {
                    dialog.preview =
                        crate::install::hints(dialog.field.text(), &*self.context.remotes)
                }
                Some(Overlay::Input(dialog))
            }
            Overlay::Confirm(dialog) => {
                let enter = key == Some(Key::Enter);
                let yes = matches!(press.text, Some('y' | 'Y')) || (enter && !dialog.default_no());
                let no = is_esc
                    || matches!(press.text, Some('n' | 'N'))
                    || (enter && dialog.default_no());
                if yes {
                    self.confirmed(dialog.purpose);
                    None
                } else if no {
                    if let ConfirmPurpose::PluginAsk(reply, _) = &dialog.purpose {
                        reply.send(serde_json::Value::Bool(false));
                    }
                    // Declining to uninstall leaves the plugin list open.
                    if matches!(dialog.purpose, ConfirmPurpose::UninstallPlugin(_)) {
                        self.plugin_uninstall_declined();
                    }
                    match dialog.purpose {
                        ConfirmPurpose::ReplaceScript(form, state) => {
                            self.script_form_again(*form, *state)
                        }
                        ConfirmPurpose::Forget(Forget::Script(_)) => self.open_scripts(),
                        _ => {}
                    }
                    self.overlay.take()
                } else {
                    Some(Overlay::Confirm(dialog))
                }
            }
            Overlay::Choose(mut dialog) => {
                let page = self.page.max(1) as isize;
                if let Some(keep) = self.choose_extra_key(&mut dialog, &press) {
                    return keep.then_some(Overlay::Choose(dialog));
                }
                if key == Some(Key::F(1))
                    && let Some((title, text)) =
                        crate::help::choose_help(&dialog.purpose, dialog.cursor)
                {
                    let mut help = MessageDialog::help(&title, text);
                    help.then_choose = Some(Box::new(dialog));
                    help.back = true;
                    return Some(Overlay::Message(help));
                }
                match key {
                    Some(Key::Up) => dialog.move_cursor(-1),
                    Some(Key::Down) => dialog.move_cursor(1),
                    Some(Key::PageUp) => dialog.move_cursor(-page),
                    Some(Key::PageDown) => dialog.move_cursor(page),
                    Some(Key::Home) => dialog.cursor = 0,
                    Some(Key::End) => dialog.move_cursor(isize::MAX),
                    // A digit picks that answer of a clarifying question.
                    _ if matches!(dialog.purpose, ChoosePurpose::AiQuestion { .. })
                        && press.text.is_some_and(|c| {
                            c.to_digit(10)
                                .is_some_and(|d| d >= 1 && (d as usize) <= dialog.items.len())
                        }) =>
                    {
                        dialog.cursor =
                            press.text.and_then(|c| c.to_digit(10)).unwrap_or(1) as usize - 1;
                        self.chosen(dialog);
                        return self.overlay.take();
                    }
                    Some(Key::Enter) => {
                        self.chosen(dialog);
                        return None;
                    }
                    Some(Key::Esc) => {
                        if matches!(dialog.purpose, ChoosePurpose::SearchResults(_)) {
                            return self.search_results_escape(dialog);
                        }
                        if let Some(cancel) = self.search_cancel.take() {
                            cancel.cancel();
                        }
                        if let ChoosePurpose::AiQuestion { helper, .. } = dialog.purpose {
                            return Some(self.ai_helper_target_back(helper.target));
                        }
                        if let ChoosePurpose::InsertPlaceholder { form, paths, .. } = dialog.purpose
                        {
                            self.show_rename_form(*form, paths);
                            return self.overlay.take();
                        }
                        if let ChoosePurpose::ScriptFunctions { form, .. } = dialog.purpose {
                            return Some(Overlay::Form(*form));
                        }
                        if let ChoosePurpose::SavedMasks { form, back, .. } = dialog.purpose {
                            self.show_form_for(*form, *back);
                            return self.overlay.take();
                        }
                        if let ChoosePurpose::Font { screen, .. }
                        | ChoosePurpose::Editor { screen, .. } = dialog.purpose
                        {
                            return Some(Overlay::Settings(*screen));
                        }
                        return None;
                    }
                    Some(Key::Delete)
                        if matches!(&dialog.purpose, ChoosePurpose::Drives(drives)
                            if drives.get(dialog.cursor).is_some_and(|d| d.saved)) =>
                    {
                        if let ChoosePurpose::Drives(drives) = &dialog.purpose {
                            let drive = &drives[dialog.cursor];
                            return Some(forget_question(
                                Forget::Connection(drive.name.clone(), drive.location.clone()),
                                format!("Remove the saved connection \"{}\"?", drive.name),
                            ));
                        }
                    }
                    _ => {}
                }
                Some(Overlay::Choose(dialog))
            }
            Overlay::Message(dialog) if dialog.back_to_settings.is_some() => match key {
                Some(Key::Enter | Key::Esc) => {
                    dialog.back_to_settings.map(|s| Overlay::Settings(*s))
                }
                _ => Some(Overlay::Message(dialog)),
            },
            Overlay::Message(dialog)
                if press.chord.key == Key::Char('c')
                    && !press.chord.alt
                    && (press.chord.ctrl || press.text.is_some())
                    && (!dialog.back_stash || dialog.title == crate::dialogs::CONNECTION_TEST)
                    && dialog.can_copy() =>
            {
                // The log of a window (an install, a test) goes to the
                // clipboard as the text shown.
                self.copy_text(dialog.lines.join("\n"), "the log");
                Some(Overlay::Message(dialog))
            }
            Overlay::Message(dialog) if dialog.back_stash => match key {
                Some(Key::Enter | Key::Esc) => self.stash.take(),
                _ => Some(Overlay::Message(dialog)),
            },
            Overlay::Message(dialog) => match key {
                Some(Key::Enter) => dialog
                    .then
                    .map(Overlay::Input)
                    .or(dialog.then_choose.map(|list| Overlay::Choose(*list))),
                // A help or details window opened from a list: back to the list.
                Some(Key::Esc | Key::Left) if dialog.back && dialog.then_choose.is_some() => {
                    dialog.then_choose.map(|list| Overlay::Choose(*list))
                }
                Some(Key::Esc) => None,
                _ => Some(Overlay::Message(dialog)),
            },
            Overlay::Text(w) => self.text_key(w, press),
            Overlay::Viewer(mut viewer) => {
                let page = self.page.max(1);
                let ipage = page as isize;
                if let Some(source) = viewer_picture_key(&mut viewer, key, press.text) {
                    let path = viewer.path.clone();
                    self.overlay = Some(Overlay::Viewer(viewer));
                    self.render_picture(path, false, source);
                    return self.overlay.take();
                }
                if viewer.shows_image() && viewer_zoom_key(&mut viewer, key, press.text) {
                    return Some(Overlay::Viewer(viewer));
                }
                if key == Some(Key::Enter)
                    && let Some(run) = viewer.sync.take()
                {
                    self.run_sync(*run);
                    return None;
                }
                if let Some(keep) = self.viewer_select_key(&mut viewer, &press, page) {
                    let _ = keep;
                    return Some(Overlay::Viewer(viewer));
                }
                if key == Some(Key::F(1)) {
                    let mut help = MessageDialog::help("Viewer", crate::help::viewer_lines());
                    help.back_stash = true;
                    self.stash = Some(Overlay::Viewer(viewer));
                    return Some(Overlay::Message(help));
                }
                match (key, press.text) {
                    (Some(Key::Esc | Key::F(3) | Key::F(10)), _) | (_, Some('q')) => {
                        return self.results_back.take().map(Overlay::Choose);
                    }
                    (Some(Key::Up), _) => viewer.scroll_by(-1, page),
                    (Some(Key::Down), _) => viewer.scroll_by(1, page),
                    (Some(Key::PageUp), _) => viewer.scroll_by(-ipage, page),
                    (Some(Key::PageDown | Key::Space), _) => viewer.scroll_by(ipage, page),
                    (Some(Key::Home), _) => viewer.scroll = 0,
                    (Some(Key::End), _) => viewer.scroll_by(isize::MAX, page),
                    (_, Some('n')) if viewer.diff.is_some() => viewer.jump_change(1),
                    (_, Some('p')) if viewer.diff.is_some() => viewer.jump_change(-1),
                    (Some(Key::F(4)), _) if viewer.is_text_file() => {
                        let path = viewer.path.clone();
                        self.edit_in_window(path);
                        return Some(Overlay::Viewer(viewer));
                    }
                    (Some(Key::F(4)), _) | (_, Some('h')) => viewer.toggle_hex(),
                    (Some(Key::F(2)), _) | (_, Some('w')) => viewer.wrap = !viewer.wrap,
                    _ => {}
                }
                Some(Overlay::Viewer(viewer))
            }
            Overlay::Jobs(mut view) => {
                if is_esc || self.context.keymap.action_for(&press.chord) == Some(Action::Jobs) {
                    return None;
                }
                if key == Some(Key::F(1)) {
                    let mut help = MessageDialog::help("Transfer queue", crate::help::jobs_lines());
                    help.back_stash = true;
                    self.stash = Some(Overlay::Jobs(view));
                    return Some(Overlay::Message(help));
                }
                let last = self.jobs.len().saturating_sub(1);
                let selected = self.jobs.get(view.cursor).map(|j| j.id);
                let result = match (key, press.text, selected) {
                    (Some(Key::Up), _, _) => {
                        view.cursor = view.cursor.saturating_sub(1);
                        Ok(())
                    }
                    (Some(Key::Down), _, _) => {
                        view.cursor = (view.cursor + 1).min(last);
                        Ok(())
                    }
                    (_, Some('p'), Some(id)) => self.manager.pause(id),
                    (_, Some('r'), Some(id)) => self.manager.resume(id),
                    (Some(Key::Delete), _, Some(id)) | (_, Some('c'), Some(id)) => {
                        self.manager.cancel(id)
                    }
                    (_, Some('+'), Some(id)) => {
                        let priority = self.jobs[view.cursor].spec.priority + 1;
                        self.manager.set_priority(id, priority)
                    }
                    (_, Some('-'), Some(id)) => {
                        let priority = self.jobs[view.cursor].spec.priority - 1;
                        self.manager.set_priority(id, priority)
                    }
                    (_, Some(']'), Some(id)) => self
                        .manager
                        .job_parallelism(id)
                        .and_then(|n| self.manager.set_parallelism(id, n + 1)),
                    (_, Some('['), Some(id)) => self
                        .manager
                        .job_parallelism(id)
                        .and_then(|n| self.manager.set_parallelism(id, n.saturating_sub(1))),
                    (_, Some('a'), Some(id)) => {
                        let auto = self.jobs[view.cursor].spec.options.auto_parallelism;
                        self.manager.set_auto_parallelism(id, !auto)
                    }
                    (_, Some('x'), _) => self.manager.purge_finished().map(|_| ()),
                    _ => Ok(()),
                };
                if let Err(e) = result {
                    self.set_error(e.to_string());
                }
                self.refresh_jobs();
                view.cursor = view.cursor.min(self.jobs.len().saturating_sub(1));
                Some(Overlay::Jobs(view))
            }
            Overlay::Settings(screen) => self.settings_key(screen, press),
            Overlay::Form(dialog) => match dialog.purpose.clone() {
                crate::dialogs::FormPurpose::Plugin(reply, fields) => {
                    self.plugin_form_key(dialog, reply, fields, press)
                }
                crate::dialogs::FormPurpose::Mask => self.mask_form_key(dialog, press),
                crate::dialogs::FormPurpose::Script(state) => {
                    self.script_form_key(dialog, state, press)
                }
                crate::dialogs::FormPurpose::Search => self.search_form_key(dialog, press),
                crate::dialogs::FormPurpose::Pack(paths) => {
                    self.pack_form_key(dialog, paths, press)
                }
                crate::dialogs::FormPurpose::Export => self.export_form_key(dialog, press),
                crate::dialogs::FormPurpose::Import => self.import_form_key(dialog, press),
                crate::dialogs::FormPurpose::ExportSettings => {
                    self.export_settings_form_key(dialog, press)
                }
                crate::dialogs::FormPurpose::Connection(state) => {
                    self.connection_form_key(dialog, state, press)
                }
                crate::dialogs::FormPurpose::Rename(paths) => {
                    self.rename_form_key(dialog, paths, press)
                }
                crate::dialogs::FormPurpose::TemplateText(ask) => {
                    self.template_text_key(dialog, *ask, press)
                }
                crate::dialogs::FormPurpose::AiHelper(helper) => {
                    self.ai_helper_key(dialog, *helper, press)
                }
            },
        }
    }
}
