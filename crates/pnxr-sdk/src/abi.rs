//! The exports of the WASM ABI and the import of the host.
#![allow(unsafe_code)] // the WASM ABI is raw memory and one import: nothing else here is unsafe

use serde_json::{Value, json};

use crate::{Error, Request, Result};

/// The API version this SDK was written for (`pnxr_abi`).
pub const ABI: u32 = 2;

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "pnxr")]
unsafe extern "C" {
    #[link_name = "call"]
    fn host(ptr: u32, len: u32) -> u64;
}

/// Without a host (not WASM, no backend): every operation fails.
#[cfg(not(target_arch = "wasm32"))]
unsafe fn host(_ptr: u32, _len: u32) -> u64 {
    0
}

/// Memory the host can write into: leaks a buffer, which `free` takes back.
pub fn alloc(len: u32) -> u32 {
    let mut buffer = Vec::<u8>::with_capacity(len.max(1) as usize);
    let ptr = buffer.as_mut_ptr();
    std::mem::forget(buffer);
    ptr as usize as u32
}

/// Gives back what `alloc` (or a result) handed out.
pub fn free(ptr: u32, len: u32) {
    if ptr != 0 {
        // SAFETY: `ptr` came from `alloc` or `leak`, with this capacity.
        unsafe { drop(Vec::from_raw_parts(ptr as usize as *mut u8, 0, len.max(1) as usize)) };
    }
}

/// Leaves `data` in memory for the host to read; returns `(ptr << 32) | len`.
fn leak(data: Vec<u8>) -> u64 {
    let len = data.len();
    let mut data = data;
    data.shrink_to(len.max(1));
    let ptr = data.as_mut_ptr();
    std::mem::forget(data);
    ((ptr as usize as u64) << 32) | len as u64
}

fn take(packed: u64) -> Vec<u8> {
    let (ptr, len) = ((packed >> 32) as u32, (packed & 0xffff_ffff) as u32);
    // SAFETY: the host wrote `len` bytes at `ptr`, in memory from `alloc`.
    unsafe { Vec::from_raw_parts(ptr as usize as *mut u8, len as usize, len.max(1) as usize) }
}

/// Sends `{"op", "args"}` to the host and reads its answer.
pub fn host_call(op: &str, args: Value) -> Result<Value> {
    let request = json!({ "op": op, "args": args }).to_string().into_bytes();
    // SAFETY: the host reads `request` during the call only.
    let packed = unsafe { host(request.as_ptr() as usize as u32, request.len() as u32) };
    if packed == 0 {
        return Err(Error::new("Unsupported", "this program has no host for plugins"));
    }
    let answer: Value = serde_json::from_slice(&take(packed))?;
    match answer.get("error") {
        Some(error) if !error.is_null() => Err(Error::new(
            error.get("code").and_then(Value::as_str).unwrap_or("Failed"),
            error.get("message").and_then(Value::as_str).unwrap_or("failed"),
        )),
        _ => Ok(answer.get("ok").cloned().unwrap_or(Value::Null)),
    }
}

/// The body of `pnxr_entry`: reads the request, runs the handler, and
/// returns nothing (0) or the error as JSON.
pub fn entry(ptr: u32, len: u32, handler: fn(Request) -> Result<()>) -> u64 {
    let bytes = take_borrowed(ptr, len);
    let outcome = serde_json::from_slice::<Request>(&bytes)
        .map_err(Error::from)
        .and_then(handler);
    match outcome {
        Ok(()) => 0,
        Err(error) => leak(
            json!({ "error": { "code": error.code, "message": error.message } })
                .to_string()
                .into_bytes(),
        ),
    }
}

fn take_borrowed(ptr: u32, len: u32) -> Vec<u8> {
    // SAFETY: the host wrote `len` bytes at `ptr`; they are copied, not owned.
    unsafe { std::slice::from_raw_parts(ptr as usize as *const u8, len as usize).to_vec() }
}
