//! # pnxr-wasm
//!
//! Compiled plugins for Pairnox: a `.wasm` module run by
//! [wasmi](https://github.com/wasmi-labs/wasmi), a WebAssembly interpreter
//! that adds about 1 MB to the program. The module has no files, network,
//! clock or processes of its own: it can only call the host through **one
//! import**, `pnxr.call`, which carries a JSON request for an operation of
//! the API (`pnxr_host::dispatch`) and returns a JSON answer. The host calls
//! the module through **one export**, `pnxr_entry`.
//!
//! ```text
//! import  pnxr.call(ptr, len) -> u64      request JSON {"op","args"}; the answer is
//!                                         allocated in the module: (ptr << 32) | len
//! export  memory
//! export  pnxr_alloc(len) -> ptr          the host gets memory in the module
//! export  pnxr_free(ptr, len)
//! export  pnxr_abi() -> u32               the API version the module was built for
//! export  pnxr_entry(ptr, len) -> u64     {"entry":"command","id":..,"ctx":{..}}; returns 0
//!                                         or (ptr << 32) | len of {"ok":..} / {"error":{..}}
//! ```
//!
//! A new operation is a new name in the spec, not a new import: modules and
//! engines written before it keep working. Memory has an exact limit,
//! execution consumes fuel and checks the user's stop signal and the time
//! limit whenever it runs out, and a module is read, validated and
//! instantiated only when something calls it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use pnxr_host::{Host, ScriptError, ScriptOptions, dispatch};
use serde_json::{Value, json};
use wasmi::{Caller, Config, Engine, Linker, Module, Store, StoreLimits, StoreLimitsBuilder};

/// Fuel for the module's allocator when the host answers (a call that cannot
/// be resumed).
const NESTED_FUEL: u64 = 50_000_000;

/// Fuel given to the module at a time. When it is used up the engine looks at
/// the stop signal and the clock, then gives the module more.
///
/// Debug builds dispatch with real calls (no tail-call optimization): a long
/// slice would use the whole stack, so it is short there.
const FUEL_SLICE: u64 = if cfg!(debug_assertions) { 4_000 } else { 2_000_000 };

/// The name of the one import and the exports of the ABI.
pub const IMPORT: (&str, &str) = ("pnxr", "call");
/// The exports a module must have.
pub const EXPORTS: [&str; 5] = ["memory", "pnxr_alloc", "pnxr_free", "pnxr_abi", "pnxr_entry"];

/// Marks the name of an operation in a module's data: the SDK writes
/// `pnxr-op/list` for each operation it can call, so that the build and the
/// loader can list the operations a module uses without running it.
pub const OP_MARKER: &str = "pnxr-op/";

/// What a module declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleInfo {
    /// The API version it was built for (`pnxr_abi`).
    pub abi: u32,
    /// The operations it can call, by name (from the markers in its data).
    pub ops: Vec<String>,
    /// Size of the module in bytes.
    pub size: usize,
}

/// The operations a module can call: every `pnxr-op/NAME` in its bytes.
pub fn used_ops(bytes: &[u8]) -> Vec<String> {
    let marker = OP_MARKER.as_bytes();
    let mut found = std::collections::BTreeSet::new();
    let mut at = 0;
    while at + marker.len() < bytes.len() {
        if &bytes[at..at + marker.len()] == marker {
            let name: String = bytes[at + marker.len()..]
                .iter()
                .take_while(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || **b == b'_')
                .map(|b| *b as char)
                .collect();
            if !name.is_empty() {
                let name = known_prefix(&name).unwrap_or(name);
                at += marker.len() + name.len();
                found.insert(name);
                continue;
            }
        }
        at += 1;
    }
    found.into_iter().collect()
}

/// The marker strings sit next to other strings in the module's data with no
/// terminator, so the scan can read a few letters of the next string after the
/// name (`listg`). When the name starts with an operation this program has,
/// the longest such operation is the name. A name that starts with none is
/// kept as read: it is an operation of a later Pairnox.
fn known_prefix(name: &str) -> Option<String> {
    pnxr_api::spec()
        .operations
        .iter()
        .map(|op| pnxr_api::snake_case(&op.name))
        .filter(|op| name.starts_with(op.as_str()))
        .max_by_key(String::len)
}

