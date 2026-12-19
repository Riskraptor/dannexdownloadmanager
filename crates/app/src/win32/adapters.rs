//! The computer's network adapters as several internet connections at once need them
//! (`crate::networks`): what each one is (Wi-Fi, a cable, a phone), its addresses, gateways and
//! DNS servers (GetAdaptersAddresses), whether its data is metered and it reaches the internet
//! (the Network List Manager), word of every change (NotifyIpInterfaceChange), and a socket held
//! to one of them by its index (`IP_UNICAST_IF`). Read only: nothing here changes an adapter or a
//! Windows setting.

use super::*;

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use windows_sys::Win32::NetworkManagement::IpHelper::IP_ADAPTER_ADDRESSES_LH;
use windows_sys::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN, SOCKADDR_IN6, SOCKET_ADDRESS,
};
use windows_sys::core::GUID;

use crate::networks::{Adapter, Look};

/// The IP address in a sockaddr the system filled.
///
/// # Safety
/// `a` points to a sockaddr of the length it says, or is null.
unsafe fn ip_of(a: &SOCKET_ADDRESS) -> Option<IpAddr> {
    if a.lpSockaddr.is_null() {
        return None;
    }
    // SAFETY: read by its family, within the length given (the caller's promise).
    unsafe {
        match (*a.lpSockaddr).sa_family {
            AF_INET if a.iSockaddrLength as usize >= size_of::<SOCKADDR_IN>() => {
                let v4 = &*(a.lpSockaddr as *const SOCKADDR_IN);
                let ip = v4.sin_addr.S_un.S_addr.to_ne_bytes();
                Some(IpAddr::V4(Ipv4Addr::from(ip)))
            }
            AF_INET6 if a.iSockaddrLength as usize >= size_of::<SOCKADDR_IN6>() => {
                let v6 = &*(a.lpSockaddr as *const SOCKADDR_IN6);
                Some(IpAddr::V6(Ipv6Addr::from(v6.sin6_addr.u.Byte)))
            }
            _ => None,
        }
    }
}

/// Each adapter that is up (this computer's own loopback left out), in the system's order.
fn each_up(mut take: impl FnMut(&IP_ADAPTER_ADDRESSES_LH)) {
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_MULTICAST,
        GetAdaptersAddresses, IF_TYPE_SOFTWARE_LOOPBACK,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    const ERROR_BUFFER_OVERFLOW: u32 = 111;
    let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST;
    let mut size = 16 * 1024u32;
    let mut buf: Vec<u64> = Vec::new();
    let mut read = false;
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
            0 => {
                read = true;
                break;
            }
            // `size` says how much.
            ERROR_BUFFER_OVERFLOW => continue,
            _ => return,
        }
    }
    if !read {
        return;
    }
    let mut a = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
    while !a.is_null() {
        // SAFETY: the list the call wrote into `buf`, walked by its own `Next` pointers while
        // `buf` lives.
        let ad = unsafe { &*a };
        if ad.OperStatus == IfOperStatusUp && ad.IfType != IF_TYPE_SOFTWARE_LOOPBACK {
            take(ad);
        }
        a = ad.Next;
    }
}

