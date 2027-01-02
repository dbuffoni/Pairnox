//! The declaration of the `Commander` QML object for cxx-qt, which
//! generates the C++ glue from it. The glue is `unsafe` code by nature, so
//! this module alone allows it; the implementation is in [`crate::bridge`].

use crate::bridge::CommanderRust;

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        /// Qt's string type.
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        /// The application, as seen from QML.
        #[qobject]
        #[qml_element]
        #[qproperty(QString, screen)]
        #[qproperty(bool, running)]
        #[qproperty(QString, clipboard)]
        #[qproperty(i32, clipboard_seq)]
        #[qproperty(i32, paste_seq)]
        #[qproperty(QString, screenshot)]
        #[qproperty(i32, window_width)]
        #[qproperty(i32, window_height)]
        type Commander = super::CommanderRust;

        /// Creates the application; call once, when the window is ready.
        /// `fonts` are the installed font families, one per line.
        #[qinvokable]
        fn start(self: Pin<&mut Commander>, fonts: &QString);

        /// A key press: `event.key`, `event.text` and `event.modifiers`.
        #[qinvokable]
        fn key(self: Pin<&mut Commander>, key: i32, text: &QString, modifiers: i32);

        /// Text pasted from the system clipboard (Ctrl+V).
        #[qinvokable]
        fn paste(self: Pin<&mut Commander>, text: &QString);

        /// Ctrl, Alt and Shift as held (`Qt::KeyboardModifier` bits): the
        /// function key bar shows what those combinations do.
        #[qinvokable]
        fn modifiers(self: Pin<&mut Commander>, modifiers: i32);

        /// A menu command, by command id.
        #[qinvokable]
        fn perform(self: Pin<&mut Commander>, id: &QString);

        /// A click in the command list: a category button or a command row.
        #[qinvokable]
        fn pick(self: Pin<&mut Commander>, what: &QString, index: i32);

        /// A click on the control `id` of a form: `line` and `column` are
        /// screen columns into its text (a wide character takes two).
        #[qinvokable]
        fn form_click(self: Pin<&mut Commander>, id: &QString, line: i32, column: i32);

        /// The mouse, button held, over the text control `id` of a form.
        #[qinvokable]
        fn form_drag(self: Pin<&mut Commander>, id: &QString, line: i32, column: i32);

        /// A double click on the text control `id` of a form: selects a word.
        #[qinvokable]
        fn form_word(self: Pin<&mut Commander>, id: &QString, line: i32, column: i32);

        /// The mouse, button held, over the field of a question.
        #[qinvokable]
        fn input_drag(self: Pin<&mut Commander>, column: i32);

        /// A double click in the field of a question: selects a word.
        #[qinvokable]
        fn input_word(self: Pin<&mut Commander>, column: i32);

        /// A click on an option of a form (`back`: the value before).
        #[qinvokable]
        fn form_step(self: Pin<&mut Commander>, id: &QString, back: bool);

        /// A click on a row of a list of a form (`toggle`: a double click).
        #[qinvokable]
        fn form_row(self: Pin<&mut Commander>, id: &QString, row: i32, toggle: bool);

        /// A click on a tab of a form.
        #[qinvokable]
        fn form_tab(self: Pin<&mut Commander>, tab: i32);

        /// The window's image loader failed on the picture of the viewer
        /// (the quick view when `quick`): the program decodes it itself.
        #[qinvokable]
        fn picture_failed(self: Pin<&mut Commander>, quick: bool);

        /// A press in the text of the viewer (the quick view when `quick`) at
        /// character `column` of visible line `row`; `count` 1, 2 (word), 3 (line).
        #[qinvokable]
        fn viewer_press(self: Pin<&mut Commander>, quick: bool, row: i32, column: i32, count: i32);

        /// The pointer moved with the button held; `row` < 0 above the text,
        /// >= `visible` below it (the text scrolls).
        #[qinvokable]
        fn viewer_drag(
            self: Pin<&mut Commander>,
            quick: bool,
            row: i32,
            column: i32,
            visible: i32,
        );

        /// The button was let go in the text of the viewer.
        #[qinvokable]
        fn viewer_release(self: Pin<&mut Commander>, quick: bool);

        /// A click in the field of a question, `column` screen columns in.
        #[qinvokable]
        fn input_click(self: Pin<&mut Commander>, column: i32);

        /// A click in the field of the quick filter bar, at character `column`.
        #[qinvokable]
        fn filter_click(self: Pin<&mut Commander>, column: i32);

        /// The mouse dragged over the field of the quick filter bar: selects.
        #[qinvokable]
        fn filter_drag(self: Pin<&mut Commander>, column: i32);

        /// A double click in the field of the quick filter bar: selects the word.
        #[qinvokable]
        fn filter_word(self: Pin<&mut Commander>, column: i32);

        /// A click on an option of the quick filter bar (0 regex, 1 type).
        #[qinvokable]
        fn filter_option(self: Pin<&mut Commander>, option: i32);

        /// The wheel over a dialog.
        #[qinvokable]
        fn scroll_overlay(self: Pin<&mut Commander>, lines: i32);

        /// A click on a row of a panel (side 0 or 1, row from the first shown).
        #[qinvokable]
        fn click_row(self: Pin<&mut Commander>, side: i32, row: i32);

        /// A click on a stacked panel that is not the one in front.
        #[qinvokable]
        fn focus_pane(self: Pin<&mut Commander>, side: i32, index: i32);

        /// How many stacked panels of a side fit and how many rows each shows.
        #[qinvokable]
        fn stack_size(self: Pin<&mut Commander>, side: i32, fit: i32, rows: i32);

        /// How far down the text of a dialog is, in rows: after the wheel,
        /// or when the keys asked for more than there is.
        #[qinvokable]
        fn dialog_scrolled(self: Pin<&mut Commander>, rows: i32);

        /// The wheel over a panel.
        #[qinvokable]
        fn scroll_rows(self: Pin<&mut Commander>, side: i32, lines: i32);

        /// A row dragged from one panel onto the other.
        #[qinvokable]
        fn drag_rows(self: Pin<&mut Commander>, from: i32, row: i32, to: i32);

        /// Files dropped on a panel from another program (`file:` URLs, one
        /// per line).
        #[qinvokable]
        fn drop_files(self: Pin<&mut Commander>, side: i32, urls: &QString);

        /// A row dragged out of the window: starts the system drag with the
        /// files (the whole selection when the row is selected). `false`
        /// when it carries no local file.
        #[qinvokable]
        fn start_drag(
            self: Pin<&mut Commander>,
            urls: &QString,
            internal: &QString,
            label: &QString,
        ) -> bool;

        /// The window's size when it is closed, kept for the next start.
        #[qinvokable]
        fn remember_window(self: Pin<&mut Commander>, width: i32, height: i32);

        /// Ends the application.
        #[qinvokable]
        fn quit(self: Pin<&mut Commander>);

        /// How many rows fit in a panel and in the viewer.
        #[qinvokable]
        fn resize(self: Pin<&mut Commander>, rows: i32, viewer_rows: i32, columns: i32);
    }

    impl cxx_qt::Threading for Commander {}
}

