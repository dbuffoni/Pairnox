//! `pnxr test`: tries a script or a plugin on sample files in a throwaway
//! folder and reports what it did (ADR 0021).
//!
//! The report is meant for the author and for AI assistants that write
//! scripts: they run `pnxr test --json`, read what broke or which files
//! changed, and fix the script until it passes.

#[cfg(not(feature = "scripting"))]
pub async fn test(
    _context: &pnxr_app::AppContext,
    _args: crate::cli::TestArgs,
) -> super::CmdResult {
    Err("scripts are not part of this build (server builds leave them out)".into())
}

#[cfg(feature = "scripting")]
pub(crate) use engine::answers_ui;
#[cfg(feature = "scripting")]
pub use engine::test;
#[cfg(feature = "ai")]
pub(crate) use engine::{report, summary};

#[cfg(feature = "scripting")]
mod engine {
    use std::collections::BTreeMap;
    use std::fs;
    use std::hash::{Hash, Hasher};
    use std::path::{Path, PathBuf};
    use std::process::ExitCode;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use pnxr_app::AppContext;
    use pnxr_script::plugin::{Plugin, Requested};
    use pnxr_script::{Invocation, Permissions, ScriptOptions};
    use pnxr_vfs::VfsPath;
    use serde::Serialize;

    use crate::cli::TestArgs;
    use crate::commands::CmdResult;

    /// Files the test panel holds when no fixture is given: a little of
    /// everything a file script meets.
    const SAMPLES: &[(&str, &str)] = &[
        ("notes.txt", "shopping list\nmilk\nbread\n"),
        ("empty.log", ""),
        ("photo.JPG", "\u{ff}\u{d8}\u{ff} not really a photo"),
        ("data.csv", "name,size\na,1\nb,2\n"),
        ("docs/readme.md", "# Readme\n\nSome text.\n"),
        ("docs/old/draft.txt", "an old draft\n"),
    ];

    #[derive(Serialize)]
    pub(crate) struct Report {
        target: String,
        kind: &'static str,
        pub(crate) passed: bool,
        checks: Vec<Check>,
        runs: Vec<Run>,
        /// Where the test folders are, with --keep.
        #[serde(skip_serializing_if = "Option::is_none")]
        folder: Option<String>,
        /// Things the test changed from a real run.
        notes: Vec<String>,
    }

    impl Report {
        /// Whether any run created, removed or changed a file.
        #[cfg(feature = "ai")]
        pub(crate) fn changed_anything(&self) -> bool {
            self.runs
                .iter()
                .any(|r| !(r.created.is_empty() && r.removed.is_empty() && r.changed.is_empty()))
        }
    }

    #[derive(Serialize)]
    struct Check {
        name: &'static str,
        status: Status,
        #[serde(skip_serializing_if = "String::is_empty")]
        message: String,
    }

    #[derive(Serialize, Clone, Copy, PartialEq, Eq)]
    #[serde(rename_all = "lowercase")]
    enum Status {
        Passed,
        Failed,
    }

    #[derive(Serialize)]
    struct Run {
        /// The plugin command; `null` for a script.
        command: Option<String>,
        passed: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<String>,
        output: Vec<String>,
        /// The dialogs the script asked for (it got the answers of `--answers`).
        #[serde(skip_serializing_if = "Vec::is_empty")]
        ui: Vec<serde_json::Value>,
        seconds: f64,
        /// Paths relative to the run's folder (`panel/...`, `other/...`).
        created: Vec<String>,
        removed: Vec<String>,
        changed: Vec<String>,
        /// What a function the plugin provides answered.
        #[serde(skip_serializing_if = "Option::is_none")]
        reply: Option<serde_json::Value>,
        /// What the test case expected and did not get (`tests/cases.json`).
        #[serde(skip_serializing_if = "Vec::is_empty")]
        unmet: Vec<String>,
    }

