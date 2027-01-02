//! Calling an operation by its name with JSON arguments: how the WASM
//! engine (and anything else that is not Rust) reaches the [`Host`].
//!
//! A request is `{"op": "read_text", "args": ["a.txt"]}` and the answer
//! `{"ok": <value>}` or `{"error": {"code": "NotFound", "message": "..."}}`.
//! Names are the snake case of the spec's operation names. Binary data
//! (`read_bytes`, `write_bytes`) travels as standard base64 text.

use serde_json::{Value, json};

use crate::{Host, HostError, UiRequest};

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with padding.
pub fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        out.push(BASE64[(n >> 18) as usize & 63] as char);
        out.push(BASE64[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { BASE64[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { BASE64[n as usize & 63] as char } else { '=' });
    }
    out
}

/// Decodes standard base64 (padding optional); `None` when it is not.
pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut buffer, mut bits) = (0u32, 0);
    for c in text.trim_end_matches('=').bytes() {
        let value = BASE64.iter().position(|b| *b == c)? as u32;
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Some(out)
}

fn invalid(message: impl Into<String>) -> HostError {
    HostError::new("InvalidArgument", message)
}

fn text(args: &[Value], at: usize, name: &str) -> Result<String, HostError> {
    args.get(at)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| invalid(format!("{name} must be text")))
}

/// An optional whole number (`null` or missing = none).
fn number(args: &[Value], at: usize, name: &str) -> Result<Option<i64>, HostError> {
    match args.get(at) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            v.as_i64().map(Some).ok_or_else(|| invalid(format!("{name} must be a whole number")))
        }
    }
}

fn texts(args: &[Value], at: usize, name: &str) -> Result<Vec<String>, HostError> {
    args.get(at)
        .and_then(Value::as_array)
        .ok_or_else(|| invalid(format!("{name} must be a list of text")))?
        .iter()
        .map(|v| {
            v.as_str()
                .map(str::to_owned)
                .ok_or_else(|| invalid(format!("{name} must be a list of text")))
        })
        .collect()
}

fn option_text(args: &[Value], at: usize, key: &str) -> Result<Option<String>, HostError> {
    match args.get(at) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Object(map)) => match map.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.clone())),
            Some(_) => Err(invalid(format!("{key} must be text"))),
        },
        Some(_) => Err(invalid("options must be a map")),
    }
}

fn option_flag(args: &[Value], at: usize, key: &str) -> bool {
    args.get(at).and_then(|o| o.get(key)).and_then(Value::as_bool).unwrap_or(false)
}

fn to_value<T: serde::Serialize>(value: &T) -> Result<Value, HostError> {
    serde_json::to_value(value).map_err(|e| HostError::new("Failed", e.to_string()))
}

