//! `pnxr run`: Rhai scripts with the API of `pnxr-host`.

#[cfg(feature = "scripting")]
use std::process::ExitCode;

use pnxr_app::AppContext;

use super::CmdResult;
use crate::cli::{PluginArgs, RunArgs};

/// Runs a script with the permissions given on the command line.
#[cfg(feature = "scripting")]
pub async fn run(context: &AppContext, args: RunArgs) -> CmdResult {
    use std::sync::Arc;

    use pnxr_script::{Permissions, ScriptOptions};

    if args.types {
        print!("{}", pnxr_rhai::reference());
        return Ok(ExitCode::SUCCESS);
    }
    if args.guide {
        print!("{}", pnxr_script::GUIDE);
        return Ok(ExitCode::SUCCESS);
    }
    let name = args.script.expect("clap requires a script unless --types");
    let source = std::fs::read_to_string(&name).map_err(|e| format!("{name}: {e}"))?;

    let mut permissions = if args.allow_all { Permissions::all() } else { Permissions::none() };
    if args.privileges {
        let privileges = pnxr_script::privileges::Privileges::of_source(&source)?;
        privileges.check()?;
        let panel = match &args.panel {
            Some(panel) => crate::location::parse(panel)?,
            None => crate::location::parse(&std::env::current_dir()?.display().to_string())?,
        };
        let other = match &args.other {
            Some(other) => crate::location::parse(other)?,
            None => panel.clone(),
        };
        permissions = privileges.permissions(&panel, &other);
    }
    for location in &args.allow_read {
        permissions.allow_read(crate::location::parse(location)?);
    }
    for location in &args.allow_write {
        permissions.allow_write(crate::location::parse(location)?);
    }
    for name in &args.allow_api {
        permissions.allow_api(name);
    }
    let time_limit = args
        .timeout
        .map(|seconds| {
            std::time::Duration::try_from_secs_f64(seconds)
                .map_err(|_| format!("--timeout {seconds}: not a number of seconds"))
        })
        .transpose()?;
    let invocation = match &args.panel {
        Some(panel) => Some(pnxr_script::Invocation::new(
            "run",
            Some(&crate::location::parse(panel)?),
            args.other.as_deref().map(crate::location::parse).transpose()?.as_ref(),
            &crate::location::parse_all(&args.selected)?,
        )),
        None => None,
    };
    let mut options = ScriptOptions::new(
        context.registry.clone(),
        std::env::current_dir()?,
        permissions,
        Arc::new(|line| crate::out!("{line}")),
    );
    options.args = args.args;
    options.heap_limit = args.memory.max(16) * 1024 * 1024;
    options.time_limit = time_limit;
    options.invocation = invocation;
    options.ui = Some(super::script_test::answers_ui(args.answers.as_deref())?);
    if !args.allow_api.is_empty() {
        let setup = pnxr_script::apis::ApiSetup {
            plugins_dir: context.paths.plugins_dir(),
            grants_file: context.paths.plugin_grants_file(),
        };
        let caller = pnxr_script::plugin::Context {
            panel: args.panel.as_deref().map(crate::location::parse).transpose()?,
            other: args.other.as_deref().map(crate::location::parse).transpose()?,
            selection: crate::location::parse_all(&args.selected)?,
            home: home_dir(),
            ..pnxr_script::plugin::Context::default()
        };
        options.apis = Some(Arc::new(pnxr_script::apis::PluginApis::new(
            setup,
            &caller,
            context.registry.clone(),
            options.output.clone(),
        )));
    }
    pnxr_script::run(&name, &source, options).await?;
    Ok(ExitCode::SUCCESS)
}