    /// `tests/cases.json` of a plugin: what each command, column and provided
    /// function must do (ADR 0072).
    #[derive(serde::Deserialize, Default)]
    struct Cases {
        /// A folder (relative to `tests/`) copied into the test panel by default.
        #[serde(default)]
        fixture: Option<String>,
        #[serde(default)]
        commands: Vec<CommandCase>,
        #[serde(default)]
        columns: Vec<ColumnCase>,
        #[serde(default)]
        functions: Vec<FunctionCase>,
    }

    /// What a case expects of the files and the output, shared by the kinds.
    #[derive(serde::Deserialize, Default, Clone)]
    struct Expect {
        /// The run must fail, with this text in its error (an error case).
        #[serde(default)]
        error_contains: Option<String>,
        #[serde(default)]
        output_contains: Vec<String>,
        #[serde(default)]
        output_not_contains: Vec<String>,
        /// Paths relative to the run's folder (`panel/x`, `other/y`).
        #[serde(default)]
        created: Vec<String>,
        #[serde(default)]
        removed: Vec<String>,
        #[serde(default)]
        changed: Vec<String>,
    }

    #[derive(serde::Deserialize, Clone)]
    struct CommandCase {
        command: String,
        #[serde(default)]
        select: Vec<String>,
        #[serde(default)]
        fixture: Option<String>,
        /// The answers to the dialogs, in order.
        #[serde(default)]
        answers: Vec<serde_json::Value>,
        #[serde(flatten)]
        expect: Expect,
    }

    #[derive(serde::Deserialize, Clone)]
    struct ColumnCase {
        column: String,
        #[serde(default)]
        select: Vec<String>,
        #[serde(default)]
        fixture: Option<String>,
        /// One value per selected file, in order.
        values: Vec<String>,
    }

    #[derive(serde::Deserialize, Clone)]
    struct FunctionCase {
        name: String,
        #[serde(default)]
        args: Vec<serde_json::Value>,
        #[serde(default)]
        fixture: Option<String>,
        #[serde(default)]
        returns: Option<serde_json::Value>,
        #[serde(flatten)]
        expect: Expect,
    }

    /// One thing to run: a command, a column or a provided function.
    struct Case {
        /// The command id passed to the plugin (`sort`, `column:similar`, `api:text.stats`).
        command: Option<String>,
        select: Vec<String>,
        fixture: Option<PathBuf>,
        answers: Option<Vec<serde_json::Value>>,
        api: Option<(String, Vec<serde_json::Value>)>,
        expect: Option<Expect>,
        /// For a column: the values expected.
        values: Option<Vec<String>>,
        /// For a function: the reply expected.
        returns: Option<serde_json::Value>,
    }

    /// The cases file of a plugin: `--cases`, else `tests/cases.json`.
    fn cases_file(args: &TestArgs, target: &Target) -> Option<PathBuf> {
        if let Some(file) = &args.cases {
            return Some(PathBuf::from(file));
        }
        let plugin = target.plugin.as_ref()?;
        let file = plugin.dir.join("tests").join("cases.json");
        file.is_file().then_some(file)
    }

    /// One script to try: its file and how to run it.
    struct Target {
        main: PathBuf,
        /// The plugin, or `None` for a script.
        plugin: Option<Plugin>,
    }

    pub async fn test(context: &AppContext, args: TestArgs) -> CmdResult {
        let report = report(context, &args).await?;
        if args.json {
            crate::out!("{}", serde_json::to_string_pretty(&report)?);
        } else {
            for line in summary(&report) {
                crate::out!("{line}");
            }
        }
        Ok(if report.passed { ExitCode::SUCCESS } else { ExitCode::from(1) })
    }

