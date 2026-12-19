//! Where the setup installed DDM: its entries in Windows' list of installed apps, this user's and
//! everyone's. Which of them is this copy, and what is done with it, is `update::installed`'s.

use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

use super::*;
use crate::update::Entry;

/// The entry's key (tools/installer/mdm.iss: its AppId, which never changes).
const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{CF4A5FBF-E3D1-463D-9E89-4E26D222BC75}_is1";

/// DDM's entries in the list of installed apps. None for an off-screen test copy: the person's
/// own installation isn't its to look at.
pub fn installed() -> Vec<Entry> {
    if crate::offscreen() {
        return Vec::new();
    }
    [(HKEY_CURRENT_USER, false), (HKEY_LOCAL_MACHINE, true)]
        .into_iter()
        .filter_map(|(root, everyone)| {
            let dir = reg_string_in(root, KEY, "InstallLocation")?;
            Some(Entry {
                everyone,
                dir: dir.into(),
                version: reg_string_in(root, KEY, "DisplayVersion").unwrap_or_default(),
            })
        })
        .collect()
}

/// This user's entry names `version` from now on. Everyone's is the administrator's to write.
pub fn set_installed_version(version: &str) {
    use windows_sys::Win32::System::Registry::{REG_SZ, RegSetKeyValueW};
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() };
    let (key, name, value) = (wide(KEY), wide("DisplayVersion"), wide(version));
    // SAFETY: NUL-terminated key, name and value; the size covers the value's bytes.
    let rc = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            REG_SZ,
            value.as_ptr() as *const c_void,
            (value.len() * 2) as u32,
        )
    };
    if rc != 0 {
        tracing::warn!("installed apps: the version couldn't be written (error {rc})");
    }
}

#[cfg(test)]
mod tests {
    /// The entry read is the one the setup writes.
    #[test]
    fn the_key_is_the_setups() {
        let iss = include_str!("../../../../tools/installer/mdm.iss");
        let id = super::KEY
            .rsplit('\\')
            .next()
            .and_then(|k| k.strip_suffix("_is1"))
            .unwrap();
        // Inno Setup writes a brace in a value twice.
        assert!(
            iss.contains(&format!("#define AppIdValue \"{{{id}\"")),
            "{id}"
        );
    }
}