/// `pnxr plugin ...`.
#[cfg(feature = "scripting")]
pub async fn plugin(context: &AppContext, args: PluginArgs) -> CmdResult {
    use std::sync::Arc;

    use pnxr_script::catalog;
    use pnxr_script::plugin::{self, Context, Grants};

    use crate::cli::PluginAction;

    let args = match args.action {
        PluginAction::New { name, rust, dir } => return super::plugin_build::new(&name, rust, dir),
        PluginAction::Build { dir, locked } => {
            return super::plugin_build::build(dir.as_deref(), locked);
        }
        PluginAction::Pack { dir, out, locked } => {
            return super::plugin_build::pack(dir.as_deref(), out, locked);
        }
        action => PluginArgs { action },
    };
    let plugins_dir = context.paths.plugins_dir();
    let mut grants = Grants::load(&context.paths.plugin_grants_file())?;
    let mut lock = pnxr_script::source::Lock::load(&context.paths.plugin_lock_file())?;
    let installed = |name: &str| -> Result<plugin::Plugin, String> {
        plugin::Plugin::load(&plugins_dir.join(name))
            .map_err(|_| format!("no plugin {name:?} is installed (see `pnxr plugin list`)"))
    };
    match args.action {
        PluginAction::List => {
            let (plugins, problems) = plugin::discover(&plugins_dir);
            for problem in problems {
                eprintln!("pnxr: {problem}");
            }
            for plugin in &plugins {
                let manifest = &plugin.manifest;
                let state = if grants.is_granted(plugin) { "allowed" } else { "not allowed yet" };
                crate::out!(
                    "{} {} ({state})  {}",
                    manifest.name,
                    manifest.version,
                    manifest.description
                );
                if let Some(zip) = lock.get(&manifest.name).and_then(|s| s.zip.as_ref()) {
                    let from = lock.get(&manifest.name).map_or("", |s| s.url.as_str());
                    crate::out!(
                        "    from {from}: {} (sha256 {})",
                        zip.url,
                        &zip.sha256[..zip.sha256.len().min(12)]
                    );
                } else if let Some(source) = lock.get(&manifest.name) {
                    let reference =
                        source.reference.as_deref().map(|r| format!("#{r}")).unwrap_or_default();
                    crate::out!(
                        "    from {}{reference} at {}",
                        source.url,
                        &source.commit[..source.commit.len().min(10)]
                    );
                }
                for command in &manifest.commands {
                    crate::out!("    {}  {}", command.id, command.title);
                }
                for line in manifest.permissions.describe() {
                    crate::out!("    may {line}");
                }
            }
        }
        PluginAction::Available { search, refresh } => {
            let specs = repository_specs(&context.config);
            let (entries, problems) =
                catalog::available(&context.paths.plugin_catalog_dir(), &specs, refresh);
            for problem in problems {
                eprintln!("pnxr: {problem}");
            }
            let rows = catalog::rows(&entries, search.as_deref().unwrap_or(""), &plugins_dir);
            if rows.is_empty() {
                crate::out!("no plugin found");
            }
            for row in rows {
                let state = row.state();
                crate::out!(
                    "{} {}  [{}]{}{}",
                    row.entry.name,
                    row.entry.version,
                    row.origin(),
                    if state.is_empty() { String::new() } else { format!(" ({state})") },
                    if row.entry.description.is_empty() {
                        String::new()
                    } else {
                        format!("  {}", row.entry.description)
                    },
                );
            }
        }
        PluginAction::Repo { action } => return repo(context, action),
        PluginAction::Install { source, subdir, yes, downgrade } => {
            let options = catalog::InstallOptions { allow_downgrade: downgrade };
            let mut proposals: Vec<String> = Vec::new();
            let plugin = match pnxr_script::source::parse_repository(&source) {
                Some(repository) => {
                    eprintln!("pnxr: fetching {}…", repository.url);
                    pnxr_script::source::install(
                        &repository,
                        subdir.as_deref(),
                        &plugins_dir,
                        &mut lock,
                    )?
                }
                None if !named_folder(&source) => {
                    if subdir.is_some() {
                        return Err("--subdir applies to a Git repository only".into());
                    }
                    let specs = repository_specs(&context.config);
                    let (entries, problems) =
                        catalog::available(&context.paths.plugin_catalog_dir(), &specs, false);
                    for problem in problems {
                        eprintln!("pnxr: {problem}");
                    }
                    let entry = catalog::find(&entries, &source)?;
                    if let Some(from) = catalog::other_origin(entry, &lock, &plugins_dir) {
                        let question = format!(
                            "{} is installed from {from}; replace it with the one from {}?",
                            entry.name, entry.listed_in
                        );
                        if !yes
                            && !(crate::prompt::interactive() && crate::prompt::confirm(&question))
                        {
                            return Err(
                                format!("not installed: {question} (confirm with --yes)").into()
                            );
                        }
                    }
                    match &entry.zip_url {
                        Some(url) => eprintln!("pnxr: downloading {url}…"),
                        None => eprintln!("pnxr: fetching {}…", entry.repository),
                    }
                    let plugin = catalog::install(entry, &plugins_dir, &mut lock, options)?;
                    for missing in
                        catalog::missing_providers(&entry.requires, &entries, &plugins_dir)
                    {
                        proposals.push(match missing.providers.first() {
                            Some(provider) => format!(
                                "{} calls {}, which no installed plugin provides: install {provider} (`pnxr plugin install {provider}`)",
                                entry.name, missing.required
                            ),
                            None => format!(
                                "{} calls {}, which no installed plugin provides and no catalogue offers",
                                entry.name, missing.required
                            ),
                        });
                    }
                    plugin
                }
                None => {
                    if subdir.is_some() {
                        return Err("--subdir applies to a Git repository only".into());
                    }
                    let path = std::path::Path::new(&source);
                    let plugin = if path.is_file()
                        && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"))
                    {
                        let installed =
                            pnxr_script::release::install_zip_file(path, &plugins_dir, downgrade)?;
                        eprintln!("pnxr: zip sha256 {}", installed.zip_sha256);
                        installed.plugin
                    } else {
                        plugin::install(path, &plugins_dir)?
                    };
                    // A copy from a folder or a file no longer follows its repository.
                    lock.forget(plugin.name())?;
                    plugin
                }
            };
            crate::out!("installed {} {}", plugin.name(), plugin.manifest.version);
            for warning in plugin.warnings() {
                eprintln!("pnxr: {warning}");
            }
            for proposal in proposals {
                eprintln!("pnxr: {proposal}");
            }
            if !grants.is_granted(&plugin) {
                eprintln!(
                    "pnxr: it asks to {}; allow it with `pnxr plugin allow {}` or at first use",
                    plugin.manifest.permissions.describe().join(", "),
                    plugin.name()
                );
            }
        }
        PluginAction::Update { names } => {
            let names: Vec<String> =
                if names.is_empty() { lock.names().map(str::to_owned).collect() } else { names };
            if names.is_empty() {
                crate::out!("no plugin was installed from a catalogue or from Git");
            }
            let mut failed = false;
            let specs = repository_specs(&context.config);
            for name in names {
                match catalog::update(
                    &name,
                    &context.paths.plugin_catalog_dir(),
                    &specs,
                    &plugins_dir,
                    &mut lock,
                ) {
                    Ok(catalog::Updated::Current { version }) => {
                        crate::out!("{name} {version} is up to date");
                    }
                    Ok(catalog::Updated::Newer { plugin, from }) => {
                        crate::out!("updated {name} {from} -> {}", plugin.manifest.version);
                        if !grants.is_granted(&plugin) {
                            eprintln!(
                                "pnxr: {name} now asks to {}; allow it with `pnxr plugin allow {name}` or at first use",
                                plugin.manifest.permissions.describe().join(", ")
                            );
                        }
                    }
                    Err(e) => {
                        eprintln!("pnxr: {name}: {e}");
                        failed = true;
                    }
                }
            }
            if failed {
                return Ok(ExitCode::from(1));
            }
        }
        PluginAction::New { .. } | PluginAction::Build { .. } | PluginAction::Pack { .. } => {
            unreachable!("handled above")
        }
        PluginAction::Remove { name } => {
            let plugin = installed(&name)?;
            std::fs::remove_dir_all(&plugin.dir)?;
            grants.revoke(&name)?;
            lock.forget(&name)?;
            crate::out!("removed {name}");
        }
        PluginAction::Allow { name } => grants.grant(&installed(&name)?)?,
        PluginAction::Deny { name } => grants.revoke(&name)?,
        PluginAction::Run { name, command, selection, panel, other } => {
            let plugin = installed(&name)?;
            if !grants.is_granted(&plugin) {
                let request = plugin.manifest.permissions.describe().join(", ");
                let question = format!("Allow plugin {name} to {request}?");
                if !crate::prompt::interactive() {
                    return Err(format!(
                        "plugin {name} asks to {request}: allow it with `pnxr plugin allow {name}`"
                    )
                    .into());
                }
                if !crate::prompt::confirm(&question) {
                    return Ok(ExitCode::from(1));
                }
                grants.grant(&plugin)?;
            }
            let panel = match panel {
                Some(text) => crate::location::parse(&text)?,
                None => pnxr_vfs::VfsPath::from_local(std::env::current_dir()?)?,
            };
            let invocation = Context {
                panel: Some(panel),
                other: other.as_deref().map(crate::location::parse).transpose()?,
                selection: crate::location::parse_all(&selection)?,
                home: home_dir(),
                results: false,
                data_dir: Some(context.paths.data_dir.clone()),
                apis: Some(pnxr_script::apis::ApiSetup {
                    plugins_dir: plugins_dir.clone(),
                    grants_file: context.paths.plugin_grants_file(),
                }),
                ..Context::default()
            };
            let output: pnxr_script::Output = Arc::new(|line| crate::out!("{line}"));
            plugin.run(&command, &invocation, context.registry.clone(), output).await?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// The user's home folder.
#[cfg(feature = "scripting")]
fn home_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(Into::into)
}

#[cfg(not(feature = "scripting"))]
pub async fn plugin(_context: &AppContext, _args: PluginArgs) -> CmdResult {
    Err("plugins are not part of this build (server builds leave them out)".into())
}

#[cfg(not(feature = "scripting"))]
pub async fn run(_context: &AppContext, _args: RunArgs) -> CmdResult {
    Err("scripts are not part of this build (server builds leave them out)".into())
}

/// The repositories in use: the official one (unless switched off; at the
/// address of the settings when there is one) and the user's.
#[cfg(feature = "scripting")]
fn repository_specs(config: &pnxr_config::Config) -> Vec<pnxr_script::catalog::RepositorySpec> {
    let extra: Vec<_> = config
        .plugins
        .repositories
        .iter()
        .map(|r| pnxr_script::catalog::RepositorySpec::new(r.url.clone(), r.reference.clone()))
        .collect();
    pnxr_script::catalog::repositories(
        config.plugins.official,
        Some(&config.plugins.catalog_url),
        &extra,
    )
}

/// Whether `text` names something on disk (a folder to install from), as
/// opposed to a plugin's name.
#[cfg(feature = "scripting")]
fn named_folder(text: &str) -> bool {
    std::path::Path::new(text).exists() || text.contains(['/', '\\']) || text.starts_with('.')
}

/// `pnxr plugin repo ...`.
#[cfg(feature = "scripting")]
fn repo(context: &AppContext, action: crate::cli::RepoAction) -> CmdResult {
    use pnxr_config::PluginRepository;
    use pnxr_script::catalog::RepositorySpec;

    use crate::cli::RepoAction;

    let mut config = context.config.clone();
    match action {
        RepoAction::List => {
            if config.plugins.official {
                let official =
                    RepositorySpec::official_at(Some(&config.plugins.catalog_url)).label();
                let built_in = config.plugins.catalog_url.trim().is_empty();
                crate::out!(
                    "{official}  (official{})",
                    if built_in { "" } else { ", from the settings" }
                );
            } else {
                crate::out!("official repository is off (pnxr plugin repo official on)");
            }
            for repository in &config.plugins.repositories {
                crate::out!("{}", repository.label());
            }
            return Ok(ExitCode::SUCCESS);
        }
        RepoAction::Add { repository, yes } => {
            let spec = RepositorySpec::parse(&repository)
                .ok_or_else(|| format!("{repository:?} is not a Git repository address"))?;
            if !yes {
                let question = format!(
                    "Add {}? Its plugins run code on your files once you allow them",
                    spec.label()
                );
                if !crate::prompt::interactive() || !crate::prompt::confirm(&question) {
                    return Err("not added (confirm with --yes)".into());
                }
            }
            eprintln!("pnxr: checking {}…", spec.url);
            let (entries, problems) =
                pnxr_script::catalog::refresh(&context.paths.plugin_catalog_dir(), &spec)?;
            if entries.is_empty() {
                return Err(format!(
                    "{} has no catalog/ or plugins/ folder with plugins{}",
                    spec.url,
                    problems.first().map(|p| format!(" ({p})")).unwrap_or_default()
                )
                .into());
            }
            if !config.plugins.add(PluginRepository { url: spec.url, reference: spec.reference }) {
                crate::out!("already in the list");
                return Ok(ExitCode::SUCCESS);
            }
            crate::out!("added: {} plugin(s) available", entries.len());
        }
        RepoAction::Remove { repository } => {
            if !config.plugins.remove(&repository) {
                return Err(
                    format!("{repository:?} is not in the list (pnxr plugin repo list)").into()
                );
            }
            crate::out!("removed (plugins installed from it stay installed)");
        }
        RepoAction::Official { state } => match state.as_str() {
            "on" => config.plugins.official = true,
            "off" => config.plugins.official = false,
            "reset" => config.plugins.catalog_url.clear(),
            address => {
                let spec = RepositorySpec::parse(address).ok_or_else(|| {
                    format!("{address:?} is not on, off, reset or a Git repository address")
                })?;
                eprintln!("pnxr: checking {}…", spec.url);
                let (entries, problems) =
                    pnxr_script::catalog::refresh(&context.paths.plugin_catalog_dir(), &spec)?;
                if entries.is_empty() {
                    return Err(format!(
                        "{} has no catalogue or plugins{}",
                        spec.url,
                        problems.first().map(|p| format!(" ({p})")).unwrap_or_default()
                    )
                    .into());
                }
                config.plugins.catalog_url = spec.label();
                config.plugins.official = true;
                crate::out!("the official catalogue is read from {}", spec.label());
            }
        },
    }
    config.save(&context.paths.config_file())?;
    Ok(ExitCode::SUCCESS)
}
