use super::*;
use crate::settings::{DebridAccount, Settings};

const PROXY: &str = "proxy-s3cret";
const TOKEN: &str = "rd-s3cret";
const SITE: &str = "site-s3cret";

fn vault_on(mem: &Arc<Memory>, scope: &str) -> Arc<Vault> {
    Arc::new(Vault::new(
        Box::new(mem.clone()),
        "DDM-test-unit",
        scope,
        true,
        false,
    ))
}

fn sample() -> Settings {
    Settings {
        proxy_host: "10.0.0.1".into(),
        proxy_port: "3128".into(),
        proxy_pass: PROXY.into(),
        debrid_accounts: vec![DebridAccount {
            id: 1,
            user: "me".into(),
            secret: format!(r#"{{"kind":"token","token":"{TOKEN}"}}"#),
            ..Default::default()
        }],
        site_logins: vec![("example.com".into(), "me".into(), SITE.into())],
        ..Default::default()
    }
}

/// The settings as the list file writes them.
fn on_disk(s: &Settings) -> String {
    let disk = s.for_disk();
    prepared(|| serde_json::to_string(&disk).unwrap())
}

fn read(json: &str) -> Settings {
    serde_json::from_str(json).unwrap()
}

#[test]
fn secrets_from_before_move_to_the_keychain_and_read_back() {
    let mem = Arc::new(Memory::default());
    let v = vault_on(&mem, "aaaa0001");
    with_vault(&v, || {
        // A list from before: sealed with DPAPI on Windows, as they are elsewhere.
        let before = serde_json::to_string(&sample()).unwrap();
        assert!(!before.contains(REF));
        let loaded = read(&before);
        assert_eq!(loaded, sample());
        // Not confirmed yet: the list keeps them as before (nothing lost if DDM ends now).
        let first = on_disk(&loaded);
        assert!(!first.contains(REF));
        assert_eq!(read(&first), sample());
        assert!(v.pending());
        v.run_once();
        assert_eq!(v.confirmed(), 3);
        assert_eq!(mem.entries.lock().unwrap().len(), 3);
        // Now references only.
        let second = on_disk(&loaded);
        for secret in [PROXY, TOKEN, SITE] {
            assert!(!second.contains(secret), "{second}");
        }
        assert_eq!(
            second.matches("keychain:DDM-test-unit/aaaa0001/").count(),
            3,
            "{second}"
        );
        assert!(second.contains("keychain:DDM-test-unit/aaaa0001/debrid/1"));
        assert!(!v.pending());
        // The next session reads them back from the keychain.
        let next = vault_on(&mem, "aaaa0001");
        let again = with_vault(&next, || read(&second));
        assert_eq!(again, sample());
        assert!(again.debrid_accounts[0].account().is_some());
        // And writes the same references without asking the keychain again.
        let third = with_vault(&next, || on_disk(&again));
        assert_eq!(third, second);
        assert!(!next.pending());
        // The labels name them in the system's UI.
        let labels: Vec<String> = mem
            .entries
            .lock()
            .unwrap()
            .values()
            .map(|(l, _)| l.clone())
            .collect();
        assert!(labels.iter().any(|l| l.contains("Real-Debrid (me)")));
        assert!(labels.iter().any(|l| l.contains("example.com (me)")));
        assert!(labels.iter().any(|l| l.contains("10.0.0.1:3128")));
    });
}

#[test]
fn a_keychain_that_fails_keeps_the_secrets_in_the_settings() {
    // None at all (no Secret Service).
    let mem = Arc::new(Memory::default());
    *mem.fault.lock().unwrap() = Some(Fault::Missing);
    let v = vault_on(&mem, "aaaa0002");
    with_vault(&v, || {
        let _ = on_disk(&sample());
        v.run_once();
        assert_eq!(v.kept(), Kept::Missing);
        let json = on_disk(&sample());
        assert!(!json.contains(REF));
        assert_eq!(read(&json), sample());
        // Not asked again and again.
        assert!(!v.pending());
    });
    // There, but every write fails: never a reference to what isn't written.
    let mem = Arc::new(Memory::default());
    let v = vault_on(&mem, "aaaa0003");
    with_vault(&v, || {
        v.run_once();
        assert_eq!(v.kept(), Kept::Keychain);
        *mem.fault.lock().unwrap() = Some(Fault::Failed("Windows error 5".into()));
        let _ = on_disk(&sample());
        v.run_once();
        let json = on_disk(&sample());
        assert!(!json.contains(REF));
        assert_eq!(read(&json), sample());
        assert!(!v.pending());
        // A new secret is tried (the old one failed, not this one).
        let mut changed = sample();
        changed.proxy_pass = "another".into();
        let _ = on_disk(&changed);
        assert!(v.pending());
    });
}

#[test]
fn a_reference_that_cant_be_read_is_written_back_as_it_was() {
    let mem = Arc::new(Memory::default());
    let v = vault_on(&mem, "aaaa0004");
    let saved = with_vault(&v, || {
        let _ = on_disk(&sample());
        v.run_once();
        on_disk(&sample())
    });
    assert!(saved.contains(REF));
    // The next session: the keyring is locked.
    *mem.fault.lock().unwrap() = Some(Fault::Locked);
    let next = vault_on(&mem, "aaaa0004");
    with_vault(&next, || {
        let loaded = read(&saved);
        assert!(loaded.proxy_pass.is_empty());
        assert!(loaded.debrid_accounts[0].account().is_none());
        assert!(next.unread("debrid/1"));
        next.run_once();
        assert_eq!(next.kept(), Kept::Locked);
        // Saved again: the same references, and the entries stay.
        let json = on_disk(&loaded);
        assert_eq!(json, saved);
        next.after_write();
        next.run_once();
    });
    *mem.fault.lock().unwrap() = None;
    assert_eq!(mem.entries.lock().unwrap().len(), 3);
    // Unlocked later: back.
    let later = vault_on(&mem, "aaaa0004");
    assert_eq!(with_vault(&later, || read(&saved)), sample());
}

#[test]
fn entries_no_longer_named_go_after_the_write_and_only_this_folders() {
    let mem = Arc::new(Memory::default());
    {
        let mut e = mem.entries.lock().unwrap();
        // Another data folder's (a test copy), and another service's.
        e.insert(
            ("DDM-test-unit".into(), "bbbb0001/debrid/1".into()),
            ("x".into(), "other".into()),
        );
        e.insert(
            ("DDM-test-other".into(), "aaaa0005/debrid/1".into()),
            ("x".into(), "other".into()),
        );
    }
    let v = vault_on(&mem, "aaaa0005");
    with_vault(&v, || {
        let _ = on_disk(&sample());
        v.run_once();
        let _ = on_disk(&sample());
        v.after_write();
        v.run_once();
        assert_eq!(mem.entries.lock().unwrap().len(), 5);
        // The account removed: its entry stays until the list without it is written.
        let mut less = sample();
        less.debrid_accounts.clear();
        let json = on_disk(&less);
        assert!(!json.contains("debrid/1"));
        v.run_once();
        assert_eq!(mem.entries.lock().unwrap().len(), 5);
        v.after_write();
        v.run_once();
        let e = mem.entries.lock().unwrap();
        assert_eq!(e.len(), 4);
        assert!(!e.contains_key(&("DDM-test-unit".into(), "aaaa0005/debrid/1".into())));
        assert!(e.contains_key(&("DDM-test-unit".into(), "bbbb0001/debrid/1".into())));
        assert!(e.contains_key(&("DDM-test-other".into(), "aaaa0005/debrid/1".into())));
    });
}

/// The list was damaged, or an older DDM couldn't read it: DDM goes on with an older copy, or an
/// empty list. The sign-ins that list doesn't name are another list's, which may be read again:
/// they stay in the keychain (they were all deleted at the next save).
#[test]
fn sign_ins_an_older_copy_of_the_list_does_not_name_stay() {
    let mem = Arc::new(Memory::default());
    let v = vault_on(&mem, "aaaa0015");
    with_vault(&v, || {
        let _ = on_disk(&sample());
        v.run_once();
        let _ = on_disk(&sample());
        v.after_write();
    });
    let entries = || mem.entries.lock().unwrap().len();
    assert_eq!(entries(), 3);
    let next = vault_on(&mem, "aaaa0015");
    with_vault(&next, || {
        let json = on_disk(&Settings::default());
        assert!(!json.contains(REF));
        next.after_write();
        next.run_once();
        next.after_write();
        next.run_once();
    });
    assert_eq!(entries(), 3);
}

#[test]
fn a_copied_data_folder_moves_the_secrets_to_its_own_entries() {
    let mem = Arc::new(Memory::default());
    let v = vault_on(&mem, "aaaa0006");
    let saved = with_vault(&v, || {
        let _ = on_disk(&sample());
        v.run_once();
        on_disk(&sample())
    });
    let copy = vault_on(&mem, "cccc0006");
    with_vault(&copy, || {
        let loaded = read(&saved);
        assert_eq!(loaded, sample());
        let _ = on_disk(&loaded);
        copy.run_once();
        let json = on_disk(&loaded);
        assert_eq!(json.matches("keychain:DDM-test-unit/cccc0006/").count(), 3);
        copy.after_write();
        copy.run_once();
    });
    // The original's entries are untouched.
    assert_eq!(mem.entries.lock().unwrap().len(), 6);
}

#[test]
fn a_portable_copy_keeps_its_secrets_in_its_settings() {
    let mem = Arc::new(Memory::default());
    let v = Arc::new(Vault::new(
        Box::new(mem.clone()),
        "DDM-test-unit",
        "aaaa0007",
        false,
        false,
    ));
    with_vault(&v, || {
        assert_eq!(v.kept(), Kept::Portable);
        let json = on_disk(&sample());
        assert!(!json.contains(REF));
        assert!(!v.pending());
        v.after_write();
        v.run_once();
    });
    assert!(mem.entries.lock().unwrap().is_empty());
}

#[test]
fn a_plain_secret_that_looks_like_a_reference_stays_itself() {
    let mem = Arc::new(Memory::default());
    *mem.fault.lock().unwrap() = Some(Fault::Missing);
    let v = vault_on(&mem, "aaaa0008");
    with_vault(&v, || {
        v.run_once();
        for odd in [
            "keychain:DDM-test-unit/aaaa0008/proxy",
            "plain:keychain:x/y/z",
            "plain:x",
        ] {
            let s = Settings {
                proxy_pass: odd.into(),
                ..Default::default()
            };
            assert_eq!(read(&on_disk(&s)).proxy_pass, odd);
            assert_eq!(read(&serde_json::to_string(&s).unwrap()).proxy_pass, odd);
        }
    });
}

/// The keychain hangs at start (a stopped gnome-keyring: each call ends at the Secret
/// Service's timeout): the list's references wait for it once, not once each, and the
/// secrets come back once it answers again.
#[test]
fn a_keychain_that_doesnt_answer_is_waited_for_once() {
    use std::sync::atomic::Ordering;
    let mem = Arc::new(Memory::default());
    let first = vault_on(&mem, "aaaa0011");
    let saved = with_vault(&first, || {
        let _ = on_disk(&sample());
        first.run_once();
        on_disk(&sample())
    });
    assert_eq!(saved.matches(REF).count(), 3);
    *mem.fault.lock().unwrap() = Some(Fault::Missing);
    let slow = Arc::new(Slow {
        inner: mem.clone(),
        delay: std::time::Duration::from_millis(400),
        calls: Default::default(),
    });
    let next = Arc::new(Vault::new(
        Box::new(slow.clone()),
        "DDM-test-unit",
        "aaaa0011",
        true,
        false,
    ));
    let start = std::time::Instant::now();
    let loaded = with_vault(&next, || read(&saved));
    let took = start.elapsed();
    assert_eq!(slow.calls.load(Ordering::SeqCst), 1, "asked once");
    assert!(took < std::time::Duration::from_millis(1000), "{took:?}");
    assert!(loaded.proxy_pass.is_empty());
    assert_eq!(next.kept(), Kept::Missing);
    // Saved meanwhile: the references as they were, nothing asked of the keychain.
    assert_eq!(with_vault(&next, || on_disk(&loaded)), saved);
    next.run_once();
    assert_eq!(slow.calls.load(Ordering::SeqCst), 1);
    // The next start, with a keychain that answers: back.
    *mem.fault.lock().unwrap() = None;
    assert_eq!(
        with_vault(&vault_on(&mem, "aaaa0011"), || read(&saved)),
        sample()
    );
}

/// Checking that the list on the disk reads (before a save keeps it as a generation) opens
/// none of its secrets: no keychain call on every save, nor on the window's last save.
#[test]
fn checking_a_list_asks_no_keychain() {
    use std::sync::atomic::Ordering;
    let mem = Arc::new(Memory::default());
    let slow = Arc::new(Slow {
        inner: mem.clone(),
        delay: std::time::Duration::ZERO,
        calls: Default::default(),
    });
    let v = Arc::new(Vault::new(
        Box::new(slow.clone()),
        "DDM-test-unit",
        "aaaa0012",
        true,
        false,
    ));
    with_vault(&v, || {
        let _ = on_disk(&sample());
        v.run_once();
        let saved = on_disk(&sample());
        assert!(saved.contains(REF));
        let before = slow.calls.load(Ordering::SeqCst);
        let checked: Settings = prepared(|| serde_json::from_str(&saved).unwrap());
        assert_eq!(slow.calls.load(Ordering::SeqCst), before);
        // As on the disk: the references themselves.
        assert!(checked.proxy_pass.starts_with(REF));
    });
}

/// Everything the log gets while secrets go every way: none of them.
#[test]
fn no_secret_reaches_the_log() {
    #[derive(Clone, Default)]
    struct Log(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Log {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let log = Log::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    tracing::subscriber::with_default(subscriber, || {
        let mem = Arc::new(Memory::default());
        let v = vault_on(&mem, "aaaa0009");
        with_vault(&v, || {
            let _ = on_disk(&sample());
            v.run_once();
            let saved = on_disk(&sample());
            let mut less = sample();
            less.debrid_accounts.clear();
            let _ = on_disk(&less);
            v.after_write();
            v.run_once();
            // Locked, then failing writes, then none at all.
            *mem.fault.lock().unwrap() = Some(Fault::Locked);
            let next = vault_on(&mem, "aaaa0009");
            with_vault(&next, || {
                let loaded = read(&saved);
                let _ = on_disk(&loaded);
                next.run_once();
            });
            *mem.fault.lock().unwrap() = Some(Fault::Failed("Windows error 1312".into()));
            let other = vault_on(&mem, "aaaa0010");
            with_vault(&other, || {
                let _ = on_disk(&sample());
                other.run_once();
            });
            let _ = read(r#"{"proxy_pass":"keychain:broken"}"#);
        });
    });
    let text = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    assert!(text.contains("sign-ins:"), "the log was caught: {text}");
    for secret in [PROXY, TOKEN, SITE] {
        assert!(!text.contains(secret), "{secret} in the log: {text}");
    }
}

/// The system's own keychain (Credential Manager, the Secret Service, the macOS keychain),
/// under a service of its own (`DDM-test-<random>`): only its entries are listed, and every
/// one is deleted again. Skipped where there is none (a CI runner without a keyring).
#[test]
fn the_system_keychain_keeps_and_forgets() {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos()) as u64
        ^ u64::from(std::process::id());
    let service = format!(
        "DDM-test-{:08x}",
        crate::settings::fnv(&nonce.to_string()) as u32
    );
    let sys = System;
    if let Err(f) = sys.probe(&service) {
        eprintln!("no system keychain here ({f}): skipped");
        return;
    }
    /// Every entry of the test's service goes, whatever happens.
    struct Clean(String);
    impl Drop for Clean {
        fn drop(&mut self) {
            if let Ok(left) = System.list(&self.0) {
                for a in left {
                    let _ = System.delete(&self.0, &a);
                }
            }
        }
    }
    let _clean = Clean(service.clone());
    assert_eq!(sys.list(&service).unwrap(), Vec::<String>::new());
    let v = Arc::new(Vault::new(
        Box::new(System),
        &service,
        "unit0001",
        true,
        false,
    ));
    let secret = format!("s3cret-{nonce:x}");
    let s = Settings {
        proxy_pass: secret.clone(),
        ..Default::default()
    };
    let saved = with_vault(&v, || {
        let _ = on_disk(&s);
        v.run_once();
        assert_eq!(v.kept(), Kept::Keychain);
        assert_eq!(v.confirmed(), 1);
        on_disk(&s)
    });
    assert!(saved.contains(&format!("keychain:{service}/unit0001/proxy")));
    assert!(!saved.contains(&secret));
    assert_eq!(
        sys.list(&service).unwrap(),
        vec!["unit0001/proxy".to_owned()]
    );
    let next = Arc::new(Vault::new(
        Box::new(System),
        &service,
        "unit0001",
        true,
        false,
    ));
    assert_eq!(with_vault(&next, || read(&saved)).proxy_pass, secret);
    // Cleared: the entry goes once the list without it is written.
    with_vault(&next, || {
        let _ = on_disk(&Settings::default());
        next.after_write();
        next.run_once();
    });
    assert_eq!(sys.list(&service).unwrap(), Vec::<String>::new());
    assert_eq!(sys.read(&service, "unit0001/proxy").unwrap(), None);
}
