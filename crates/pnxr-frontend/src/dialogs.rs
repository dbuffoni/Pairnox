//! The state of every overlay window: dialogs, menu, help, viewer, jobs.
//!
//! Overlays only hold data. What happens when one is confirmed is decided in
//! `app.rs`, by matching on the dialog's *purpose*.

use pnxr_config::{Action, Category, ExportBundle};
use pnxr_ops::Conflict;
use pnxr_ops::Resolution;
use pnxr_vfs::VfsPath;
use tokio::sync::oneshot;

use crate::input::TextField;
use crate::settings::{Field, SettingsScreen};
use crate::viewer::Viewer;

/// Where the answer of a dialog a plugin asked for goes. The
/// plugin waits for it on a thread of its own. Letting the dialog go without
/// answering (Esc, or any other window taking its place) answers `null`:
/// the user cancelled.
#[derive(Clone)]
pub struct PluginReply(std::sync::Arc<ReplyInner>);

struct ReplyInner {
    sender: std::sync::Mutex<Option<std::sync::mpsc::Sender<serde_json::Value>>>,
}

impl Drop for ReplyInner {
    fn drop(&mut self) {
        if let Some(sender) = self.sender.get_mut().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = sender.send(serde_json::Value::Null);
        }
    }
}

impl PluginReply {
    /// A reply that sends its answer to `sender`.
    pub fn new(sender: std::sync::mpsc::Sender<serde_json::Value>) -> Self {
        PluginReply(std::sync::Arc::new(ReplyInner { sender: std::sync::Mutex::new(Some(sender)) }))
    }

    /// Answers; later answers are ignored.
    pub fn send(&self, answer: serde_json::Value) {
        let sender = self.0.sender.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(sender) = sender {
            let _ = sender.send(answer);
        }
    }
}

impl std::fmt::Debug for PluginReply {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PluginReply")
    }
}

impl PartialEq for PluginReply {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for PluginReply {}

/// A field of a form a plugin asked for: its name for the answer and what
/// kind of value it gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginField {
    /// The name the answer uses.
    pub name: String,
    /// The control's id (the name, kept for the life of the program).
    pub id: &'static str,
    /// `text`, `password`, `number`, `checkbox`, `select` or `note`.
    pub kind: String,
}

/// The window drawn over the panels, if any.
#[derive(Debug)]
pub enum Overlay {
    /// F1: the main shortcuts.
    Help,
    /// F9: the menu bar.
    Commands(crate::commands::CommandPalette),
    /// A one-line question.
    Input(InputDialog),
    /// A yes/no question.
    Confirm(ConfirmDialog),
    /// Pick one item from a list.
    Choose(ChooseDialog),
    /// Information to read and dismiss.
    Message(MessageDialog),
    /// F3: the file viewer.
    Viewer(Viewer),
    /// A text file in the text window: View (F3), Edit (F4), New.
    Text(Box<crate::textwin::TextWindow>),
    /// Ctrl+J: the transfer queue.
    Jobs(JobsView),
    /// Ctrl+,: options and shortcuts.
    Settings(SettingsScreen),
    /// Several controls at once.
    Form(FormDialog),
}

/// A row of the saved masks list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaskRow {
    /// A ready-made mask, by its place in `masks::PRESETS`.
    Ready(usize),
    /// A mask of the user's, by its place in the settings.
    Mine(usize),
}

/// A form and what it is for.
#[derive(Debug, Clone)]
pub struct FormDialog {
    /// The controls and their state.
    pub form: crate::form::Form,
    /// What Enter does with it.
    pub purpose: FormPurpose,
}

