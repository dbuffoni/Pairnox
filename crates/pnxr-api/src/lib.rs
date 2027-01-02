//! # pnxr-api
//!
//! The API of scripts and plugins as data. `api/pnxr-api.toml` declares it
//! once: its version, the error codes, the permissions, the kinds
//! of plugin and every operation with its arguments, result and the
//! permission it needs. This crate reads that file and offers the checks
//! everything else uses:
//!
//! - [`check_manifest`]: is `api` and `main` of a `plugin.json` acceptable?
//! - [`check_source`]: does a plugin's source call only operations that
//!   exist, in the version it declares, with the permissions it asks for?
//! - [`breaking_changes`]: what a new spec removes or changes against the
//!   version before it (the lifecycle check run by the tests and CI).

use std::collections::BTreeSet;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

/// The text of `api/pnxr-api.toml`, as it was when this program was built.
pub const SPEC_TOML: &str = include_str!("../../../api/pnxr-api.toml");

/// The specs of the versions that were released, frozen: `(version, text)`.
/// A plugin written for one of them is checked against it.
pub const RELEASED: &[(u32, &str)] = &[
    (1, include_str!("../../../api/released/1.toml")),
    (2, include_str!("../../../api/released/2.toml")),
];

/// The whole spec file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Spec {
    /// The version of the API.
    pub api: ApiInfo,
    /// Error codes.
    #[serde(default, rename = "error")]
    pub errors: Vec<ErrorCode>,
    /// What a plugin can ask for.
    #[serde(default, rename = "permission")]
    pub permissions: Vec<PermissionSpec>,
    /// What a plugin can be made of.
    #[serde(default, rename = "kind")]
    pub kinds: Vec<KindSpec>,
    /// The operations.
    #[serde(default, rename = "operation")]
    pub operations: Vec<Operation>,
    /// The standard namespaces of functions that plugins provide.
    #[serde(default, rename = "namespace")]
    pub namespaces: Vec<Namespace>,
}

/// A standard namespace of functions that plugins provide (`text.stats`):
/// the contract every plugin that provides a function in it must follow.
/// Namespaces that are not in the spec belong to whoever uses them first
/// (the plugin author), and have no contract.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Namespace {
    /// Its name: lowercase letters and digits.
    pub name: String,
    /// What it is for.
    pub summary: String,
    /// The API version that introduced it.
    pub since: u32,
    /// Its functions.
    #[serde(default, rename = "function")]
    pub functions: Vec<Function>,
}

/// A function of a standard namespace.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Function {
    /// Its name inside the namespace (`stats` of `text.stats`).
    pub name: String,
    /// One line about it.
    pub summary: String,
    /// The arguments, in order.
    #[serde(default)]
    pub args: Vec<Arg>,
    /// The type of the result.
    pub returns: String,
    /// The API version that introduced it.
    pub since: u32,
}

/// What a plugin declares in `apis` of `plugin.json`: a function that
/// scripts and other plugins call with `call_api("namespace.name", [..])`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provided {
    /// `namespace.name`: two lowercase identifiers (letters, digits, `_`)
    /// joined by a dot.
    pub name: String,
    /// One line about it.
    #[serde(default)]
    pub summary: String,
    /// The arguments, in order (the API spec's notation for types).
    #[serde(default)]
    pub args: Vec<Arg>,
    /// The type of the result (`void` when it has none).
    #[serde(default = "void")]
    pub returns: String,
    /// The version of this function, 1 or more. Raise it when you add an
    /// optional argument or a field of the result; callers may ask for a
    /// minimum with `"name@2"`. A change that breaks callers needs a new name.
    #[serde(default = "one")]
    pub version: u32,
}

fn void() -> String {
    "void".into()
}

fn one() -> u32 {
    1
}

impl Provided {
    /// How many arguments a call must have at least, and at most.
    pub fn arity(&self) -> (usize, usize) {
        (self.args.iter().filter(|a| !a.optional).count(), self.args.len())
    }
}

/// The most nested calls (a function that calls a function...) allowed.
pub const MAX_API_DEPTH: u32 = 4;

/// Splits `ns.name@3` into (`ns.name`, 3); the version is 1 when missing.
pub fn split_call(text: &str) -> Result<(&str, u32), String> {
    match text.split_once('@') {
        None => Ok((text, 1)),
        Some((name, version)) => match version.parse::<u32>() {
            Ok(v) if v >= 1 => Ok((name, v)),
            _ => Err(format!("{text:?}: the version after @ must be a number from 1")),
        },
    }
}