/// An adapter's gateways and DNS servers, in the system's order.
fn gateways_and_dns(ad: &IP_ADAPTER_ADDRESSES_LH) -> (Vec<IpAddr>, Vec<IpAddr>) {
    let (mut gateways, mut dns) = (Vec::new(), Vec::new());
    // SAFETY: the adapter's own lists, in the same buffer (`each_up`).
    unsafe {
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
    (gateways, dns)
}

/// The gateways, then the DNS servers, of the adapters that are up (loopback left out), in the
/// system's order, each once: what the latency probe may ask when no download server is known.
pub fn probe_targets() -> Vec<IpAddr> {
    let (mut gateways, mut dns) = (Vec::new(), Vec::new());
    each_up(|ad| {
        let (g, d) = gateways_and_dns(ad);
        gateways.extend(g);
        dns.extend(d);
    });
    let mut out: Vec<IpAddr> = Vec::new();
    for ip in gateways.into_iter().chain(dns) {
        if crate::networks::asked(ip) && !out.contains(&ip) {
            out.push(ip);
        }
    }
    out
}

/// The text at `p`, up to its zero.
///
/// # Safety
/// `p` is null or points to a zero-ended wide string.
unsafe fn wide(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: read up to the zero that ends it (the caller's promise).
    unsafe {
        let n = (0..).take_while(|i| *p.add(*i) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    }
}

/// The adapters that are up, for `crate::networks`. A few milliseconds.
pub fn network_adapters() -> Vec<Adapter> {
    let costs = connections();
    let main = best_interface();
    let mut out = Vec::new();
    each_up(|ad| {
        // SAFETY: the adapter's own strings and lists, in the same buffer (`each_up`).
        let (guid, system, what) = unsafe {
            let guid = std::ffi::CStr::from_ptr(ad.AdapterName as *const std::ffi::c_char);
            let guid = guid.to_string_lossy().to_ascii_lowercase();
            (guid, wide(ad.FriendlyName), wide(ad.Description))
        };
        let (mut v4, mut v6) = (Vec::new(), Vec::new());
        let mut a = ad.FirstUnicastAddress;
        while !a.is_null() {
            // SAFETY: as above.
            let one = unsafe { &*a };
            // Not one still being checked for a double, or past its lease.
            let usable =
                one.DadState == windows_sys::Win32::Networking::WinSock::IpDadStatePreferred;
            // SAFETY: as above.
            match unsafe { ip_of(&one.Address) }.filter(|_| usable) {
                Some(IpAddr::V4(ip)) => v4.push((ip, one.OnLinkPrefixLength)),
                Some(IpAddr::V6(ip)) => v6.push(ip),
                None => {}
            }
            a = one.Next;
        }
        // SAFETY: a plain number in a union the system filled.
        let index = match unsafe { ad.Anonymous1.Anonymous.IfIndex } {
            0 => ad.Ipv6IfIndex,
            n => n,
        };
        let (gateways, dns) = gateways_and_dns(ad);
        let said = costs.get(&guid).copied().unwrap_or_default();
        out.push(Adapter {
            kind: crate::networks::kind_of(&Look {
                if_type: ad.IfType,
                what: &what,
                hardware: is_hardware(index),
            }),
            id: guid,
            device: system.clone(),
            system,
            what,
            index,
            v4,
            v6,
            gateways,
            dns,
            metered: said.metered,
            internet: said.internet,
            main: main == Some(index),
            loopback: false,
        });
    });
    out
}

/// The interface the system sends to the internet through (a look at the routing table, nothing
/// sent).
fn best_interface() -> Option<u32> {
    use windows_sys::Win32::NetworkManagement::IpHelper::GetBestInterface;
    // 1.1.1.1: any public address does.
    let public = u32::from_ne_bytes([1, 1, 1, 1]);
    let mut best = 0u32;
    // SAFETY: the output is a local.
    (unsafe { GetBestInterface(public, &mut best) } == 0).then_some(best)
}

/// Whether interface `index` is a device rather than a program's (a VPN's, a virtual switch's).
fn is_hardware(index: u32) -> bool {
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetIfEntry2, MIB_IF_ROW2};
    let mut row = MIB_IF_ROW2 {
        InterfaceIndex: index,
        ..Default::default()
    };
    // SAFETY: `row` is a local of the type the call fills, found by its index.
    let read = unsafe { GetIfEntry2(&mut row) } == 0;
    // The first bit: HardwareInterface.
    read && row.InterfaceAndOperStatusFlags._bitfield & 1 != 0
}

/// What the Network List Manager says of an adapter's connection.
#[derive(Clone, Copy, Default)]
struct Said {
    metered: Option<bool>,
    internet: Option<bool>,
}

/// A COM object held until dropped.
struct Com(*mut c_void);

impl Com {
    /// Slot `n` of its method table.
    ///
    /// # Safety
    /// The object has that many methods.
    unsafe fn slot(&self, n: usize) -> *const c_void {
        // SAFETY: a COM object starts with a pointer to its methods (the caller's promise on n).
        unsafe { *(*(self.0 as *const *const *const c_void)).add(n) }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: Release is the third method of every COM object.
        unsafe {
            let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                std::mem::transmute(self.slot(2));
            release(self.0);
        }
    }
}

/// The Network List Manager's connections: what each adapter's (by its id, lower case) costs and
/// whether it reaches the internet. Empty when the service doesn't answer.
fn connections() -> HashMap<String, Said> {
    use windows_sys::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    };
    // windows-sys has no COM interfaces: the methods' places are the documented order of
    // netlistmgr.h (IUnknown's three, IDispatch's four, then the interface's own).
    const CLSID_NETWORK_LIST_MANAGER: GUID =
        GUID::from_u128(0xdcb00c01_570f_4a9b_8d69_199fdba5723b);
    const IID_INETWORK_LIST_MANAGER: GUID = GUID::from_u128(0xdcb00000_570f_4a9b_8d69_199fdba5723b);
    const IID_INETWORK_CONNECTION_COST: GUID =
        GUID::from_u128(0xdcb0000a_570f_4a9b_8d69_199fdba5723b);
    const GET_NETWORK_CONNECTIONS: usize = 9;
    const NEXT: usize = 8;
    const IS_CONNECTED_TO_INTERNET: usize = 8;
    const GET_ADAPTER_ID: usize = 12;
    const GET_COST: usize = 3;
    const UNRESTRICTED: u32 = 0x1;
    const COUNTED: u32 = 0x2 | 0x4 | 0x4_0000; // fixed, variable, roaming
    type Get<T> = unsafe extern "system" fn(*mut c_void, *mut T) -> i32;
    type Query = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32;
    type Next = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void, *mut u32) -> i32;
    let mut out = HashMap::new();
    // SAFETY: COM on the watch's own thread (a second CoInitializeEx is harmless). Each out
    // pointer receives an object of the interface asked for, checked before use, called through
    // the places above and released by `Com`.
    unsafe {
        CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32);
        let mut p: *mut c_void = std::ptr::null_mut();
        let hr = CoCreateInstance(
            &CLSID_NETWORK_LIST_MANAGER,
            std::ptr::null_mut(),
            CLSCTX_ALL,
            &IID_INETWORK_LIST_MANAGER,
            &mut p,
        );
        if hr < 0 || p.is_null() {
            return out;
        }
        let manager = Com(p);
        let mut p: *mut c_void = std::ptr::null_mut();
        let list: Get<*mut c_void> = std::mem::transmute(manager.slot(GET_NETWORK_CONNECTIONS));
        if list(manager.0, &mut p) < 0 || p.is_null() {
            return out;
        }
        let all = Com(p);
        let next: Next = std::mem::transmute(all.slot(NEXT));
        // A computer has a handful; the bound is for a list that never ends.
        for _ in 0..64 {
            let (mut p, mut got): (*mut c_void, u32) = (std::ptr::null_mut(), 0);
            if next(all.0, 1, &mut p, &mut got) != 0 || got == 0 || p.is_null() {
                break;
            }
            let one = Com(p);
            let mut id: GUID = zeroed();
            let adapter: Get<GUID> = std::mem::transmute(one.slot(GET_ADAPTER_ID));
            if adapter(one.0, &mut id) < 0 {
                continue;
            }
            let mut said = Said::default();
            let mut yes = 0i16;
            let internet: Get<i16> = std::mem::transmute(one.slot(IS_CONNECTED_TO_INTERNET));
            if internet(one.0, &mut yes) >= 0 {
                said.internet = Some(yes != 0);
            }
            let query: Query = std::mem::transmute(one.slot(0));
            let mut p: *mut c_void = std::ptr::null_mut();
            if query(one.0, &IID_INETWORK_CONNECTION_COST, &mut p) >= 0 && !p.is_null() {
                let priced = Com(p);
                let mut cost = 0u32;
                let get: Get<u32> = std::mem::transmute(priced.slot(GET_COST));
                if get(priced.0, &mut cost) >= 0 && cost != 0 {
                    said.metered = Some(cost & COUNTED != 0 && cost & UNRESTRICTED == 0);
                }
            }
            out.insert(guid_text(&id), said);
        }
    }
    out
}

