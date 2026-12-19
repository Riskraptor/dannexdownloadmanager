//! The networks as DDM uses and shows them, worked out from adapters, settings, a date and the
//! bytes used that the tests decide.

use chrono::NaiveDate;

use super::watch::parse_tests;
use super::*;

fn day(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

fn found(text: &str) -> Found {
    Found {
        read: true,
        all: parse_tests(text),
        ..Found::default()
    }
}

fn on() -> Several {
    Several {
        on: true,
        ..Several::default()
    }
}

/// The plan on 19 December 2026, nothing used.
fn planned(s: &Several, f: &Found) -> Plan {
    plan(s, f, "", day(2026, 12, 19), |_, _| 0)
}

const HOME: &str = "Wi-Fi=127.0.0.2,wifi,main;Ethernet=127.0.0.3,cable;Pixel=127.0.0.4,phone";

#[test]
fn off_until_switched_on() {
    let p = planned(&Several::default(), &found(HOME));
    assert_eq!(p.off, Some(Off::Switch));
    assert_eq!(p.working(), 0);
    assert_eq!(p.metered(), None);
    assert_eq!(p.nets.len(), 3, "the list shows them all the same");
}

#[test]
fn the_houses_networks_by_themselves_a_phone_only_when_ticked() {
    let mut s = on();
    let f = found(HOME);
    let p = planned(&s, &f);
    assert!(p.active());
    assert_eq!(p.picked(), ["test:wi-fi", "test:ethernet"]);
    let phone = p.get("test:pixel").unwrap();
    assert!(phone.metered && !phone.on, "its data costs");
    s.of_mut("test:pixel", Kind::Phone, "Pixel").on = Some(true);
    s.of_mut("test:ethernet", Kind::Cable, "Ethernet").on = Some(false);
    let p = planned(&s, &f);
    assert_eq!(p.picked(), ["test:wi-fi", "test:pixel"]);
    assert_eq!(p.working(), 2);
}

#[test]
fn a_vpn_or_a_chosen_adapter_wins() {
    let vpn = found("Tunnel=127.0.0.5,vpn,main;Wi-Fi=127.0.0.2,wifi;Ethernet=127.0.0.3,cable");
    let p = planned(&on(), &vpn);
    assert_eq!(p.off, Some(Off::Vpn("VPN (Tunnel)".into())));
    assert_eq!((p.active(), p.working()), (false, 0));
    let held = plan(
        &on(),
        &found(HOME),
        " ProtonVPN ",
        day(2026, 12, 19),
        |_, _| 0,
    );
    assert_eq!(held.off, Some(Off::Adapter("ProtonVPN".into())));
    // A VPN beside, that carries nothing, changes nothing and isn't used by itself.
    let beside = found("Wi-Fi=127.0.0.2,wifi,main;Ethernet=127.0.0.3,cable;Tunnel=127.0.0.5,vpn");
    let p = planned(&on(), &beside);
    assert!(p.active() && !p.get("test:tunnel").unwrap().on);
}

#[test]
fn none_ticked_is_off() {
    let mut s = on();
    s.of_mut("test:wi-fi", Kind::Wifi, "Wi-Fi").on = Some(false);
    let p = planned(&s, &found("Wi-Fi=127.0.0.2,wifi,main"));
    assert_eq!(p.off, Some(Off::NoneOn));
}

#[test]
fn a_data_limit_counts_its_own_period() {
    let mut s = on();
    let own = s.of_mut("test:pixel", Kind::Phone, "Pixel");
    (own.on, own.data_on, own.data_mb, own.day) = (Some(true), true, 100, 15);
    let f = found(HOME);
    let today = day(2026, 12, 19);
    let used = |mb: u64| {
        move |id: &str, from: NaiveDate| match id {
            "test:pixel" => {
                assert_eq!(from, day(2026, 12, 15), "from its billing day");
                mb << 20
            }
            _ => 0,
        }
    };
    let p = plan(&s, &f, "", today, used(40));
    let phone = p.get("test:pixel").unwrap();
    assert!(phone.works() && phone.again == day(2027, 1, 15));
    // 60 MB are left: the engine stops it there, counted from what it brought so far.
    let given = p.given(|_| 7 << 20);
    let until =
        |g: &[mdm_engine::networks::Given]| g.iter().find(|g| g.id == "test:pixel").unwrap().until;
    assert_eq!(until(&given), Some(67 << 20));
    let p = plan(&s, &f, "", today, used(100));
    assert!(p.get("test:pixel").unwrap().spent());
    assert_eq!(p.working(), 2);
    assert_eq!(until(&p.given(|_| 7 << 20)), Some(0), "spent now");
}

#[test]
fn used_by_day() {
    let mut used = Used::new();
    let days = used.entry("a".into()).or_default();
    for (d, b) in [("2026-11-30", 1), ("2026-12-01", 2), ("2026-12-19", 4)] {
        days.insert(d.into(), b);
    }
    assert_eq!(used_since(&used, "a", day(2026, 12, 1)), 6);
    assert_eq!(used_since(&used, "a", day(2026, 12, 20)), 0);
    assert_eq!(used_since(&used, "b", day(2026, 1, 1)), 0);
}

#[test]
fn metered_only_when_every_one_is_and_ddm_took_them() {
    let mut s = on();
    let f = found("Hotspot=127.0.0.2,wifi,main,metered;Pixel=127.0.0.4,phone");
    assert_eq!(planned(&s, &f).metered(), Some(true));
    let ours = s.of_mut("test:pixel", Kind::Phone, "Pixel");
    ours.on = Some(true);
    assert_eq!(planned(&s, &f).metered(), Some(false), "ticked on purpose");
    assert_eq!(planned(&on(), &found(HOME)).metered(), Some(false));
}

#[test]
fn a_network_away_keeps_its_place_and_its_settings() {
    let mut s = on();
    let own = s.of_mut("test:pixel", Kind::Phone, "Pixel");
    (own.on, own.limit_on, own.limit_kb) = (Some(true), true, 500);
    let mut f = found("Wi-Fi=127.0.0.2,wifi,main");
    f.away = vec![("test:ethernet".into(), Kind::Cable, "Ethernet".into())];
    let p = planned(&s, &f);
    // The phone (set by hand) and the cable (seen before) join as they come back.
    assert_eq!(p.picked(), ["test:wi-fi", "test:ethernet", "test:pixel"]);
    let phone = p.get("test:pixel").unwrap();
    assert_eq!((phone.reach, phone.limit), (Reach::Gone, Some(500 << 10)));
    assert_eq!(p.working(), 1);
    assert_eq!(p.hints, [Hint::OnlyOne("Wi-Fi".into())]);
}

#[test]
fn honest_warnings() {
    let same = found(
        "Wi-Fi=127.0.0.2,wifi,main,router 127.0.0.9;Ethernet=127.0.0.3,cable,router 127.0.0.9",
    );
    let p = planned(&on(), &same);
    // As they are called here: Linux' own names say little ("Cable (Ethernet)").
    let name = |p: &Plan, id: &str| p.get(id).unwrap().name.clone();
    let pair = Hint::SameRouter(name(&p, "test:wi-fi"), name(&p, "test:ethernet"));
    assert_eq!(p.hints, [pair]);
    let mut f = found(HOME);
    f.not_held = vec!["test:ethernet".into()];
    f.policy = true;
    let p = planned(&on(), &f);
    let held = Hint::NotHeld(name(&p, "test:ethernet"));
    assert!(p.hints.contains(&held));
    assert!(p.hints.contains(&Hint::Policy));
    assert!(!p.get("test:ethernet").unwrap().on, "never used");
}

#[test]
fn each_has_its_own_colour() {
    let mut s = on();
    let f = found("Wi-Fi=127.0.0.2,wifi,main;Wi-Fi 2=127.0.0.3,wifi;Pixel=127.0.0.4,phone");
    s.of_mut("test:pixel", Kind::Phone, "Pixel").colour = Some(0);
    let p = planned(&s, &f);
    let mut all: Vec<u8> = p.nets.iter().map(|n| n.colour).collect();
    assert_eq!(p.get("test:pixel").unwrap().colour, 0, "the one picked");
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), 3);
}

