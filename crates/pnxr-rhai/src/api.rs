//! The operations of the API as Rhai functions and objects.

use std::sync::Arc;

use pnxr_host::{EntryInfo, Host, HostError, UiRequest};
use rhai::serde::{from_dynamic, to_dynamic};
use rhai::{Array, Blob, Dynamic, Engine, EvalAltResult, INT, Map, Position, Scope};
use serde_json::Value;

type R<T> = Result<T, Box<EvalAltResult>>;

/// A host error as the value a script catches: `#{ code, message }`.
pub(crate) fn error(e: HostError) -> Box<EvalAltResult> {
    let mut map = Map::new();
    map.insert("code".into(), Dynamic::from(e.code.to_owned()));
    map.insert("message".into(), Dynamic::from(e.message));
    EvalAltResult::ErrorRuntime(map.into(), Position::NONE).into()
}

/// A value as text for people: `()` is shown as `()`.
pub(crate) fn show(value: &Dynamic) -> String {
    if value.is_unit() { "()".to_owned() } else { value.to_string() }
}

fn invalid(message: impl Into<String>) -> Box<EvalAltResult> {
    error(HostError::new("InvalidArgument", message))
}

fn dynamic<T: serde::Serialize>(value: &T) -> R<Dynamic> {
    to_dynamic(value).map_err(|e| error(HostError::new("Failed", e.to_string())))
}

fn json_of(value: Dynamic) -> R<Value> {
    from_dynamic::<Value>(&value).map_err(|e| invalid(format!("not plain data: {e}")))
}

fn strings(items: Array, what: &str) -> R<Vec<String>> {
    items
        .into_iter()
        .map(|item| {
            item.into_string().map_err(|t| invalid(format!("{what} must be strings, not {t}")))
        })
        .collect()
}

/// The reply of a function as a script's value (`null` is `()`).
fn api_answer(answer: Result<Value, HostError>) -> R<Dynamic> {
    match answer.map_err(error)? {
        Value::Null => Ok(Dynamic::UNIT),
        value => to_dynamic(value).map_err(|e| invalid(e.to_string())),
    }
}

/// A file or a folder a script holds: the path, and what is known of it.
#[derive(Clone)]
pub struct File {
    host: Arc<Host>,
    path: String,
    info: Option<EntryInfo>,
}

/// A folder.
#[derive(Clone)]
pub struct Dir {
    host: Arc<Host>,
    path: String,
    info: Option<EntryInfo>,
}

fn item(host: &Arc<Host>, entry: &EntryInfo) -> Dynamic {
    if entry.kind == "dir" {
        Dynamic::from(Dir {
            host: host.clone(),
            path: entry.path.clone(),
            info: Some(entry.clone()),
        })
    } else {
        Dynamic::from(File {
            host: host.clone(),
            path: entry.path.clone(),
            info: Some(entry.clone()),
        })
    }
}

fn info_of(host: &Host, path: &str, known: &Option<EntryInfo>) -> R<EntryInfo> {
    match known {
        Some(info) => Ok(info.clone()),
        None => host.stat(path).map_err(error),
    }
}

/// The folder named by a destination argument: a path or a `Dir`.
trait Destination {
    fn place(&self) -> String;
}

impl Destination for String {
    fn place(&self) -> String {
        self.clone()
    }
}

impl Destination for Dir {
    fn place(&self) -> String {
        self.path.clone()
    }
}

macro_rules! item_common {
    ($engine:expr, $ty:ident) => {{
        $engine
            .register_type_with_name::<$ty>(stringify!($ty))
            .register_get("path", |i: &mut $ty| i.path.clone())
            .register_get("name", |i: &mut $ty| pnxr_host::basename(&i.path))
            .register_get("dir", |i: &mut $ty| pnxr_host::dirname(&i.path))
            .register_get("size", |i: &mut $ty| -> R<INT> {
                Ok(info_of(&i.host, &i.path, &i.info)?.size as INT)
            })
            .register_get("modified", |i: &mut $ty| -> R<Dynamic> {
                Ok(match info_of(&i.host, &i.path, &i.info)?.modified {
                    Some(ms) => Dynamic::from(ms as INT),
                    None => Dynamic::UNIT,
                })
            })
            .register_fn("exists", |i: &mut $ty| -> R<bool> {
                i.host.exists(&i.path).map_err(error)
            })
            .register_fn("to_string", |i: &mut $ty| i.path.clone())
            .register_fn("to_debug", |i: &mut $ty| format!("{}({})", stringify!($ty), i.path));
    }};
}

