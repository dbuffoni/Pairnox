//! Helpers that run natively: what a script would otherwise do in a slow
//! loop (sorting, grouping, text and dates).

use std::cmp::Ordering;
use std::sync::Arc;

use pnxr_host::Host;
use rhai::{Array, Dynamic, Engine, EvalAltResult, FLOAT, FnPtr, INT, Map, NativeCallContext};

type R<T> = Result<T, Box<EvalAltResult>>;

/// Orders two values a script computed as keys: numbers by value, text by
/// text, anything else as equal.
fn compare(a: &Dynamic, b: &Dynamic) -> Ordering {
    let number = |v: &Dynamic| v.as_int().map(|i| i as FLOAT).or_else(|_| v.as_float()).ok();
    if let (Some(x), Some(y)) = (number(a), number(b)) {
        return x.partial_cmp(&y).unwrap_or(Ordering::Equal);
    }
    if let (Ok(x), Ok(y)) = (a.clone().into_string(), b.clone().into_string()) {
        return x.cmp(&y);
    }
    if let (Ok(x), Ok(y)) = (a.as_bool(), b.as_bool()) {
        return x.cmp(&y);
    }
    Ordering::Equal
}

fn keys(ctx: &NativeCallContext, items: &Array, key: &FnPtr) -> R<Vec<Dynamic>> {
    items.iter().map(|item| key.call_within_context::<Dynamic>(ctx, (item.clone(),))).collect()
}

fn sort_by(ctx: &NativeCallContext, items: Array, key: FnPtr, descending: bool) -> R<Array> {
    let keys = keys(ctx, &items, &key)?;
    let mut pairs: Vec<(Dynamic, Dynamic)> = keys.into_iter().zip(items).collect();
    pairs.sort_by(|a, b| compare(&a.0, &b.0));
    if descending {
        pairs.reverse();
    }
    Ok(pairs.into_iter().map(|(_, item)| item).collect())
}

/// Letters with accents, and a few more, as plain ASCII.
fn fold(c: char) -> Option<&'static str> {
    Some(match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' => "a",
        'ç' | 'ć' | 'č' => "c",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ę' => "e",
        'ì' | 'í' | 'î' | 'ï' | 'ī' => "i",
        'ñ' | 'ń' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' => "o",
        'ù' | 'ú' | 'û' | 'ü' | 'ū' => "u",
        'ý' | 'ÿ' => "y",
        'š' | 'ś' => "s",
        'ž' | 'ź' | 'ż' => "z",
        'ß' => "ss",
        'æ' => "ae",
        'œ' => "oe",
        _ => return None,
    })
}

/// Lower case words joined by dashes: "My File (1)" gives "my-file-1".
fn slug(text: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in text.chars().flat_map(char::to_lowercase) {
        let piece = match fold(c) {
            Some(plain) => plain.to_owned(),
            None if c.is_ascii_alphanumeric() => c.to_string(),
            None => String::new(),
        };
        if piece.is_empty() {
            dash = !out.is_empty();
        } else {
            if dash {
                out.push('-');
                dash = false;
            }
            out.push_str(&piece);
        }
    }
    out
}

/// `ms` since 1970 as local time written by `pattern`: YYYY MM DD HH mm ss.
fn format_date(ms: INT, pattern: &str) -> R<String> {
    let stamp = jiff::Timestamp::from_millisecond(ms).map_err(|e| {
        crate::api::error(pnxr_host::HostError::new("InvalidArgument", e.to_string()))
    })?;
    let zoned = stamp.to_zoned(jiff::tz::TimeZone::system());
    let two = |n: i8| format!("{n:02}");
    Ok(pattern
        .replace("YYYY", &format!("{:04}", zoned.year()))
        .replace("MM", &two(zoned.month()))
        .replace("DD", &two(zoned.day()))
        .replace("HH", &two(zoned.hour()))
        .replace("mm", &two(zoned.minute()))
        .replace("ss", &two(zoned.second())))
}