#[test]
fn settings_are_kept_small_and_load_from_nothing() {
    let mut s = on();
    s.of_mut("a", Kind::Wifi, "Wi-Fi");
    assert!(s.own[0].plain(), "nothing chosen");
    s.of_mut("a", Kind::Wifi, "Wi-Fi").colour = Some(3);
    assert!(!s.own[0].plain());
    let text = serde_json::to_string(&s).unwrap();
    assert!(text.contains("\"nets_on\":true") && text.contains("\"nets_own\""));
    assert_eq!(serde_json::from_str::<Several>(&text).unwrap(), s);
    assert_eq!(
        serde_json::from_str::<Several>("{}").unwrap(),
        Several::default()
    );
}

#[test]
fn periods() {
    let d = day(2026, 12, 19); // a Saturday
    assert_eq!(Every::Day.start(d, 1), d);
    assert_eq!(Every::Week.start(d, 1), day(2026, 12, 14));
    assert_eq!(Every::Week.next(d, 1), day(2026, 12, 21));
    assert_eq!(Every::Month.start(d, 20), day(2026, 11, 20));
    assert_eq!(Every::Month.next(d, 20), day(2026, 12, 20));
}

#[test]
fn what_windows_calls_them() {
    let kind = |if_type, what, hardware| {
        kind_of(&Look {
            if_type,
            what,
            hardware,
        })
    };
    assert_eq!(kind(71, "Intel(R) Wi-Fi 6 AX201 160MHz", true), Kind::Wifi);
    assert_eq!(
        kind(6, "Realtek PCIe GbE Family Controller", true),
        Kind::Cable
    );
    let phone = "Remote NDIS based Internet Sharing Device #3";
    assert_eq!(kind(6, phone, true), Kind::Phone);
    assert_eq!(kind(6, "Apple Mobile Device Ethernet", true), Kind::Phone);
    assert_eq!(
        kind(243, "Generic Mobile Broadband Adapter", true),
        Kind::Mobile
    );
    assert_eq!(kind(53, "WireGuard Tunnel", false), Kind::Vpn);
    assert_eq!(kind(6, "TAP-Windows Adapter V9", false), Kind::Vpn);
    assert_eq!(
        kind(6, "Hyper-V Virtual Ethernet Adapter", false),
        Kind::Virtual
    );
    assert_eq!(
        adapter::phone_id(phone),
        adapter::phone_id("Remote NDIS based Internet Sharing Device"),
        "plugged in again: the same phone"
    );
}

#[test]
fn an_adapter_that_leads_nowhere_isnt_bound() {
    let mut a = Adapter {
        id: "x".into(),
        system: "Ethernet".into(),
        index: 7,
        v4: vec![("169.254.10.1".parse().unwrap(), 16)],
        ..Adapter::default()
    };
    assert_eq!(a.binding(), None, "no address from a router");
    a.v4 = vec![("192.168.1.20".parse().unwrap(), 24)];
    assert_eq!(a.binding(), None, "no way out");
    a.gateways = vec!["192.168.1.1".parse().unwrap()];
    let b = a.binding().unwrap();
    assert_eq!((b.index, b.v6), (7, None));
    a.dns = vec![
        "192.168.1.1".parse().unwrap(),
        "fe80::1".parse().unwrap(),
        "0.0.0.0".parse().unwrap(),
    ];
    assert_eq!(a.dns_servers(), ["192.168.1.1:53".parse().unwrap()]);
}