/// Whether `name` is `namespace.function` with identifiers on both sides.
pub fn valid_function_name(name: &str) -> bool {
    let ident = |part: &str| {
        part.chars().next().is_some_and(|c| c.is_ascii_lowercase())
            && part.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    };
    matches!(name.split_once('.'), Some((ns, f)) if ident(ns) && ident(f))
}

/// Whether the entry `allowed` of `permissions.apis` covers the function
/// `name`: the name itself, or `namespace.*`.
pub fn api_allows(allowed: &str, name: &str) -> bool {
    match allowed.strip_suffix(".*") {
        Some(ns) => name.split_once('.').is_some_and(|(n, _)| n == ns),
        None => allowed == name,
    }
}

/// The `[api]` table.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ApiInfo {
    /// The API version (`"api"` in `plugin.json`).
    pub version: u32,
}

/// An error code.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ErrorCode {
    /// Its name, as `error.code`.
    pub code: String,
    /// What it means.
    pub meaning: String,
}

/// A permission of `plugin.json`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PermissionSpec {
    /// Its name.
    pub name: String,
    /// What it allows.
    pub meaning: String,
}

/// A kind of plugin, by the extension of its `main` file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct KindSpec {
    /// File extension without the dot.
    pub extension: String,
    /// The engine that runs it.
    pub engine: String,
    /// The first API version that has it.
    pub since: u32,
}

/// An argument of an operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Arg {
    /// Its name.
    pub name: String,
    /// Its type, in the notation of the spec.
    #[serde(rename = "type")]
    pub kind: String,
    /// Whether it may be left out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
}

/// One operation.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Operation {
    /// Its name.
    pub name: String,
    /// One line about it.
    pub summary: String,
    /// `read`, `write`, `run`, `ui` or `none`.
    pub access: String,
    /// The arguments, in order.
    #[serde(default)]
    pub args: Vec<Arg>,
    /// The type of the result.
    pub returns: String,
    /// The API version that introduced it.
    pub since: u32,
    /// The version from which it is deprecated, if any.
    #[serde(default)]
    pub deprecated: Option<u32>,
}

/// What a plugin asks for in `permissions`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Asked {
    /// Some location to read.
    pub read: bool,
    /// Some location to write.
    pub write: bool,
    /// Some program to run.
    pub run: bool,
    /// Some host to reach (`fetch`).
    pub network: bool,
    /// Everything.
    pub all: bool,
    /// Some function of another plugin to call.
    pub apis: bool,
}

/// An operation name as Rhai and WASM name it: `readText` is `read_text`.
pub fn snake_case(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// The members of the global `pnxr` that are not operations.
pub const VALUES: &[&str] = &["version", "apiVersion", "args", "context"];

impl Spec {
    /// Reads a spec from TOML text.
    pub fn parse(text: &str) -> Result<Spec, String> {
        let spec: Spec = toml::from_str(text).map_err(|e| e.to_string())?;
        spec.validate()?;
        Ok(spec)
    }

    /// The operation called `name`.
    pub fn operation(&self, name: &str) -> Option<&Operation> {
        self.operations.iter().find(|op| op.name == name)
    }

    /// The names of all operations.
    pub fn operation_names(&self) -> BTreeSet<&str> {
        self.operations.iter().map(|op| op.name.as_str()).collect()
    }

    /// The names of all error codes.
    pub fn error_codes(&self) -> BTreeSet<&str> {
        self.errors.iter().map(|e| e.code.as_str()).collect()
    }

    /// The spec must agree with itself.
    fn validate(&self) -> Result<(), String> {
        if self.api.version == 0 {
            return Err("api.version must be 1 or more".into());
        }
        let mut seen = BTreeSet::new();
        for op in &self.operations {
            if !seen.insert(op.name.as_str()) {
                return Err(format!("operation {} is declared twice", op.name));
            }
            if !["read", "write", "run", "network", "ui", "apis", "none"]
                .contains(&op.access.as_str())
            {
                return Err(format!("operation {}: unknown access {:?}", op.name, op.access));
            }
            if op.since == 0 || op.since > self.api.version {
                return Err(format!(
                    "operation {}: since {} is not between 1 and the version {}",
                    op.name, op.since, self.api.version
                ));
            }
            if let Some(deprecated) = op.deprecated
                && deprecated < op.since
            {
                return Err(format!("operation {}: deprecated before it existed", op.name));
            }
        }
        let mut spaces = BTreeSet::new();
        for ns in &self.namespaces {
            if !spaces.insert(ns.name.as_str()) {
                return Err(format!("namespace {} is declared twice", ns.name));
            }
            if ns.name == "pnxr" || !valid_function_name(&format!("{}.x", ns.name)) {
                return Err(format!("namespace {:?} is not a name a plugin may use", ns.name));
            }
            if ns.since == 0 || ns.since > self.api.version {
                return Err(format!("namespace {}: since {} is not valid", ns.name, ns.since));
            }
            let mut names = BTreeSet::new();
            for f in &ns.functions {
                if !names.insert(f.name.as_str()) || !valid_function_name(&format!("x.{}", f.name))
                {
                    return Err(format!(
                        "namespace {}: function {:?} is invalid or repeated",
                        ns.name, f.name
                    ));
                }
                if f.since == 0 || f.since > self.api.version {
                    return Err(format!("{}.{}: since {} is not valid", ns.name, f.name, f.since));
                }
            }
        }
        Ok(())
    }

    /// The namespace called `name`.
    pub fn namespace(&self, name: &str) -> Option<&Namespace> {
        self.namespaces.iter().find(|ns| ns.name == name)
    }

    /// The standard function `namespace.name`.
    pub fn function(&self, full: &str) -> Option<(&Namespace, &Function)> {
        let (ns, f) = full.split_once('.')?;
        let ns = self.namespace(ns)?;
        ns.functions.iter().find(|x| x.name == f).map(|f| (ns, f))
    }
}

/// The spec this program was built with.
pub fn spec() -> &'static Spec {
    static SPEC: OnceLock<Spec> = OnceLock::new();
    SPEC.get_or_init(|| Spec::parse(SPEC_TOML).expect("api/pnxr-api.toml is valid"))
}