/// Registers everything a script can call.
pub(crate) fn register(engine: &mut Engine, host: &Arc<Host>) {
    item_common!(engine, File);
    item_common!(engine, Dir);
    register_values(engine, host);
    register_files(engine, host);
    register_objects(engine, host);
    register_ui(engine, host);
}

/// The values and the plain functions over text.
fn register_values(engine: &mut Engine, host: &Arc<Host>) {
    // `log(a, b, c)`: values separated by a space. (`print` takes one value:
    // Rhai gives it a meaning of its own and does not let it be overloaded.)
    macro_rules! print_many {
        ($($arg:ident),+) => {{
            let h = host.clone();
            engine.register_fn("log", move |$($arg: Dynamic),+| {
                let parts: Vec<String> = vec![$(show(&$arg)),+];
                h.print(&parts.join(" "));
            });
        }};
    }
    print_many!(a, b);
    print_many!(a, b, c);
    print_many!(a, b, c, d);
    print_many!(a, b, c, d, e);
    print_many!(a, b, c, d, e, f);
    print_many!(a, b, c, d, e, f, g);
    engine.register_fn("join", |a: &str, b: &str| pnxr_host::join(&[a, b]));
    engine.register_fn("join", |a: &str, b: &str, c: &str| pnxr_host::join(&[a, b, c]));
    engine.register_fn("join", |parts: Array| -> R<String> {
        let parts = strings(parts, "the parts of a path")?;
        let refs: Vec<&str> = parts.iter().map(String::as_str).collect();
        Ok(pnxr_host::join(&refs))
    });
    // `[..].join(sep)`: Rhai's arrays have no join.
    engine.register_fn("join", |items: &mut Array, separator: &str| -> String {
        items.iter().map(ToString::to_string).collect::<Vec<_>>().join(separator)
    });
    engine.register_fn("basename", |path: &str| pnxr_host::basename(path));
    engine.register_fn("dirname", |path: &str| pnxr_host::dirname(path));
}

