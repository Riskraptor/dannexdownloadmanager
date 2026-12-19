//! Several internet connections for a run without the app's window
//! (`dannexdownloadmanager-cli get --networks`, `crate::cliside`): the networks worked out once,
//! then followed while the download runs, so one that goes or comes back is noticed as in the
//! app.

use std::sync::{Arc, Weak};
use std::time::Duration;

use mdm_engine::networks::{Board, Choice};

use super::{Found, Plan, Reach, Several, off_text, once, plan};
use crate::settings::Settings;

/// How often the adapters are read.
const EVERY: Duration = Duration::from_secs(2);

/// The networks a download of the command line goes over. `want`: those named ("Wi-Fi", a
/// kind's name, an address; none named: those of Options); None: as Options say, the usual way
/// when they say nothing. What is wrong, in plain words, when it was asked for.
pub fn choice(s: &Settings, want: Option<&[String]>) -> Result<Option<Choice>, String> {
    let mut several = s.several.clone();
    if want.is_none() && !several.on {
        return Ok(None);
    }
    several.on = true;
    let found = once();
    let named = want.unwrap_or_default();
    let ids = match picks(&mut several, &found, &s.net_adapter, named) {
        Ok(ids) => ids,
        // Not asked for by this command: the usual way.
        Err(_) if want.is_none() => return Ok(None),
        Err(why) => return Err(why),
    };
    let board = Board::new();
    board.set(planned(&several, &found, &s.net_adapter).given(|_| 0));
    let (kept, adapter) = (Arc::downgrade(&board), s.net_adapter.clone());
    crate::launch::spawn("ddm-networks", move || follow(kept, several, adapter));
    Ok(Some(Choice::new(board, Some(ids))))
}

fn follow(board: Weak<Board>, several: Several, adapter: String) {
    let mut last = Found::default();
    loop {
        std::thread::sleep(EVERY);
        // The download is over.
        let Some(board) = board.upgrade() else { return };
        let found = once();
        if found != last {
            board.set(planned(&several, &found, &adapter).given(|_| 0));
            last = found;
        }
    }
}

fn planned(several: &Several, found: &Found, adapter: &str) -> Plan {
    let today = crate::clock::now().date_naive();
    plan(several, found, adapter, today, |_, _| 0)
}

/// The ids of the networks to use. One with a data limit only when it is named: what comes
/// here isn't counted against it (the app's file is the app's), so `several` drops the limit of
/// a named one.
fn picks(
    several: &mut Several,
    found: &Found,
    adapter: &str,
    named: &[String],
) -> Result<Vec<String>, String> {
    let now = planned(several, found, adapter);
    let mut ids: Vec<String> = Vec::new();
    for want in named.iter().map(|n| n.trim()).filter(|n| !n.is_empty()) {
        let same = |s: &str| s.eq_ignore_ascii_case(want);
        let is = |n: &&super::Net| {
            same(&n.name)
                || same(&n.system)
                || same(super::kind_name(n.kind))
                || n.address.is_some_and(|ip| same(&ip.to_string()))
        };
        // One connected before one away.
        let mut hits: Vec<&super::Net> = now.nets.iter().filter(is).collect();
        hits.sort_by_key(|n| n.reach != Reach::Ready);
        let Some(net) = hits.first() else {
            let all: Vec<&str> = now.nets.iter().map(|n| n.name.as_str()).collect();
            return Err(format!(
                "no internet connection called `{want}` here; there are: {}",
                all.join(", ")
            ));
        };
        if net.reach == Reach::NotHeld {
            return Err(format!(
                "this system can't send a download over {}",
                net.name
            ));
        }
        let own = several.of_mut(&net.id, net.kind, &net.system);
        (own.on, own.data_on) = (Some(true), false);
        if !ids.contains(&net.id) {
            ids.push(net.id.clone());
        }
    }
    let now = planned(several, found, adapter);
    if ids.is_empty() {
        let free = now.nets.iter().filter(|n| n.on && n.allowance.is_none());
        ids.extend(free.map(|n| n.id.clone()));
    }
    match &now.off {
        Some(off) => Err(off_text(off)),
        None if ids.is_empty() => Err(off_text(&super::Off::NoneOn)),
        None => Ok(ids),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::networks::Kind;

    fn found() -> Found {
        Found {
            read: true,
            all: super::super::test_list(
                "Wi-Fi=127.0.0.2,wifi,main;Ethernet 2=127.0.0.3,cable;Pixel=127.0.0.4,phone",
            ),
            ..Found::default()
        }
    }

    #[test]
    fn networks_by_name_kind_or_address() {
        let on = Several {
            on: true,
            ..Several::default()
        };
        let pick = |s: &Several, named: &[&str]| {
            let named: Vec<String> = named.iter().map(|n| n.to_string()).collect();
            picks(&mut s.clone(), &found(), "", &named)
        };
        assert_eq!(pick(&on, &[]).unwrap(), ["test:wi-fi", "test:ethernet 2"]);
        assert_eq!(
            pick(&on, &["wi-fi", " phone ", "127.0.0.3"]).unwrap(),
            ["test:wi-fi", "test:pixel", "test:ethernet 2"]
        );
        let why = pick(&on, &["satellite"]).unwrap_err();
        assert!(
            why.contains("satellite") && why.contains("Ethernet 2"),
            "{why}"
        );
        // One with a data limit: only by name.
        let mut limited = on.clone();
        limited.of_mut("test:wi-fi", Kind::Wifi, "Wi-Fi").data_on = true;
        assert_eq!(pick(&limited, &[]).unwrap(), ["test:ethernet 2"]);
        assert_eq!(pick(&limited, &["Wi-Fi"]).unwrap(), ["test:wi-fi"]);
    }

    #[test]
    fn nothing_goes_around_a_chosen_adapter() {
        let mut on = Several {
            on: true,
            ..Several::default()
        };
        let why = picks(&mut on, &found(), "ProtonVPN", &["Wi-Fi".into()]).unwrap_err();
        assert!(why.contains("ProtonVPN"), "{why}");
    }
}