/// A GUID as the adapters' names write it, in lower case.
fn guid_text(g: &GUID) -> String {
    let d = g.data4;
    format!(
        "{{{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}}}",
        g.data1, g.data2, g.data3, d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]
    )
}

/// `f` is called (on a thread of the system's) whenever an adapter comes, goes or gets another
/// address, for as long as DDM runs. False: the system won't say; the adapters are read now and
/// then anyway.
pub fn on_network_change(f: fn()) -> bool {
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        MIB_IPINTERFACE_ROW, MIB_NOTIFICATION_TYPE, MIB_UNICASTIPADDRESS_ROW,
        NotifyIpInterfaceChange, NotifyUnicastIpAddressChange,
    };
    static TELL: OnceLock<fn()> = OnceLock::new();
    unsafe extern "system" fn interface(
        _: *const c_void,
        _: *const MIB_IPINTERFACE_ROW,
        _: MIB_NOTIFICATION_TYPE,
    ) {
        if let Some(f) = TELL.get() {
            f();
        }
    }
    unsafe extern "system" fn address(
        _: *const c_void,
        _: *const MIB_UNICASTIPADDRESS_ROW,
        _: MIB_NOTIFICATION_TYPE,
    ) {
        if let Some(f) = TELL.get() {
            f();
        }
    }
    if TELL.set(f).is_err() {
        return true;
    }
    let mut handle: HANDLE = std::ptr::null_mut();
    // SAFETY: the callbacks are functions of this program, use none of their arguments, and are
    // never taken back (they last as long as the program).
    unsafe {
        let a = NotifyIpInterfaceChange(
            AF_UNSPEC,
            Some(interface),
            std::ptr::null(),
            false,
            &mut handle,
        );
        let b = NotifyUnicastIpAddressChange(
            AF_UNSPEC,
            Some(address),
            std::ptr::null(),
            false,
            &mut handle,
        );
        a == 0 && b == 0
    }
}

