//! The login of a saved connection that asks for its password every time,
//! and storing a connection (the form is in `connection_form.rs`).

use pnxr_secrets::netrc;
use pnxr_vfs::VfsPath;

use super::App;
use crate::connections::{host_of, profile_of, user_of, uses_keys, uses_password};
use crate::dialogs::{InputDialog, InputPurpose, Overlay, S3Next};

type Replace = Option<(String, String)>;

impl App {
    /// Asks for the access key ID, then the secret access key.
    fn ask_s3_keys(&mut self, next: S3Next) {
        let dialog =
            InputDialog::new("S3 keys", "Access key ID:", "", InputPurpose::S3AccessKey { next });
        self.overlay = Some(Overlay::Input(dialog));
    }

    /// An answer of the login questions typed in a dialog.
    pub(super) fn submit_login(
        &mut self,
        purpose: InputPurpose,
        text: String,
        dialog: InputDialog,
    ) {
        match purpose {
            InputPurpose::S3AccessKey { next } => {
                let access = text.trim().to_owned();
                if access.is_empty() {
                    let purpose = InputPurpose::S3AccessKey { next };
                    return self.ask_again(
                        InputDialog { purpose, ..dialog },
                        "Type the access key ID".to_owned(),
                    );
                }
                let mut ask = InputDialog::new(
                    "S3 keys",
                    "Secret access key (hidden):",
                    "",
                    InputPurpose::S3Secret { next, access },
                );
                ask.secret = true;
                self.overlay = Some(Overlay::Input(ask));
            }
            InputPurpose::S3Secret { next, access } => {
                if text.is_empty() {
                    let purpose = InputPurpose::S3Secret { next, access };
                    return self.ask_again(
                        InputDialog { purpose, ..dialog },
                        "Type the secret access key".to_owned(),
                    );
                }
                self.use_s3_keys(next, &access, &text);
            }
            InputPurpose::ConnectionOpen { uri, test } => {
                let Ok(path) = VfsPath::parse(&uri) else { return };
                if text.is_empty() {
                    let purpose = InputPurpose::ConnectionOpen { uri, test };
                    return self.ask_again(
                        InputDialog { purpose, ..dialog },
                        "Type the password".to_owned(),
                    );
                }
                netrc::set_session(&host_of(&path), &user_of(&path).unwrap_or_default(), &text);
                self.context.registry.forget(&path);
                if test {
                    self.test_connection(uri, None);
                } else {
                    let request = self.workspace.active_mut().navigate(path);
                    self.load(request);
                }
            }
            _ => {}
        }
    }

    /// Uses the S3 keys for what they were asked for.
    fn use_s3_keys(&mut self, next: S3Next, access: &str, secret: &str) {
        match next {
            S3Next::Open { uri, test } => {
                let Ok(path) = VfsPath::parse(&uri) else { return };
                self.context.remotes.s3_set_session(profile_of(&path).as_deref(), access, secret);
                self.context.registry.forget(&path);
                if test {
                    self.test_connection(uri, None);
                } else {
                    let request = self.workspace.active_mut().navigate(path);
                    self.load(request);
                }
            }
        }
    }

    /// Whether the saved connection at `uri` asks for its password.
    pub(super) fn connection_asks(&self, uri: &str) -> bool {
        self.context
            .config
            .connections
            .iter()
            .any(|c| c.uri == uri && c.options.get("password").is_some_and(|v| v == "ask"))
    }

    /// Stores the connection (a new one, or the edited one) and opens a new
    /// one in the active panel.
    pub(super) fn store_connection(
        &mut self,
        name: String,
        uri: String,
        replace: Replace,
        ask: bool,
    ) {
        let set = |options: &mut std::collections::BTreeMap<String, String>| {
            if ask {
                options.insert("password".into(), "ask".into());
            } else {
                options.remove("password");
            }
        };
        match replace {
            Some((old_name, old_uri)) => {
                let Some(c) = self
                    .context
                    .config
                    .connections
                    .iter_mut()
                    .find(|c| c.name == old_name && c.uri == old_uri)
                else {
                    return;
                };
                c.name = name.clone();
                c.uri = uri;
                set(&mut c.options);
                if self.save_settings() {
                    self.set_status(format!("Saved the changes to {name}"));
                }
            }
            None => {
                let mut connection = pnxr_config::Connection {
                    name: name.clone(),
                    uri: uri.clone(),
                    identity_file: None,
                    options: Default::default(),
                };
                set(&mut connection.options);
                // An older connection of this name must not pass its numbers on.
                self.manager.forget_connection_stats(&name);
                self.context.config.connections.push(connection);
                if !self.save_settings() {
                    return;
                }
                self.set_status(format!("Saved {name} in the drive list"));
                match VfsPath::parse(&uri) {
                    Ok(path) => {
                        let request = self.workspace.active_mut().navigate(path);
                        self.load(request);
                    }
                    Err(e) => self.set_error(e.to_string()),
                }
            }
        }
    }

    /// Opens (or tests) `path`; when its saved connection asks for the
    /// password every time and none was typed yet, asks for it first.
    pub(super) fn open_connection(&mut self, uri: &str, path: VfsPath, test: bool) {
        if self.connection_asks(uri)
            && uses_keys(&path)
            && !self.context.remotes.s3_has_session(profile_of(&path).as_deref())
        {
            return self.ask_s3_keys(S3Next::Open { uri: uri.to_owned(), test });
        }
        let user = user_of(&path);
        let needs = self.connection_asks(uri)
            && uses_password(&path)
            && !uses_keys(&path)
            && user.as_ref().is_some_and(|u| !netrc::has_session(&host_of(&path), u));
        if needs {
            let mut dialog = InputDialog::new(
                "Password",
                &format!(
                    "Password of {}@{} (kept in memory until you quit):",
                    user.unwrap_or_default(),
                    host_of(&path)
                ),
                "",
                InputPurpose::ConnectionOpen { uri: uri.to_owned(), test },
            );
            dialog.secret = true;
            self.overlay = Some(Overlay::Input(dialog));
        } else if test {
            self.test_connection(uri.to_owned(), None);
        } else {
            let request = self.workspace.active_mut().navigate(path);
            self.load(request);
        }
    }
}
