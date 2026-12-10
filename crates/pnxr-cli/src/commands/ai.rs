//! `pnxr ai`: scripts and plugins written by Claude.
//!
//! `pnxr ai new "description"` asks the Claude API for the files, tries them
//! with `pnxr test` (the same report a person or an AI assistant gets), and
//! sends the report back until the test passes or the tries run out. A
//! script that passes goes to the user's scripts folder, so it is in the
//! command list (F9, Scripts); a plugin is installed. The program has no
//! model of its own: it uses the user's API key.

use pnxr_app::AppContext;

use super::CmdResult;
use crate::cli::AiArgs;

#[cfg(not(feature = "ai"))]
pub async fn ai(_context: &AppContext, _args: AiArgs) -> CmdResult {
    Err("`pnxr ai` is not part of this build (server builds leave it out)".into())
}

#[cfg(feature = "ai")]
pub async fn ai(context: &AppContext, args: AiArgs) -> CmdResult {
    use crate::cli::AiAction;
    match args.action {
        AiAction::Key { provider } => engine::save_key(context, provider.as_deref()),
        AiAction::Providers => engine::providers(context),
        AiAction::New {
            description,
            plugin,
            out,
            fixture,
            tries,
            model,
            provider,
            force,
            draft,
            current,
            asked,
        } => {
            let request = engine::Request {
                description: description.join(" "),
                plugin,
                out,
                fixture,
                tries: tries.max(1),
                model,
                provider,
                force,
                draft,
                current,
                asked,
            };
            engine::new(context, request).await
        }
        AiAction::Rename { description, paths, model, provider, json } => {
            engine::rename(context, &description, &paths, model, provider, json).await
        }
        AiAction::Mask { description, paths, current, model, provider, json } => {
            engine::mask(context, &description, &paths, current, model, provider, json).await
        }
        AiAction::Search { description, names, current, model, provider, json } => {
            engine::search(context, &description, &names, current, model, provider, json).await
        }
        AiAction::Template { description, names, current, model, provider, json } => {
            engine::template(context, &description, &names, current, model, provider, json).await
        }
    }
}

#[cfg(feature = "ai")]
mod engine {
    use std::fs;
    use std::io::Read;
    use std::path::{Component, Path, PathBuf};
    use std::process::ExitCode;
    use std::time::Duration;

    use pnxr_app::AppContext;
    use pnxr_config::{AiKind, AiProvider};
    use serde::Deserialize;
    use serde_json::{Value, json};

    use crate::cli::TestArgs;
    use crate::commands::CmdResult;
    use crate::commands::script_test;

    /// The API, unless `PNXR_AI_URL` names another server (tests).
    /// Models that fall back to another model when they decline a request
    /// (`fallbacks: "default"`).
    const WITH_FALLBACKS: [&str; 5] = [
        "claude-opus-5-5",
        "claude-opus-5",
        "claude-sonnet-5-5",
        "claude-fable-5-2",
        "claude-fable-5-1",
    ];

    pub struct Request {
        pub description: String,
        pub plugin: bool,
        pub out: Option<String>,
        pub fixture: Option<String>,
        pub tries: u32,
        pub model: Option<String>,
        pub provider: Option<String>,
        pub force: bool,
        /// Print the result as JSON and save nothing.
        pub draft: bool,
        /// A script to change (draft only).
        pub current: Option<String>,
        /// The clarifying questions already answered (draft only): a JSON list
        /// of `{question, answer}`.
        pub asked: Option<String>,
    }

    /// The most clarifying questions a draft may ask before it must answer.
    pub const MAX_QUESTIONS: usize = 3;

    /// A question and what the user chose.
    #[derive(Deserialize)]
    struct Asked {
        question: String,
        answer: String,
    }

    /// What Claude answers each time (structured output).
    #[derive(Deserialize)]
    struct Answer {
        summary: String,
        #[serde(default)]
        files: Vec<AnswerFile>,
        /// Not empty: what is asked is not a script's job, and why.
        #[serde(default)]
        unsupported: String,
        /// The closest thing a script can do instead.
        #[serde(default)]
        alternative: String,
        /// Not empty: one closed question to ask the user before writing.
        #[serde(default)]
        question: String,
        /// The answers to choose from (2 to 5).
        #[serde(default)]
        options: Vec<String>,
        /// Not empty: there is not enough information to write a script, and why.
        #[serde(default)]
        error: String,
    }