    /// Tests `args.target` as `pnxr test` does, and returns the report.
    pub(crate) async fn report(
        context: &AppContext,
        args: &TestArgs,
    ) -> Result<Report, Box<dyn std::error::Error>> {
        let root = tempfile::Builder::new().prefix("pnxr-test-").tempdir()?;
        let mut report = Report {
            target: args.target.clone(),
            kind: "script",
            passed: false,
            checks: Vec::new(),
            runs: Vec::new(),
            folder: None,
            notes: Vec::new(),
        };
        // Permissions compare real paths (macOS keeps temp in /private/var).
        let folder = fs::canonicalize(root.path())?;
        if let Some(target) = load(args, &mut report) {
            check_source(&target, &folder, &mut report);
            if report.checks.iter().all(|check| check.status != Status::Failed) {
                run_all(context, args, &target, &folder, &mut report).await?;
            }
        }
        report.passed = !report.runs.is_empty()
            && report.runs.iter().all(|run| run.passed)
            && report.checks.iter().all(|check| check.status != Status::Failed);
        if args.keep {
            report.folder = Some(root.keep().display().to_string());
        }
        Ok(report)
    }

    /// The script or plugin named on the command line; a failed check
    /// when it cannot be loaded.
    fn load(args: &TestArgs, report: &mut Report) -> Option<Target> {
        let path = Path::new(&args.target);
        if path.is_dir() {
            report.kind = "plugin";
            match Plugin::load(path) {
                Ok(plugin) => {
                    for id in &args.command {
                        if plugin.command(id).is_none() {
                            report.checks.push(failed("manifest", format!("no command {id:?}")));
                            return None;
                        }
                    }
                    report.checks.push(passed("manifest"));
                    report.notes.extend(plugin.warnings());
                    Some(Target {
                        main: plugin.dir.join(&plugin.manifest.main),
                        plugin: Some(plugin),
                    })
                }
                Err(error) => {
                    report.checks.push(failed("manifest", error.to_string()));
                    None
                }
            }
        } else if path.is_file() {
            Some(Target { main: path.to_path_buf(), plugin: None })
        } else {
            report.checks.push(failed("syntax", format!("{}: not a file or folder", args.target)));
            None
        }
    }

    /// Syntax and the API: Rhai is compiled (an undefined name is an error)
    /// and a plugin is checked against the spec.
    fn check_source(target: &Target, _root: &Path, report: &mut Report) {
        let name = target.main.display().to_string();
        if target.main.extension().is_some_and(|ext| ext == "rhai") {
            let source = match fs::read_to_string(&target.main) {
                Ok(source) => source,
                Err(error) => {
                    report.checks.push(failed("syntax", format!("{name}: {error}")));
                    return;
                }
            };
            match pnxr_rhai::check(&name, &source) {
                Ok(()) => report.checks.push(passed("syntax")),
                Err(error) => {
                    report.checks.push(failed("syntax", error.to_string()));
                    return;
                }
            }
        }
        if let Some(plugin) = &target.plugin {
            match plugin.check_api() {
                Ok(problems) if problems.is_empty() => report.checks.push(passed("api")),
                Ok(problems) => report.checks.push(failed("api", problems.join("; "))),
                Err(error) => report.checks.push(failed("api", error.to_string())),
            }
        }
    }

