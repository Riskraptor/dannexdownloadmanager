//! Whether the system's firewall lets the other computers at home reach DDM (its remote control
//! and LAN Boost listen on the local network), per kind of network, so Options can say what keeps
//! a phone or another DDM out, and the fix.
//!
//! Windows Defender Firewall: its rules for DDM's own program (`win32::firewall_rules` reads them),
//! each a line such as `v2.30|Action=Allow|Active=TRUE|Dir=In|Protocol=6|Profile=Private|App=C:\…`.
//! A block rule wins over an allow; without either, other computers are kept out (Windows asks the
//! first time DDM listens, and Cancel there writes block rules). A firewall turned off for a kind
//! of network keeps no one out; "Block all incoming connections" keeps everyone out, allowed or
//! not. Pure (tested on every system); Linux and macOS read nothing (`unix`: their firewalls are
//! off by default, and their rules can't be read without the administrator).

// The rules are read on Windows only (`now`); elsewhere the parser runs in its tests alone.
#![cfg_attr(not(windows), allow(dead_code))]

use std::path::Path;

/// A kind of network, as Windows sorts them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    Domain,
    /// A home or work network set as private.
    Private,
    /// Any other: a café's, a network Windows was never told about, a cable straight between
    /// two computers (no router names it).
    Public,
}

/// Whether other computers reach DDM on a kind of network.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inbound {
    Allowed,
    /// A rule blocks DDM.
    Blocked,
    /// No rule lets DDM in.
    NoRule,
    /// The firewall is off there.
    Off,
    /// "Block all incoming connections, including those in the list of allowed apps".
    AllBlocked,
}

/// One of the firewall's rules, as far as it matters here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub allow: bool,
    pub active: bool,
    pub inbound: bool,
    /// Empty: every kind of network.
    pub profiles: Vec<Profile>,
    /// Its program's path as written (environment variables not expanded).
    pub app: String,
    /// IP protocol number (6 TCP, 17 UDP); None: any.
    pub protocol: Option<u32>,
}

/// A rule read from its registry line; None for one that isn't a program's rule.
pub fn parse_rule(line: &str) -> Option<Rule> {
    let mut rule = Rule {
        allow: false,
        active: false,
        inbound: false,
        profiles: Vec::new(),
        app: String::new(),
        protocol: None,
    };
    for field in line.split('|') {
        let Some((k, v)) = field.split_once('=') else {
            continue;
        };
        match k.to_ascii_lowercase().as_str() {
            "action" => rule.allow = v.eq_ignore_ascii_case("allow"),
            "active" => rule.active = v.eq_ignore_ascii_case("true"),
            "dir" => rule.inbound = v.eq_ignore_ascii_case("in"),
            "protocol" => rule.protocol = v.parse().ok(),
            "app" => rule.app = v.to_owned(),
            "profile" => rule.profiles.push(match v.to_ascii_lowercase().as_str() {
                "domain" => Profile::Domain,
                "private" => Profile::Private,
                "public" => Profile::Public,
                _ => continue,
            }),
            _ => {}
        }
    }
    (!rule.app.is_empty()).then_some(rule)
}