    /// A script that does nothing: empty, only comments, or only `log(...)`
    /// and `print(...)` lines. A model's way of saying "I could not".
    pub fn is_placeholder(code: &str) -> bool {
        code.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("//"))
            .all(|l| l.starts_with("log(") || l.starts_with("print(") || l.starts_with("debug("))
    }

    /// What a draft prints when there is no script to show: the app tells the
    /// user (it never puts a placeholder in the editor).
    fn print_error(reason: &str) {
        crate::out!("{}", json!({ "error": reason.trim() }));
    }

    #[derive(Deserialize)]
    struct AnswerFile {
        path: String,
        content: String,
    }

    /// The provider named `name`, or the default one.
    fn provider_named(context: &AppContext, name: Option<&str>) -> Result<AiProvider, String> {
        match name {
            None => Ok(context.config.ai.default_provider()),
            Some(name) => context.config.ai.get(name).ok_or_else(|| {
                let known: Vec<_> = context.config.ai.all().into_iter().map(|p| p.name).collect();
                format!(
                    "no AI provider {name:?} (known: {}; add one in Settings)",
                    known.join(", ")
                )
            }),
        }
    }

    /// `pnxr ai key`: saves the key read from standard input, readable only
    /// by the user.
    pub fn save_key(context: &AppContext, provider: Option<&str>) -> CmdResult {
        let provider = provider_named(context, provider)?;
        let mut key = String::new();
        std::io::stdin().read_to_string(&mut key)?;
        let key = key.trim();
        if key.is_empty() {
            return Err("no key on standard input (echo KEY | pnxr ai key)".into());
        }
        let path = pnxr_config::ai::save_key(&provider, &context.paths.config_dir, key)?;
        crate::out!("saved the key of {} in {}", provider.name, path.display());
        Ok(ExitCode::SUCCESS)
    }

    /// `pnxr ai providers`.
    pub fn providers(context: &AppContext) -> CmdResult {
        for provider in context.config.ai.all() {
            let mark = if context.config.ai.is_default(&provider.name) { "*" } else { " " };
            let key = if !provider.needs_key() {
                "no key needed".to_owned()
            } else {
                match pnxr_config::ai::find_key(&provider, &context.paths.config_dir) {
                    Some((_, source)) => format!("key from {}", source.describe()),
                    None => "no key".to_owned(),
                }
            };
            crate::out!(
                "{mark} {:<12} {:<18} {} {}  ({key})",
                provider.name,
                provider.kind.label(),
                provider.base_url,
                provider.model
            );
        }
        Ok(ExitCode::SUCCESS)
    }

    /// The provider, its key (when it needs one) and the model for a
    /// request.
    fn connect(
        context: &AppContext,
        provider: Option<&str>,
        model: Option<String>,
    ) -> Result<Client, String> {
        let provider = provider_named(context, provider)?;
        let key = match pnxr_config::ai::find_key(&provider, &context.paths.config_dir) {
            Some((key, _)) => key,
            None if !provider.needs_key() => String::new(),
            None => {
                let how = if provider.key_env.is_empty() {
                    String::new()
                } else {
                    format!("set {} or ", provider.key_env)
                };
                return Err(format!(
                    "no API key for {}: {how}save one with `pnxr ai key --provider {}` \
                     (or enter it in Settings, AI providers)",
                    provider.name, provider.name
                ));
            }
        };
        let model =
            model.filter(|m| !m.trim().is_empty()).unwrap_or_else(|| provider.model.clone());
        if model.is_empty() {
            return Err(format!(
                "no model for {}: set one in Settings, AI providers, or pass --model",
                provider.name
            ));
        }
        Client::new(&provider, key, model)
    }

    /// `pnxr ai new`: ask, test, fix, save (or, with `--draft`, print the
    /// result as JSON and save nothing).
    pub async fn new(context: &AppContext, request: Request) -> CmdResult {
        let client = connect(context, request.provider.as_deref(), request.model.clone())?;
        let draft = tempfile::Builder::new().prefix("pnxr-ai-").tempdir()?;
        let current = match (&request.current, request.draft) {
            (Some(file), true) => {
                Some(fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?)
            }
            _ => None,
        };
        let asked: Vec<Asked> = match &request.asked {
            Some(text) => {
                serde_json::from_str(text).map_err(|e| format!("--asked is not readable: {e}"))?
            }
            None => Vec::new(),
        };
        let mut messages = vec![json!({
            "role": "user",
            "content": first_message(&request, current.as_deref(), &asked),
        })];
        let mut last: Option<(String, String, Vec<String>)> = None;
        for attempt in 1..=request.tries {
            if !request.draft {
                crate::out!("asking {} (try {attempt} of {})…", client.model, request.tries);
            }
            let content = client.ask(&system_prompt(), &messages, answer_schema()).await?;
            let answer: Answer = parse_answer(&content)?;
            if request.draft {
                if !answer.error.trim().is_empty() {
                    print_error(&answer.error);
                    return Ok(ExitCode::SUCCESS);
                }
                if !answer.question.trim().is_empty() {
                    let options: Vec<&str> =
                        answer.options.iter().map(|o| o.trim()).filter(|o| !o.is_empty()).collect();
                    // The limit is the program's: a fourth question is an error.
                    if asked.len() >= MAX_QUESTIONS || options.len() < 2 {
                        print_error("There is not enough information to write the script.");
                    } else {
                        crate::out!(
                            "{}",
                            json!({ "question": answer.question.trim(), "options": options })
                        );
                    }
                    return Ok(ExitCode::SUCCESS);
                }
                let nothing = answer.unsupported.trim().is_empty()
                    && answer.files.iter().all(|f| is_placeholder(&f.content));
                if nothing {
                    print_error("There is not enough information to write a script.");
                    return Ok(ExitCode::SUCCESS);
                }
            }
            if request.draft && !answer.unsupported.trim().is_empty() {
                // Not a script's job: no test loop.
                crate::out!(
                    "{}",
                    json!({
                        "unsupported": answer.unsupported.trim(),
                        "alternative": answer.alternative.trim(),
                        "hint": "this needs a plugin (docs/plugins.md, \"Developing a plugin with AI\")",
                    })
                );
                return Ok(ExitCode::SUCCESS);
            }
            if !answer.unsupported.trim().is_empty() && !request.plugin {
                return Err(format!(
                    "this is not a script's job: {} (closest: {}). A plugin can do more: \
                     docs/plugins.md, \"Developing a plugin with AI\"",
                    answer.unsupported.trim(),
                    answer.alternative.trim()
                )
                .into());
            }
            // The assistant turn goes back unchanged (thinking included).
            messages.push(json!({ "role": "assistant", "content": content }));
            let folder = draft.path().join(format!("try-{attempt}"));
            let target = match write_answer(&answer, &folder, request.plugin) {
                Ok(target) => target,
                Err(problem) => {
                    messages.push(json!({ "role": "user", "content": problem }));
                    continue;
                }
            };
            let test = TestArgs {
                target: target.display().to_string(),
                args: Vec::new(),
                fixture: request.fixture.clone(),
                command: Vec::new(),
                select: Vec::new(),
                timeout: 30.0,
                json: true,
                keep: false,
                answers: None,
                cases: None,
                require_cases: false,
            };
            let report = script_test::report(context, &test).await?;
            if request.draft {
                let name = target.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let code = fs::read_to_string(&target).unwrap_or_default();
                let lines = script_test::summary(&report);
                if report.passed {
                    let warning = (!report.changed_anything()).then_some(
                        "The test passed but changed nothing: check that it does what you asked.",
                    );
                    crate::out!(
                        "{}",
                        json!({
                            "name": name, "code": code, "summary": answer.summary.trim(),
                            "passed": true, "report": lines, "warning": warning,
                        })
                    );
                    return Ok(ExitCode::SUCCESS);
                }
                last = Some((name, code, lines));
            } else if report.passed {
                let saved = save(context, &request, &target)?;
                crate::out!("{}", answer.summary.trim());
                for line in script_test::summary(&report) {
                    crate::out!("{line}");
                }
                crate::out!("saved {}", saved);
                crate::out!(
                    "It passed on sample files; read it before using it on files that matter."
                );
                return Ok(ExitCode::SUCCESS);
            }
            if !request.draft {
                crate::out!("the test failed; asking for a fix");
            }
            messages.push(json!({
                "role": "user",
                "content": format!(
                    "`pnxr test` did not pass. Fix the files and answer with all of them again.\n\n{}",
                    serde_json::to_string_pretty(&report)?
                ),
            }));
        }
        if let Some((name, code, lines)) = last {
            // The last version and its report: the dialog shows them.
            crate::out!(
                "{}",
                json!({
                    "name": name, "code": code, "summary": "", "passed": false, "report": lines,
                })
            );
            return Ok(ExitCode::SUCCESS);
        }
        let kept = draft.keep();
        Err(format!(
            "no version passed `pnxr test` in {} tries; the drafts are in {}",
            request.tries,
            kept.display()
        )
        .into())
    }

    fn first_message(request: &Request, current: Option<&str>, asked: &[Asked]) -> String {
        let mut text = first_request(request, current);
        if !asked.is_empty() {
            text.push_str("\n\nQuestions already asked, and the user's answers:\n");
            for (n, a) in asked.iter().enumerate() {
                text.push_str(&format!("{}. {} -> {}\n", n + 1, a.question, a.answer));
            }
            if asked.len() >= MAX_QUESTIONS {
                text.push_str("No more questions: write the script, or answer with `error`.\n");
            }
        }
        text
    }

    fn first_request(request: &Request, current: Option<&str>) -> String {
        if let Some(code) = current {
            return format!(
                "Change this script as asked, keeping its header comment lines \
                 (`// title:` and the like) up to date. The script:\n\n```ts\n{code}\n```\n\n\
                 What to change:\n\n{}",
                request.description
            );
        }
        let kind = if request.plugin { "a plugin" } else { "a script" };
        format!("Write {kind} that does this:\n\n{}", request.description)
    }

    /// Everything Claude needs: the guide, the API and the answer format.
    fn system_prompt() -> String {
        format!(
            "You write Rhai scripts and plugins for Pairnox, a dual-pane file \
             manager. Your answer is tested with `pnxr test` on sample files; when the test \
             fails you get its report and answer again with every file.\n\n\
             Answer with `summary` (one or two sentences for the user on what it does and any \
             limits) and `files`:\n\
             - for a script: one file, a short kebab-case name ending in .rhai \
             (e.g. `sort-photos.rhai`). It runs from the command list on the active panel: use \
             `panel`, `other`, `selection`, `file()`, `dir()` and the functions of the API; \
             `args[0]` is a folder given on the command line.\n\
             - for a plugin: `plugin.json` and its script (`main.rhai`); ask in the manifest \
             only for `$PANEL`, `$OTHER` or `$SELECTION`, and give every command a \
             \"short\" name of at most 8 characters for the bottom bar.\n\
             A script starts with a header of comment lines: `// title:` (what the command \
             list shows), `// description:` (one line), and optionally `// category:` and \
             `// short:` (at most 8 characters). Comment every step: a header comment and one \
             line before each step. A script can only work on files and folders and the dialogs \
             of the API; if what is asked needs something else (the network, a new \
             command, a column in the panels, watching for changes), do not write code: answer \
             with `unsupported` (why) and `alternative` (the closest a script can do) and no \
             files.\n\
             When the request is too vague to write a working script, do not invent one and do \
             not write a script that only logs a message: answer with `error` (a short reason \
             for the user) and no files; random characters or a request with no meaning are \
             always an `error`. When the request is understandable but incomplete, you may ask \
             one closed question (`question` and 2 to 5 `options`, no files); at most three \
             questions in all, then write the script or answer with `error`.\n\
             Paths are relative, without folders other than the plugin's own. Use only the \
             API below and Rhai. Print a short line about what was done.\n\n\
             <guide>\n{}\n</guide>\n\n<api file=\"api.rhai\">\n{}\n</api>",
            pnxr_script::GUIDE,
            pnxr_rhai::reference()
        )
    }

    fn answer_schema() -> Value {
        json!({
            "type": "object",
            "properties": {
                "summary": { "type": "string" },
                "unsupported": { "type": "string" },
                "alternative": { "type": "string" },
                "question": { "type": "string" },
                "options": { "type": "array", "items": { "type": "string" } },
                "error": { "type": "string" },
                "files": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "path": { "type": "string" },
                            "content": { "type": "string" }
                        },
                        "required": ["path", "content"],
                        "additionalProperties": false
                    }
                }
            },
            "required": ["summary", "files"],
            "additionalProperties": false
        })
    }

    /// The answer in the text blocks of `content`.
    fn parse_answer<T: serde::de::DeserializeOwned>(content: &Value) -> Result<T, String> {
        let text: String = content
            .as_array()
            .into_iter()
            .flatten()
            .filter(|block| block["type"] == "text")
            .filter_map(|block| block["text"].as_str())
            .collect();
        serde_json::from_str(&text).map_err(|e| format!("Claude's answer is not readable: {e}"))
    }

    /// Writes the answer's files into `folder`; returns what to test (the
    /// script, or the plugin folder), or the problem to tell Claude.
    fn write_answer(answer: &Answer, folder: &Path, plugin: bool) -> Result<PathBuf, String> {
        if answer.files.is_empty() || answer.files.len() > 10 {
            return Err(format!("Answer with 1 to 10 files, not {}.", answer.files.len()));
        }
        for file in &answer.files {
            let path = Path::new(&file.path);
            let inside = !file.path.is_empty()
                && path.components().all(|c| matches!(c, Component::Normal(_)));
            if !inside {
                return Err(format!("{:?}: use a relative path inside the plugin.", file.path));
            }
            let destination = folder.join(path);
            let written = fs::create_dir_all(destination.parent().unwrap_or(folder))
                .and_then(|()| fs::write(&destination, &file.content));
            written.map_err(|e| format!("cannot write {}: {e}", file.path))?;
        }
        if plugin {
            if !folder.join("plugin.json").is_file() {
                return Err("A plugin needs a plugin.json.".into());
            }
            return Ok(folder.to_path_buf());
        }
        let scripts: Vec<&AnswerFile> =
            answer.files.iter().filter(|f| f.path.ends_with(".rhai")).collect();
        match scripts.as_slice() {
            [script] if !script.path.contains('/') => Ok(folder.join(&script.path)),
            _ => Err("A script is one .rhai file, without folders.".into()),
        }
    }

    /// Saves what passed: `--out`, else the scripts folder (a script) or
    /// the installed plugins (a plugin). Returns where.
    fn save(context: &AppContext, request: &Request, target: &Path) -> Result<String, String> {
        let error = |e: std::io::Error| e.to_string();
        if request.plugin {
            if let Some(out) = &request.out {
                let out = Path::new(out);
                refuse_existing(out, request.force)?;
                copy_folder(target, out).map_err(error)?;
                return Ok(format!("{} (install it with `pnxr plugin install`)", out.display()));
            }
            let plugin = pnxr_script::plugin::Plugin::load(target).map_err(|e| e.to_string())?;
            let installed = context.paths.plugins_dir().join(plugin.name());
            refuse_existing(&installed, request.force)?;
            pnxr_script::plugin::install(target, &context.paths.plugins_dir())
                .map_err(|e| e.to_string())?;
            return Ok(format!(
                "and installed plugin {} (F9, or Ctrl+Shift+P; it asks for its permissions at first use)",
                plugin.name()
            ));
        }
        let name = target.file_name().unwrap_or_default();
        let destination = match &request.out {
            Some(out) => PathBuf::from(out),
            None => {
                fs::create_dir_all(context.paths.scripts_dir()).map_err(error)?;
                context.paths.scripts_dir().join(name)
            }
        };
        refuse_existing(&destination, request.force)?;
        fs::copy(target, &destination).map_err(error)?;
        let place = if request.out.is_none() { " (F9, Scripts)" } else { "" };
        Ok(format!("{}{place}", destination.display()))
    }

    fn refuse_existing(path: &Path, force: bool) -> Result<(), String> {
        if path.exists() && !force {
            return Err(format!("{} exists; use --out or --force", path.display()));
        }
        Ok(())
    }

    fn copy_folder(from: &Path, to: &Path) -> std::io::Result<()> {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            let target = to.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                copy_folder(&entry.path(), &target)?;
            } else {
                fs::copy(entry.path(), target)?;
            }
        }
        Ok(())
    }

    /// What Claude answers for a rename: a multi-rename rule.
    #[derive(Deserialize)]
    struct RenameAnswer {
        explanation: String,
        template: String,
        find: String,
        replace: String,
        regex: bool,
        case: pnxr_ops::CaseChange,
        counter_start: u64,
        counter_step: u64,
        counter_width: usize,
    }

    fn rename_schema() -> Value {
        let text = json!({ "type": "string" });
        let number = json!({ "type": "integer" });
        json!({
            "type": "object",
            "properties": {
                "explanation": text, "template": text, "find": text, "replace": text,
                "regex": { "type": "boolean" },
                "case": { "type": "string", "enum": ["Unchanged", "Lower", "Upper", "Title"] },
                "counter_start": number, "counter_step": number, "counter_width": number
            },
            "required": ["explanation", "template", "find", "replace", "regex", "case",
                "counter_start", "counter_step", "counter_width"],
            "additionalProperties": false
        })
    }

    /// The names Claude sees: enough to show the pattern.
    const RENAME_SAMPLES: usize = 40;

    /// `pnxr ai rename`: Claude writes the multi-rename rule (template,
    /// find/replace, regex, case, counter) for the description; the rule
    /// is checked on the files and fixed when it fails. Prints the rule
    /// and the new names; renames nothing.
    pub async fn rename(
        context: &AppContext,
        description: &str,
        paths: &[String],
        model: Option<String>,
        provider: Option<String>,
        as_json: bool,
    ) -> CmdResult {
        let client = connect(context, provider.as_deref(), model)?;
        let files = crate::location::parse_all(paths)?;
        let names: Vec<&str> =
            files.iter().map(|path| path.file_name().unwrap_or_default()).collect();
        let shown = names.iter().take(RENAME_SAMPLES).copied().collect::<Vec<_>>().join("\n");
        let more = names.len().saturating_sub(RENAME_SAMPLES);
        let mut messages = vec![json!({
            "role": "user",
            "content": format!(
                "Rename these {} files: {description}\n\n<names>\n{shown}\n</names>{}",
                names.len(),
                if more > 0 { format!("\n(and {more} more like them)") } else { String::new() }
            ),
        })];
        for _ in 0..3 {
            let content = client.ask(RENAME_PROMPT, &messages, rename_schema()).await?;
            let answer: RenameAnswer = parse_answer(&content)?;
            messages.push(json!({ "role": "assistant", "content": content }));
            let rule = pnxr_ops::RenameRule {
                template: answer.template,
                find: answer.find,
                replace: answer.replace,
                regex: answer.regex,
                case: answer.case,
                counter_start: answer.counter_start,
                counter_step: answer.counter_step.max(1),
                counter_width: answer.counter_width.max(1),
            };
            match pnxr_ops::preview_renames(&files, &rule) {
                Ok(new_names) => {
                    // Names that belong to other files: `pnxr rename` and
                    // the window refuse them, so the preview shows them.
                    let conflicts =
                        pnxr_ops::rename_conflicts(&context.registry, &files, &new_names).await?;
                    let taken: Vec<&str> =
                        conflicts.iter().filter_map(|path| path.file_name()).collect();
                    if as_json {
                        let report = json!({
                            "explanation": answer.explanation,
                            "rule": rule,
                            "names": new_names,
                            "conflicts": taken,
                        });
                        crate::out!("{report}");
                    } else {
                        crate::out!("{}", answer.explanation.trim());
                        crate::out!("{}", rename_command(&rule));
                        for ((path, old), new) in files.iter().zip(&names).zip(&new_names) {
                            if old != new {
                                let mark = if conflicts.contains(&pnxr_ops::renamed(path, new)) {
                                    "  (already exists)"
                                } else {
                                    ""
                                };
                                crate::out!("{old} -> {new}{mark}");
                            }
                        }
                    }
                    return Ok(ExitCode::SUCCESS);
                }
                Err(error) => messages.push(json!({
                    "role": "user",
                    "content": format!("This rule fails on these files: {error}. Fix it."),
                })),
            }
        }
        Err("Claude found no working rule; try describing it differently".into())
    }

    /// What Claude answers for the Select by mask form.
    #[derive(Deserialize)]
    struct MaskAnswer {
        explanation: String,
        action: String,
        mask: String,
        regex: bool,
        case: bool,
        files: bool,
        folders: bool,
    }

    fn mask_schema() -> Value {
        let text = json!({ "type": "string" });
        let flag = json!({ "type": "boolean" });
        json!({
            "type": "object",
            "properties": {
                "explanation": text, "mask": text,
                "action": { "type": "string", "enum": ["Select", "Unselect", "Keep only"] },
                "regex": flag, "case": flag, "files": flag, "folders": flag
            },
            "required": ["explanation", "action", "mask", "regex", "case", "files", "folders"],
            "additionalProperties": false
        })
    }

    /// `pnxr ai mask`: Claude fills the Select by mask form for the
    /// description; the mask is checked (it must parse) and counted on the
    /// given names. Prints the form as JSON; selects nothing.
    pub async fn mask(
        context: &AppContext,
        description: &str,
        paths: &[String],
        current: Option<String>,
        model: Option<String>,
        provider: Option<String>,
        as_json: bool,
    ) -> CmdResult {
        let client = connect(context, provider.as_deref(), model)?;
        let names: Vec<&str> = paths.iter().map(String::as_str).collect();
        let shown = names.iter().take(RENAME_SAMPLES * 5).copied().collect::<Vec<_>>().join("\n");
        let more = names.len().saturating_sub(RENAME_SAMPLES * 5);
        let before = current
            .map(|c| format!("\n\nThe form now holds (change it as asked): {c}"))
            .unwrap_or_default();
        let mut messages = vec![json!({
            "role": "user",
            "content": format!(
                "{description}{before}\n\n<names>\n{shown}\n</names>{}",
                if more > 0 { format!("\n(and {more} more like them)") } else { String::new() }
            ),
        })];
        for _ in 0..3 {
            let content = client.ask(MASK_PROMPT, &messages, mask_schema()).await?;
            let answer: MaskAnswer = parse_answer(&content)?;
            messages.push(json!({ "role": "assistant", "content": content }));
            let source = if answer.regex && !answer.mask.trim_start().starts_with("re:") {
                format!("re:{}", answer.mask)
            } else {
                answer.mask.clone()
            };
            match pnxr_index::Mask::parse_with(&source, answer.case) {
                Ok(mask) => {
                    let matches = names.iter().filter(|name| mask.matches(name)).count();
                    if as_json {
                        let report = json!({
                            "explanation": answer.explanation,
                            "action": answer.action,
                            "mask": answer.mask,
                            "regex": answer.regex,
                            "case": answer.case,
                            "files": answer.files,
                            "folders": answer.folders,
                            "matches": matches,
                            "total": names.len(),
                        });
                        crate::out!("{report}");
                    } else {
                        crate::out!("{}", answer.explanation.trim());
                        crate::out!("{}: {source} ({matches} of {})", answer.action, names.len());
                    }
                    return Ok(ExitCode::SUCCESS);
                }
                Err(error) => messages.push(json!({
                    "role": "user",
                    "content": format!("This mask is not valid: {}. Fix it.", error.reason),
                })),
            }
        }
        Err("Claude found no valid mask; try describing it differently".into())
    }

    /// What Claude answers for the Search form.
    #[derive(Deserialize)]
    struct SearchAnswer {
        explanation: String,
        name: String,
        name_regex: bool,
        content: String,
        content_regex: bool,
        size_from: String,
        size_to: String,
        newer: String,
        older: String,
        subfolders: bool,
        case: bool,
        archives: bool,
    }

    fn search_schema() -> Value {
        let text = json!({ "type": "string" });
        let flag = json!({ "type": "boolean" });
        json!({
            "type": "object",
            "properties": {
                "explanation": text, "name": text, "content": text, "size_from": text,
                "size_to": text, "newer": text, "older": text,
                "name_regex": flag, "content_regex": flag, "subfolders": flag, "case": flag,
                "archives": flag
            },
            "required": ["explanation", "name", "name_regex", "content", "content_regex",
                "size_from", "size_to", "newer", "older", "subfolders", "case", "archives"],
            "additionalProperties": false
        })
    }

    /// What is wrong with a search answer, in words for Claude.
    fn search_problem(answer: &SearchAnswer) -> Option<String> {
        let name = if answer.name.trim().is_empty() { "*" } else { answer.name.as_str() };
        let source = if answer.name_regex && !name.starts_with("re:") {
            format!("re:{name}")
        } else {
            name.to_owned()
        };
        if let Err(error) = pnxr_index::Mask::parse_with(&source, answer.case) {
            return Some(format!("The name is not valid: {}", error.reason));
        }
        if !answer.content.is_empty() {
            let pattern = answer.content.strip_prefix("re:");
            let query = match pattern {
                Some(p) => pnxr_index::ContentQuery::regex(p, answer.case),
                None if answer.content_regex => {
                    pnxr_index::ContentQuery::regex(&answer.content, answer.case)
                }
                None => Ok(pnxr_index::ContentQuery::text(&answer.content, answer.case)),
            };
            if let Err(error) = query {
                return Some(format!("The text is not a valid regular expression: {error}"));
            }
        }
        for (what, text) in [("size_from", &answer.size_from), ("size_to", &answer.size_to)] {
            if !text.is_empty() && pnxr_panel::format::parse_size(text).is_none() {
                return Some(format!("{what} \"{text}\" is not a size (use 10k, 2.5M, 1G)"));
            }
        }
        for (what, text) in [("newer", &answer.newer), ("older", &answer.older)] {
            if !text.is_empty()
                && let Err(error) = pnxr_panel::format::parse_age(text)
            {
                return Some(format!("{what}: {error}"));
            }
        }
        None
    }

    /// `pnxr ai search`: Claude fills the Search form for the description;
    /// every field is checked. Prints the form as JSON; searches nothing.
    pub async fn search(
        context: &AppContext,
        description: &str,
        names: &[String],
        current: Option<String>,
        model: Option<String>,
        provider: Option<String>,
        as_json: bool,
    ) -> CmdResult {
        let client = connect(context, provider.as_deref(), model)?;
        let shown = names.iter().take(200).cloned().collect::<Vec<_>>().join("\n");
        let before = current
            .map(|c| format!("\n\nThe form now holds (change it as asked): {c}"))
            .unwrap_or_default();
        let mut messages = vec![json!({
            "role": "user",
            "content": format!("{description}{before}\n\n<names>\n{shown}\n</names>"),
        })];
        for _ in 0..3 {
            let content = client.ask(SEARCH_PROMPT, &messages, search_schema()).await?;
            let answer: SearchAnswer = parse_answer(&content)?;
            messages.push(json!({ "role": "assistant", "content": content }));
            match search_problem(&answer) {
                None => {
                    if as_json {
                        crate::out!(
                            "{}",
                            json!({
                                "explanation": answer.explanation,
                                "name": answer.name,
                                "name_regex": answer.name_regex,
                                "content": answer.content,
                                "content_regex": answer.content_regex,
                                "size_from": answer.size_from,
                                "size_to": answer.size_to,
                                "newer": answer.newer,
                                "older": answer.older,
                                "subfolders": answer.subfolders,
                                "case": answer.case,
                                "archives": answer.archives,
                            })
                        );
                    } else {
                        crate::out!("{}", answer.explanation.trim());
                        crate::out!(
                            "name {}{}, containing {:?}{}, size {}..{}, age {}..{}{}{}{}",
                            answer.name,
                            if answer.name_regex { " (regex)" } else { "" },
                            answer.content,
                            if answer.content_regex { " (regex)" } else { "" },
                            answer.size_from,
                            answer.size_to,
                            answer.newer,
                            answer.older,
                            if answer.subfolders { "" } else { ", this folder only" },
                            if answer.case { ", case" } else { "" },
                            if answer.archives { ", archives" } else { "" },
                        );
                    }
                    return Ok(ExitCode::SUCCESS);
                }
                Some(problem) => messages.push(json!({
                    "role": "user",
                    "content": format!("{problem}. Fix it."),
                })),
            }
        }
        Err("Claude found no valid search; try describing it differently".into())
    }

    const SEARCH_PROMPT: &str = "You fill the Search form of Pairnox, a file manager. `name`: \
        wildcard patterns separated by ; or , (`*` any run, `?` one character, `!` in front \
        leaves out what matches: `*.log;!old*`), or `has:text`; with `name_regex` true it is a \
        Rust regular expression found anywhere in the name (anchor with ^ and $). Use `*` for \
        any name. `content`: text to find inside the files, empty for any file; with \
        `content_regex` true a regular expression. `size_from` and `size_to`: sizes such as 10k, \
        2.5M, 1G, empty when not asked. `newer`: the file changed less than this long ago (12h, \
        7d, 2w, 3m for months, 1y); `older`: changed more than this long ago; empty when not \
        asked. `subfolders` true looks in the folders below too (the usual); false only the \
        folder itself. `case` true: letters must match in case (usually false). `archives` true \
        looks inside zip and other archives too. Set every field. `explanation`: one short \
        sentence, in the language of the request.";

    /// What Claude answers for the Multi-rename template.
    #[derive(Deserialize)]
    struct TemplateAnswer {
        explanation: String,
        template: String,
    }

    fn template_schema() -> Value {
        let text = json!({ "type": "string" });
        json!({
            "type": "object",
            "properties": { "explanation": text, "template": text },
            "required": ["explanation", "template"],
            "additionalProperties": false
        })
    }

    /// `pnxr ai template`: Claude writes the Multi-rename template for the
    /// description; it is checked (it must parse) and shown on the names.
    pub async fn template(
        context: &AppContext,
        description: &str,
        names: &[String],
        current: Option<String>,
        model: Option<String>,
        provider: Option<String>,
        as_json: bool,
    ) -> CmdResult {
        let client = connect(context, provider.as_deref(), model)?;
        let shown = names.iter().take(200).cloned().collect::<Vec<_>>().join("\n");
        let before = current
            .map(|c| format!("\n\nThe template now is (change it as asked): {c}"))
            .unwrap_or_default();
        let mut messages = vec![json!({
            "role": "user",
            "content": format!("{description}{before}\n\n<names>\n{shown}\n</names>"),
        })];
        for _ in 0..3 {
            let content = client.ask(TEMPLATE_PROMPT, &messages, template_schema()).await?;
            let answer: TemplateAnswer = parse_answer(&content)?;
            messages.push(json!({ "role": "assistant", "content": content }));
            match pnxr_ops::NameTemplate::parse(&answer.template) {
                Ok(parsed) => {
                    let example = names.first().map(|name| {
                        let item = pnxr_ops::Item { name, parent: "", date: "", is_dir: false };
                        parsed.render(&item, 0, pnxr_ops::Counter::default())
                    });
                    if as_json {
                        crate::out!(
                            "{}",
                            json!({ "explanation": answer.explanation, "template": answer.template })
                        );
                    } else {
                        crate::out!("{}", answer.explanation.trim());
                        crate::out!("{}", answer.template);
                        if let (Some(before), Some(after)) = (names.first(), example) {
                            crate::out!("{before} -> {after}");
                        }
                    }
                    return Ok(ExitCode::SUCCESS);
                }
                Err(error) => messages.push(json!({
                    "role": "user",
                    "content": format!("This template is not valid: {error}. Fix it."),
                })),
            }
        }
        Err("Claude found no valid template; try describing it differently".into())
    }

    const TEMPLATE_PROMPT: &str = "You write the template of the Multi-rename form of Pairnox, \
        a file manager: one line that gives the whole new name. Placeholders in braces: {name} \
        (name without extension), {ext} (extension without the dot), {counter} or {counter:3} \
        (counter, 3 digits), {date} (file date, 2026-12-01), {parent} (folder name); {{ and }} \
        are literal braces. After the word, changes in order: lower, upper, title, \
        `replace A with B` (literal text), `remove A`, `regex \"A\" with \"B\"` (regular \
        expression, only when nothing simpler works). Text with spaces goes in quotes, or write \
        `space`: {name replace space with _}. Typical: photo-{counter:3}.{ext lower}. Always \
        keep the extension unless asked to change it. `explanation`: one short sentence, in the \
        language of the request.";

    const MASK_PROMPT: &str = "You fill the Select by mask form of Pairnox, a file manager. \
        `action`: Select, Unselect or Keep only. `mask`: wildcard patterns separated by ; or , \
        (`*` any run, `?` one character, `[ab]` a class, `!` in front leaves out what matches: \
        `*.log;!old*`), or `has:text` for names containing text; with `regex` true it is a \
        Rust regular expression found anywhere in the name (anchor with ^ and $). `case` true: \
        letters must match in case (usually false). `files` and `folders`: what the mask looks \
        at (usually files only). Match the real names you are shown. `explanation`: one \
        short sentence, in the language of the request.";

    /// The `pnxr rename` options of `rule`, to see (and reuse) it.
    fn rename_command(rule: &pnxr_ops::RenameRule) -> String {
        let quote = |text: &str| format!("'{}'", text.replace('\'', "'\\''"));
        let mut line = format!("pnxr rename --template {}", quote(&rule.template));
        if !rule.find.is_empty() {
            line += &format!(" --find {} --replace {}", quote(&rule.find), quote(&rule.replace));
            if rule.regex {
                line += " --regex";
            }
        }
        let case = match rule.case {
            pnxr_ops::CaseChange::Unchanged => "",
            pnxr_ops::CaseChange::Lower => " --case lower",
            pnxr_ops::CaseChange::Upper => " --case upper",
            pnxr_ops::CaseChange::Title => " --case title",
        };
        line += case;
        if rule.template.contains("[C]") {
            line += &format!(
                " --start {} --step {} --digits {}",
                rule.counter_start, rule.counter_step, rule.counter_width
            );
        }
        line
    }

    const RENAME_PROMPT: &str = "You write rules for the multi-rename of Pairnox, a \
        file manager. A rule renames every file the same way, in this order:\n\
        1. `template` builds the name: [N] name without extension, [N2-5] characters 2 to 5 \
        of it (1-based), [N3-] from character 3, [E] extension without the dot, [X] \
        extension with the dot (or nothing), [C] counter, [P] parent folder name, [[ and ]] \
        literal brackets; other text is kept. `[N][X]` keeps the name.\n\
        2. `find` / `replace` (when `find` is not empty) on that result: literal text, or \
        with `regex` true a Rust regular expression (no look-around, no backreferences in \
        the pattern) whose `replace` may use $1, ${name}; every match is replaced.\n\
        3. `case`: Unchanged, Lower, Upper or Title.\n\
        The counter starts at `counter_start`, adds `counter_step` per file (in the order \
        given) and has at least `counter_width` digits; use 1, 1, 1 when there is no [C].\n\
        Prefer the simplest rule; keep extensions unless asked. New names must differ from \
        each other. `explanation`: one short sentence, in the language of the request.";

    /// The AI service over HTTPS (there is no official Rust SDK): the
    /// Anthropic Messages API, or the OpenAI chat API that OpenRouter and
    /// local servers speak.
    struct Client {
        http: reqwest::Client,
        kind: AiKind,
        key: String,
        model: String,
        url: String,
    }

    impl Client {
        fn new(provider: &AiProvider, key: String, model: String) -> Result<Self, String> {
            // reqwest is built without a crypto provider; use ring, as
            // WebDAV and S3 do. Installing twice fails harmlessly.
            let _ = rustls::crypto::ring::default_provider().install_default();
            let http = reqwest::Client::builder()
                .user_agent(concat!("Pairnox/", env!("CARGO_PKG_VERSION")))
                .connect_timeout(Duration::from_secs(30))
                .timeout(Duration::from_secs(600))
                .build()
                .map_err(|e| format!("cannot start the HTTP client: {e}"))?;
            // `PNXR_AI_URL` names another server (tests).
            let base = std::env::var("PNXR_AI_URL")
                .ok()
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| provider.base_url.clone());
            if base.trim().is_empty() {
                return Err(format!(
                    "no address for {}: set it in Settings, AI providers",
                    provider.name
                ));
            }
            let base = base.trim_end_matches('/');
            let url = match provider.kind {
                AiKind::Anthropic => format!("{base}/v1/messages"),
                AiKind::OpenAi => format!("{base}/chat/completions"),
            };
            Ok(Client { http, kind: provider.kind, key, model, url })
        }

        /// One request; the answer's content blocks.
        async fn ask(
            &self,
            system: &str,
            messages: &[Value],
            schema: Value,
        ) -> Result<Value, String> {
            match self.kind {
                AiKind::Anthropic => self.ask_anthropic(system, messages, schema).await,
                AiKind::OpenAi => self.ask_openai(system, messages, schema).await,
            }
        }

        /// The OpenAI chat API: the schema goes into the instructions and the
        /// reply is asked as a JSON object (every server that speaks this API
        /// knows that; not all know schemas). The answer comes back as one
        /// text block, like Anthropic's.
        async fn ask_openai(
            &self,
            system: &str,
            messages: &[Value],
            schema: Value,
        ) -> Result<Value, String> {
            let system = format!(
                "{system}\n\nAnswer with one JSON object and nothing else, matching this JSON \
                 schema:\n{schema}"
            );
            let mut all = vec![json!({ "role": "system", "content": system })];
            for message in messages {
                all.push(json!({
                    "role": message["role"],
                    "content": flat_text(&message["content"]),
                }));
            }
            let body = json!({
                "model": self.model,
                "messages": all,
                "response_format": { "type": "json_object" },
            });
            let mut request = self.http.post(&self.url).header("content-type", "application/json");
            if !self.key.is_empty() {
                request = request.bearer_auth(&self.key);
            }
            let response = request
                .body(body.to_string())
                .send()
                .await
                .map_err(|e| format!("cannot reach the AI service at {}: {e}", self.url))?;
            let status = response.status();
            let text = response.text().await.map_err(|e| format!("the AI service stopped: {e}"))?;
            let reply: Value = serde_json::from_str(&text)
                .map_err(|_| format!("the AI service answered {status}: {text}"))?;
            if !status.is_success() {
                let message =
                    reply["error"]["message"].as_str().or(reply["error"].as_str()).unwrap_or(&text);
                return Err(format!("the AI service answered {status}: {message}"));
            }
            let choice = &reply["choices"][0];
            if choice["finish_reason"].as_str() == Some("length") {
                return Err("the answer was too long; ask for something smaller".into());
            }
            let content = choice["message"]["content"].as_str().unwrap_or_default();
            if content.trim().is_empty() {
                let why = choice["message"]["refusal"].as_str().unwrap_or("it sent no answer");
                return Err(format!("the model declined to write this script: {why}"));
            }
            Ok(json!([{ "type": "text", "text": content }]))
        }

        async fn ask_anthropic(
            &self,
            system: &str,
            messages: &[Value],
            schema: Value,
        ) -> Result<Value, String> {
            let mut body = json!({
                "model": self.model,
                "max_tokens": 16000,
                "system": system,
                "messages": messages,
                "output_config": {
                    "effort": "high",
                    "format": { "type": "json_schema", "schema": schema }
                },
            });
            let mut request = self
                .http
                .post(&self.url)
                .header("x-api-key", &self.key)
                .header("anthropic-version", "2026-10-21")
                .header("content-type", "application/json");
            if WITH_FALLBACKS.contains(&self.model.as_str()) {
                body["fallbacks"] = json!("default");
                request = request.header("anthropic-beta", "server-side-fallback-2026-07-01");
            }
            let response = request
                .body(body.to_string())
                .send()
                .await
                .map_err(|e| format!("cannot reach the Claude API: {e}"))?;
            let status = response.status();
            let text = response.text().await.map_err(|e| format!("the Claude API stopped: {e}"))?;
            let reply: Value = serde_json::from_str(&text)
                .map_err(|_| format!("the Claude API answered {status}: {text}"))?;
            if !status.is_success() {
                let message = reply["error"]["message"].as_str().unwrap_or(&text);
                return Err(format!("the Claude API answered {status}: {message}"));
            }
            match reply["stop_reason"].as_str() {
                Some("refusal") => {
                    let why = reply["stop_details"]["explanation"].as_str().unwrap_or("");
                    Err(format!("Claude declined to write this script. {why}").trim().to_owned())
                }
                Some("max_tokens") => {
                    Err("the answer was too long; ask for something smaller".into())
                }
                _ => Ok(reply["content"].clone()),
            }
        }
    }

    /// The text of a message's content: a string, or the text blocks of a
    /// list (thinking blocks are left out).
    fn flat_text(content: &Value) -> String {
        match content {
            Value::String(text) => text.clone(),
            Value::Array(blocks) => blocks
                .iter()
                .filter(|b| b["type"].as_str() == Some("text"))
                .filter_map(|b| b["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n"),
            other => other.to_string(),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn answer(files: &[(&str, &str)]) -> Answer {
            Answer {
                summary: String::new(),
                unsupported: String::new(),
                alternative: String::new(),
                question: String::new(),
                options: Vec::new(),
                error: String::new(),
                files: files
                    .iter()
                    .map(|(p, c)| AnswerFile { path: (*p).into(), content: (*c).into() })
                    .collect(),
            }
        }

        #[test]
        fn answers_stay_in_their_folder() {
            let dir = tempfile::TempDir::new().unwrap();
            let script = write_answer(&answer(&[("a.rhai", "x")]), dir.path(), false).unwrap();
            assert_eq!(script, dir.path().join("a.rhai"));
            for bad in ["../a.rhai", "/etc/a.rhai", "sub/a.rhai", ""] {
                assert!(write_answer(&answer(&[(bad, "x")]), dir.path(), false).is_err(), "{bad}");
            }
            assert!(write_answer(&answer(&[("main.rhai", "x")]), dir.path(), true).is_err());
        }

        #[test]
        fn the_answer_is_read_from_the_text_blocks() {
            let content = json!([
                { "type": "thinking", "thinking": "" },
                { "type": "text", "text": "{\"summary\":\"s\",\"files\":[]}" }
            ]);
            assert_eq!(parse_answer::<Answer>(&content).unwrap().summary, "s");
            assert!(parse_answer::<Answer>(&json!([])).is_err());
        }
    }
}
