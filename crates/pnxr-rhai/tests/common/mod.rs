//! A folder to run scripts in, and what they print.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use pnxr_host::{Permissions, Scripted, ScriptError, ScriptOptions};
use pnxr_vfs::VfsPath;
use tempfile::TempDir;

pub struct Sandbox {
    _dir: TempDir,
    pub root: PathBuf,
    printed: Arc<Mutex<Vec<String>>>,
    pub ui: Arc<Scripted>,
}

impl Sandbox {
    pub fn new() -> Self {
        let dir = TempDir::new().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        Sandbox { _dir: dir, root, printed: Arc::default(), ui: Arc::new(Scripted::default()) }
    }

    pub fn with_answers(answers: Vec<serde_json::Value>) -> Self {
        let mut sandbox = Sandbox::new();
        sandbox.ui = Arc::new(Scripted::new(answers));
        sandbox
    }

    pub fn options(&self, permissions: Permissions) -> ScriptOptions {
        let printed = self.printed.clone();
        let output = Arc::new(move |line: &str| printed.lock().unwrap().push(line.to_owned()));
        let mut options = ScriptOptions::new(
            Arc::new(pnxr_providers::default_registry()),
            self.root.clone(),
            permissions,
            output,
        );
        options.args = vec!["first".into(), "second".into()];
        options.ui = Some(self.ui.clone());
        options
    }

    /// Permission to read and write the sandbox folder.
    pub fn own_folder(&self) -> Permissions {
        let mut permissions = Permissions::none();
        let folder = VfsPath::from_local(&self.root).unwrap();
        permissions.allow_read(folder.clone()).allow_write(folder);
        permissions
    }

    pub async fn run(&self, source: &str, permissions: Permissions) -> Result<(), ScriptError> {
        pnxr_rhai::run("test.rhai", source, self.options(permissions)).await
    }

    pub fn printed(&self) -> Vec<String> {
        self.printed.lock().unwrap().clone()
    }

    pub fn path(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }
}

pub fn write(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}
