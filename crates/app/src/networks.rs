//! Several internet connections at once (GitHub #12, beyond IDM): Wi-Fi, a cable and a phone
//! bring one download together. Off until switched on (Options → Connection → Internet
//! connections).
//!
//! - `win32::adapters`, `unix::adapters`: the computer's adapters; `watch` reads them, at once
//!   when the system says one changed, and [`found`] gives what it saw last.
//! - `saved`: what the person set for each network (used or not, speed limit, data allowance,
//!   colour, name), by an id that stays the same when it comes back.
//! - `plan`: from both, the networks as DDM uses and shows them, what stands in the way
//!   ([`Off`]) and what is worth knowing ([`Hint`]).
//! - `shown`: a download's networks, as its progress window shows them.
//! - `words`: their texts. `alone`: the command line's downloads.
//!
//! The app's side (`app/networks.rs`) puts the plan on the engine's board
//! (`mdm_engine::networks`), which the downloads running follow, and counts each network's data.
//! Only downloads use it: everything else DDM asks of the internet stays on the computer's main
//! connection.

mod adapter;
mod alone;
mod plan;
mod saved;
mod shown;
#[cfg(test)]
mod tests;
mod watch;
mod words;

pub use self::adapter::{Adapter, Kind};
#[cfg(any(windows, test))]
pub use self::adapter::{Look, kind_of};
pub use self::alone::choice as choice_alone;
pub use self::plan::{COLOURS, Hint, Net, Off, Plan, Reach, plan};
pub use self::saved::{Every, Several};
pub use self::shown::{Share, Shown};
#[cfg(test)]
pub use self::watch::parse_tests as test_list;
pub use self::watch::{Found, found, once, wakes};
pub use self::words::{
    colour, every_text, hint_text, kind_name, off_text, over_text, reach_text, state_text,
};

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};

/// Whether `ip` is another computer that can be asked something: not this one, not nowhere, and
/// not one of the made-up site-local servers (fec0:0:0:ffff::1…) the system lists for an adapter
/// without IPv6 DNS.
pub fn asked(ip: IpAddr) -> bool {
    !ip.is_loopback()
        && !ip.is_unspecified()
        && !matches!(ip, IpAddr::V6(v6) if v6.segments()[0] & 0xffc0 == 0xfec0)
}

/// The bytes each network brought, by its id and by day (`network.json` keeps them).
pub type Used = BTreeMap<String, BTreeMap<String, u64>>;

/// What network `id` brought since the day `from`, that day too.
pub fn used_since(used: &Used, id: &str, from: chrono::NaiveDate) -> u64 {
    let from = crate::network::day_key(from);
    let days = used.get(id);
    days.map_or(0, |d| d.range(from..).map(|(_, b)| *b).sum())
}

static USED: Mutex<Option<Arc<Used>>> = Mutex::new(None);
static NOW: Mutex<Option<Arc<Plan>>> = Mutex::new(None);

/// The bytes each network brought, as the app last counted them.
pub fn used() -> Arc<Used> {
    USED.lock().unwrap().clone().unwrap_or_default()
}

/// The networks as the app last worked them out, for the windows that show them.
pub fn now() -> Arc<Plan> {
    NOW.lock().unwrap().clone().unwrap_or_default()
}

pub(crate) fn publish(p: Arc<Plan>, used: Option<Arc<Used>>) {
    *NOW.lock().unwrap() = Some(p);
    if let Some(used) = used {
        *USED.lock().unwrap() = Some(used);
    }
}
