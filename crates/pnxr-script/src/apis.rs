//! Functions that plugins provide to scripts and to other plugins (ADR 0070).
//!
//! A plugin lists them in `apis` of its manifest. A script calls one with
//! `call_api("namespace.name", [args])`; [`PluginApis`] finds the installed
//! plugin that provides it, checks that the user allowed that plugin, runs it
//! as the command `api:namespace.name` and returns what it passed to
//! `reply`. The provider keeps its own permissions, narrowed to what the
//! caller may touch too ([`pnxr_host::Permissions::limited_by`]), so a
//! plugin cannot use another to reach more than it was given.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use pnxr_host::{ApiCall, Apis, HostError, Output, Permissions};
use pnxr_vfs::ProviderRegistry;
use serde_json::Value;

use crate::ScriptError;
use crate::plugin::{Context, Grants, Plugin, PluginError, discover};

/// Where the installed plugins and the user's grants are.
#[derive(Debug, Clone)]
pub struct ApiSetup {
    /// The folder of the installed plugins.
    pub plugins_dir: PathBuf,
    /// The file the grants are kept in.
    pub grants_file: PathBuf,
}

/// Runs the functions of the installed plugins for a calling script.
pub struct PluginApis {
    setup: ApiSetup,
    /// The context of the caller: panels, selection, dialogs, queue.
    base: Context,
    registry: Arc<ProviderRegistry>,
    output: Output,
    runtime: tokio::runtime::Handle,
}

impl PluginApis {
    /// For the script that runs now (call it inside the program's runtime).
    pub fn new(
        setup: ApiSetup,
        context: &Context,
        registry: Arc<ProviderRegistry>,
        output: Output,
    ) -> Self {
        let mut base = context.clone();
        // What the caller was asked for does not pass on to the provider.
        base.api_call = None;
        base.reply = None;
        base.limit = None;
        base.event = None;
        PluginApis { setup, base, registry, output, runtime: tokio::runtime::Handle::current() }
    }

    /// The installed plugin that provides `name`.
    fn provider(&self, name: &str) -> Result<Plugin, HostError> {
        let (plugins, _) = discover(&self.setup.plugins_dir);
        let mut found: Vec<Plugin> =
            plugins.into_iter().filter(|plugin| plugin.provided(name).is_some()).collect();
        // Several providers: the first by name, so that the choice is stable.
        found.sort_by(|a, b| a.name().cmp(b.name()));
        found.into_iter().next().ok_or_else(|| {
            HostError::new("NotFound", format!("no installed plugin provides {name}"))
        })
    }
}

impl Apis for PluginApis {
    fn call(
        &self,
        name: &str,
        args: Vec<Value>,
        caller: &Permissions,
        depth: u32,
    ) -> Result<Value, HostError> {
        let (plain, wanted) =
            pnxr_api::split_call(name).map_err(|m| HostError::new("InvalidArgument", m))?;
        let plugin = self.provider(plain)?;
        let granted = Grants::load(&self.setup.grants_file)
            .map(|grants| grants.is_granted(&plugin))
            .map_err(|e| HostError::new("Failed", e.to_string()))?;
        if !granted {
            return Err(HostError::new(
                "PermissionDenied",
                format!(
                    "{plain} is provided by the plugin {}, which you have not allowed yet",
                    plugin.name()
                ),
            ));
        }
        let provided = plugin.provided(plain).expect("the provider was chosen by it");
        if provided.version < wanted {
            return Err(HostError::new(
                "Unsupported",
                format!(
                    "{plain} is version {} in {}, the caller needs {wanted}",
                    provided.version,
                    plugin.name()
                ),
            ));
        }
        let (least, most) = provided.arity();
        if args.len() < least || args.len() > most {
            let wanted =
                if least == most { most.to_string() } else { format!("{least} to {most}") };
            return Err(HostError::new(
                "InvalidArgument",
                format!("{plain} takes {wanted} arguments, not {}", args.len()),
            ));
        }
        let reply: Arc<Mutex<Option<Value>>> = Arc::default();
        let mut context = self.base.clone();
        context.api_call = Some(ApiCall { name: plain.to_owned(), args, depth });
        context.reply = Some(reply.clone());
        context.limit = Some(caller.clone());
        let command = format!("api:{plain}");
        let run = plugin.run(&command, &context, self.registry.clone(), self.output.clone());
        self.runtime.block_on(run).map_err(|error| match error {
            PluginError::Script { error: ScriptError::Cancelled, .. } => {
                HostError::new("Cancelled", "the script was stopped")
            }
            other => HostError::new("Failed", format!("{plain}: {other}")),
        })?;
        let answer = reply.lock().unwrap_or_else(|e| e.into_inner()).take();
        Ok(answer.unwrap_or(Value::Null))
    }
}