    /// The cases to run: from `tests/cases.json` when the plugin has one,
    /// otherwise one default run per command (or per `--command`).
    fn plan(
        args: &TestArgs,
        target: &Target,
        report: &mut Report,
    ) -> Result<Vec<Case>, Box<dyn std::error::Error>> {
        let default_case = |command: Option<String>| Case {
            command,
            select: args.select.clone(),
            fixture: args.fixture.as_ref().map(PathBuf::from),
            answers: None,
            api: None,
            expect: None,
            values: None,
            returns: None,
        };
        let Some(plugin) = &target.plugin else { return Ok(vec![default_case(None)]) };
        let file = cases_file(args, target);
        let Some(file) = file else {
            if args.require_cases {
                report.checks.push(failed(
                    "coverage",
                    "the plugin has no tests/cases.json (a test per command, column and function is required)".into(),
                ));
            }
            let commands: Vec<String> = if args.command.is_empty() {
                plugin.manifest.commands.iter().map(|c| c.id.clone()).collect()
            } else {
                args.command.clone()
            };
            return Ok(commands.into_iter().map(|c| default_case(Some(c))).collect());
        };
        let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let cases: Cases = serde_json::from_str(&text)
            .map_err(|e| format!("{}: not a test case file: {e}", file.display()))?;
        let base = file.parent().map(Path::to_path_buf).unwrap_or_default();
        let fixture_of = |own: &Option<String>| -> Option<PathBuf> {
            own.as_ref()
                .or(cases.fixture.as_ref())
                .map(|f| base.join(f))
                .or_else(|| args.fixture.as_ref().map(PathBuf::from))
        };
        // Coverage: every command, column and provided function has a case.
        let manifest = &plugin.manifest;
        let mut missing = Vec::new();
        for command in &manifest.commands {
            if !cases.commands.iter().any(|c| c.command == command.id) {
                missing.push(format!("the command {:?} has no case", command.id));
            }
        }
        for column in &manifest.columns {
            if !cases.columns.iter().any(|c| c.column == column.id) {
                missing.push(format!("the column {:?} has no case", column.id));
            }
        }
        for function in &manifest.apis {
            if !cases.functions.iter().any(|c| c.name == function.name) {
                missing.push(format!("the function {:?} has no case", function.name));
            }
        }
        for case in &cases.commands {
            if plugin.command(&case.command).is_none() {
                missing.push(format!(
                    "a case names the command {:?}, which the plugin lacks",
                    case.command
                ));
            }
        }
        report.checks.push(if missing.is_empty() {
            passed("coverage")
        } else {
            failed("coverage", missing.join("; "))
        });
        let wanted = |id: &str| args.command.is_empty() || args.command.iter().any(|c| c == id);
        let mut plan = Vec::new();
        for case in &cases.commands {
            if wanted(&case.command) {
                plan.push(Case {
                    command: Some(case.command.clone()),
                    select: if case.select.is_empty() {
                        args.select.clone()
                    } else {
                        case.select.clone()
                    },
                    fixture: fixture_of(&case.fixture),
                    answers: Some(case.answers.clone()),
                    api: None,
                    expect: Some(case.expect.clone()),
                    values: None,
                    returns: None,
                });
            }
        }
        if args.command.is_empty() {
            for case in &cases.columns {
                plan.push(Case {
                    command: Some(format!("column:{}", case.column)),
                    select: case.select.clone(),
                    fixture: fixture_of(&case.fixture),
                    answers: None,
                    api: None,
                    expect: Some(Expect::default()),
                    values: Some(case.values.clone()),
                    returns: None,
                });
            }
            for case in &cases.functions {
                plan.push(Case {
                    command: Some(format!("api:{}", case.name)),
                    select: Vec::new(),
                    fixture: fixture_of(&case.fixture),
                    answers: None,
                    api: Some((case.name.clone(), case.args.clone())),
                    expect: Some(case.expect.clone()),
                    values: None,
                    returns: case.returns.clone(),
                });
            }
        }
        Ok(plan)
    }