/// The spec of API `version`: a released one, or the open one.
pub fn spec_for(version: u32) -> Option<Spec> {
    if let Some((_, text)) = RELEASED.iter().find(|(v, _)| *v == version) {
        return Spec::parse(text).ok();
    }
    (spec().api.version == version).then(|| spec().clone())
}

/// The API version of this program.
pub fn version() -> u32 {
    spec().api.version
}

/// Checks the `api` and `main` fields of a manifest.
pub fn check_manifest(spec: &Spec, api: Option<u32>, main: &str) -> Result<(), String> {
    // A manifest without "api" is for the API of the spec it is checked
    // against: with TypeScript gone, every plugin that runs is API 2.
    let api = api.unwrap_or(spec.api.version);
    if api == 0 {
        return Err("\"api\" must be 1 or more".into());
    }
    // The number is not a gate: a plugin written for a later API
    // runs when every operation it uses is here, unchanged ([`unavailable_ops`]).
    let extension = main.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    if matches!(extension, "ts" | "js" | "mts")
        && spec.api.version >= 2
        && spec.kinds.iter().all(|k| k.extension != extension)
    {
        return Err(format!(
            "\"main\": TypeScript plugins (.{extension}) were removed in API 2; \
             rewrite it in Rhai (main.rhai) or WASM (see docs/plugins.md)"
        ));
    }
    match spec.kinds.iter().find(|k| k.extension == extension) {
        None => Err(format!("\"main\": .{extension} files are not a kind of plugin")),
        Some(kind) if kind.since > api => Err(format!(
            "\"main\": .{extension} plugins need API {} (the plugin says {api})",
            kind.since
        )),
        Some(_) => Ok(()),
    }
}