/// What each call of the module can see and use.
struct State {
    host: Arc<Host>,
    limits: StoreLimits,
}

/// The fuel an "ran out of fuel" error says it needs to go on.
fn required_fuel(error: &wasmi::Error) -> Option<u64> {
    let text = error.to_string();
    let at = text.find("required_fuel=")? + "required_fuel=".len();
    text[at..].chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok()
}

fn engine() -> Engine {
    let mut config = Config::default();
    config.consume_fuel(true);
    // Lazy translation costs fuel in the middle of a run, and running out of
    // fuel there cannot be resumed: translate everything when the module is
    // loaded (a plugin is small; it takes milliseconds).
    config.compilation_mode(wasmi::CompilationMode::Eager);
    Engine::new(&config)
}

fn read_memory(caller: &Caller<'_, State>, ptr: u32, len: u32) -> Result<Vec<u8>, String> {
    let memory = caller
        .get_export("memory")
        .and_then(wasmi::Extern::into_memory)
        .ok_or("the module has no memory")?;
    let mut data = vec![0u8; len as usize];
    memory.read(caller, ptr as usize, &mut data).map_err(|e| e.to_string())?;
    Ok(data)
}

/// Copies `data` into the module's memory, in space the module allocates.
fn give(caller: &mut Caller<'_, State>, data: &[u8]) -> Result<u64, String> {
    // The module's allocator runs inside this call and cannot be resumed:
    // it gets its own fuel (it is short).
    if caller.get_fuel().map_err(|e| e.to_string())? < NESTED_FUEL {
        caller.set_fuel(NESTED_FUEL).map_err(|e| e.to_string())?;
    }
    let alloc = caller
        .get_export("pnxr_alloc")
        .and_then(wasmi::Extern::into_func)
        .ok_or("the module has no pnxr_alloc")?
        .typed::<u32, u32>(&*caller)
        .map_err(|e| e.to_string())?;
    let ptr = alloc.call(&mut *caller, data.len() as u32).map_err(|e| e.to_string())?;
    let memory = caller
        .get_export("memory")
        .and_then(wasmi::Extern::into_memory)
        .ok_or("the module has no memory")?;
    memory.write(&mut *caller, ptr as usize, data).map_err(|e| e.to_string())?;
    Ok((u64::from(ptr) << 32) | data.len() as u64)
}

fn linker(engine: &Engine) -> Linker<State> {
    let mut linker = Linker::new(engine);
    linker
        .func_wrap(IMPORT.0, IMPORT.1, |mut caller: Caller<'_, State>, ptr: u32, len: u32| -> u64 {
            let answer = match read_memory(&caller, ptr, len) {
                Ok(request) => {
                    let host = caller.data().host.clone();
                    dispatch::call_json(&host, &String::from_utf8_lossy(&request))
                }
                Err(e) => json!({ "error": { "code": "Failed", "message": e } }).to_string(),
            };
            match give(&mut caller, answer.as_bytes()) {
                Ok(packed) => packed,
                Err(e) => {
                    let _ = e;
                    0
                }
            }
        })
        .expect("the import of the ABI");
    linker
}

/// Checks that `bytes` is a module that speaks the ABI: valid WebAssembly, no
/// import but `pnxr.call`, every export of the ABI, and an `abi` the program
/// supports. Returns what it declares. Nothing of the module runs but
/// `pnxr_abi`.
pub fn validate(bytes: &[u8]) -> Result<ModuleInfo, String> {
    // Translating a module recurses deeply in debug builds, and the caller's
    // thread may be small (Windows main threads have 1 MiB): use a big one.
    let bytes = bytes.to_vec();
    std::thread::Builder::new()
        .name("pnxr-wasm-validate".into())
        .stack_size(128 * 1024 * 1024)
        .spawn(move || validate_here(&bytes))
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "validating the module crashed".to_string())?
}