    /// What a run did, against what its case expected: the lines that were not met.
    fn unmet(case: &Case, run: &Run) -> Vec<String> {
        let mut unmet = Vec::new();
        let Some(expect) = &case.expect else { return unmet };
        match (&expect.error_contains, &run.error) {
            (Some(want), Some(error)) if !error.contains(want.as_str()) => {
                unmet.push(format!("the error should contain {want:?}: {error}"));
            }
            (Some(want), None) => unmet.push(format!("it should have failed with {want:?}")),
            (None, Some(_)) => {} // reported as the run's own failure
            _ => {}
        }
        let text = run.output.join("\n");
        for want in &expect.output_contains {
            if !text.contains(want.as_str()) {
                unmet.push(format!("the output has no {want:?}"));
            }
        }
        for unwanted in &expect.output_not_contains {
            if text.contains(unwanted.as_str()) {
                unmet.push(format!("the output should not have {unwanted:?}"));
            }
        }
        for (title, wanted, got) in [
            ("created", &expect.created, &run.created),
            ("removed", &expect.removed, &run.removed),
            ("changed", &expect.changed, &run.changed),
        ] {
            for path in wanted {
                if !got.contains(path) {
                    unmet.push(format!("{path:?} was not {title}"));
                }
            }
        }
        if let Some(values) = &case.values {
            let got: Vec<&str> = run.output.iter().map(String::as_str).collect();
            let want: Vec<&str> = values.iter().map(String::as_str).collect();
            if got != want {
                unmet.push(format!("the column gave {got:?}, expected {want:?}"));
            }
        }
        if let Some(returns) = &case.returns
            && run.reply.as_ref() != Some(returns)
        {
            unmet.push(format!(
                "the function answered {}, expected {returns}",
                run.reply.as_ref().map_or("nothing".to_owned(), ToString::to_string)
            ));
        }
        unmet
    }

    /// Runs the script once, or each case of a plugin, each in fresh folders.
    async fn run_all(
        context: &AppContext,
        args: &TestArgs,
        target: &Target,
        root: &Path,
        report: &mut Report,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let cases = plan(args, target, report)?;
        if let Some(plugin) = &target.plugin {
            report.notes.extend(ungranted(&plugin.manifest.permissions));
        }
        for (index, case) in cases.into_iter().enumerate() {
            let command = case.command.clone();
            let folder = root.join(format!("run-{}", index + 1));
            let (panel, other) = (folder.join("panel"), folder.join("other"));
            fs::create_dir_all(&other)?;
            match &case.fixture {
                Some(fixture) => copy_tree(fixture, &panel)?,
                None => write_samples(&panel)?,
            }
            let (panel, other) = (fs::canonicalize(panel)?, fs::canonicalize(other)?);
            let selection: Vec<VfsPath> = if case.select.is_empty() {
                let mut names: Vec<_> =
                    fs::read_dir(&panel)?.flatten().map(|entry| entry.file_name()).collect();
                names.sort();
                names
                    .iter()
                    .map(|n| VfsPath::from_local(panel.join(n)))
                    .collect::<Result<_, _>>()?
            } else {
                case.select
                    .iter()
                    .map(|n| VfsPath::from_local(panel.join(n)))
                    .collect::<Result<_, _>>()?
            };
            let (panel_path, other_path) =
                (VfsPath::from_local(&panel)?, VfsPath::from_local(&other)?);

            let (permissions, script_args, time_limit, heap_limit) = match &target.plugin {
                Some(plugin) => (
                    plugin_permissions(
                        &plugin.manifest.permissions,
                        &panel_path,
                        &other_path,
                        &selection,
                    ),
                    Vec::new(),
                    Duration::from_secs(plugin.manifest.limits.timeout.max(1)),
                    plugin.manifest.limits.memory.max(16) * 1024 * 1024,
                ),
                None => {
                    let mut permissions = Permissions::none();
                    permissions.allow_write(VfsPath::from_local(&folder)?);
                    let text = |p: &Path| p.display().to_string();
                    let fill = |a: &String| {
                        a.replace("$PANEL", &text(&panel)).replace("$OTHER", &text(&other))
                    };
                    let script_args = if args.args.is_empty() {
                        vec![text(&panel)]
                    } else {
                        args.args.iter().map(fill).collect()
                    };
                    let limit = Duration::try_from_secs_f64(args.timeout).map_err(|_| {
                        format!("--timeout {}: not a number of seconds", args.timeout)
                    })?;
                    (permissions, script_args, limit, pnxr_script::DEFAULT_HEAP_LIMIT)
                }
            };
            let printed: Arc<Mutex<Vec<String>>> = Arc::default();
            let sink = printed.clone();
            let scripted = match &case.answers {
                Some(answers) => Arc::new(pnxr_script::Scripted::new(answers.clone())),
                None => scripted_ui(args.answers.as_deref())?,
            };
            let mut options = ScriptOptions::new(
                context.registry.clone(),
                panel.clone(),
                permissions,
                Arc::new(move |line| sink.lock().expect("output").push(line.to_owned())),
            );
            options.args = script_args;
            options.heap_limit = heap_limit;
            options.time_limit = Some(time_limit);
            options.ui = Some(scripted.clone());
            let mut invocation = Invocation::new(
                command.as_deref().unwrap_or("run"),
                Some(&panel_path),
                Some(&other_path),
                &selection,
            );
            if let Some((name, call_args)) = &case.api {
                invocation.api = Some(pnxr_script::ApiCall {
                    name: name.clone(),
                    args: call_args.clone(),
                    depth: 0,
                });
            }
            options.invocation = Some(invocation);
            let reply = options.reply.clone();
            let before = snapshot(&folder);
            let started = Instant::now();
            let outcome = pnxr_script::run_main(&target.main, options).await;
            let seconds = (started.elapsed().as_secs_f64() * 1000.0).round() / 1000.0;
            let after = snapshot(&folder);
            let output = printed.lock().expect("output").clone();
            let answer = reply.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let expects_error = case.expect.as_ref().is_some_and(|e| e.error_contains.is_some());
            let mut run = Run {
                command,
                passed: outcome.is_ok() || expects_error,
                error: outcome.err().map(|e| e.to_string()),
                output,
                ui: scripted.asked(),
                seconds,
                created: Vec::new(),
                removed: Vec::new(),
                changed: Vec::new(),
                reply: answer,
                unmet: Vec::new(),
            };
            compare(&before, &after, &mut run);
            run.unmet = unmet(&case, &run);
            if !run.unmet.is_empty() {
                run.passed = false;
            }
            report.runs.push(run);
        }
        Ok(())
    }