/// The calls of the form `pnxr.name(` in `source`.
pub fn calls(source: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = source;
    while let Some(at) = rest.find("pnxr.") {
        let before_ok = at == 0
            || !rest[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_');
        rest = &rest[at + 5..];
        if !before_ok {
            continue;
        }
        let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        if !name.is_empty() && rest[name.len()..].trim_start().starts_with('(') {
            found.push(name);
        }
    }
    found
}

/// Checks a plugin's source against the spec: every `pnxr.name(` is an
/// operation, it exists in the API version the plugin declares, and the
/// plugin asked for what it needs. Returns one line per problem.
pub fn check_source(spec: &Spec, api: Option<u32>, asked: Asked, source: &str) -> Vec<String> {
    let api = api.unwrap_or(1);
    let mut problems = BTreeSet::new();
    for name in calls(source) {
        if VALUES.contains(&name.as_str()) {
            continue;
        }
        let Some(op) = spec.operation(&name) else {
            problems.insert(format!("pnxr.{name}() is not in the API"));
            continue;
        };
        if op.since > api {
            problems
                .insert(format!("pnxr.{name}() needs API {} (the plugin says {api})", op.since));
        }
        let ok = match op.access.as_str() {
            "read" => asked.read || asked.write || asked.all,
            "write" => asked.write || asked.all,
            "run" => asked.run,
            "apis" => asked.apis,
            _ => true,
        };
        if !ok {
            problems.insert(format!(
                "pnxr.{name}() needs the {} permission, which plugin.json does not ask for",
                op.access
            ));
        }
    }
    problems.into_iter().collect()
}

/// The calls of `name(` in Rhai source: an identifier followed by `(` that
/// is not a method (`.name(`), a definition (`fn name(`) or part of a longer
/// word. Strings and comments are skipped.
pub fn rhai_calls(source: &str) -> Vec<String> {
    let mut clean = String::with_capacity(source.len());
    let mut chars = source.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '/' if chars.peek() == Some(&'/') => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        clean.push('\n');
                        break;
                    }
                }
            }
            '"' | '`' => {
                let quote = c;
                while let Some(c) = chars.next() {
                    if c == '\\' {
                        chars.next();
                    } else if c == quote {
                        break;
                    }
                }
                clean.push(' ');
            }
            _ => clean.push(c),
        }
    }
    let bytes: Vec<char> = clean.chars().collect();
    let mut found = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_alphabetic() || bytes[i] == '_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_alphanumeric() || bytes[i] == '_') {
                i += 1;
            }
            let name: String = bytes[start..i].iter().collect();
            let before: String = bytes[..start].iter().collect();
            let before = before.trim_end();
            let mut after = i;
            while after < bytes.len() && bytes[after].is_whitespace() {
                after += 1;
            }
            let is_call = bytes.get(after) == Some(&'(');
            if is_call && !before.ends_with('.') && !before.ends_with("fn") {
                found.push(name);
            }
        } else {
            i += 1;
        }
    }
    found
}

/// [`check_source`] for Rhai: the operations a script calls are checked
/// against the permissions the plugin asks for, and the version it declares.
pub fn check_source_rhai(spec: &Spec, api: Option<u32>, asked: Asked, source: &str) -> Vec<String> {
    check_ops(spec, api, asked, rhai_calls(source))
}

/// The operations a compiled (WASM) plugin can call, by their snake case
/// names, checked as [`check_source_rhai`] does.
pub fn check_ops(
    spec: &Spec,
    api: Option<u32>,
    asked: Asked,
    names: impl IntoIterator<Item = String>,
) -> Vec<String> {
    let api = api.unwrap_or(spec.api.version);
    let mut problems = BTreeSet::new();
    let ops: Vec<(String, &Operation)> =
        spec.operations.iter().map(|op| (snake_case(&op.name), op)).collect();
    for name in names {
        let Some((_, op)) = ops.iter().find(|(snake, _)| *snake == name) else {
            continue;
        };
        if op.since > api {
            problems.insert(format!("{name}() needs API {} (the plugin says {api})", op.since));
        }
        let ok = match op.access.as_str() {
            "read" => asked.read || asked.write || asked.all,
            "write" => asked.write || asked.all,
            "run" => asked.run,
            "network" => asked.network,
            "apis" => asked.apis,
            _ => true,
        };
        if !ok {
            problems.insert(format!(
                "{name}() needs the {} permission, which plugin.json does not ask for",
                op.access
            ));
        }
    }
    problems.into_iter().collect()
}

/// The longest operation of this program that `name` starts with, if any. The
/// `pnxr-op/NAME` markers in a compiled plugin sit next to other strings with
/// no terminator, so a scan can read a few letters of the next string after
/// the name (`listg`). A name that starts with no operation is kept as read:
/// it is an operation of a later Pairnox.
pub fn known_prefix(name: &str) -> Option<String> {
    spec()
        .operations
        .iter()
        .map(|op| snake_case(&op.name))
        .filter(|op| name.starts_with(op.as_str()))
        .max_by_key(String::len)
}

