//! This computer's Wi-Fi ("Why is it slow?", `crate::network::Wifi`).
//!
//! Linux: the kernel's wireless table (`/proc/net/wireless`): the link's quality for each
//! wireless adapter, out of 70 as the drivers count it. The rate on the air isn't there (only
//! nl80211 or the `iw` tool say it): left unknown, the signal alone is weighed. macOS: CoreWLAN
//! (Objective-C) would say, and its command-line tool (`airport`) is gone from macOS 14.4: none,
//! the line's own measure stands ("Your connection is full").

/// The connected Wi-Fi's signal (0 to 100); its rate unknown. None without one.
#[cfg(target_os = "linux")]
pub fn wifi() -> Option<crate::network::Wifi> {
    let text = std::fs::read_to_string("/proc/net/wireless").ok()?;
    parse_wireless(&text)
}

#[cfg(not(target_os = "linux"))]
pub fn wifi() -> Option<crate::network::Wifi> {
    None
}

/// The best link quality in `/proc/net/wireless`'s table, as a share of the drivers' 70.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_wireless(text: &str) -> Option<crate::network::Wifi> {
    text.lines()
        .skip(2)
        .filter_map(|line| {
            let (_, rest) = line.split_once(':')?;
            let link = rest.split_whitespace().nth(1)?;
            let q: f64 = link.trim_end_matches('.').parse().ok()?;
            (q > 0.0).then(|| (q * 100.0 / 70.0).round().clamp(0.0, 100.0) as u8)
        })
        .max()
        .map(|signal| crate::network::Wifi { signal, rate: None })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kernels_table_is_read() {
        let table = "Inter-| sta-|   Quality        |   Discarded packets               | Missed | WE\n face | tus | link level noise |  nwid  crypt   frag  retry   misc | beacon | 22\nwlp2s0: 0000   58.  -52.  -256        0      0      0      0     27        0\n";
        assert_eq!(
            parse_wireless(table),
            Some(crate::network::Wifi {
                signal: 83,
                rate: None
            })
        );
        let header_only = table.lines().take(2).collect::<Vec<_>>().join("\n");
        assert_eq!(parse_wireless(&header_only), None);
        assert_eq!(parse_wireless("garbage"), None);
    }
}
