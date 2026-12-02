//! Windows Defender Firewall's rules and switches, read from the registry (readable by every
//! user; nothing is changed): what `crate::firewall` decides from.

use super::*;

/// What the firewall keeps: its rules' lines, and for private and public networks whether it is
/// on and whether it blocks every incoming connection.
pub struct FirewallRead {
    pub rules: Vec<String>,
    pub private: (bool, bool),
    pub public: (bool, bool),
}

const POLICY: &str = r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy";
/// What Group Policy sets, which goes before the local switches.
const GROUP_POLICY: &str = r"SOFTWARE\Policies\Microsoft\WindowsFirewall";

fn hklm_dword(key: &str, name: &str) -> Option<u32> {
    use windows_sys::Win32::System::Registry::{
        HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW,
    };
    let key: Vec<u16> = key.encode_utf16().chain(Some(0)).collect();
    let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    let mut value: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: a registry read into a u32 of the size given.
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut value as *mut u32).cast(),
            &mut size,
        )
    };
    (rc == 0).then_some(value)
}

/// Every string value of HKLM\`key` (the rules: one value each).
fn hklm_strings(key: &str) -> Option<Vec<String>> {
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ, RegCloseKey, RegEnumValueW, RegOpenKeyExW,
    };
    let wkey: Vec<u16> = key.encode_utf16().chain(Some(0)).collect();
    let mut h: HKEY = std::ptr::null_mut();
    // SAFETY: opens a key for reading; closed below.
    if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, wkey.as_ptr(), 0, KEY_READ, &mut h) } != 0 {
        return None;
    }
    let mut out = Vec::new();
    let mut name = vec![0u16; 16_384];
    let mut data = vec![0u16; 8192];
    for index in 0..20_000u32 {
        let mut name_len = name.len() as u32;
        let mut data_len = (data.len() * 2) as u32;
        let mut kind = 0u32;
        // SAFETY: both buffers' sizes are passed (the name's in characters, the data's in
        // bytes); a value too long for them is skipped (ERROR_MORE_DATA).
        let rc = unsafe {
            RegEnumValueW(
                h,
                index,
                name.as_mut_ptr(),
                &mut name_len,
                std::ptr::null(),
                &mut kind,
                data.as_mut_ptr().cast(),
                &mut data_len,
            )
        };
        match rc {
            0 if kind == REG_SZ => {
                let len = (data_len as usize / 2).min(data.len());
                let s = String::from_utf16_lossy(&data[..len]);
                out.push(s.trim_end_matches('\0').to_owned());
            }
            // ERROR_MORE_DATA: a value longer than any rule; another type.
            0 | 234 => {}
            // ERROR_NO_MORE_ITEMS, or anything else: the end.
            _ => break,
        }
    }
    // SAFETY: the key opened above.
    unsafe { RegCloseKey(h) };
    Some(out)
}

/// The firewall's rules and switches (None when its rules can't be read).
pub fn firewall_rules() -> Option<FirewallRead> {
    let rules = hklm_strings(&format!(r"{POLICY}\FirewallRules"))?;
    let switches = |profile: &str| {
        let get = |name: &str| {
            hklm_dword(&format!(r"{GROUP_POLICY}\{profile}"), name)
                .or_else(|| hklm_dword(&format!(r"{POLICY}\{profile}"), name))
        };
        let on = get("EnableFirewall").is_none_or(|v| v != 0);
        let all_blocked = get("DoNotAllowExceptions").is_some_and(|v| v != 0);
        (on, all_blocked)
    };
    Some(FirewallRead {
        rules,
        private: switches("StandardProfile"),
        public: switches("PublicProfile"),
    })
}