/// The operations of `ops` (snake case names, as a compiled plugin declares
/// them) that this program does not offer as the plugin expects, one line each:
/// an operation this program does not have (the plugin is for a later
/// Pairnox), or one whose arguments, result or permission changed since the
/// API version the plugin says it is written for. The API number itself is not
/// a gate: a plugin whose operations are all here, unchanged, runs.
pub fn unavailable_ops(api: Option<u32>, ops: impl IntoIterator<Item = String>) -> Vec<String> {
    let current = spec();
    let written_for = api.and_then(spec_for);
    let mut found = BTreeSet::new();
    for name in ops {
        // A name published with letters of the next string glued on
        // (`read_bytespnxr`) is the operation it starts with.
        let name = known_prefix(&name).unwrap_or(name);
        let here = current.operations.iter().find(|op| snake_case(&op.name) == name);
        let Some(here) = here else {
            found.insert(format!("{name}() is not in this Pairnox"));
            continue;
        };
        let before = written_for
            .as_ref()
            .and_then(|spec| spec.operations.iter().find(|op| snake_case(&op.name) == name));
        if let Some(before) = before
            && (before.access != here.access
                || !args_only_extended(&before.args, &here.args)
                || before.returns != here.returns)
        {
            found.insert(format!(
                "{name}() changed since API {}",
                written_for.as_ref().map_or(0, |s| s.api.version)
            ));
        }
    }
    found.into_iter().collect()
}

/// Whether `now` is `before` with optional arguments appended (the additive
/// change docs/api-lifecycle.md allows): plugins written for `before` still run.
fn args_only_extended(before: &[Arg], now: &[Arg]) -> bool {
    now.len() >= before.len()
        && now[..before.len()] == *before
        && now[before.len()..].iter().all(|a| a.optional)
}