fn validate_here(bytes: &[u8]) -> Result<ModuleInfo, String> {
    let engine = engine();
    let module = Module::new(&engine, bytes).map_err(|e| format!("not a valid module: {e}"))?;
    for import in module.imports() {
        if (import.module(), import.name()) != IMPORT {
            return Err(format!(
                "the module imports {}.{}: only {}.{} is available",
                import.module(),
                import.name(),
                IMPORT.0,
                IMPORT.1
            ));
        }
    }
    for name in EXPORTS {
        if !module.exports().any(|export| export.name() == name) {
            return Err(format!("the module does not export {name}"));
        }
    }
    let mut store = Store::new(&engine, state_for_check());
    store.set_fuel(FUEL_SLICE).map_err(|e| e.to_string())?;
    let instance = linker(&engine)
        .instantiate_and_start(&mut store, &module)
        .map_err(|e| format!("cannot start the module: {e}"))?;
    let abi = instance
        .get_typed_func::<(), u32>(&store, "pnxr_abi")
        .and_then(|f| f.call(&mut store, ()))
        .map_err(|e| format!("pnxr_abi failed: {e}"))?;
    if abi == 0 || abi > pnxr_host::api_version() {
        return Err(format!(
            "the module is built for API {abi}; this Pairnox has API {}",
            pnxr_host::api_version()
        ));
    }
    Ok(ModuleInfo { abi, ops: used_ops(bytes), size: bytes.len() })
}

/// A state for `validate`: a host that cannot reach anything.
fn state_for_check() -> State {
    let (host, _, _) = ScriptOptions::new(
        Arc::new(pnxr_host::empty_registry()),
        std::path::PathBuf::from("."),
        pnxr_host::Permissions::none(),
        Arc::new(|_| {}),
    )
    .into_host();
    State { host: Arc::new(host), limits: StoreLimitsBuilder::new().build() }
}