/// `%NAME%` in `path` replaced by the environment's value (as the firewall writes
/// `%ProgramFiles%`, `%LOCALAPPDATA%`).
fn expand(path: &str, env: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = path;
    while let Some(a) = rest.find('%') {
        out.push_str(&rest[..a]);
        let after = &rest[a + 1..];
        match after.find('%') {
            Some(b) => {
                match env(&after[..b]) {
                    Some(v) => out.push_str(&v),
                    None => {
                        out.push('%');
                        out.push_str(&after[..b]);
                        out.push('%');
                    }
                }
                rest = &after[b + 1..];
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Whether a rule's program is `exe` (paths compared as Windows does: any case, either slash).
pub fn same_program(app: &str, exe: &Path, env: &dyn Fn(&str) -> Option<String>) -> bool {
    let norm = |s: &str| s.replace('/', "\\").trim_end_matches('\\').to_lowercase();
    norm(&expand(app, env)) == norm(&exe.to_string_lossy())
}

/// Whether other computers reach `exe` over TCP (the listener) on networks of `profile`, by
/// `rules`, with the firewall `on` there and its exceptions allowed or not.
pub fn inbound(
    rules: &[Rule],
    exe: &Path,
    profile: Profile,
    on: bool,
    all_blocked: bool,
    env: &dyn Fn(&str) -> Option<String>,
) -> Inbound {
    if !on {
        return Inbound::Off;
    }
    if all_blocked {
        return Inbound::AllBlocked;
    }
    let applies = |r: &&Rule| {
        r.active
            && r.inbound
            && r.protocol.is_none_or(|p| p == 6)
            && (r.profiles.is_empty() || r.profiles.contains(&profile))
            && same_program(&r.app, exe, env)
    };
    let mine: Vec<&Rule> = rules.iter().filter(applies).collect();
    if mine.iter().any(|r| !r.allow) {
        Inbound::Blocked
    } else if mine.iter().any(|r| r.allow) {
        Inbound::Allowed
    } else {
        Inbound::NoRule
    }
}

/// Whether one of `rules` keeps `exe` from going out. None does by default: such a rule was
/// made by somebody, or by a program that shuts others out.
pub fn outbound_blocked(rules: &[Rule], exe: &Path, env: &dyn Fn(&str) -> Option<String>) -> bool {
    rules
        .iter()
        .any(|r| r.active && !r.inbound && !r.allow && same_program(&r.app, exe, env))
}

/// Whether the system's firewall has a rule that keeps this program from going out; false where
/// it can't be told ([`now`]).
pub fn stops_out() -> bool {
    #[cfg(windows)]
    {
        let read = (std::env::current_exe().ok()).zip(crate::win32::firewall_rules());
        read.is_some_and(|(exe, read)| {
            let rules: Vec<Rule> = read.rules.iter().filter_map(|l| parse_rule(l)).collect();
            outbound_blocked(&rules, &exe, &|k: &str| std::env::var(k).ok())
        })
    }
    // Linux and macOS: as for [`now`].
    #[cfg(not(windows))]
    {
        false
    }
}

/// What the firewall does to DDM on private and on public networks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Firewall {
    pub private: Inbound,
    pub public: Inbound,
}

impl Firewall {
    /// Whether other computers are kept out on networks of `profile`.
    pub fn keeps_out(&self, profile: Profile) -> bool {
        let i = match profile {
            Profile::Public => self.public,
            _ => self.private,
        };
        matches!(i, Inbound::Blocked | Inbound::NoRule | Inbound::AllBlocked)
    }
}

/// What Windows Defender Firewall does to this program now (None where it can't be told:
/// Linux and macOS, a registry that can't be read).
pub fn now() -> Option<Firewall> {
    #[cfg(windows)]
    {
        let exe = std::env::current_exe().ok()?;
        let read = crate::win32::firewall_rules()?;
        let rules: Vec<Rule> = read.rules.iter().filter_map(|l| parse_rule(l)).collect();
        let env = |k: &str| std::env::var(k).ok();
        let of = |p: Profile, (on, all_blocked): (bool, bool)| {
            inbound(&rules, &exe, p, on, all_blocked, &env)
        };
        Some(Firewall {
            private: of(Profile::Private, read.private),
            public: of(Profile::Public, read.public),
        })
    }
    // Linux and macOS: no firewall keeps a program out by default, and theirs can't be read
    // without the administrator: nothing is said.
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str =
        r"C:\Users\Pat\AppData\Local\Programs\Dannex Download Manager\dannexdownloadmanager.exe";

    fn env(k: &str) -> Option<String> {
        (k.eq_ignore_ascii_case("LOCALAPPDATA")).then(|| r"C:\Users\Pat\AppData\Local".to_owned())
    }

    fn rules(lines: &[&str]) -> Vec<Rule> {
        lines.iter().filter_map(|l| parse_rule(l)).collect()
    }

    /// The rules Windows writes when its question is answered: Allow on private networks only;
    /// Cancel writes block rules.
    #[test]
    fn the_questions_answers() {
        let exe = Path::new(EXE);
        let allowed_private = rules(&[
            &format!(
                "v2.30|Action=Allow|Active=TRUE|Dir=In|Protocol=6|Profile=Private|App={EXE}|Name=dannexdownloadmanager.exe|"
            ),
            &format!(
                "v2.30|Action=Allow|Active=TRUE|Dir=In|Protocol=17|Profile=Private|App={EXE}|Name=dannexdownloadmanager.exe|"
            ),
        ]);
        let at = |r: &[Rule], p| inbound(r, exe, p, true, false, &env);
        assert_eq!(at(&allowed_private, Profile::Private), Inbound::Allowed);
        assert_eq!(at(&allowed_private, Profile::Public), Inbound::NoRule);
        let cancelled = rules(&[&format!(
            "v2.30|Action=Block|Active=TRUE|Dir=In|Protocol=6|Profile=Public|Profile=Private|App={EXE}|"
        )]);
        assert_eq!(at(&cancelled, Profile::Private), Inbound::Blocked);
        // A block wins over an allow.
        let both: Vec<Rule> = allowed_private.iter().chain(&cancelled).cloned().collect();
        assert_eq!(at(&both, Profile::Private), Inbound::Blocked);
        // Off, disabled, outbound, another program, UDP only: none of these.
        let others = rules(&[
            &format!("v2.30|Action=Block|Active=FALSE|Dir=In|App={EXE}|"),
            &format!("v2.30|Action=Block|Active=TRUE|Dir=Out|App={EXE}|"),
            r"v2.30|Action=Block|Active=TRUE|Dir=In|App=C:\Other\x.exe|",
            &format!("v2.30|Action=Block|Active=TRUE|Dir=In|Protocol=17|App={EXE}|"),
        ]);
        assert_eq!(at(&others, Profile::Public), Inbound::NoRule);
        assert_eq!(
            inbound(&others, exe, Profile::Public, false, false, &env),
            Inbound::Off
        );
        assert_eq!(
            inbound(&both, exe, Profile::Public, true, true, &env),
            Inbound::AllBlocked
        );
    }

    /// What keeps DDM from going out: a block rule of its own program, in force.
    #[test]
    fn a_rule_that_shuts_ddm_in() {
        let exe = Path::new(EXE);
        let shut = |line: String| outbound_blocked(&rules(&[&line]), exe, &env);
        let r = |what: &str| format!("v2.30|{what}|App={EXE}|");
        assert!(shut(r("Action=Block|Active=TRUE|Dir=Out")));
        assert!(!shut(r("Action=Block|Active=FALSE|Dir=Out")));
        assert!(!shut(r("Action=Block|Active=TRUE|Dir=In")));
        assert!(!shut(r("Action=Allow|Active=TRUE|Dir=Out")));
        let other = r"v2.30|Action=Block|Active=TRUE|Dir=Out|App=C:\Other\x.exe|";
        assert!(!shut(other.to_owned()));
    }

    /// Paths as the firewall writes them: any case, an environment variable, no profile (all).
    #[test]
    fn paths_and_profiles_as_written() {
        let exe = Path::new(EXE);
        let r = rules(&[
            r"v2.30|Action=Allow|Active=TRUE|Dir=In|App=%LOCALAPPDATA%\programs\DANNEX DOWNLOAD MANAGER\dannexdownloadmanager.exe|",
        ]);
        assert_eq!(r[0].profiles, Vec::new());
        assert_eq!(
            inbound(&r, exe, Profile::Public, true, false, &env),
            Inbound::Allowed
        );
        assert!(same_program(
            "%NOPE%\\x.exe",
            Path::new("%NOPE%\\x.exe"),
            &env
        ));
        assert!(
            parse_rule("v2.30|Action=Allow|Dir=In|").is_none(),
            "no program"
        );
        let f = Firewall {
            private: Inbound::Allowed,
            public: Inbound::NoRule,
        };
        assert!(!f.keeps_out(Profile::Private) && f.keeps_out(Profile::Public));
    }
}