unsafe extern "C" {
    fn pnxr_set_window_icon(data: *const u8, length: u64);
    fn pnxr_use_consistent_style();
    fn pnxr_clipboard_set_files(paths: *const u8, length: u64, cut: bool);
    fn pnxr_clipboard_files(cut: *mut bool) -> u64;
    fn pnxr_start_drag(
        urls: *const u8,
        urls_length: u64,
        internal: *const u8,
        internal_length: u64,
        label: *const u8,
        label_length: u64,
    ) -> i32;
    fn pnxr_clipboard_files_text(out: *mut u8);
    fn pnxr_load_bundled_fonts();
    fn pnxr_send_mouse(kind: i32, x: i32, y: i32);
    fn pnxr_item_point(
        name: *const std::ffi::c_char,
        dx: i32,
        dy: i32,
        x: *mut i32,
        y: *mut i32,
    ) -> bool;
}

/// What a self-test mouse step does at a point of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseStep {
    /// Left button down.
    Press = 0,
    /// Move with the left button down.
    Move = 1,
    /// Left button up.
    Release = 2,
    /// Second click of a double click (button down, then up).
    DoubleClick = 3,
}

/// Sends a real mouse event to the window, as Qt would deliver one from the
/// system: it goes through the QML mouse areas, unlike the form calls.
pub fn send_mouse(step: MouseStep, x: i32, y: i32) {
    // SAFETY: plain integers; the C++ function does nothing without a window.
    unsafe { pnxr_send_mouse(step as i32, x, y) }
}