/// Runs the module's entry once, on the calling thread. `entry` is the JSON
/// the module receives (`{"entry": "command", "id": ..}`).
pub fn run_blocking(
    bytes: &[u8],
    entry: &Value,
    options: ScriptOptions,
) -> Result<(), ScriptError> {
    let (host, heap, time) = options.into_host();
    let host = Arc::new(host);
    let deadline = time.map(|time| Instant::now() + time);
    let failed = |message: String| ScriptError::Failed(message);
    let engine = engine();
    let module =
        Module::new(&engine, bytes).map_err(|e| failed(format!("not a valid module: {e}")))?;
    let limits =
        StoreLimitsBuilder::new().memory_size(heap).instances(1).trap_on_grow_failure(true).build();
    let mut store = Store::new(&engine, State { host: host.clone(), limits });
    store.limiter(|state| &mut state.limits);
    store.set_fuel(FUEL_SLICE).map_err(|e| failed(e.to_string()))?;
    let instance = linker(&engine)
        .instantiate_and_start(&mut store, &module)
        .map_err(|e| failed(format!("cannot start the module: {e}")))?;

    // The request goes into the module's memory.
    let request = entry.to_string();
    let alloc = instance
        .get_typed_func::<u32, u32>(&store, "pnxr_alloc")
        .map_err(|e| failed(e.to_string()))?;
    let free = instance
        .get_typed_func::<(u32, u32), ()>(&store, "pnxr_free")
        .map_err(|e| failed(e.to_string()))?;
    let memory = instance
        .get_memory(&store, "memory")
        .ok_or_else(|| failed("the module has no memory".into()))?;
    store.set_fuel(NESTED_FUEL).map_err(|e| failed(e.to_string()))?;
    let ptr = alloc.call(&mut store, request.len() as u32).map_err(|e| failed(e.to_string()))?;
    store.set_fuel(FUEL_SLICE).map_err(|e| failed(e.to_string()))?;
    memory
        .write(&mut store, ptr as usize, request.as_bytes())
        .map_err(|e| failed(e.to_string()))?;

    // Run, giving fuel slice by slice, so that stopping and the time limit work.
    let function = instance
        .get_typed_func::<(u32, u32), u64>(&store, "pnxr_entry")
        .map_err(|e| failed(e.to_string()))?;
    // A function with a big frame needs more fuel than a slice just to
    // start: the error says how much.
    let mut fuel = FUEL_SLICE;
    let mut call = loop {
        match function.call_resumable(&mut store, (ptr, request.len() as u32)) {
            Ok(call) => break call,
            Err(error) => match required_fuel(&error) {
                Some(needed) if needed + FUEL_SLICE > fuel && needed < NESTED_FUEL => {
                    fuel = needed + FUEL_SLICE;
                    store.set_fuel(fuel).map_err(|e| failed(e.to_string()))?;
                }
                _ => return Err(trap(error, time, heap)),
            },
        }
    };
    let packed = loop {
        match call {
            wasmi::TypedResumableCall::Finished(packed) => break packed,
            wasmi::TypedResumableCall::OutOfFuel(pending) => {
                if host.stop_signal().load(std::sync::atomic::Ordering::Relaxed) {
                    return Err(ScriptError::Cancelled);
                }
                if deadline.is_some_and(|d| Instant::now() >= d) {
                    return Err(ScriptError::TimedOut(time.unwrap_or_default()));
                }
                // A big instruction (a memory copy) can need more than a slice.
                let fuel = FUEL_SLICE + pending.required_fuel();
                store.set_fuel(fuel).map_err(|e| failed(e.to_string()))?;
                call = pending.resume(&mut store).map_err(|e| trap(e, time, heap))?;
            }
            wasmi::TypedResumableCall::HostTrap(_) => {
                return Err(failed("the module called the host in a way it does not allow".into()));
            }
        }
    };
    let _ = store.set_fuel(NESTED_FUEL);
    let _ = free.call(&mut store, (ptr, request.len() as u32));
    if packed == 0 {
        return Ok(());
    }
    let (ptr, len) = ((packed >> 32) as usize, (packed & 0xffff_ffff) as usize);
    let mut answer = vec![0u8; len];
    memory.read(&store, ptr, &mut answer).map_err(|e| failed(e.to_string()))?;
    let answer: Value = serde_json::from_slice(&answer)
        .map_err(|e| failed(format!("the module answered something that is not JSON: {e}")))?;
    match answer.get("error") {
        None | Some(Value::Null) => Ok(()),
        Some(error) => {
            let code = error.get("code").and_then(Value::as_str).unwrap_or("Failed");
            let message = error.get("message").and_then(Value::as_str).unwrap_or("failed");
            Err(failed(if code == "Failed" {
                message.to_owned()
            } else {
                format!("{code}: {message}")
            }))
        }
    }
}

/// A trap of the module as the error a script would end with.
fn trap(error: wasmi::Error, time: Option<Duration>, heap: usize) -> ScriptError {
    let text = error.to_string();
    let lower = text.to_lowercase();
    if lower.contains("growth") || (lower.contains("memory") && lower.contains("grow")) {
        return ScriptError::OutOfMemory(heap);
    }
    let _ = time;
    ScriptError::Failed(format!("the module stopped: {text}"))
}

/// Runs the module on a thread of its own and waits for it.
pub async fn run(bytes: Vec<u8>, entry: Value, options: ScriptOptions) -> Result<(), ScriptError> {
    let (done, result) = tokio::sync::oneshot::channel();
    std::thread::Builder::new()
        .name("pnxr-wasm".into())
        .stack_size(128 * 1024 * 1024)
        .spawn(move || {
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run_blocking(&bytes, &entry, options)
            }));
            let _ = done.send(outcome.unwrap_or_else(|_| {
                Err(ScriptError::Failed("the module engine failed unexpectedly".into()))
            }));
        })
        .map_err(|e| ScriptError::Failed(format!("cannot start the module: {e}")))?;
    result.await.map_err(|_| ScriptError::Failed("the module thread ended unexpectedly".into()))?
}

/// The request the module's entry receives for a command.
pub fn command_entry(id: &str, context: Option<&pnxr_host::Invocation>) -> Value {
    json!({ "entry": "command", "id": id, "ctx": context })
}
