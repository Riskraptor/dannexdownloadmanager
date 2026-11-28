//! What Find subtitles remembers, in its own file of the data folder
//! (`subtitles/subtitles.json`): the languages picked before (the latest first), the person's
//! OpenSubtitles account, and the subtitle files it wrote (a later pick may replace one of those,
//! never a file of the person's own).
//!
//! The OpenSubtitles key and password live in the system's keychain as DDM's other sign-ins do
//! (`crate::secrets`' store: Credential Manager, the Secret Service, the macOS keychain), under
//! an account name of their own (`subtitles/<data folder's hash>/…`, which the settings' sweep of
//! its own entries never touches; `--forget-sign-ins` removes them with the rest). Without a
//! keychain (a portable copy, none answering) they are sealed in this file as the settings seal
//! theirs (DPAPI on Windows). Reading and writing them may wait for the keychain: never on the
//! window's thread.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::secrets::{REF, Store};

/// The most languages remembered, and files.
const LANGUAGES: usize = 6;
const WRITTEN: usize = 500;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Prefs {
    /// Languages picked in the window, the latest first.
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub os_user: String,
    /// The key and the password as kept: a keychain reference, or sealed ([`keep`]).
    #[serde(default)]
    pub os_key: String,
    #[serde(default)]
    pub os_password: String,
    /// The subtitle files written beside videos, the latest last.
    #[serde(default)]
    pub written: Vec<PathBuf>,
}

/// `<data>/subtitles`.
pub fn folder() -> Option<PathBuf> {
    mdm_ipc::data_dir().map(|d| d.join("subtitles"))
}

impl Prefs {
    fn path(dir: &Path) -> PathBuf {
        dir.join("subtitles.json")
    }

    /// As last saved in `dir` (nothing: nothing remembered).
    pub fn load(dir: &Path) -> Prefs {
        std::fs::read(Self::path(dir))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let json = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        craft_atomic::atomic_write(&Self::path(dir), &json)
    }

    /// Language `code` was picked: first from now on.
    pub fn picked(&mut self, code: &str) {
        self.languages.retain(|l| l != code);
        self.languages.insert(0, code.to_owned());
        self.languages.truncate(LANGUAGES);
    }

    /// DDM wrote `path`.
    pub fn wrote(&mut self, path: &Path) {
        self.written.retain(|p| p != path);
        self.written.push(path.to_owned());
        if self.written.len() > WRITTEN {
            let extra = self.written.len() - WRITTEN;
            self.written.drain(..extra);
        }
    }

    /// Whether DDM wrote `path` (it may be replaced).
    pub fn ours(&self, path: &Path) -> bool {
        self.written.iter().any(|p| p == path)
    }

    pub fn has_account(&self) -> bool {
        !self.os_key.is_empty()
    }
}

/// The keychain these secrets go to (tests: one in memory, never the system's).
fn store() -> &'static dyn Store {
    #[cfg(test)]
    {
        static MEMORY: std::sync::LazyLock<std::sync::Arc<crate::secrets::Memory>> =
            std::sync::LazyLock::new(Default::default);
        &*MEMORY
    }
    #[cfg(not(test))]
    {
        &crate::secrets::System
    }
}

/// The keychain's service: DDM's, or a test run's own (`MDM_KEYCHAIN_SERVICE=DDM-test-…`, as the
/// settings take it).
fn service() -> String {
    std::env::var("MDM_KEYCHAIN_SERVICE")
        .ok()
        .filter(|s| s.starts_with("DDM-test-") && !s.contains('/'))
        .unwrap_or_else(|| crate::secrets::SERVICE.to_owned())
}

/// The account a secret named `name` is kept under for this data folder.
fn account(name: &str) -> String {
    let path = mdm_ipc::data_dir()
        .map(|d| d.to_string_lossy().into_owned())
        .unwrap_or_default();
    let path = if cfg!(windows) {
        path.to_lowercase()
    } else {
        path
    };
    let h = crate::settings::fnv(&path);
    format!("subtitles/{:08x}/{name}", (h ^ (h >> 32)) as u32)
}

/// A portable copy writes nothing outside its folder.
fn portable() -> bool {
    mdm_ipc::env_var_os("DATA_DIR").is_none() && mdm_ipc::portable_dir().is_some()
}

/// Keep `secret` (named `name`, labelled `label` in the system's own keychain window): its
/// reference once the keychain has it (written and read back the same), else sealed. An empty
/// secret is nothing to keep.
pub fn keep(name: &str, label: &str, secret: &str) -> String {
    if secret.is_empty() {
        return String::new();
    }
    if !portable() {
        let (service, account) = (service(), account(name));
        let s = store();
        let kept = s.write(&service, &account, label, secret).and_then(|()| {
            match s.read(&service, &account)? {
                Some(back) if back == secret => Ok(()),
                _ => Err(crate::secrets::Fault::Failed("reads back otherwise".into())),
            }
        });
        match kept {
            Ok(()) => return format!("{REF}{service}/{account}"),
            Err(f) => tracing::warn!("subtitles: the key stays in DDM's own file ({f})"),
        }
    }
    crate::settings::sealed::seal(secret)
}

/// The secret kept as `stored` ("" when it can't be read now: a locked keychain).
pub fn open(stored: &str) -> String {
    if let Some((service, account)) = stored.strip_prefix(REF).and_then(|r| r.split_once('/')) {
        return match store().read(service, account) {
            Ok(Some(s)) => s,
            Ok(None) => String::new(),
            Err(f) => {
                tracing::warn!("subtitles: the key can't be read from the keychain ({f})");
                String::new()
            }
        };
    }
    crate::settings::sealed::open(stored)
}

/// Forget what `stored` refers to in the keychain.
pub fn forget(stored: &str) {
    if let Some((service, account)) = stored.strip_prefix(REF).and_then(|r| r.split_once('/'))
        && let Err(f) = store().delete(service, account)
    {
        tracing::warn!("subtitles: the key couldn't be removed from the keychain ({f})");
    }
}