/// Holds `socket`, not yet connected, to the interface `index` whatever the routing table says:
/// the engine's `mdm_engine::net::set_interface_pin`.
pub fn hold_to_interface(
    socket: std::os::windows::io::RawSocket,
    v6: bool,
    index: u32,
) -> std::io::Result<()> {
    use windows_sys::Win32::Networking::WinSock::{
        IP_UNICAST_IF, IPPROTO_IP, IPPROTO_IPV6, IPV6_UNICAST_IF, SOCKET, setsockopt,
    };
    let (level, option, value) = unicast_if(v6, index);
    debug_assert!(matches!(
        (level, option),
        (IPPROTO_IP, IP_UNICAST_IF) | (IPPROTO_IPV6, IPV6_UNICAST_IF)
    ));
    // SAFETY: the socket is open for the whole call (the engine's), the value is a local of the
    // four bytes both options take.
    let r = unsafe {
        setsockopt(
            socket as SOCKET,
            level,
            option,
            value.as_ptr(),
            value.len() as i32,
        )
    };
    match r {
        0 => Ok(()),
        _ => Err(std::io::Error::last_os_error()),
    }
}

/// The option that holds a socket to interface `index`, and its value's bytes: IPv4's is in
/// network byte order, IPv6's in this computer's (as Microsoft documents them).
fn unicast_if(v6: bool, index: u32) -> (i32, i32, [u8; 4]) {
    use windows_sys::Win32::Networking::WinSock::{
        IP_UNICAST_IF, IPPROTO_IP, IPPROTO_IPV6, IPV6_UNICAST_IF,
    };
    match v6 {
        false => (IPPROTO_IP, IP_UNICAST_IF, index.to_be_bytes()),
        true => (IPPROTO_IPV6, IPV6_UNICAST_IF, index.to_ne_bytes()),
    }
}

/// Windows' policy "Minimize the number of simultaneous connections to the Internet or a Windows
/// Domain" as an administrator set it (None: not set). 3: Wi-Fi goes off while a cable is in;
/// 1 and 2: Wi-Fi isn't joined by itself beside one. Read only.
pub fn simultaneous_policy() -> Option<u32> {
    use windows_sys::Win32::System::Registry::{
        HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW,
    };
    let to_wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let key = to_wide(r"SOFTWARE\Policies\Microsoft\Windows\WcmSvc\GroupPolicy");
    let name = to_wide("fMinimizeConnections");
    let (mut value, mut size) = (0u32, 4u32);
    // SAFETY: zero-ended names; the value goes into a local of the size said.
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut value).cast(),
            &mut size,
        )
    };
    (r == 0).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The byte orders the two options want (a mix-up holds a socket to another adapter).
    #[test]
    fn the_index_goes_in_each_options_own_byte_order() {
        assert_eq!(unicast_if(false, 0x12).2, [0, 0, 0, 0x12]);
        assert_eq!(unicast_if(true, 0x12).2, 0x12u32.to_ne_bytes());
    }

    /// Asked of the system as it is (read only): every adapter named, with an index; the one that
    /// carries the internet, if there is one, holds a socket to itself.
    #[test]
    fn the_adapters_read_and_hold_a_socket() {
        mdm_engine::net::set_interface_pin(hold_to_interface);
        let all = network_adapters();
        for a in &all {
            assert!(
                !a.id.is_empty() && !a.system.is_empty() && a.index > 0,
                "{a:?}"
            );
        }
        assert!(all.iter().filter(|a| a.main).count() <= 1);
        if let Some(main) = all.iter().find(|a| a.main && !a.v4.is_empty()) {
            let b = main.binding().expect("it has an address");
            assert!(mdm_engine::net::holds(&b), "{main:?}");
        }
    }
}