/// Runs the operation `op` of `host` with JSON `args`.
pub fn call(host: &Host, op: &str, args: &[Value]) -> Result<Value, HostError> {
    match op {
        "print" | "log" => {
            let line: Vec<String> = args
                .iter()
                .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned))
                .collect();
            host.print(&line.join(" "));
            Ok(Value::Null)
        }
        "list" => to_value(&host.list(&text(args, 0, "path")?)?),
        "stat" => to_value(&host.stat(&text(args, 0, "path")?)?),
        "exists" => Ok(json!(host.exists(&text(args, 0, "path")?)?)),
        "read_text" => Ok(json!(host.read_text(&text(args, 0, "path")?)?)),
        "read_bytes" => {
            let path = text(args, 0, "path")?;
            let bytes = if args.len() > 1 {
                host.read_range(
                    &path,
                    number(args, 1, "offset")?.unwrap_or(0),
                    number(args, 2, "length")?,
                )?
            } else {
                host.read_bytes(&path)?
            };
            Ok(json!(base64_encode(&bytes)))
        }
        "hash" => {
            let algorithm = match args.get(1) {
                None | Some(Value::Null) => None,
                Some(Value::String(name)) => Some(name.clone()),
                Some(_) => return Err(invalid("algorithm must be text")),
            };
            Ok(json!(host.hash(
                &text(args, 0, "path")?,
                algorithm.as_deref(),
                number(args, 2, "offset")?.unwrap_or(0),
                number(args, 3, "length")?,
            )?))
        }
        "write_text" => {
            host.write_text(&text(args, 0, "path")?, &text(args, 1, "text")?)?;
            Ok(Value::Null)
        }
        "write_bytes" => {
            let bytes = base64_decode(&text(args, 1, "bytes")?)
                .ok_or_else(|| invalid("bytes must be base64 text"))?;
            host.write_bytes(&text(args, 0, "path")?, bytes)?;
            Ok(Value::Null)
        }
        "mkdir" => {
            host.mkdir(&text(args, 0, "path")?)?;
            Ok(Value::Null)
        }
        "rename" => {
            host.rename(&text(args, 0, "from")?, &text(args, 1, "to")?)?;
            Ok(Value::Null)
        }
        "remove" => {
            host.remove(&text(args, 0, "path")?)?;
            Ok(Value::Null)
        }
        "copy" => {
            let conflict = option_text(args, 2, "conflict")?.unwrap_or_else(|| "fail".into());
            to_value(&host.copy(
                &texts(args, 0, "sources")?,
                &text(args, 1, "destination")?,
                &conflict,
            )?)
        }
        "move" => {
            let conflict = option_text(args, 2, "conflict")?.unwrap_or_else(|| "fail".into());
            to_value(&host.move_files(
                &texts(args, 0, "sources")?,
                &text(args, 1, "destination")?,
                &conflict,
            )?)
        }
        "delete" => {
            host.delete(&texts(args, 0, "paths")?, option_flag(args, 1, "trash"))?;
            Ok(Value::Null)
        }
        "pack" => to_value(&host.pack(
            &texts(args, 0, "sources")?,
            &text(args, 1, "archive")?,
            args.get(2).unwrap_or(&Value::Null),
        )?),
        "unpack" => to_value(&host.unpack(
            &text(args, 0, "archive")?,
            &text(args, 1, "destination")?,
            args.get(2).unwrap_or(&Value::Null),
        )?),
        "archive_path" => {
            let inner = if args.len() > 1 { text(args, 1, "inner")? } else { String::new() };
            Ok(Value::String(host.archive_path(&text(args, 0, "archive")?, &inner)?))
        }
        "job" => to_value(&host.job(
            &text(args, 0, "kind")?,
            args.get(1).ok_or_else(|| invalid("the job needs its arguments"))?,
        )?),
        "fetch" => host.fetch(&text(args, 0, "url")?, args.get(1).unwrap_or(&Value::Null)),
        "call_api" => {
            let list = match args.get(1) {
                None | Some(Value::Null) => Vec::new(),
                Some(Value::Array(list)) => list.clone(),
                Some(_) => return Err(invalid("the arguments of a call must be a list")),
            };
            host.call_api(&text(args, 0, "name")?, list)
        }
        "reply" => {
            host.reply(args.first().cloned().unwrap_or(Value::Null))?;
            Ok(Value::Null)
        }
        "store_get" => host.store_get(&text(args, 0, "key")?),
        "store_set" => {
            host.store_set(&text(args, 0, "key")?, args.get(1).cloned().unwrap_or(Value::Null))?;
            Ok(Value::Null)
        }
        "store_remove" => {
            host.store_remove(&text(args, 0, "key")?)?;
            Ok(Value::Null)
        }
        "set_clipboard" => host.ask(UiRequest::SetClipboard { text: text(args, 0, "text")? }),
        "navigate" => host.ask(UiRequest::Navigate { path: text(args, 0, "path")? }),
        "select" => host.ask(UiRequest::Select { names: texts(args, 0, "names")? }),
        "run" => {
            let cwd = option_text(args, 2, "cwd")?;
            let list = if args.len() > 1 { texts(args, 1, "args")? } else { Vec::new() };
            to_value(&host.run(&text(args, 0, "program")?, &list, cwd.as_deref())?)
        }
        "show_results" => {
            host.show_results(args.first().unwrap_or(&Value::Null))?;
            Ok(Value::Null)
        }
        "join" => {
            let parts = texts(args, 0, "parts")?;
            let refs: Vec<&str> = parts.iter().map(String::as_str).collect();
            Ok(json!(crate::join(&refs)))
        }
        "basename" => Ok(json!(crate::basename(&text(args, 0, "path")?))),
        "dirname" => Ok(json!(crate::dirname(&text(args, 0, "path")?))),
        "context" => to_value(&host.context()),
        "args" => to_value(&host.args()),
        "alert" => host.ask(UiRequest::Alert { text: text(args, 0, "text")? }),
        "confirm" => host.ask(UiRequest::Confirm {
            text: text(args, 0, "text")?,
            destructive: option_flag(args, 1, "destructive"),
        }),
        "prompt" => host.ask(UiRequest::Prompt {
            label: text(args, 0, "label")?,
            default: option_text(args, 1, "initial")?.unwrap_or_default(),
            secret: option_flag(args, 1, "secret"),
        }),
        "pick" => host.ask(UiRequest::Pick {
            title: text(args, 0, "title")?,
            items: texts(args, 1, "items")?,
            multi: option_flag(args, 2, "multi"),
        }),
        "form" => host.ask(UiRequest::Form { spec: args.first().cloned().unwrap_or(Value::Null) }),
        "progress" => host.ask(UiRequest::Progress {
            done: args.first().and_then(Value::as_f64).unwrap_or(0.0),
            total: args.get(1).and_then(Value::as_f64).unwrap_or(0.0),
            label: text(args, 2, "label").unwrap_or_default(),
        }),
        "status" => host.ask(UiRequest::Status { text: text(args, 0, "text")? }),
        other => Err(HostError::new("InvalidArgument", format!("unknown operation {other:?}"))),
    }
}

/// [`call`] for a request in JSON text; the answer is JSON text too.
pub fn call_json(host: &Host, request: &str) -> String {
    let answer = (|| {
        let request: Value = serde_json::from_str(request)
            .map_err(|e| invalid(format!("the request is not JSON: {e}")))?;
        let op = request
            .get("op")
            .and_then(Value::as_str)
            .ok_or_else(|| invalid("the request has no \"op\""))?;
        let args = request.get("args").and_then(Value::as_array).cloned().unwrap_or_default();
        call(host, op, &args)
    })();
    match answer {
        Ok(value) => json!({ "ok": value }),
        Err(e) => json!({ "error": { "code": e.code, "message": e.message } }),
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trips() {
        for data in [&b""[..], b"a", b"ab", b"abc", b"\x00\xff\x10 binary"] {
            assert_eq!(base64_decode(&base64_encode(data)).unwrap(), data);
        }
        assert_eq!(base64_encode(b"Man"), "TWFu");
        assert_eq!(base64_encode(b"Ma"), "TWE=");
        assert!(base64_decode("not base64!").is_none());
    }
}
