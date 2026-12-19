//! What the computer's connection costs (INetworkCostManager: Settings → Network → "Metered
//! connection", a phone's hotspot, mobile data). Each adapter's own: `adapters`.

use super::*;

// windows-sys has no COM interface tables: INetworkCostManager's, in its vtable order (IUnknown's
// three, then GetCost, GetDataPlanStatus, SetDestinationAddresses).
#[repr(C)]
struct CostManagerVtbl {
    _query_interface: usize,
    _add_ref: usize,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_cost: unsafe extern "system" fn(*mut c_void, *mut u32, *const c_void) -> i32,
    _get_data_plan_status: usize,
    _set_destination_addresses: usize,
}

/// The machine's connection cost now (its connections to the internet as a whole), None when
/// Windows can't say.
pub fn connection_cost() -> Option<crate::network::Cost> {
    use windows_sys::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows_sys::core::GUID;
    const CLSID_NETWORK_LIST_MANAGER: GUID =
        GUID::from_u128(0xdcb00c01_570f_4a9b_8d69_199fdba5723b);
    const IID_INETWORK_COST_MANAGER: GUID = GUID::from_u128(0xdcb00008_570f_4a9b_8d69_199fdba5723b);
    const UNRESTRICTED: u32 = 0x1;
    const FIXED: u32 = 0x2;
    const VARIABLE: u32 = 0x4;
    const OVER_DATA_LIMIT: u32 = 0x1_0000;
    const ROAMING: u32 = 0x4_0000;
    const APPROACHING_DATA_LIMIT: u32 = 0x8_0000;
    let mut obj: *mut c_void = std::ptr::null_mut();
    let mut cost = 0u32;
    // SAFETY: COM on the watch's own thread (a second CoInitializeEx is harmless); the out
    // pointer receives an INetworkCostManager on success, checked before use, called through
    // the vtable above and released after.
    let hr = unsafe {
        CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32);
        let hr = CoCreateInstance(
            &CLSID_NETWORK_LIST_MANAGER,
            std::ptr::null_mut(),
            CLSCTX_ALL,
            &IID_INETWORK_COST_MANAGER,
            &mut obj,
        );
        if hr < 0 || obj.is_null() {
            return None;
        }
        let vtbl = obj as *mut *const CostManagerVtbl;
        let hr = ((**vtbl).get_cost)(obj, &mut cost, std::ptr::null());
        ((**vtbl).release)(obj);
        hr
    };
    if hr < 0 || cost == 0 {
        return None;
    }
    Some(crate::network::Cost {
        metered: cost & (FIXED | VARIABLE | ROAMING) != 0 && cost & UNRESTRICTED == 0,
        roaming: cost & ROAMING != 0,
        near_limit: cost & APPROACHING_DATA_LIMIT != 0,
        over_limit: cost & OVER_DATA_LIMIT != 0,
    })
}
