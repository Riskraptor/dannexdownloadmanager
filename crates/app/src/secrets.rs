//! Sign-in secrets in the system's keychain (#44): the debrid accounts' credentials, Sites
//! Logins' passwords and the proxy's password. The settings keep a reference in a secret's
//! place, `keychain:<service>/<scope>/<key>`, and the secret lives in Windows Credential
//! Manager (win32.rs), the Secret Service keyring on Linux or the macOS keychain (unix.rs).
//!
//! - In memory a secret is the secret itself (`settings::sealed` opens a reference when the
//!   settings are read), so nothing that reads the settings changes.
//! - Writes happen off the window's thread (the worker here). Until the keychain confirmed one
//!   (written, then read back the same), the settings keep that secret as before (sealed with
//!   DPAPI on Windows, as it is in the owner-only data folder elsewhere): a secret is always in
//!   one place at least. Once confirmed, the next save writes the reference.
//! - A reference that can't be read (a locked keyring, an entry removed meanwhile) is written
//!   back as it was, so the secret comes back once the keyring opens again.
//! - Entries this data folder no longer refers to (an account removed) are deleted after the
//!   list without them is on the disk.
//! - Where no keychain answers (no Secret Service running, a locked keyring: never unlocked
//!   from here, that would prompt) secrets stay in the settings. A portable copy writes nothing
//!   outside its folder: it keeps them there too.
//!
//! Nothing here writes a secret to the log: only keys, references and error codes.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

#[cfg(unix)]
use crate::unix as os;
#[cfg(windows)]
use crate::win32 as os;

#[cfg(test)]
mod memory;
#[cfg(test)]
mod tests;
mod vault;

#[cfg(test)]
pub use self::memory::*;
pub use self::vault::*;

/// The keychain's name for DDM's entries (Credential Manager's targets start with it; Secret
/// Service's `service` attribute; the macOS keychain's service).
pub const SERVICE: &str = "Dannex Download Manager";
/// What the settings hold in a secret's place.
pub const REF: &str = "keychain:";

/// Where the secrets are kept, for Options → Accounts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    /// Not known yet: the first look at the keychain is under way.
    Looking,
    /// In the system's keychain.
    Keychain,
    /// A portable copy: in its own settings.
    Portable,
    /// The keyring is locked (DDM never unlocks it): in the settings.
    Locked,
    /// No keychain answered: in the settings.
    Missing,
}

/// Why the keychain didn't do something. Never holds a secret: an error code at most.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// No keychain here (no Secret Service running, no session).
    Missing,
    /// It is there but locked; opening it would prompt the user.
    Locked,
    /// Anything else, as the system said it (a code).
    Failed(String),
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fault::Missing => f.write_str("no keychain"),
            Fault::Locked => f.write_str("the keychain is locked"),
            Fault::Failed(why) => f.write_str(why),
        }
    }
}

/// A keychain: entries by service and account, each with a label for the system's own UI.
pub trait Store: Send + Sync {
    /// Whether it can be used now, without asking the user anything.
    fn probe(&self, service: &str) -> Result<(), Fault>;
    /// None: no such entry.
    fn read(&self, service: &str, account: &str) -> Result<Option<String>, Fault>;
    /// Create or replace.
    fn write(&self, service: &str, account: &str, label: &str, secret: &str) -> Result<(), Fault>;
    /// Deleting what isn't there is no fault.
    fn delete(&self, service: &str, account: &str) -> Result<(), Fault>;
    /// The accounts of this service's entries (only these: never another program's).
    fn list(&self, service: &str) -> Result<Vec<String>, Fault>;
}

/// The system's keychain (win32.rs, unix.rs).
pub struct System;

impl Store for System {
    fn probe(&self, service: &str) -> Result<(), Fault> {
        os::keychain_probe(service)
    }
    fn read(&self, service: &str, account: &str) -> Result<Option<String>, Fault> {
        os::keychain_read(service, account)
    }
    fn write(&self, service: &str, account: &str, label: &str, secret: &str) -> Result<(), Fault> {
        os::keychain_write(service, account, label, secret)
    }
    fn delete(&self, service: &str, account: &str) -> Result<(), Fault> {
        os::keychain_delete(service, account)
    }
    fn list(&self, service: &str) -> Result<Vec<String>, Fault> {
        os::keychain_list(service)
    }
}