    /// A plugin's request with its placeholders filled in with the test
    /// folders. Other locations are not granted in a test ([`ungranted`]).
    fn plugin_permissions(
        requested: &Requested,
        panel: &VfsPath,
        other: &VfsPath,
        selection: &[VfsPath],
    ) -> Permissions {
        let mut permissions = Permissions::none();
        let expand = |location: &str| -> Vec<VfsPath> {
            match location {
                "$PANEL" => vec![panel.clone()],
                "$OTHER" => vec![other.clone()],
                "$SELECTION" => selection.to_vec(),
                _ => Vec::new(),
            }
        };
        for location in &requested.read {
            for path in expand(location) {
                permissions.allow_read(path);
            }
        }
        for location in &requested.write {
            for path in expand(location) {
                permissions.allow_write(path);
            }
        }
        permissions
    }

    /// What a plugin asks for that the test does not grant.
    fn ungranted(requested: &Requested) -> Vec<String> {
        let mut notes = Vec::new();
        if requested.all {
            notes.push(
                "the plugin asks for all files: the test grants only $PANEL, $OTHER and $SELECTION"
                    .into(),
            );
        }
        for location in requested.read.iter().chain(&requested.write) {
            if !["$PANEL", "$OTHER", "$SELECTION"].contains(&location.as_str()) {
                notes.push(format!("{location} is not granted during the test"));
            }
        }
        notes
    }

    /// The dialogs' answers from the file of `--answers` (a JSON list).
    fn scripted_ui(file: Option<&str>) -> Result<Arc<pnxr_script::Scripted>, String> {
        let answers: Vec<serde_json::Value> = match file {
            None => Vec::new(),
            Some(file) => {
                let text = fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
                serde_json::from_str(&text)
                    .map_err(|e| format!("{file}: expected a JSON list of answers: {e}"))?
            }
        };
        Ok(Arc::new(pnxr_script::Scripted::new(answers)))
    }