/// What a form is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormPurpose {
    /// A form a plugin asked for (`form(...)`): the reply and its fields.
    Plugin(PluginReply, Vec<PluginField>),
    /// Select, Unselect and Keep only by mask.
    Mask,
    /// Multi-rename of these items.
    Rename(Vec<VfsPath>),
    /// Advanced Pack of these items.
    Pack(Vec<VfsPath>),
    /// Export the listing.
    Export,
    /// Import settings.
    Import,
    /// Export settings.
    ExportSettings,
    /// Add or edit a connection.
    Connection(Box<ConnectionState>),
    /// Search below the folder of the active panel.
    Search,
    /// The text a replace, remove or regular expression of a rename template
    /// needs; the finished placeholder goes into the template.
    TemplateText(Box<TemplateText>),
    /// The AI helper dialog, for a target form.
    AiHelper(Box<AiHelper>),
    /// Edit a script: Code, Metadata and Sandbox test.
    Script(Box<ScriptState>),
}

/// What the script form remembers besides its controls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptState {
    /// The file being edited; `None` for a script not saved yet.
    pub file: Option<std::path::PathBuf>,
    /// What the command is known by now (the `id` of the header or the file
    /// name); kept when the file is renamed.
    pub id: String,
    /// The sandbox test in progress, by its number.
    pub testing: Option<u64>,
}

/// What the connection form remembers besides its controls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionState {
    /// The connection being edited (name, location), if any.
    pub edit: Option<(String, String)>,
    /// The name the address suggested, to keep it up while it is not changed.
    pub suggested: String,
    /// The address as the form last read it.
    pub address: String,
    /// The test in progress, by its number.
    pub testing: Option<u64>,
}

/// The small prompt that finishes a `{name replace A with B}` placeholder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateText {
    /// The rename form it goes into.
    pub form: crate::form::Form,
    /// The items being renamed.
    pub paths: Vec<VfsPath>,
    /// `name`, `ext`… the placeholder starts with.
    pub source: String,
    /// `replace`, `remove` or `regex`.
    pub change: String,
}

/// What the AI helper fills.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiTarget {
    /// The Select by mask form.
    Mask(Box<crate::form::Form>),
    /// The Multi-rename form, and the items it renames.
    Rename(Box<crate::form::Form>, Vec<VfsPath>),
    /// The Search form.
    Search(Box<crate::form::Form>),
    /// The script form (create or change with AI).
    Script(Box<crate::form::Form>, Box<ScriptState>),
}

/// The state of the AI helper dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiHelper {
    /// The form the answer goes to (and Esc goes back to).
    pub target: AiTarget,
    /// The request in progress, by its number.
    pub asking: Option<u64>,
    /// Which earlier request is shown (Up and Down).
    pub history: Option<usize>,
    /// The clarifying questions answered so far (question, answer).
    pub asked: Vec<(String, String)>,
    /// The request as first written, kept while questions are asked.
    pub original: String,
    /// Refine (true) or Clean and generate, kept while questions are asked.
    pub refine: Option<bool>,
}

/// What typed S3 keys are used for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum S3Next {
    /// Open (or test) the saved connection at `uri` with them.
    Open {
        /// Its location.
        uri: String,
        /// Test it instead of opening it.
        test: bool,
    },
}