/// The operations over paths: `list`, `read_text`, `copy`...
fn register_files(engine: &mut Engine, host: &Arc<Host>) {
    macro_rules! op {
        ($name:expr, |$h:ident $(, $arg:ident : $ty:ty)*| -> $ret:ty { $($body:tt)* }) => {{
            let $h = host.clone();
            engine.register_fn($name, move |$($arg: $ty),*| -> $ret { $($body)* });
        }};
    }
    op!("list", |h, path: &str| -> R<Array> {
        let entries = h.list(path).map_err(error)?;
        entries.iter().map(dynamic).collect()
    });
    op!("stat", |h, path: &str| -> R<Dynamic> { dynamic(&h.stat(path).map_err(error)?) });
    op!("exists", |h, path: &str| -> R<bool> { h.exists(path).map_err(error) });
    op!("read_text", |h, path: &str| -> R<String> { h.read_text(path).map_err(error) });
    op!("read_bytes", |h, path: &str| -> R<Blob> { h.read_bytes(path).map_err(error) });
    op!("read_bytes", |h, path: &str, offset: i64| -> R<Blob> {
        h.read_range(path, offset, None).map_err(error)
    });
    op!("read_bytes", |h, path: &str, offset: i64, length: i64| -> R<Blob> {
        h.read_range(path, offset, Some(length)).map_err(error)
    });
    op!("hash", |h, path: &str| -> R<String> { h.hash(path, None, 0, None).map_err(error) });
    op!("hash", |h, path: &str, algorithm: &str| -> R<String> {
        h.hash(path, Some(algorithm), 0, None).map_err(error)
    });
    op!("hash", |h, path: &str, algorithm: &str, offset: i64, length: i64| -> R<String> {
        h.hash(path, Some(algorithm), offset, Some(length)).map_err(error)
    });
    op!("write_text", |h, path: &str, text: &str| -> R<()> {
        h.write_text(path, text).map_err(error)
    });
    op!("write_bytes", |h, path: &str, bytes: Blob| -> R<()> {
        h.write_bytes(path, bytes).map_err(error)
    });
    op!("mkdir", |h, path: &str| -> R<()> { h.mkdir(path).map_err(error) });
    op!("rename", |h, from: &str, to: &str| -> R<()> { h.rename(from, to).map_err(error) });
    op!("remove", |h, path: &str| -> R<()> { h.remove(path).map_err(error) });
    op!("copy", |h, sources: Array, destination: &str| -> R<Dynamic> {
        let sources = strings(sources, "the sources")?;
        dynamic(&h.copy(&sources, destination, "fail").map_err(error)?)
    });
    op!("copy", |h, sources: Array, destination: &str, options: Map| -> R<Dynamic> {
        let sources = strings(sources, "the sources")?;
        let conflict = match options.get("conflict") {
            Some(value) => value
                .clone()
                .into_string()
                .map_err(|t| invalid(format!("conflict must be text, not {t}")))?,
            None => "fail".to_owned(),
        };
        dynamic(&h.copy(&sources, destination, &conflict).map_err(error)?)
    });
    op!("move", |h, sources: Array, destination: &str| -> R<Dynamic> {
        let sources = strings(sources, "the sources")?;
        dynamic(&h.move_files(&sources, destination, "fail").map_err(error)?)
    });
    op!("move", |h, sources: Array, destination: &str, options: Map| -> R<Dynamic> {
        let sources = strings(sources, "the sources")?;
        let conflict = match options.get("conflict") {
            Some(value) => value
                .clone()
                .into_string()
                .map_err(|t| invalid(format!("conflict must be text, not {t}")))?,
            None => "fail".to_owned(),
        };
        dynamic(&h.move_files(&sources, destination, &conflict).map_err(error)?)
    });
    op!("delete", |h, paths: Array| -> R<()> {
        let paths = strings(paths, "the paths")?;
        h.delete(&paths, false).map_err(error)
    });
    op!("delete", |h, paths: Array, options: Map| -> R<()> {
        let paths = strings(paths, "the paths")?;
        let trash = match options.get("trash") {
            Some(value) => value
                .as_bool()
                .map_err(|t| invalid(format!("trash must be true or false, not {t}")))?,
            None => false,
        };
        h.delete(&paths, trash).map_err(error)
    });
    op!("job", |h, kind: &str, args: Map| -> R<Dynamic> {
        let args = json_of(Dynamic::from(args))?;
        dynamic(&h.job(kind, &args).map_err(error)?)
    });
    op!("pack", |h, sources: Array, archive: &str| -> R<Dynamic> {
        let sources = strings(sources, "the sources")?;
        dynamic(&h.pack(&sources, archive, &Value::Null).map_err(error)?)
    });
    op!("pack", |h, sources: Array, archive: &str, options: Map| -> R<Dynamic> {
        let sources = strings(sources, "the sources")?;
        let options = json_of(Dynamic::from(options))?;
        dynamic(&h.pack(&sources, archive, &options).map_err(error)?)
    });
    op!("unpack", |h, archive: &str, destination: &str| -> R<Dynamic> {
        dynamic(&h.unpack(archive, destination, &Value::Null).map_err(error)?)
    });
    op!("unpack", |h, archive: &str, destination: &str, options: Map| -> R<Dynamic> {
        let options = json_of(Dynamic::from(options))?;
        dynamic(&h.unpack(archive, destination, &options).map_err(error)?)
    });
    op!("archive_path", |h, archive: &str| -> R<String> {
        h.archive_path(archive, "").map_err(error)
    });
    op!("archive_path", |h, archive: &str, inner: &str| -> R<String> {
        h.archive_path(archive, inner).map_err(error)
    });
    op!("fetch", |h, url: &str| -> R<Dynamic> {
        dynamic(&h.fetch(url, &Value::Null).map_err(error)?)
    });
    op!("fetch", |h, url: &str, options: Map| -> R<Dynamic> {
        let options = json_of(Dynamic::from(options))?;
        dynamic(&h.fetch(url, &options).map_err(error)?)
    });
    op!("store_get", |h, key: &str| -> R<Dynamic> {
        match h.store_get(key).map_err(error)? {
            Value::Null => Ok(Dynamic::UNIT),
            value => to_dynamic(value).map_err(|e| invalid(e.to_string())),
        }
    });
    op!("store_set", |h, key: &str, value: Dynamic| -> R<()> {
        h.store_set(key, json_of(value)?).map_err(error)
    });
    op!("store_remove", |h, key: &str| -> R<()> { h.store_remove(key).map_err(error) });
    op!("call_api", |h, name: &str| -> R<Dynamic> { api_answer(h.call_api(name, Vec::new())) });
    op!("call_api", |h, name: &str, args: Array| -> R<Dynamic> {
        let args = args.into_iter().map(json_of).collect::<R<Vec<Value>>>()?;
        api_answer(h.call_api(name, args))
    });
    op!("reply", |h, value: Dynamic| -> R<()> { h.reply(json_of(value)?).map_err(error) });
    op!("set_clipboard", |h, text: &str| -> R<()> {
        h.ask(UiRequest::SetClipboard { text: text.to_owned() }).map_err(error)?;
        Ok(())
    });
    op!("navigate", |h, path: &str| -> R<()> {
        h.ask(UiRequest::Navigate { path: path.to_owned() }).map_err(error)?;
        Ok(())
    });
    op!("select", |h, names: Array| -> R<()> {
        let names = strings(names, "the names")?;
        h.ask(UiRequest::Select { names }).map_err(error)?;
        Ok(())
    });
    op!("run", |h, program: &str, args: Array| -> R<Dynamic> {
        let args = strings(args, "the arguments")?;
        dynamic(&h.run(program, &args, None).map_err(error)?)
    });
    op!("run", |h, program: &str, args: Array, options: Map| -> R<Dynamic> {
        let args = strings(args, "the arguments")?;
        let cwd = match options.get("cwd") {
            Some(value) => Some(
                value
                    .clone()
                    .into_string()
                    .map_err(|t| invalid(format!("cwd must be text, not {t}")))?,
            ),
            None => None,
        };
        dynamic(&h.run(program, &args, cwd.as_deref()).map_err(error)?)
    });
    op!("show_results", |h, results: Map| -> R<()> {
        let json = json_of(Dynamic::from(results))?;
        h.show_results(&json).map_err(error)
    });
}