/// A number from 0 up to (not including) `max`; 0 when `max` is not
/// positive. Not for secrets: it only mixes the time and a counter.
fn random_below(max: INT) -> INT {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    if max <= 0 {
        return 0;
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    let mut z = nanos ^ COUNTER.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z % max as u64) as INT
}

fn now_ms() -> INT {
    jiff::Timestamp::now().as_millisecond()
}

/// Registers the helpers.
pub(crate) fn register(engine: &mut Engine, host: &Arc<Host>) {
    // Lists that grow by `push` and `insert` are checked against the limit.
    let max = engine.max_array_size();
    engine.register_fn("push", move |items: &mut Array, item: Dynamic| -> R<()> {
        if max > 0 && items.len() >= max {
            return Err(EvalAltResult::ErrorDataTooLarge(
                "Size of array".into(),
                rhai::Position::NONE,
            )
            .into());
        }
        items.push(item);
        Ok(())
    });
    engine.register_fn("insert", move |items: &mut Array, at: INT, item: Dynamic| -> R<()> {
        if max > 0 && items.len() >= max {
            return Err(EvalAltResult::ErrorDataTooLarge(
                "Size of array".into(),
                rhai::Position::NONE,
            )
            .into());
        }
        let at = if at < 0 {
            items.len().saturating_sub(at.unsigned_abs() as usize)
        } else {
            (at as usize).min(items.len())
        };
        items.insert(at, item);
        Ok(())
    });
    engine.register_fn("sort_by", |ctx: NativeCallContext, items: Array, key: FnPtr| {
        sort_by(&ctx, items, key, false)
    });
    engine.register_fn(
        "sort_by",
        |ctx: NativeCallContext, items: Array, key: FnPtr, desc: bool| {
            sort_by(&ctx, items, key, desc)
        },
    );
    engine.register_fn("group_by", |ctx: NativeCallContext, items: Array, key: FnPtr| -> R<Map> {
        let keys = keys(&ctx, &items, &key)?;
        let mut groups = Map::new();
        for (key, item) in keys.into_iter().zip(items) {
            let name = key.to_string();
            let slot = groups.entry(name.into()).or_insert_with(|| Dynamic::from(Array::new()));
            if let Some(mut list) = slot.write_lock::<Array>() {
                list.push(item);
            }
        }
        Ok(groups)
    });
    engine.register_fn("unique", |items: Array| -> Array {
        let mut seen = Vec::<String>::new();
        items
            .into_iter()
            .filter(|item| {
                let key = item.to_string();
                let new = !seen.contains(&key);
                if new {
                    seen.push(key);
                }
                new
            })
            .collect()
    });
    engine.register_fn("unique", |ctx: NativeCallContext, items: Array, key: FnPtr| -> R<Array> {
        let keys = keys(&ctx, &items, &key)?;
        let mut seen = Vec::<String>::new();
        let mut out = Array::new();
        for (key, item) in keys.into_iter().zip(items) {
            let name = key.to_string();
            if !seen.contains(&name) {
                seen.push(name);
                out.push(item);
            }
        }
        Ok(out)
    });
    engine.register_fn("slug", |text: &str| slug(text));
    engine.register_fn("pad", |value: INT, width: INT| {
        format!("{value:0>width$}", width = width.max(0) as usize)
    });
    engine.register_fn("pad", |value: &str, width: INT| {
        format!("{value:0>width$}", width = width.max(0) as usize)
    });
    engine.register_fn("random", |max: INT| random_below(max));
    engine.register_fn("now", now_ms);
    engine.register_fn("today", || format_date(now_ms(), "YYYY-MM-DD").unwrap_or_default());
    engine.register_fn("format_date", |ms: INT| format_date(ms, "YYYY-MM-DD"));
    engine.register_fn("format_date", |ms: INT, pattern: &str| format_date(ms, pattern));

    let h = host.clone();
    engine.register_fn("log", move |value: Dynamic| h.print(&crate::api::show(&value)));
    let h = host.clone();
    engine.register_fn("warn", move |value: Dynamic| {
        h.print(&format!("warning: {}", crate::api::show(&value)))
    });
}