/// Loads the fonts that are part of the program; call after the application
/// exists and before the fonts of the settings are listed or used.
pub fn load_bundled_fonts() {
    // SAFETY: the C++ function takes no arguments and only adds fonts to
    // Qt's font database from the resources of the program.
    unsafe { pnxr_load_bundled_fonts() }
}

/// Picks the Quick Controls style that has one palette (on Windows only);
/// call before the first window is loaded.
pub fn use_consistent_style() {
    // SAFETY: the C++ function takes no arguments and only sets an
    // environment variable of the process, before any other thread uses it.
    unsafe { pnxr_use_consistent_style() }
}

/// Adds a size (a PNG) to the icon of every window of the application.
pub fn add_window_icon(png: &[u8]) {
    // SAFETY: the pointer and length describe `png`, which outlives the call;
    // Qt copies what it needs.
    unsafe { pnxr_set_window_icon(png.as_ptr(), png.len() as u64) }
}

/// Where the point (`dx`, `dy`) of the QML item called `name` is, in window pixels.
pub fn item_point(name: &str, dx: i32, dy: i32) -> Option<(i32, i32)> {
    let name = std::ffi::CString::new(name).ok()?;
    let (mut x, mut y) = (0, 0);
    // SAFETY: `name` is a C string that outlives the call; `x` and `y` are
    // valid for writes.
    unsafe { pnxr_item_point(name.as_ptr(), dx, dy, &mut x, &mut y) }.then_some((x, y))
}

/// Puts files on the system clipboard (copied, or cut with the cut marker of
/// the desktop), so that file managers can paste them.
pub fn set_clipboard_files(paths: &[std::path::PathBuf], cut: bool) {
    let text = paths.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("\n");
    // SAFETY: the pointer and length describe `text`, which outlives the call;
    // Qt copies what it needs.
    unsafe { pnxr_clipboard_set_files(text.as_ptr(), text.len() as u64, cut) }
}

/// Starts dragging local files (`file:` URLs, one per line) out of the
/// window; `internal` is what a drop on the other panel needs. `true` when a
/// drag was started.
pub fn start_drag(urls: &str, internal: &str, label: &str) -> bool {
    // SAFETY: each pointer and length describe a string that outlives the
    // call; Qt copies what it needs before the call returns.
    unsafe {
        pnxr_start_drag(
            urls.as_ptr(),
            urls.len() as u64,
            internal.as_ptr(),
            internal.len() as u64,
            label.as_ptr(),
            label.len() as u64,
        ) != 0
    }
}

/// The local files on the system clipboard (put there by a file manager or
/// by this program) and whether they were cut.
pub fn clipboard_files() -> Option<(Vec<std::path::PathBuf>, bool)> {
    let mut cut = false;
    // SAFETY: `cut` is valid for writes; the second call fills a buffer of
    // exactly the length the first one reported.
    let length = unsafe { pnxr_clipboard_files(&mut cut) } as usize;
    if length == 0 {
        return None;
    }
    let mut buffer = vec![0u8; length];
    unsafe { pnxr_clipboard_files_text(buffer.as_mut_ptr()) };
    let text = String::from_utf8_lossy(&buffer).into_owned();
    let paths: Vec<_> =
        text.lines().filter(|l| !l.is_empty()).map(std::path::PathBuf::from).collect();
    (!paths.is_empty()).then_some((paths, cut))
}