/// The names a Rhai source passes to `call_api("name", ..)` as literals.
pub fn api_calls_in_rhai(source: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = source;
    while let Some(at) = rest.find("call_api") {
        let before_ok = at == 0
            || !rest[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_');
        rest = &rest[at + 8..];
        if !before_ok {
            continue;
        }
        let tail = rest.trim_start();
        let Some(tail) = tail.strip_prefix('(') else { continue };
        let Some(tail) = tail.trim_start().strip_prefix('"') else { continue };
        if let Some(end) = tail.find('"') {
            found.push(tail[..end].to_owned());
        }
    }
    found
}

/// Checks the functions a plugin calls (`call_api`): every literal name
/// must be allowed by `permissions.apis` (`allowed`), and a function of a
/// standard namespace must exist in it, in the API version the plugin says.
pub fn check_api_calls(
    spec: &Spec,
    api: Option<u32>,
    allowed: &[String],
    calls: &[String],
) -> Vec<String> {
    let api = api.unwrap_or(spec.api.version);
    let mut problems = BTreeSet::new();
    for call in calls {
        let name = match split_call(call) {
            Ok((name, _)) => name,
            Err(message) => {
                problems.insert(message);
                continue;
            }
        };
        if !valid_function_name(name) {
            problems.insert(format!("call_api({name:?}): a function is named namespace.name"));
            continue;
        }
        if !allowed.iter().any(|a| api_allows(a, name)) {
            problems.insert(format!(
                "call_api({name:?}) is not in \"apis\" of the permissions in plugin.json"
            ));
        }
        let space = name.split_once('.').map_or("", |(ns, _)| ns);
        if let Some(ns) = spec.namespace(space) {
            match spec.function(name) {
                None => {
                    problems.insert(format!(
                        "{name} is not a function of the standard namespace {space}"
                    ));
                }
                Some((_, f)) if f.since > api || ns.since > api => {
                    problems.insert(format!(
                        "{name} needs API {} (the plugin says {api})",
                        f.since.max(ns.since)
                    ));
                }
                Some(_) => {}
            }
        }
    }
    problems.into_iter().collect()
}

/// Checks the functions a plugin provides (`apis` of `plugin.json`) against
/// the spec: well-formed, not repeated, and, in a standard namespace, the
/// contract of the spec (same arguments and result, and nothing new in it).
pub fn check_provided(spec: &Spec, api: Option<u32>, provided: &[Provided]) -> Vec<String> {
    let api = api.unwrap_or(spec.api.version);
    let mut problems = Vec::new();
    let mut seen = BTreeSet::new();
    for p in provided {
        if !valid_function_name(&p.name) {
            problems.push(format!(
                "apis: {:?} is not namespace.name (lowercase letters, digits and _)",
                p.name
            ));
            continue;
        }
        if !seen.insert(p.name.as_str()) {
            problems.push(format!("apis: {} is declared twice", p.name));
        }
        if p.version == 0 {
            problems.push(format!("apis: {}: version starts at 1", p.name));
        }
        let (space, _) = p.name.split_once('.').unwrap_or_default();
        if space == "pnxr" {
            problems.push(format!("apis: {}: the namespace pnxr is reserved", p.name));
        }
        let mut optional_seen = false;
        for arg in &p.args {
            if optional_seen && !arg.optional {
                problems.push(format!(
                    "apis: {}: an optional argument is followed by a required one",
                    p.name
                ));
            }
            optional_seen |= arg.optional;
        }
        let Some(ns) = spec.namespace(space) else { continue };
        match spec.function(&p.name) {
            None => problems.push(format!(
                "apis: {} is not in the standard namespace {space} of API {}; use another namespace",
                p.name, spec.api.version
            )),
            Some((_, f)) => {
                if f.since > api || ns.since > api {
                    problems.push(format!("apis: {} needs API {} (the plugin says {api})", p.name, f.since.max(ns.since)));
                }
                let mine: Vec<_> = p.args.iter().map(|a| (&a.name, &a.kind, a.optional)).collect();
                let wanted: Vec<_> = f.args.iter().map(|a| (&a.name, &a.kind, a.optional)).collect();
                if mine != wanted {
                    problems.push(format!("apis: {}: the arguments differ from the standard ones in the spec", p.name));
                }
                if p.returns != f.returns {
                    problems.push(format!(
                        "apis: {}: it returns {:?}, the standard says {:?}",
                        p.name, p.returns, f.returns
                    ));
                }
            }
        }
    }
    problems
}

/// What `new` removes or changes against `old`, the spec of the version
/// before it, in a way that could break a plugin. Additions are fine.
pub fn breaking_changes(old: &Spec, new: &Spec) -> Vec<String> {
    let mut changes = Vec::new();
    for op in &old.operations {
        match new.operation(&op.name) {
            None => changes.push(format!("operation {} was removed", op.name)),
            Some(now) => {
                if now.access != op.access {
                    changes.push(format!("operation {}: access changed", op.name));
                }
                if now.returns != op.returns {
                    changes.push(format!("operation {}: result changed", op.name));
                }
                if now.since != op.since {
                    changes.push(format!("operation {}: since changed", op.name));
                }
                let required = |o: &Operation| {
                    o.args.iter().map(|a| (a.name.clone(), a.kind.clone())).collect::<Vec<_>>()
                };
                let before = required(op);
                let after = required(now);
                if after.len() < before.len() || after[..before.len()] != before[..] {
                    changes.push(format!("operation {}: arguments changed", op.name));
                }
                if after.len() > before.len()
                    && now.args[before.len()..].iter().any(|a| !a.optional)
                {
                    changes.push(format!("operation {}: a new argument is not optional", op.name));
                }
            }
        }
    }
    for ns in &old.namespaces {
        if new.namespace(&ns.name).is_none() {
            changes.push(format!("namespace {} was removed", ns.name));
            continue;
        }
        for f in &ns.functions {
            let full = format!("{}.{}", ns.name, f.name);
            match new.function(&full) {
                None => changes.push(format!("function {full} was removed")),
                Some((_, now)) => {
                    if now.returns != f.returns {
                        changes.push(format!("function {full}: result changed"));
                    }
                    let key = |x: &Function| {
                        x.args.iter().map(|a| (a.name.clone(), a.kind.clone())).collect::<Vec<_>>()
                    };
                    let (before, after) = (key(f), key(now));
                    if after.len() < before.len() || after[..before.len()] != before[..] {
                        changes.push(format!("function {full}: arguments changed"));
                    }
                    if after.len() > before.len()
                        && now.args[before.len()..].iter().any(|a| !a.optional)
                    {
                        changes.push(format!("function {full}: a new argument is not optional"));
                    }
                }
            }
        }
    }
    for code in &old.errors {
        if !new.errors.iter().any(|c| c.code == code.code) {
            changes.push(format!("error code {} was removed", code.code));
        }
    }
    for permission in &old.permissions {
        if !new.permissions.iter().any(|p| p.name == permission.name) {
            changes.push(format!("permission {} was removed", permission.name));
        }
    }
    for kind in &old.kinds {
        if !new.kinds.iter().any(|k| k.extension == kind.extension && k.engine == kind.engine) {
            changes.push(format!(".{} plugins were removed", kind.extension));
        }
    }
    changes
}

/// What `new` adds against `old`: operations, error codes, permissions and
/// kinds of plugin.
pub fn additions(old: &Spec, new: &Spec) -> Vec<String> {
    let mut added = Vec::new();
    for op in &new.operations {
        match old.operation(&op.name) {
            None => added.push(format!("operation {}: {}", op.name, op.summary)),
            Some(before) if op.args.len() > before.args.len() => {
                let names: Vec<_> =
                    op.args[before.args.len()..].iter().map(|a| a.name.as_str()).collect();
                added.push(format!(
                    "operation {}: new optional argument {}",
                    op.name,
                    names.join(", ")
                ));
            }
            Some(_) => {}
        }
    }
    for ns in &new.namespaces {
        if old.namespace(&ns.name).is_none() {
            added.push(format!("namespace {}: {}", ns.name, ns.summary));
        }
        for f in &ns.functions {
            if old.function(&format!("{}.{}", ns.name, f.name)).is_none() {
                added.push(format!("function {}.{}: {}", ns.name, f.name, f.summary));
            }
        }
    }
    for code in &new.errors {
        if !old.errors.iter().any(|c| c.code == code.code) {
            added.push(format!("error code {}", code.code));
        }
    }
    for permission in &new.permissions {
        if !old.permissions.iter().any(|p| p.name == permission.name) {
            added.push(format!("permission {}: {}", permission.name, permission.meaning));
        }
    }
    for kind in &new.kinds {
        if !old.kinds.iter().any(|k| k.extension == kind.extension && k.engine == kind.engine) {
            added.push(format!(".{} plugins ({})", kind.extension, kind.engine));
        }
    }
    added
}

/// The changelog lines of the API between two specs, as Markdown: what was
/// added and what breaks. Used by `api-changes` (CI) so the notes of a
/// release are never written by hand.
pub fn changelog(old: &Spec, new: &Spec) -> String {
    let mut text = format!("### API {} (was {})\n", new.api.version, old.api.version);
    let added = additions(old, new);
    let broken = breaking_changes(old, new);
    if added.is_empty() && broken.is_empty() {
        text.push_str("\nNo change to the API.\n");
    }
    if !added.is_empty() {
        text.push_str("\nAdded:\n");
        for line in &added {
            text.push_str(&format!("- {line}\n"));
        }
    }
    if !broken.is_empty() {
        text.push_str("\nBreaking:\n");
        for line in &broken {
            text.push_str(&format!("- {line}\n"));
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spec_file_is_valid() {
        assert!(version() >= 1);
        assert!(spec().operation("copy").is_some());
        assert_eq!(version(), 2);
        assert!(spec_for(1).is_some() && spec_for(2).is_some() && spec_for(3).is_none());
    }

    #[test]
    fn manifests_are_checked() {
        let spec = spec();
        assert!(check_manifest(spec, Some(2), "main.rhai").is_ok());
        assert!(check_manifest(spec, Some(2), "plugin.wasm").is_ok());
        // A later api number is not refused: what matters is the operations used.
        assert!(check_manifest(spec, Some(99), "main.rhai").is_ok());
        assert!(check_manifest(spec, Some(0), "main.rhai").is_err());
        assert!(check_manifest(spec, Some(2), "main.lua").unwrap_err().contains("not a kind"));
        let v1 = spec_for(1).unwrap();
        assert!(check_manifest(&v1, None, "main.ts").is_ok());
        assert!(check_manifest(spec, None, "main.ts").unwrap_err().contains("removed in API 2"));
    }

    #[test]
    fn sources_are_checked() {
        let spec = spec();
        let read = Asked { read: true, ..Asked::default() };
        let source = "const e = await pnxr.list(p); pnxr.print(e); xpnxr.nothing(1);";
        assert!(check_source(spec, None, read, source).is_empty());
        let bad = "await pnxr.remove(p); await pnxr.fly(1); pnxr.version;";
        let problems = check_source(spec, None, read, bad);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems.iter().any(|p| p.contains("remove") && p.contains("write")));
        assert!(problems.iter().any(|p| p.contains("fly")));
    }

    #[test]
    fn rhai_sources_are_checked() {
        let spec = spec();
        let read = Asked { read: true, ..Asked::default() };
        let good = "// remove(x) in a comment\nlet e = list(p); let s = \"copy(a)\"; e.remove(1); fn read_text(x) { 1 }";
        assert!(check_source_rhai(spec, None, read, good).is_empty(), "{:?}", rhai_calls(good));
        let bad = "remove(p); copy([a], b); run(\"ls\", []); list(p);";
        let problems = check_source_rhai(spec, None, read, bad);
        assert_eq!(problems.len(), 3, "{problems:?}");
    }

    #[test]
    fn function_names_and_calls_are_understood() {
        assert!(valid_function_name("text.stats"));
        assert!(valid_function_name("my_ns.do_2"));
        for bad in ["stats", "Text.stats", "text.", ".x", "a.b.c", "1a.b", "a b.c"] {
            assert!(!valid_function_name(bad), "{bad}");
        }
        assert_eq!(split_call("text.stats").unwrap(), ("text.stats", 1));
        assert_eq!(split_call("text.stats@3").unwrap(), ("text.stats", 3));
        assert!(split_call("text.stats@0").is_err() && split_call("text.stats@x").is_err());
        assert!(api_allows("text.stats", "text.stats"));
        assert!(api_allows("text.*", "text.stats"));
        assert!(!api_allows("text.*", "texts.stats") && !api_allows("text.stats", "text.other"));
        let source =
            r#"let a = call_api("text.stats", [p]); x_call_api("no.pe"); call_api ( "a.b@2" )"#;
        assert_eq!(api_calls_in_rhai(source), ["text.stats", "a.b@2"]);
    }

    #[test]
    fn calls_are_checked_against_the_permissions_and_the_standard_namespaces() {
        let spec = spec();
        let allowed = vec!["text.*".to_owned(), "mine.go".to_owned()];
        let ok = ["text.stats".to_owned(), "mine.go@2".to_owned()];
        assert!(check_api_calls(spec, Some(2), &allowed, &ok).is_empty());
        let bad = ["text.nothing".to_owned(), "other.x".to_owned(), "nodot".to_owned()];
        let problems = check_api_calls(spec, Some(2), &allowed, &bad);
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems.iter().any(|p| p.contains("not a function of the standard")));
        assert!(problems.iter().any(|p| p.contains("other.x") && p.contains("apis")));
    }

    #[test]
    fn provided_functions_follow_the_standard_contract() {
        let spec = spec();
        let function = |name: &str, args: &[(&str, &str)], returns: &str| Provided {
            name: name.into(),
            summary: String::new(),
            args: args
                .iter()
                .map(|(n, k)| Arg { name: (*n).into(), kind: (*k).into(), optional: false })
                .collect(),
            returns: returns.into(),
            version: 1,
        };
        let stats = function("text.stats", &[("path", "string")], "TextStats");
        assert!(check_provided(spec, Some(2), std::slice::from_ref(&stats)).is_empty());
        let wrong = function("text.stats", &[("file", "string")], "TextStats");
        assert!(check_provided(spec, Some(2), &[wrong])[0].contains("arguments"));
        let free = function("mine.anything", &[], "void");
        assert!(check_provided(spec, Some(2), std::slice::from_ref(&free)).is_empty());
        assert!(check_provided(spec, Some(2), &[free.clone(), free]).len() == 1);
        assert!(
            check_provided(spec, Some(2), &[function("pnxr.x", &[], "void")])[0]
                .contains("reserved")
        );
        let mut late = stats;
        late.version = 0;
        assert!(check_provided(spec, Some(2), &[late])[0].contains("version"));
    }

    #[test]
    fn a_changed_standard_function_is_breaking_and_a_new_one_is_not() {
        let old = spec().clone();
        let mut new = old.clone();
        assert!(breaking_changes(&old, &new).is_empty());
        new.namespaces[0].functions.push(Function {
            name: "extra".into(),
            summary: "x".into(),
            args: vec![],
            returns: "int".into(),
            since: 2,
        });
        assert!(breaking_changes(&old, &new).is_empty());
        assert!(additions(&old, &new).iter().any(|a| a.contains("function text.extra")));
        let mut broken = old.clone();
        broken.namespaces[0].functions[0].returns = "int".into();
        assert!(breaking_changes(&old, &broken)[0].contains("text.stats: result changed"));
        let mut gone = old.clone();
        gone.namespaces.clear();
        assert_eq!(breaking_changes(&old, &gone), ["namespace text was removed"]);
    }

    #[test]
    fn a_removed_or_changed_operation_is_breaking() {
        let old = spec().clone();
        let mut new = old.clone();
        assert!(breaking_changes(&old, &new).is_empty());
        new.operations.retain(|op| op.name != "stat");
        new.operation_names();
        assert_eq!(breaking_changes(&old, &new), ["operation stat was removed"]);
        let mut new = old.clone();
        new.operations[1].returns = "string".into();
        assert!(breaking_changes(&old, &new)[0].contains("result changed"));
        let mut new = old.clone();
        new.operations[1].args.push(Arg {
            name: "extra".into(),
            kind: "string".into(),
            optional: false,
        });
        assert!(breaking_changes(&old, &new)[0].contains("not optional"));
        let mut new = old.clone();
        new.operations[1].args.push(Arg {
            name: "extra".into(),
            kind: "string".into(),
            optional: true,
        });
        assert!(breaking_changes(&old, &new).is_empty());
    }
}