/// What an [`InputDialog`] is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputPurpose {
    /// A line of text a plugin asked for (`prompt(...)`).
    PluginAsk(PluginReply),
    /// The name to save the mask form's content under.
    SaveMask(Box<crate::form::Form>, Box<FormPurpose>),
    /// The new name of a saved mask (its place in the settings).
    RenameMask(usize, Box<crate::form::Form>, Box<FormPurpose>),
    /// The address of a plugin repository to add.
    AddPluginRepo,
    /// The address of the official catalogue (empty: the built-in one).
    OfficialCatalogUrl,
    /// The short name of the bottom bar button of the command with this id.
    FunctionKeyName(String),
    /// Copy these items to the typed location.
    CopyTo(Vec<VfsPath>),
    /// Move these items to the typed location.
    MoveTo(Vec<VfsPath>),
    /// Create a folder with the typed name.
    MakeDir,
    /// Rename this item.
    Rename(VfsPath),
    /// Open the typed location.
    GoTo,
    /// The name a connection that was just made is saved under (the
    /// location is `uri`).
    NameConnection {
        /// The location.
        uri: String,
    },
    /// The access key ID of an S3 connection...
    S3AccessKey {
        /// What the keys are for.
        next: S3Next,
    },
    /// ...then its secret access key.
    S3Secret {
        /// What the keys are for.
        next: S3Next,
        /// The access key ID just typed.
        access: String,
    },
    /// The password of a connection that asks for it every time.
    ConnectionOpen {
        /// Its location.
        uri: String,
        /// Test it instead of opening it.
        test: bool,
    },
    /// A new name for a saved connection (F2 in the drive list).
    RenameConnection {
        /// The name now.
        name: String,
        /// Its location.
        uri: String,
    },
    /// The message of a Git commit in this folder.
    GitCommit(std::path::PathBuf),
    /// Pack these items into the typed archive.
    PackInto(Vec<VfsPath>),
    /// The password of an encrypted archive (the container file).
    ArchivePassword(VfsPath),
    /// Change the dates and permissions of these items.
    Attributes(Vec<VfsPath>),
    /// A value typed for a row of the Properties dialog, which opens again.
    PropsEdit {
        /// The row.
        row: crate::properties::PropRow,
        /// The dialog's state.
        state: Box<crate::properties::PropsState>,
    },
    /// A typed value for an option of the settings screen, which opens
    /// again afterwards.
    SettingValue {
        /// The option.
        field: Field,
        /// The screen to go back to.
        screen: Box<SettingsScreen>,
    },
    /// Send the settings to the typed machine (from the settings screen).
    SendSettings(Box<SettingsScreen>),
    /// Fetch the settings of the typed machine (from the settings screen).
    FetchSettings(Box<SettingsScreen>),
    /// Install `pnxr serve` on the typed server.
    InstallServe,
    /// The folder to put the `pnxr` command in.
    InstallCommandFolder,
    /// The API key of this AI provider, and what to do once it is saved.
    AiKey {
        /// The provider.
        provider: String,
        /// What comes next.
        then: crate::app::AiThen,
    },
    /// A text of this AI provider.
    AiProviderField {
        /// The provider.
        provider: String,
        /// Which text.
        field: crate::app::AiField,
    },
    /// The `sudo` password of the server, to turn lingering on; the text is
    /// the install it belongs to (the install is run again with it).
    InstallLinger(String),
}

impl InputPurpose {
    /// How many rows under the field the question reserves for what is
    /// written there while typing (examples, what was understood, the new
    /// names): the window keeps its size whatever is shown. At least one,
    /// for the error that may come after Enter.
    pub fn preview_rows(&self) -> usize {
        match self {
            InputPurpose::InstallServe => 10,
            InputPurpose::AiKey { .. } => 11,
            _ => 1,
        }
    }

    /// Whether the answer is a place (a path or an address), shown whole
    /// under the field when it does not fit in it.
    pub fn is_path(&self) -> bool {
        matches!(
            self,
            InputPurpose::CopyTo(_)
                | InputPurpose::MoveTo(_)
                | InputPurpose::GoTo
                | InputPurpose::PackInto(_)
        )
    }

    /// The settings screen a dialog opened from, to go back to.
    pub fn settings_screen(&self) -> Option<&SettingsScreen> {
        match self {
            InputPurpose::SettingValue { screen, .. }
            | InputPurpose::SendSettings(screen)
            | InputPurpose::FetchSettings(screen) => Some(screen),
            _ => None,
        }
    }
}

/// A one-line question.
#[derive(Debug, Clone)]
pub struct InputDialog {
    /// Window title.
    pub title: String,
    /// Text above the field.
    pub prompt: String,
    /// The answer being typed.
    pub field: TextField,
    /// What the answer is for.
    pub purpose: InputPurpose,
    /// Lines shown below the field, updated while typing (the new names
    /// of a multi-rename).
    pub preview: Vec<String>,
    /// A password: shown as dots.
    pub secret: bool,
    /// For copy and move: how many panels could be the destination (0 when
    /// there is only one, so there is nothing to pick) and which one the
    /// field shows now, counted in [`Workspace::other_panels`] order.
    ///
    /// [`Workspace::other_panels`]: pnxr_panel::Workspace::other_panels
    pub destinations: (usize, usize),
}

