//! The measurements of the wasmi spike (ADR 0068, docs/spikes/wasm-engine.md).
//! They are slow, so they run only when asked:
//!
//! `cargo test --release -p pnxr-script --test spike_wasm -- --ignored --nocapture`

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use pnxr_script::plugin::{Context, Plugin};
use pnxr_vfs::VfsPath;

/// `count` small pictures: a hundred different ones, repeated, so the
/// plugin finds groups.
fn make_pictures(folder: &Path, count: usize) {
    std::fs::create_dir_all(folder).unwrap();
    for i in 0..count {
        let seed = (i % 100) as u32;
        let image = image::RgbImage::from_fn(32, 32, |x, y| {
            let v = ((x * 7 + y * 13 + seed * 31) % 256) as u8;
            image::Rgb([v, v.wrapping_add(seed as u8), 255 - v])
        });
        image.save(folder.join(format!("p{i:05}.png"))).unwrap();
    }
}

fn plugin_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/image-duplicates")
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measurement, not a test"]
async fn find_similar_pictures_in_ten_thousand_files() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("pictures");
    let started = Instant::now();
    make_pictures(&folder, 10_000);
    println!("made 10000 pictures in {:?}", started.elapsed());

    let plugin = Plugin::load(&plugin_dir()).unwrap();
    let panel = VfsPath::from_local(&folder).unwrap();
    let context = Context {
        panel: Some(panel.clone()),
        other: Some(panel),
        results: false,
        ..Context::default()
    };
    let printed = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = printed.clone();
    let output: pnxr_script::Output = Arc::new(move |l| sink.lock().unwrap().push(l.to_owned()));
    let registry = Arc::new(pnxr_providers::default_registry());
    let started = Instant::now();
    let result = plugin.run("find", &context, registry, output).await;
    let took = started.elapsed();
    println!("find: {result:?} in {took:?}; {} lines", printed.lock().unwrap().len());
    if let Some(line) = printed.lock().unwrap().first() {
        println!("first line: {line}");
    }
    result.unwrap();
}
