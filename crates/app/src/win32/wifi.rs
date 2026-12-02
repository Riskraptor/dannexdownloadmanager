//! This computer's Wi-Fi ("Why is it slow?", `crate::network::Wifi`): the signal's quality and
//! the link's rate on the air of the connected wireless adapter, from the WLAN service.

use super::*;

/// The connected Wi-Fi's signal (0 to 100) and receive rate (bytes/s); None without one (a
/// computer on a cable, the WLAN service not running). A few milliseconds: asked beside the
/// window (`crate::network::wifi`).
pub fn wifi() -> Option<crate::network::Wifi> {
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::NetworkManagement::WiFi::{
        WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO_LIST, WlanCloseHandle, WlanEnumInterfaces,
        WlanFreeMemory, WlanOpenHandle, WlanQueryInterface, wlan_interface_state_connected,
        wlan_intf_opcode_current_connection,
    };
    let mut version = 0u32;
    let mut handle: HANDLE = std::ptr::null_mut();
    // SAFETY: the outputs are locals; version 2 is the WLAN API of Vista and later.
    if unsafe { WlanOpenHandle(2, std::ptr::null(), &mut version, &mut handle) } != 0 {
        return None;
    }
    let mut found = None;
    let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
    // SAFETY: `handle` is open; the list the call allocates is read within its item count and
    // freed below with WlanFreeMemory, as is each query's answer.
    unsafe {
        if WlanEnumInterfaces(handle, std::ptr::null(), &mut list) == 0 && !list.is_null() {
            let n = (*list).dwNumberOfItems as usize;
            let first = (*list).InterfaceInfo.as_ptr();
            for i in 0..n {
                let info = &*first.add(i);
                // Connected, and the way out to the internet (a computer on a cable too keeps its
                // Wi-Fi's link, which then carries nothing).
                if info.isState != wlan_interface_state_connected
                    || !carries_the_internet(&info.InterfaceGuid)
                {
                    continue;
                }
                let mut size = 0u32;
                let mut data: *mut std::ffi::c_void = std::ptr::null_mut();
                let asked = WlanQueryInterface(
                    handle,
                    &info.InterfaceGuid,
                    wlan_intf_opcode_current_connection,
                    std::ptr::null(),
                    &mut size,
                    &mut data,
                    std::ptr::null_mut(),
                );
                if asked == 0
                    && !data.is_null()
                    && size as usize >= size_of::<WLAN_CONNECTION_ATTRIBUTES>()
                {
                    let a =
                        &(*(data as *const WLAN_CONNECTION_ATTRIBUTES)).wlanAssociationAttributes;
                    found = Some(crate::network::Wifi {
                        signal: a.wlanSignalQuality.min(100) as u8,
                        // Kbit/s on the air.
                        rate: (a.ulRxRate > 0).then(|| u64::from(a.ulRxRate) * 1000 / 8),
                    });
                }
                if !data.is_null() {
                    WlanFreeMemory(data);
                }
                if found.is_some() {
                    break;
                }
            }
        }
        if !list.is_null() {
            WlanFreeMemory(list as *const std::ffi::c_void);
        }
        WlanCloseHandle(handle, std::ptr::null());
    }
    found
}

/// Whether the adapter `guid` is the one the system routes the internet through (its best
/// interface to a public address; a routing-table look-up, nothing sent). True when the system
/// can't say.
fn carries_the_internet(guid: &windows_sys::core::GUID) -> bool {
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        ConvertInterfaceGuidToLuid, ConvertInterfaceLuidToIndex, GetBestInterface,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::NET_LUID_LH;
    // 1.1.1.1 in network byte order: any public address does.
    let public = u32::from_ne_bytes([1, 1, 1, 1]);
    // SAFETY: the outputs are locals of the types the calls write.
    unsafe {
        let mut luid: NET_LUID_LH = zeroed();
        let (mut index, mut best) = (0u32, 0u32);
        if ConvertInterfaceGuidToLuid(guid, &mut luid) != 0
            || ConvertInterfaceLuidToIndex(&luid, &mut index) != 0
            || GetBestInterface(public, &mut best) != 0
        {
            return true;
        }
        index == best
    }
}

#[cfg(test)]
mod tests {
    /// Asked of the system as it is: a computer on a cable has none, one on Wi-Fi a signal within
    /// 0 to 100 and a plausible rate. It never fails or hangs.
    #[test]
    fn the_wifi_reads_or_is_absent() {
        if let Some(w) = super::wifi() {
            assert!(w.signal <= 100, "{w:?}");
            if let Some(r) = w.rate {
                assert!((100_000..=10_000_000_000).contains(&r), "{w:?}");
            }
        }
    }
}