impl InputDialog {
    /// A dialog with `initial` text in the field.
    pub fn new(title: &str, prompt: &str, initial: &str, purpose: InputPurpose) -> Self {
        InputDialog {
            title: title.to_owned(),
            prompt: prompt.to_owned(),
            field: TextField::new(initial),
            purpose,
            preview: Vec::new(),
            secret: false,
            destinations: (0, 0),
        }
    }

    /// What Enter does in this question, when it is clear (`rename`,
    /// `copy`, `move`, `go`, `create`); `OK` for a generic prompt, such as
    /// the value of a setting.
    pub fn verb(&self) -> &'static str {
        match &self.purpose {
            InputPurpose::Rename(_) => "rename",
            InputPurpose::CopyTo(_) => "copy",
            InputPurpose::MoveTo(_) => "move",
            InputPurpose::GoTo => "go",
            InputPurpose::MakeDir => "create",
            InputPurpose::PackInto(_) => "pack",
            InputPurpose::GitCommit(_) => "commit",
            _ => "OK",
        }
    }

    /// The keys shown under the field (the `prompt` row of the footer rule):
    /// Enter with its verb, `Ctrl+U: clear`, the keys this question adds,
    /// `F1: help` where it has a help page, then Esc.
    pub fn hint(&self) -> String {
        let mut extra: Vec<&str> = Vec::new();
        match &self.purpose {
            InputPurpose::PackInto(_) => extra.push("Ctrl+O: more options"),
            InputPurpose::InstallServe => extra.push("Ctrl+T: test"),
            InputPurpose::CopyTo(_) | InputPurpose::MoveTo(_) if self.destinations.0 > 1 => {
                extra.push("Ctrl+N: next panel")
            }
            _ => {}
        }
        if self.purpose == InputPurpose::InstallServe
            || crate::help::input_help(&self.purpose).is_some()
        {
            extra.push("F1: help");
        }
        crate::hints::prompt(self.verb(), &extra)
    }

    /// The field as it is drawn: dots for a password.
    pub fn shown(&self) -> TextField {
        if !self.secret {
            return self.field.clone();
        }
        let mut shown = TextField::new(&"•".repeat(self.field.text().chars().count()));
        match self.field.selection() {
            Some((a, b)) if self.field.cursor() == a => shown.select(b, a),
            Some((a, b)) => shown.select(a, b),
            None => shown.set_cursor(self.field.cursor()),
        }
        shown
    }
}

/// What a [`ConfirmDialog`] is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfirmPurpose {
    /// Run this failed job again with administrator rights.
    Elevate(Box<pnxr_transfer::JobSpec>),
    /// Delete these paths, to the trash or permanently.
    Delete {
        /// Items to delete.
        paths: Vec<VfsPath>,
        /// Use the recycle bin.
        trash: bool,
    },
    /// Rename `paths` to `names`.
    MultiRename {
        /// Files to rename.
        paths: Vec<VfsPath>,
        /// Their new names.
        names: Vec<String>,
    },
    /// A question a plugin asked (`confirm(...)`); `true`: a destructive
    /// one, which never has yes as its default.
    PluginAsk(PluginReply, bool),
    /// Run a plugin command or a script (allowing it first).
    RunPlugin(crate::app::PluginChoice),
    /// Uninstall the plugin with this name.
    UninstallPlugin(String),
    /// Add this plugin repository.
    AddPluginRepo(pnxr_config::PluginRepository),
    /// Give a function key that another command has to this one.
    ReplaceFunctionKey {
        /// The command's id.
        id: String,
        /// Its name for the user.
        name: String,
        /// The key, as text (`Shift+F5`).
        chord: String,
    },
    /// A script with this name exists: replace it with what the form holds.
    ReplaceScript(Box<crate::form::Form>, Box<ScriptState>),
    /// Install `pnxr serve` as typed in the question (server and options).
    InstallServe(String),
    /// Forget something the user saved (the list it came from opens again).
    Forget(Forget),
    /// Replace the checksum files that exist and write them all.
    ChecksumOverwrite(Box<crate::app::ChecksumJob>),
    /// Discard the changes of these files (names relative to the folder).
    GitDiscard(std::path::PathBuf, Vec<String>),
    /// A bookmark cannot be removed because a panel starts on it: yes
    /// opens the settings, where the startup place is changed.
    OpenStartupSettings,
    /// Open these items with the system's programs (many, or a big copy).
    OpenSystem(Vec<VfsPath>),
    /// A server of a saved `scs://` location does not answer: offer to
    /// install `pnxr serve` there (its host).
    OfferInstall(String),
}