/// `file(path)` and `dir(path)` with their methods.
fn register_objects(engine: &mut Engine, host: &Arc<Host>) {
    let h = host.clone();
    engine.register_fn("file", move |path: &str| File {
        host: h.clone(),
        path: path.to_owned(),
        info: None,
    });
    let h = host.clone();
    engine.register_fn("dir", move |path: &str| Dir {
        host: h.clone(),
        path: path.to_owned(),
        info: None,
    });

    engine.register_get("stem", |f: &mut File| {
        let name = pnxr_host::basename(&f.path);
        match name.rfind('.') {
            Some(at) if at > 0 => name[..at].to_owned(),
            _ => name,
        }
    });
    engine.register_get("ext", |f: &mut File| {
        let name = pnxr_host::basename(&f.path);
        match name.rfind('.') {
            Some(at) if at > 0 => name[at + 1..].to_owned(),
            _ => String::new(),
        }
    });
    engine.register_fn("is_dir", |_: &mut File| false);
    engine.register_fn("is_dir", |_: &mut Dir| true);
    engine.register_fn("text", |f: &mut File| -> R<String> {
        f.host.read_text(&f.path).map_err(error)
    });
    engine.register_fn("lines", |f: &mut File| -> R<Array> {
        let text = f.host.read_text(&f.path).map_err(error)?;
        Ok(text.lines().map(|line| Dynamic::from(line.to_owned())).collect())
    });
    engine.register_fn("bytes", |f: &mut File| -> R<Blob> {
        f.host.read_bytes(&f.path).map_err(error)
    });
    engine.register_fn("json", |f: &mut File| -> R<Dynamic> {
        let text = f.host.read_text(&f.path).map_err(error)?;
        let value: Value = serde_json::from_str(&text)
            .map_err(|e| invalid(format!("{}: not JSON: {e}", f.path)))?;
        to_dynamic(value).map_err(|e| invalid(e.to_string()))
    });
    engine.register_fn("write", |f: &mut File, text: &str| -> R<File> {
        f.host.write_text(&f.path, text).map_err(error)?;
        Ok(File { info: None, ..f.clone() })
    });
    engine.register_fn("write_json", |f: &mut File, value: Dynamic| -> R<File> {
        let text =
            serde_json::to_string_pretty(&json_of(value)?).map_err(|e| invalid(e.to_string()))?;
        f.host.write_text(&f.path, &format!("{text}\n")).map_err(error)?;
        Ok(File { info: None, ..f.clone() })
    });
    engine.register_fn("append", |f: &mut File, text: &str| -> R<File> {
        let mut content = if f.host.exists(&f.path).map_err(error)? {
            f.host.read_text(&f.path).map_err(error)?
        } else {
            String::new()
        };
        content.push_str(text);
        f.host.write_text(&f.path, &content).map_err(error)?;
        Ok(File { info: None, ..f.clone() })
    });
    engine.register_fn("remove", |f: &mut File| -> R<()> { f.host.remove(&f.path).map_err(error) });
    engine.register_fn("rename_to", |f: &mut File, name: &str| -> R<File> {
        let target = pnxr_host::join(&[&pnxr_host::dirname(&f.path), name]);
        f.host.rename(&f.path, &target).map_err(error)?;
        Ok(File { host: f.host.clone(), path: target, info: None })
    });

    fn copy_file(f: &File, place: String, conflict: &str) -> R<File> {
        f.host.copy(std::slice::from_ref(&f.path), &place, conflict).map_err(error)?;
        Ok(File {
            host: f.host.clone(),
            path: pnxr_host::join(&[&place, &pnxr_host::basename(&f.path)]),
            info: None,
        })
    }
    fn move_file(f: &File, place: String) -> R<File> {
        let target = pnxr_host::join(&[&place, &pnxr_host::basename(&f.path)]);
        f.host.rename(&f.path, &target).map_err(error)?;
        Ok(File { host: f.host.clone(), path: target, info: None })
    }
    fn conflict_of(options: &Map) -> R<String> {
        match options.get("conflict") {
            Some(v) => v
                .clone()
                .into_string()
                .map_err(|t| invalid(format!("conflict must be text, not {t}"))),
            None => Ok("fail".to_owned()),
        }
    }
    engine.register_fn("copy_to", |f: &mut File, d: &str| copy_file(f, d.to_owned(), "fail"));
    engine.register_fn("copy_to", |f: &mut File, d: Dir| copy_file(f, d.place(), "fail"));
    engine.register_fn("copy_to", |f: &mut File, d: &str, o: Map| {
        copy_file(f, d.to_owned(), &conflict_of(&o)?)
    });
    engine.register_fn("copy_to", |f: &mut File, d: Dir, o: Map| {
        copy_file(f, d.place(), &conflict_of(&o)?)
    });
    engine.register_fn("move_to", |f: &mut File, d: &str| move_file(f, d.to_owned()));
    engine.register_fn("move_to", |f: &mut File, d: Dir| move_file(f, d.place()));

    fn listing(d: &Dir) -> R<Vec<EntryInfo>> {
        let mut entries = d.host.list(&d.path).map_err(error)?;
        // Folders first, then by name, as the panels do.
        entries.sort_by(|a, b| {
            (a.kind != "dir")
                .cmp(&(b.kind != "dir"))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        Ok(entries)
    }
    engine.register_fn("list", |d: &mut Dir| -> R<Array> {
        Ok(listing(d)?.iter().map(|e| item(&d.host, e)).collect())
    });
    engine.register_fn("files", |d: &mut Dir| -> R<Array> {
        Ok(listing(d)?.iter().filter(|e| e.kind != "dir").map(|e| item(&d.host, e)).collect())
    });
    engine.register_fn("dirs", |d: &mut Dir| -> R<Array> {
        Ok(listing(d)?.iter().filter(|e| e.kind == "dir").map(|e| item(&d.host, e)).collect())
    });
    fn walk(d: &Dir, out: &mut Array, depth: usize) -> R<()> {
        if depth > 64 {
            return Err(invalid("folders nested too deeply"));
        }
        for entry in listing(d)? {
            let found = item(&d.host, &entry);
            out.push(found.clone());
            if let Some(sub) = found.try_cast::<Dir>() {
                walk(&sub, out, depth + 1)?;
            }
        }
        Ok(())
    }
    engine.register_fn("all", |d: &mut Dir| -> R<Array> {
        let mut out = Array::new();
        walk(d, &mut out, 0)?;
        Ok(out)
    });
    engine.register_fn("file", |d: &mut Dir, name: &str| File {
        host: d.host.clone(),
        path: pnxr_host::join(&[&d.path, name]),
        info: None,
    });
    engine.register_fn("dir", |d: &mut Dir, name: &str| Dir {
        host: d.host.clone(),
        path: pnxr_host::join(&[&d.path, name]),
        info: None,
    });
    engine.register_fn("make", |d: &mut Dir| -> R<Dir> {
        if !d.host.exists(&d.path).map_err(error)? {
            d.host.mkdir(&d.path).map_err(error)?;
        }
        Ok(Dir { info: None, ..d.clone() })
    });
    engine.register_fn("move_to", |d: &mut Dir, to: &str| -> R<Dir> {
        let target = pnxr_host::join(&[to, &pnxr_host::basename(&d.path)]);
        d.host.rename(&d.path, &target).map_err(error)?;
        Ok(Dir { host: d.host.clone(), path: target, info: None })
    });
    engine.register_fn("move_to", |d: &mut Dir, to: Dir| -> R<Dir> {
        let target = pnxr_host::join(&[&to.path, &pnxr_host::basename(&d.path)]);
        d.host.rename(&d.path, &target).map_err(error)?;
        Ok(Dir { host: d.host.clone(), path: target, info: None })
    });
    engine.register_fn("rename_to", |d: &mut Dir, name: &str| -> R<Dir> {
        let target = pnxr_host::join(&[&pnxr_host::dirname(&d.path), name]);
        d.host.rename(&d.path, &target).map_err(error)?;
        Ok(Dir { host: d.host.clone(), path: target, info: None })
    });
    fn copy_dir(d: &Dir, place: String, conflict: &str) -> R<Dir> {
        d.host.copy(std::slice::from_ref(&d.path), &place, conflict).map_err(error)?;
        Ok(Dir {
            host: d.host.clone(),
            path: pnxr_host::join(&[&place, &pnxr_host::basename(&d.path)]),
            info: None,
        })
    }
    engine.register_fn("copy_to", |d: &mut Dir, to: &str| copy_dir(d, to.to_owned(), "fail"));
    engine.register_fn("copy_to", |d: &mut Dir, to: Dir| copy_dir(d, to.place(), "fail"));
    engine.register_fn("copy_to", |d: &mut Dir, to: &str, o: Map| {
        copy_dir(d, to.to_owned(), &conflict_of(&o)?)
    });
    engine.register_fn("copy_to", |d: &mut Dir, to: Dir, o: Map| {
        copy_dir(d, to.place(), &conflict_of(&o)?)
    });
    fn remove_all(d: &Dir, depth: usize) -> R<()> {
        if depth > 64 {
            return Err(invalid("folders nested too deeply"));
        }
        for entry in listing(d)? {
            match item(&d.host, &entry).try_cast::<Dir>() {
                Some(sub) => remove_all(&sub, depth + 1)?,
                None => d.host.remove(&entry.path).map_err(error)?,
            }
        }
        d.host.remove(&d.path).map_err(error)
    }
    engine.register_fn("remove", |d: &mut Dir| -> R<()> { remove_all(d, 0) });
}

/// The dialogs.
fn register_ui(engine: &mut Engine, host: &Arc<Host>) {
    fn text_option(options: &Map, key: &str) -> R<Option<String>> {
        match options.get(key) {
            Some(v) => v
                .clone()
                .into_string()
                .map(Some)
                .map_err(|t| invalid(format!("{key} must be text, not {t}"))),
            None => Ok(None),
        }
    }
    fn flag(options: &Map, key: &str) -> R<bool> {
        match options.get(key) {
            Some(v) => {
                v.as_bool().map_err(|t| invalid(format!("{key} must be true or false, not {t}")))
            }
            None => Ok(false),
        }
    }
    let h = host.clone();
    engine.register_fn("alert", move |text: &str| -> R<()> {
        h.ask(UiRequest::Alert { text: text.to_owned() }).map_err(error)?;
        Ok(())
    });
    let h = host.clone();
    engine.register_fn("confirm", move |text: &str| -> R<bool> {
        let answer = h
            .ask(UiRequest::Confirm { text: text.to_owned(), destructive: false })
            .map_err(error)?;
        Ok(answer.as_bool().unwrap_or(false))
    });
    let h = host.clone();
    engine.register_fn("confirm", move |text: &str, options: Map| -> R<bool> {
        let destructive = flag(&options, "destructive")?;
        let answer =
            h.ask(UiRequest::Confirm { text: text.to_owned(), destructive }).map_err(error)?;
        Ok(answer.as_bool().unwrap_or(false))
    });
    fn prompt(h: &Host, label: &str, default: String, secret: bool) -> R<Dynamic> {
        let answer =
            h.ask(UiRequest::Prompt { label: label.to_owned(), default, secret }).map_err(error)?;
        Ok(match answer.as_str() {
            Some(text) => Dynamic::from(text.to_owned()),
            None => Dynamic::UNIT,
        })
    }
    let h = host.clone();
    engine.register_fn("prompt", move |label: &str| prompt(&h, label, String::new(), false));
    let h = host.clone();
    engine.register_fn("prompt", move |label: &str, options: Map| {
        prompt(
            &h,
            label,
            text_option(&options, "initial")?.unwrap_or_default(),
            flag(&options, "secret")?,
        )
    });
    fn pick(h: &Host, title: &str, items: Array, multi: bool) -> R<Dynamic> {
        let items = strings(items, "the items")?;
        let answer = h
            .ask(UiRequest::Pick { title: title.to_owned(), items: items.clone(), multi })
            .map_err(error)?;
        let at = |value: &Value| value.as_u64().and_then(|i| items.get(i as usize)).cloned();
        Ok(match (&answer, multi) {
            (Value::Null, _) => Dynamic::UNIT,
            (Value::Array(list), _) => {
                list.iter().filter_map(at).map(Dynamic::from).collect::<Array>().into()
            }
            (value, false) => at(value).map(Dynamic::from).unwrap_or(Dynamic::UNIT),
            (_, true) => Dynamic::from(Array::new()),
        })
    }
    let h = host.clone();
    engine.register_fn("pick", move |title: &str, items: Array| pick(&h, title, items, false));
    let h = host.clone();
    engine.register_fn("pick", move |title: &str, items: Array, options: Map| {
        pick(&h, title, items, flag(&options, "multi")?)
    });
    let h = host.clone();
    engine.register_fn("form", move |spec: Map| -> R<Dynamic> {
        let spec = json_of(Dynamic::from(spec))?;
        let answer = h.ask(UiRequest::Form { spec }).map_err(error)?;
        if answer.is_null() {
            return Ok(Dynamic::UNIT);
        }
        to_dynamic(answer).map_err(|e| invalid(e.to_string()))
    });
    let h = host.clone();
    engine.register_fn("progress", move |done: INT, total: INT| -> R<()> {
        h.ask(UiRequest::Progress { done: done as f64, total: total as f64, label: String::new() })
            .map_err(error)?;
        Ok(())
    });
    let h = host.clone();
    engine.register_fn("progress", move |done: INT, total: INT, label: &str| -> R<()> {
        h.ask(UiRequest::Progress {
            done: done as f64,
            total: total as f64,
            label: label.to_owned(),
        })
        .map_err(error)?;
        Ok(())
    });
    let h = host.clone();
    engine.register_fn("status", move |text: &str| -> R<()> {
        h.ask(UiRequest::Status { text: text.to_owned() }).map_err(error)?;
        Ok(())
    });
}

/// The constants of a script: `args`, `context`, `panel`, `other`,
/// `selection`, `version` and `api_version`.
pub(crate) fn constants(scope: &mut Scope<'static>, host: &Arc<Host>) {
    scope.push_constant("args", host.args().iter().cloned().map(Dynamic::from).collect::<Array>());
    scope.push_constant("version", host.version().to_owned());
    scope.push_constant("api_version", host.api_version() as INT);
    let context = host.context();
    scope.push_constant(
        "context",
        context.map(|c| to_dynamic(c).unwrap_or(Dynamic::UNIT)).unwrap_or(Dynamic::UNIT),
    );
    let folder = |path: Option<&String>| match path {
        Some(path) => Dynamic::from(Dir { host: host.clone(), path: path.clone(), info: None }),
        None => Dynamic::UNIT,
    };
    scope.push_constant("panel", folder(context.and_then(|c| c.panel.as_ref())));
    scope.push_constant("other", folder(context.and_then(|c| c.other.as_ref())));
    let selection: Array = context
        .map(|c| {
            c.selection
                .iter()
                .map(|path| match host.stat(path) {
                    Ok(entry) => item(host, &entry),
                    Err(_) => {
                        Dynamic::from(File { host: host.clone(), path: path.clone(), info: None })
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    scope.push_constant("selection", selection);
}
