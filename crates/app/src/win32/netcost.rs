//! What the connection costs (INetworkCostManager: Settings → Network → "Metered connection",
//! a phone's hotspot, mobile data), and the gateways and DNS servers the latency probe may ask
//! when no download server is known (GetAdaptersAddresses).

use super::*;

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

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

/// The gateways, then the DNS servers, of the adapters that are up (loopback left out), in the
/// system's order, each once.
pub fn probe_targets() -> Vec<IpAddr> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_MULTICAST,
        GetAdaptersAddresses, IF_TYPE_SOFTWARE_LOOPBACK, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows_sys::Win32::Networking::WinSock::{
        AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN, SOCKADDR_IN6, SOCKET_ADDRESS,
    };
    // SAFETY: reads a sockaddr the system filled, of the length it says, by its family.
    let ip_of = |a: &SOCKET_ADDRESS| -> Option<IpAddr> {
        if a.lpSockaddr.is_null() {
            return None;
        }
        unsafe {
            match (*a.lpSockaddr).sa_family {
                AF_INET if a.iSockaddrLength as usize >= size_of::<SOCKADDR_IN>() => {
                    let v4 = &*(a.lpSockaddr as *const SOCKADDR_IN);
                    Some(IpAddr::V4(Ipv4Addr::from(
                        v4.sin_addr.S_un.S_addr.to_ne_bytes(),
                    )))
                }
                AF_INET6 if a.iSockaddrLength as usize >= size_of::<SOCKADDR_IN6>() => {
                    let v6 = &*(a.lpSockaddr as *const SOCKADDR_IN6);
                    Some(IpAddr::V6(Ipv6Addr::from(v6.sin6_addr.u.Byte)))
                }
                _ => None,
            }
        }
    };
    let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST;
    let mut size = 16 * 1024u32;
    let mut buf: Vec<u64> = Vec::new();
    for _ in 0..3 {
        buf = vec![0u64; (size as usize).div_ceil(8)];
        // SAFETY: the buffer is `size` bytes, 8-aligned; the call says when it needs more.
        let r = unsafe {
            GetAdaptersAddresses(
                AF_UNSPEC as u32,
                flags,
                std::ptr::null(),
                buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH,
                &mut size,
            )
        };
        match r {
            0 => break,
            // ERROR_BUFFER_OVERFLOW: `size` says how much.
            111 => continue,
            _ => return Vec::new(),
        }
    }
    let mut gateways = Vec::new();
    let mut dns = Vec::new();
    // SAFETY: the list the call wrote into `buf`, walked by its own `Next` pointers while `buf`
    // lives.
    unsafe {
        let mut a = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        while !a.is_null() {
            let ad = &*a;
            if ad.OperStatus == IfOperStatusUp && ad.IfType != IF_TYPE_SOFTWARE_LOOPBACK {
                let mut g = ad.FirstGatewayAddress;
                while !g.is_null() {
                    gateways.extend(ip_of(&(*g).Address));
                    g = (*g).Next;
                }
                let mut d = ad.FirstDnsServerAddress;
                while !d.is_null() {
                    dns.extend(ip_of(&(*d).Address));
                    d = (*d).Next;
                }
            }
            a = ad.Next;
        }
    }
    let mut out: Vec<IpAddr> = Vec::new();
    for ip in gateways.into_iter().chain(dns) {
        let usable = !ip.is_loopback() && !ip.is_unspecified() && !is_site_local_v6(ip);
        if usable && !out.contains(&ip) {
            out.push(ip);
        }
    }
    out
}

/// fec0::/10, the DNS servers Windows lists when none is set over IPv6 (never answer).
fn is_site_local_v6(ip: IpAddr) -> bool {
    matches!(ip, IpAddr::V6(v6) if (v6.segments()[0] & 0xffc0) == 0xfec0)
}