/// What the user saved that a list can remove. Policy for destructive
/// questions: whatever cannot be undone asks first, and Enter means no when
/// it also touches files or secrets (permanent delete, a saved connection,
/// which may hold a login); for the rest Enter means yes. Taking one path out
/// of the basket asks nothing (the files are untouched, adding it again is
/// one key).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Forget {
    /// A bookmark, by its index in the settings.
    Bookmark(usize),
    /// A saved connection (name and location).
    Connection(String, String),
    /// Every path in the basket.
    Basket,
    /// A saved mask, by its place in the settings (and the form to go back to).
    Mask(usize, Box<crate::form::Form>, Box<FormPurpose>),
    /// A script of the scripts folder (it goes to `.removed`, and loses its
    /// keys).
    Script(std::path::PathBuf),
}

impl ConfirmDialog {
    /// Enter says no: what cannot be undone is never one key away.
    pub fn default_no(&self) -> bool {
        matches!(
            self.purpose,
            ConfirmPurpose::Delete { trash: false, .. }
                | ConfirmPurpose::PluginAsk(_, true)
                | ConfirmPurpose::Forget(Forget::Connection(..))
        )
    }

    /// The keys shown under the question.
    pub fn hint(&self) -> String {
        crate::hints::confirm(self.default_no())
    }
}

/// A yes/no question.
#[derive(Debug, Clone)]
pub struct ConfirmDialog {
    /// Window title.
    pub title: String,
    /// The question and any details, one string per line.
    pub lines: Vec<String>,
    /// What "yes" does.
    pub purpose: ConfirmPurpose,
}

/// Title of the window that shows the log of a connection test.
pub const CONNECTION_TEST: &str = "Test connection";

