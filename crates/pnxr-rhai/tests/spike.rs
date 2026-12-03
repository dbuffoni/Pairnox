//! The scripts of the Rhai spike (ADR 0068): twelve typical requests, as a
//! model writes them from the guide, run on a fixed folder. They are the
//! regression suite of the language and the API: if a change to the engine
//! or the guide breaks what a model would write, one of them fails.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::Sandbox;
use pnxr_host::{Invocation, ScriptError};

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

struct Case {
    s: Sandbox,
    panel: PathBuf,
    other: PathBuf,
}

impl Case {
    fn new() -> Self {
        let s = Sandbox::new();
        let panel = s.path("panel");
        let other = s.path("other");
        copy_tree(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/spike/fixture"), &panel);
        fs::create_dir_all(&other).unwrap();
        Case { s, panel, other }
    }

    async fn run(&self, script: &str) -> Result<(), ScriptError> {
        self.run_with(script, vec![]).await
    }

    async fn run_with(
        &self,
        script: &str,
        answers: Vec<serde_json::Value>,
    ) -> Result<(), ScriptError> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/spike/scripts").join(script);
        let source = fs::read_to_string(&path).unwrap();
        let mut options = self.s.options(self.s.own_folder());
        options.ui = Some(std::sync::Arc::new(pnxr_host::Scripted::new(answers)));
        let mut entries = names(&self.panel);
        entries.sort();
        options.invocation = Some(Invocation {
            command: "run".into(),
            panel: Some(self.panel.display().to_string()),
            other: Some(self.other.display().to_string()),
            selection: entries.iter().map(|n| self.panel.join(n).display().to_string()).collect(),
            results: false,
            event: None,
            api: None,
        });
        options.base = self.panel.clone();
        pnxr_rhai::run(script, &source, options).await
    }
}

#[tokio::test]
async fn sort_by_extension() {
    let c = Case::new();
    c.run("01-sort-by-ext.rhai").await.unwrap();
    assert_eq!(names(&c.panel.join("txt")), ["a.txt", "b.txt", "notes.txt"]);
    assert_eq!(names(&c.panel.join("jpg")), ["My Photo (1).JPG"]);
    assert!(c.panel.join("docs").is_dir(), "folders stay where they are");
}

#[tokio::test]
async fn date_prefix() {
    let c = Case::new();
    c.run("02-date-prefix.rhai").await.unwrap();
    let today = c.s.printed().len();
    assert_eq!(today, 8);
    let list = names(&c.panel);
    assert!(list.iter().filter(|n| n.starts_with("20")).count() == 8, "{list:?}");
}

#[tokio::test]
async fn the_biggest_files() {
    let c = Case::new();
    c.run("03-biggest.rhai").await.unwrap();
    let out = c.s.printed();
    assert_eq!(out[0], "video.mp4: 90000 bytes");
    assert_eq!(out[1], "big.csv: 3000 bytes");
    assert_eq!(out.len(), 5);
}

#[tokio::test]
async fn copy_the_pdfs() {
    let c = Case::new();
    c.run("04-copy-pdfs.rhai").await.unwrap();
    assert_eq!(names(&c.other), ["invoice.PDF", "report.pdf"]);
    assert_eq!(c.s.printed(), ["copied 2 PDFs"]);
}

#[tokio::test]
async fn backup_the_selection() {
    let c = Case::new();
    c.run("05-backup.rhai").await.unwrap();
    let backup = names(&c.other);
    assert_eq!(backup.len(), 1);
    assert!(backup[0].starts_with("backup-20"));
    let inside = names(&c.other.join(&backup[0]));
    assert_eq!(inside.len(), 9);
    assert!(c.other.join(&backup[0]).join("docs/invoice.PDF").exists());
}

#[tokio::test]
async fn remove_empty_files() {
    let c = Case::new();
    c.run("06-remove-empty.rhai").await.unwrap();
    assert!(!c.panel.join("empty.log").exists());
    assert_eq!(c.s.printed(), ["removed 1 empty files"]);
}

#[tokio::test]
async fn size_classes() {
    let c = Case::new();
    c.run("07-size-classes.rhai").await.unwrap();
    assert_eq!(names(&c.panel.join("big")), ["video.mp4"]);
    assert_eq!(names(&c.panel.join("medium")), ["big.csv"]);
    assert_eq!(names(&c.panel.join("small")).len(), 6);
}

#[tokio::test]
async fn count_lines() {
    let c = Case::new();
    c.run("08-count-lines.rhai").await.unwrap();
    assert_eq!(c.s.printed().last().unwrap(), "total: 8");
}

#[tokio::test]
async fn csv_report() {
    let c = Case::new();
    c.run("09-csv-report.rhai").await.unwrap();
    let text = fs::read_to_string(c.panel.join("report.csv")).unwrap();
    assert!(text.starts_with("name,size\n"));
    assert!(text.contains("video.mp4,90000\n"), "{text}");
}

#[tokio::test]
async fn move_the_selection_after_asking() {
    let c = Case::new();
    c.run_with("10-move-ask.rhai", vec!["moved".into(), true.into()]).await.unwrap();
    let inside = names(&c.panel.join("moved"));
    assert_eq!(inside.len(), 9, "{inside:?}");
    assert!(c.panel.join("moved/docs/readme.md").exists(), "folders move too");
    // No answer, no change: the safe defaults.
    let c = Case::new();
    c.run("10-move-ask.rhai").await.unwrap();
    assert_eq!(names(&c.panel).len(), 9);
    // Cancelling the question changes nothing either.
    let c = Case::new();
    c.run_with("10-move-ask.rhai", vec![serde_json::Value::Null]).await.unwrap();
    assert_eq!(names(&c.panel).len(), 9);
}

#[tokio::test]
async fn files_of_the_same_size() {
    let c = Case::new();
    c.run("11-same-size.rhai").await.unwrap();
    assert_eq!(c.s.printed(), ["3: a.txt, b.txt"]);
}

#[tokio::test]
async fn slug_names() {
    let c = Case::new();
    c.run("12-slug-names.rhai").await.unwrap();
    assert!(c.panel.join("my-photo-1.jpg").exists());
    assert!(!c.panel.join("My Photo (1).JPG").exists());
}