/// Keeps one data folder's entries apart from another's: a short hash of its path, so a test
/// copy beside the real data never writes over the real entries.
fn scope() -> String {
    let path = mdm_ipc::data_dir()
        .map(|d| d.to_string_lossy().into_owned())
        .unwrap_or_default();
    let path = if cfg!(windows) {
        path.to_lowercase()
    } else {
        path
    };
    let h = crate::settings::fnv(&path);
    format!("{:08x}", (h ^ (h >> 32)) as u32)
}

/// The service's name: `SERVICE`, or a test's own (`MDM_KEYCHAIN_SERVICE=DDM-test-…`; only names
/// of that form, so a test never writes DDM's real entries).
fn service() -> String {
    std::env::var("MDM_KEYCHAIN_SERVICE")
        .ok()
        .filter(|s| s.starts_with("DDM-test-") && !s.contains('/'))
        .unwrap_or_else(|| SERVICE.to_owned())
}

/// Where LAN Boost keeps a paired DDM's key (crate::lan): DDM's service, an account apart from
/// the sign-ins' (`lan-<scope>/<id>`: their sweep, which looks at `<scope>/` only, never deletes
/// it; `--forget-sign-ins` does, with the rest). None for a portable copy, which writes nothing
/// outside its folder.
pub(crate) fn lan_entry(id: &str) -> Option<(String, String)> {
    let portable = mdm_ipc::env_var_os("DATA_DIR").is_none() && mdm_ipc::portable_dir().is_some();
    (!portable).then(|| (service(), format!("lan-{}/{id}", scope())))
}

fn global() -> &'static Arc<Vault> {
    static VAULT: OnceLock<Arc<Vault>> = OnceLock::new();
    VAULT.get_or_init(|| {
        // Unit tests never touch the system's keychain through the settings.
        #[cfg(test)]
        let store: Box<dyn Store> = Box::new(Arc::new(Memory::default()));
        #[cfg(not(test))]
        let store: Box<dyn Store> = Box::new(System);
        let portable =
            mdm_ipc::env_var_os("DATA_DIR").is_none() && mdm_ipc::portable_dir().is_some();
        Arc::new(Vault::new(
            store,
            &service(),
            &scope(),
            !portable,
            !cfg!(test),
        ))
    })
}

#[cfg(test)]
thread_local! {
    static TEST_VAULT: std::cell::RefCell<Option<Arc<Vault>>> = const { std::cell::RefCell::new(None) };
}

/// The vault the settings use (in a test, the one it set on its thread).
pub fn vault() -> Arc<Vault> {
    #[cfg(test)]
    if let Some(v) = TEST_VAULT.with(|t| t.borrow().clone()) {
        return v;
    }
    global().clone()
}

/// Run `f` with `v` as this thread's vault.
#[cfg(test)]
pub fn with_vault<R>(v: &Arc<Vault>, f: impl FnOnce() -> R) -> R {
    let before = TEST_VAULT.with(|t| t.replace(Some(v.clone())));
    let r = f();
    TEST_VAULT.with(|t| *t.borrow_mut() = before);
    r
}

thread_local! {
    static PREPARED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Serialize settings made ready for the disk ([`crate::settings::Settings::for_disk`]): their
/// secret fields already hold what is written (a reference or a sealed secret) and go as they
/// are. Settings read inside it are read as the disk has them, the same way: nothing is opened
/// nor asked of the keychain (a check that a list reads).
pub fn prepared<R>(f: impl FnOnce() -> R) -> R {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            PREPARED.with(|p| p.set(false));
        }
    }
    PREPARED.with(|p| p.set(true));
    let _reset = Reset;
    f()
}

pub fn is_prepared() -> bool {
    PREPARED.with(std::cell::Cell::get)
}

/// `--forget-sign-ins` (the Windows uninstaller runs it when the user chose to remove the data
/// too): every entry of DDM's service goes, whichever data folder wrote it. Nothing else is
/// touched.
pub fn forget_all() -> std::process::ExitCode {
    match Vault::new(Box::new(System), &service(), "", true, false).forget_all() {
        Ok(n) => {
            println!("{n} sign-in(s) removed from the keychain");
            std::process::ExitCode::SUCCESS
        }
        // Nothing to remove.
        Err(Fault::Missing) => std::process::ExitCode::SUCCESS,
        Err(f) => {
            eprintln!("Error: {f}");
            std::process::ExitCode::FAILURE
        }
    }
}