/// What a [`ChooseDialog`] is for.
#[derive(Debug, Clone)]
pub enum ChoosePurpose {
    /// Bookmarks, then recent folders, filtered by what is typed (Enter
    /// opens the row, Delete removes a bookmark).
    Bookmarks(Vec<JumpRow>),
    /// Open one of a bookmark's target folders in the other panel.
    BookmarkTarget(Vec<String>),
    /// The slots of the function key bar for a command (Ctrl+F in the
    /// command list); Enter gives it the highlighted slot.
    FunctionKey {
        /// The command's id.
        id: String,
        /// The command's name for the user.
        name: String,
    },
    /// Open a drive or saved connection, one per row (the last row asks
    /// for a new connection; Delete removes a saved one).
    Drives(Vec<crate::drives::Drive>),
    /// Go to a search hit.
    SearchResults(Vec<VfsPath>),
    /// Replace or merge imported settings.
    ImportMode(Box<ExportBundle>),
    /// The settings file came from another computer and holds permissions
    /// of plugins: with them (first row) or without (second row).
    ImportGrants {
        /// The file, read.
        backup: Box<pnxr_app::backup::Backup>,
        /// Replace or merge.
        mode: pnxr_config::ImportMode,
    },
    /// Run one of these plugin commands or scripts.
    Plugin(Vec<crate::app::PluginChoice>),
    /// One of the items a plugin offered (`pick(...)`); the answer is its place.
    PluginAsk(PluginReply),
    /// The user's scripts (Settings, Scripts…): Enter runs the one under
    /// the cursor.
    Scripts(Vec<std::path::PathBuf>),
    /// The plugins of the repositories (Enter installs or updates).
    PluginStore(Vec<crate::app::StoreRow>),
    /// A clarifying question of the AI: the answers (the last one is always
    /// "None of these"), and the helper to go on with.
    AiQuestion {
        /// The question asked.
        question: String,
        /// The answers offered by the model (the fixed last row is not here).
        options: Vec<String>,
        /// The helper that asked, to go on with.
        helper: Box<AiHelper>,
    },
    /// The AI providers (their names).
    AiProviders(Vec<String>),
    /// The ready-made providers to add.
    AiPresets(Vec<pnxr_config::AiProvider>),
    /// The rows of one AI provider (its name).
    AiProvider(String),
    /// The rows of "Install the pnxr command".
    InstallCommand(Vec<crate::app::InstallRow>),
    /// The messages of the status line (c copies one, a copies all): the
    /// texts, newest first.
    MessageLog(Vec<String>),
    /// The plugin repositories (Enter switches the official one).
    PluginRepos(Vec<crate::app::RepoRow>),
    /// Copy these items' paths in the chosen form.
    CopyPath(Vec<VfsPath>),
    /// Make the chosen kind of link to these items in the other panel.
    LinkKind(Vec<VfsPath>),
    /// The basket: Enter shows the item in the panel.
    Basket(Vec<VfsPath>),
    /// How to synchronize the two folders.
    SyncMode,
    /// The items of a folder by size: Enter looks into a folder.
    DiskUsage {
        /// The folder listed.
        folder: VfsPath,
        /// The rows' names, and whether each is a folder.
        names: Vec<(String, bool)>,
    },
    /// What a plugin command found (`pnxr.showResults`): rows to sort and
    /// mark, then trash, or give to one of the plugin's commands.
    PluginResults {
        /// The rows, marks and sort.
        results: Box<crate::results::Results>,
        /// The plugin whose commands the actions run.
        plugin: Option<std::path::PathBuf>,
    },
    /// Groups of identical files (the first of each is the one kept), after
    /// a row that puts the extra copies in the basket.
    Duplicates(Vec<Vec<VfsPath>>),
    /// The disks and partitions; where each is mounted.
    Disks(Vec<Option<String>>),
    /// A font family for a setting (the first name may be empty: the
    /// system's), back to the settings screen afterwards.
    Font {
        /// The option.
        field: Field,
        /// The screen to go back to.
        screen: Box<SettingsScreen>,
        /// The rows' font families.
        names: Vec<String>,
    },
    /// Ctrl+L in the script editor: the functions a script can call, filtered
    /// by what is typed; Enter writes the chosen name into the code.
    ScriptFunctions {
        /// The script form it came from: the chosen function goes into its
        /// code.
        form: Box<FormDialog>,
        /// The functions and words shown (name and what it is).
        words: Vec<(String, String)>,
    },
    /// Ready-made masks (see below).
    SavedMasks {
        /// The form it came from, to go back to.
        form: Box<crate::form::Form>,
        /// What that form is for: the mask form (masks) or the rename form
        /// (templates).
        back: Box<FormPurpose>,
        /// What each shown row is.
        rows: Vec<MaskRow>,
    },
    /// The Git actions for the folder `dir` and the files `files` (names
    /// relative to `dir`).
    Git {
        /// The folder of the panel.
        dir: std::path::PathBuf,
        /// The selected files.
        files: Vec<String>,
    },
    /// Branches to switch to.
    GitBranches {
        /// The folder of the panel.
        dir: std::path::PathBuf,
        /// The branch of each row.
        names: Vec<String>,
    },
    /// What `{` offers in the rename template: the form to go back to, the
    /// items, and the rows of `renames::INSERTS` that are shown.
    InsertPlaceholder {
        /// The rename form.
        form: Box<crate::form::Form>,
        /// The items being renamed.
        paths: Vec<VfsPath>,
        /// Which inserts are shown.
        rows: Vec<usize>,
    },
    /// Checksum files to write for `sources` (relative to `base`), and, when
    /// the cursor is on a checksum file, to check it (the first row).
    Checksums {
        /// The folder the names are relative to.
        base: VfsPath,
        /// The files and folders to hash.
        sources: Vec<VfsPath>,
        /// A checksum file that can be checked.
        verify: Option<VfsPath>,
    },
    /// The Properties of the items: read-only until `e` or F2.
    Properties(Box<crate::properties::PropsState>),
    /// An editor command for a setting; the first row is the default and the
    /// last lets the user type a command, back to the settings afterwards.
    Editor {
        /// The option.
        field: Field,
        /// The screen to go back to.
        screen: Box<SettingsScreen>,
        /// The command of each row except the last ("" is the default).
        commands: Vec<String>,
    },
}