    /// The `Ui` of `pnxr run`: answers from `--answers`, else safe defaults.
    pub(crate) fn answers_ui(file: Option<&str>) -> Result<Arc<dyn pnxr_script::Ui>, String> {
        Ok(scripted_ui(file)? as Arc<dyn pnxr_script::Ui>)
    }

    fn write_samples(panel: &Path) -> std::io::Result<()> {
        for (name, text) in SAMPLES {
            let path = panel.join(name);
            fs::create_dir_all(path.parent().expect("a parent"))?;
            fs::write(path, text)?;
        }
        Ok(())
    }

    fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            let target = to.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                copy_tree(&entry.path(), &target)?;
            } else {
                fs::copy(entry.path(), target)?;
            }
        }
        Ok(())
    }

    /// Every entry below `folder`: relative path to a fingerprint of its
    /// contents (`None` for folders).
    fn snapshot(folder: &Path) -> BTreeMap<String, Option<u64>> {
        fn walk(base: &Path, dir: &Path, found: &mut BTreeMap<String, Option<u64>>) {
            let Ok(entries) = fs::read_dir(dir) else { return };
            for entry in entries.flatten() {
                let path = entry.path();
                let name =
                    path.strip_prefix(base).unwrap_or(&path).to_string_lossy().replace('\\', "/");
                if path.is_dir() {
                    found.insert(name, None);
                    walk(base, &path, found);
                } else {
                    let mut hasher = std::collections::hash_map::DefaultHasher::new();
                    fs::read(&path).unwrap_or_default().hash(&mut hasher);
                    found.insert(name, Some(hasher.finish()));
                }
            }
        }
        let mut found = BTreeMap::new();
        walk(folder, folder, &mut found);
        found
    }

    fn compare(
        before: &BTreeMap<String, Option<u64>>,
        after: &BTreeMap<String, Option<u64>>,
        run: &mut Run,
    ) {
        for (path, print) in after {
            match before.get(path) {
                None => run.created.push(path.clone()),
                Some(old) if old != print => run.changed.push(path.clone()),
                Some(_) => {}
            }
        }
        run.removed = before.keys().filter(|path| !after.contains_key(*path)).cloned().collect();
    }

    fn passed(name: &'static str) -> Check {
        Check { name, status: Status::Passed, message: String::new() }
    }

    fn failed(name: &'static str, message: String) -> Check {
        Check { name, status: Status::Failed, message }
    }

    /// The report as lines of text.
    pub(crate) fn summary(report: &Report) -> Vec<String> {
        let mut lines = Vec::new();
        lines.push(format!("pnxr test {} ({})", report.target, report.kind));
        for check in &report.checks {
            let status = match check.status {
                Status::Passed => "passed",
                Status::Failed => "FAILED",
            };
            match check.message.as_str() {
                "" => lines.push(format!("  {:<9} {status}", check.name)),
                message => lines.push(format!("  {:<9} {status}: {message}", check.name)),
            }
        }
        for note in &report.notes {
            lines.push(format!("  note: {note}"));
        }
        for run in &report.runs {
            let label =
                run.command.as_deref().map(|c| format!("run {c}")).unwrap_or_else(|| "run".into());
            let status = if run.passed { "passed" } else { "FAILED" };
            lines.push(format!("  {label:<9} {status} in {:.2} s", run.seconds));
            if let Some(error) = &run.error {
                lines.push(format!("    error: {error}"));
            }
            for line in &run.output {
                lines.push(format!("    | {line}"));
            }
            for line in &run.unmet {
                lines.push(format!("    expected: {line}"));
            }
            for (title, paths) in
                [("created", &run.created), ("removed", &run.removed), ("changed", &run.changed)]
            {
                for path in paths {
                    lines.push(format!("    {title} {path}"));
                }
            }
        }
        if let Some(folder) = &report.folder {
            lines.push(format!("  folder kept: {folder}"));
        }
        lines.push((if report.passed { "passed" } else { "FAILED" }).to_owned());
        lines
    }
}