/// What a row of the bookmarks list stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JumpRow {
    /// The bookmark at this index of the configuration.
    Bookmark(usize),
    /// A recently opened folder (as a VFS URI).
    Recent(String),
    /// The title of the recent folders; cannot be chosen.
    Header,
}

/// Pick one item from a list.
#[derive(Debug, Clone)]
pub struct ChooseDialog {
    /// Window title.
    pub title: String,
    /// The rows.
    pub items: Vec<String>,
    /// Highlighted row.
    pub cursor: usize,
    /// What choosing does.
    pub purpose: ChoosePurpose,
    /// Shown below the list (e.g. "searching…").
    pub footer: String,
    /// What was typed to filter the rows, for lists that filter.
    pub query: Option<String>,
    /// Rows whose end is drawn in a colour (a flag); empty when none is, else
    /// one entry per row.
    pub marks: Vec<Option<RowMark>>,
}

/// The colour of the end of a list row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    /// A state worth noticing (blue): installed.
    Info,
    /// A warning (yellow, amber).
    Warn,
    /// Something failed (red).
    Bad,
}

/// A row of a list whose text from character `from` on is drawn in `accent`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct RowMark {
    /// The first character of the coloured part.
    pub from: usize,
    /// Its colour.
    pub accent: Accent,
}

impl ChooseDialog {
    /// A list with the cursor on the first row.
    pub fn new(title: &str, items: Vec<String>, purpose: ChoosePurpose) -> Self {
        ChooseDialog {
            title: title.to_owned(),
            items,
            cursor: 0,
            purpose,
            footer: crate::hints::pick(false, "cancel"),
            query: None,
            marks: Vec::new(),
        }
    }

    /// The footer as shown: `F1: help` joins it, before Esc, when the row
    /// under the cursor has a help page (so a list never promises a help it
    /// does not have, nor hides one it has).
    pub fn shown_footer(&self) -> String {
        let has_help = crate::help::choose_help(&self.purpose, self.cursor).is_some();
        if !has_help || self.footer.split(crate::hints::SEP).any(|p| p.starts_with("F1: ")) {
            return self.footer.clone();
        }
        crate::hints::with_help(&self.footer)
    }

    /// Whether the rows change while the list is open (filtered while typing,
    /// search results arriving): the window then keeps one size.
    pub fn keeps_size(&self) -> bool {
        self.query.is_some()
            || matches!(
                self.purpose,
                ChoosePurpose::SearchResults(_) | ChoosePurpose::PluginResults { .. }
            )
    }

    /// Moves the cursor by `delta`, clamped to the list.
    pub fn move_cursor(&mut self, delta: isize) {
        let last = self.items.len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(delta).min(last);
    }
}

/// Information to read and dismiss.
#[derive(Debug, Clone)]
pub struct MessageDialog {
    /// Window title.
    pub title: String,
    /// Text, one string per line.
    pub lines: Vec<String>,
    /// Pressing Enter opens this follow-up dialog (e.g. "change permissions").
    pub then: Option<InputDialog>,
    /// Or Enter goes back to this list.
    pub then_choose: Option<Box<ChooseDialog>>,
    /// Enter goes back to the dialog it came from (a help window).
    pub back: bool,
    /// Enter or Esc goes back to the settings screen.
    pub back_to_settings: Option<Box<crate::settings::SettingsScreen>>,
    /// Enter or Esc goes back to the window kept aside while this help is
    /// shown (the viewer, the transfer queue).
    pub back_stash: bool,
    /// The logo is shown above the text (About).
    pub logo: bool,
    /// The work behind it is still going: lines are added as it goes.
    pub busy: bool,
    /// The text is output with columns (checksums, git): a window shows it
    /// in the fixed-width font.
    pub fixed: bool,
    /// A plugin waits for this message to be closed.
    pub reply: Option<PluginReply>,
    /// A help window: its text is laid out with the common help format
    /// (see [`crate::help_page`]).
    pub help: bool,
}

impl MessageDialog {
    /// A plain message.
    pub fn new(title: &str, lines: Vec<String>) -> Self {
        MessageDialog {
            title: title.to_owned(),
            lines,
            then: None,
            then_choose: None,
            back: false,
            back_to_settings: None,
            back_stash: false,
            logo: false,
            busy: false,
            fixed: false,
            reply: None,
            help: false,
        }
    }

    /// A help window: the text is shown with the common help format.
    pub fn help(title: &str, lines: Vec<String>) -> Self {
        MessageDialog { help: true, ..MessageDialog::new(title, lines) }
    }

    /// Whoever asked for this message (`alert(...)`) waits until it is closed.
    pub fn waited_by(mut self, reply: PluginReply) -> Self {
        self.reply = Some(reply);
        self
    }

    /// The same text, in the fixed-width font of a window.
    pub fn with_fixed_font(mut self) -> Self {
        self.fixed = true;
        self
    }

    /// A log (the steps of an install, a connection test) is read from its
    /// end; any other text from its start, and it scrolls with the keys.
    pub fn is_log(&self) -> bool {
        // The connection test is read from its start: it wraps at the window's
        // width, scrolls, and its long errors are never cut.
        self.busy
            || (self.title != CONNECTION_TEST
                && self.lines.first().is_some_and(|l| l.starts_with('[')))
    }

    /// The hint below the text: `Enter: <next dialog>   Esc: close`.
    pub fn hint(&self) -> String {
        let copy = self.can_copy().then_some("c: copy");
        let extra: Vec<&str> = copy.into_iter().collect();
        if self.busy {
            return crate::hints::status("Working…", &crate::hints::message(None, &extra));
        }
        if self.back_stash {
            let copy = (self.title == CONNECTION_TEST && self.can_copy()).then_some("c: copy");
            return crate::hints::message(Some("back"), &copy.into_iter().collect::<Vec<_>>());
        }
        if self.back {
            return crate::hints::message(Some("back"), &extra);
        }
        let next = (self.then.is_some() || self.then_choose.is_some()).then_some("next");
        crate::hints::message(next, &extra)
    }

    /// Whether `c` copies this window's text to the clipboard: a log (an
    /// install, a test), not a short message or the About window.
    pub fn can_copy(&self) -> bool {
        !self.logo && self.lines.len() >= 3
    }
}

/// The built-in commands of menu `category`, in table order (the GUI's
/// menu bar).
pub fn menu_actions(category: Category) -> Vec<Action> {
    Action::ALL.iter().copied().filter(|a| a.category() == category).collect()
}

/// The transfer queue window.
#[derive(Debug, Clone, Copy, Default)]
pub struct JobsView {
    /// Highlighted job.
    pub cursor: usize,
}

/// A copy collision waiting for the user's answer.
#[derive(Debug)]
pub struct PendingConflict {
    /// What collides.
    pub conflict: Conflict,
    /// Where the answer goes.
    pub reply: oneshot::Sender<Resolution>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menus_cover_every_action() {
        let total: usize = Category::ALL.iter().map(|&c| menu_actions(c).len()).sum();
        assert_eq!(total, Action::ALL.len());
    }

    #[test]
    fn choose_cursor_is_clamped() {
        let mut dialog = ChooseDialog::new(
            "t",
            vec!["a".into(), "b".into()],
            ChoosePurpose::Bookmarks(Vec::new()),
        );
        dialog.move_cursor(5);
        assert_eq!(dialog.cursor, 1);
        dialog.move_cursor(-5);
        assert_eq!(dialog.cursor, 0);
    }
}
