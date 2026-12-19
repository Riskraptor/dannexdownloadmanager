//! The vault: one data folder's secrets as references, opened when the settings are read and
//! written to the keychain off the window's thread, confirmed, and an entry deleted once the list
//! DDM read or wrote it for no longer names it.

use super::*;

/// A secret's place in the keychain.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Target {
    service: String,
    /// `<scope>/<key>`.
    account: String,
}

impl Target {
    fn reference(&self) -> String {
        format!("{REF}{}/{}", self.service, self.account)
    }

    fn parse(stored: &str) -> Option<Target> {
        let (service, account) = stored.strip_prefix(REF)?.split_once('/')?;
        (!service.is_empty() && account.contains('/')).then(|| Target {
            service: service.to_owned(),
            account: account.to_owned(),
        })
    }

    /// The setting it holds (`debrid/3`), whichever data folder wrote it.
    fn key(&self) -> &str {
        self.account
            .split_once('/')
            .map_or(&*self.account, |(_, key)| key)
    }

    /// The data folder that wrote it.
    fn scope(&self) -> &str {
        self.account.split_once('/').map_or("", |(scope, _)| scope)
    }
}

#[derive(Default)]
struct State {
    kept: Option<Kept>,
    /// What the keychain holds, as read or written and read back: the reference can be saved.
    held: HashMap<Target, String>,
    /// References that couldn't be read, by key: written back as they were.
    unread: HashMap<String, String>,
    /// Writes for the worker: the newest secret for each place, and its label.
    queued: HashMap<Target, (String, String)>,
    /// Writes that failed this session: not tried again for the same secret.
    failed: HashMap<Target, String>,
    /// The places the newest settings use (written or waiting): never deleted.
    wanted: HashSet<Target>,
    /// This data folder's places read or written since DDM started. Only these are ever deleted,
    /// once the settings no longer use them: a place DDM doesn't know is another list's (one that
    /// was damaged, or saved by a newer DDM), not one to be rid of.
    known: HashSet<Target>,
    sweep_due: bool,
    /// Writes confirmed so far: the app saves again when it grows.
    confirmed: u64,
    worker: bool,
}

/// The settings' secrets and the keychain, for one data folder.
pub struct Vault {
    store: Box<dyn Store>,
    service: String,
    /// Keeps one data folder's entries apart from another's.
    scope: String,
    /// False for a portable copy: nothing written outside its folder.
    writes: bool,
    /// The worker runs on a thread of its own (tests run it by hand).
    background: bool,
    state: Mutex<State>,
    wake: Condvar,
}

impl Vault {
    pub fn new(
        store: Box<dyn Store>,
        service: &str,
        scope: &str,
        writes: bool,
        background: bool,
    ) -> Vault {
        Vault {
            store,
            service: service.to_owned(),
            scope: scope.to_owned(),
            writes,
            background,
            state: Mutex::default(),
            wake: Condvar::new(),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn target(&self, key: &str) -> Target {
        Target {
            service: self.service.clone(),
            account: format!("{}/{key}", self.scope),
        }
    }

    /// A reference read from the settings: its secret, or "" when it can't be read now (the
    /// reference is then kept for the next save). The list is read before the window opens:
    /// once the keychain didn't answer (none, or none within the Secret Service's 5 s), the
    /// other references aren't asked this session, so DDM waits for it once, not once each.
    pub fn open(&self, stored: &str) -> String {
        let Some(target) = Target::parse(stored) else {
            tracing::warn!("sign-ins: a keychain reference that doesn't read");
            return String::new();
        };
        let outcome = if self.lock().kept == Some(Kept::Missing) {
            Err(Fault::Missing)
        } else {
            self.store.read(&target.service, &target.account)
        };
        if outcome == Err(Fault::Missing) {
            self.lock().kept.get_or_insert(Kept::Missing);
        }
        match outcome {
            Ok(Some(secret)) => {
                let mut s = self.lock();
                s.unread.remove(target.key());
                if target.service == self.service && target.scope() == self.scope {
                    s.known.insert(target.clone());
                }
                s.held.insert(target, secret.clone());
                secret
            }
            outcome => {
                let why = match outcome {
                    Err(f) => f.to_string(),
                    Ok(_) => "no such entry".to_owned(),
                };
                tracing::warn!(
                    "sign-ins: {} can't be read from the keychain ({why}); its reference is kept",
                    target.key()
                );
                let key = target.key().to_owned();
                self.lock().unread.insert(key, stored.to_owned());
                String::new()
            }
        }
    }

    /// A save's look at the secrets: [`Pass::secret`] for each, then [`Pass::finish`].
    pub fn pass(&self) -> Pass<'_> {
        Pass {
            vault: self,
            wanted: HashSet::new(),
            work: false,
        }
    }

    /// The list was written: the entries it referred to and no longer does can go.
    pub fn after_write(&self) {
        if !self.writes {
            return;
        }
        let mut s = self.lock();
        if s.known.iter().any(|t| !s.wanted.contains(t)) {
            s.sweep_due = true;
            drop(s);
            self.start();
        }
    }

    /// Where the secrets are kept (the first call starts looking).
    pub fn kept(&self) -> Kept {
        if !self.writes {
            return Kept::Portable;
        }
        let kept = self.lock().kept;
        kept.unwrap_or_else(|| {
            self.start();
            Kept::Looking
        })
    }

    /// The key's reference couldn't be read this session (a locked keyring).
    pub fn unread(&self, key: &str) -> bool {
        self.lock().unread.contains_key(key)
    }

    /// Writes confirmed so far.
    pub fn confirmed(&self) -> u64 {
        self.lock().confirmed
    }

    /// Work still waiting for the worker.
    pub fn pending(&self) -> bool {
        let s = self.lock();
        !s.queued.is_empty() || s.sweep_due
    }

    /// Wake the worker, starting it the first time.
    fn start(&self) {
        let mut s = self.lock();
        if self.background && !s.worker {
            s.worker = true;
            drop(s);
            let spawned = std::thread::Builder::new()
                .name("sign-ins".into())
                .spawn(|| {
                    let v = global();
                    loop {
                        v.wait();
                        v.run_once();
                    }
                });
            if spawned.is_err() {
                self.lock().worker = false;
            }
            return;
        }
        drop(s);
        self.wake.notify_all();
    }

    /// Until there is something to do.
    fn wait(&self) {
        let mut s = self.lock();
        while s.kept.is_some() && s.queued.is_empty() && !s.sweep_due {
            s = self.wake.wait(s).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// The worker's round: look at the keychain once, then the waiting writes, then the sweep.
    pub fn run_once(&self) {
        if self.lock().kept.is_none() {
            let kept = match self.store.probe(&self.service) {
                Ok(()) => {
                    tracing::info!("sign-ins: kept in the system's keychain");
                    Kept::Keychain
                }
                Err(Fault::Locked) => {
                    tracing::info!("sign-ins: the keychain is locked; kept in the settings");
                    Kept::Locked
                }
                Err(f) => {
                    tracing::info!("sign-ins: no keychain ({f}); kept in the settings");
                    Kept::Missing
                }
            };
            self.lock().kept = Some(kept);
        }
        let usable = self.lock().kept == Some(Kept::Keychain);
        let queued: Vec<_> = self.lock().queued.drain().collect();
        for (target, (label, secret)) in queued {
            if !usable {
                self.lock().failed.insert(target, secret);
                continue;
            }
            let written = self
                .store
                .write(&target.service, &target.account, &label, &secret)
                .and_then(
                    |()| match self.store.read(&target.service, &target.account)? {
                        Some(back) if back == secret => Ok(()),
                        _ => Err(Fault::Failed("it reads back otherwise".into())),
                    },
                );
            let mut s = self.lock();
            match written {
                Ok(()) => {
                    tracing::info!("sign-ins: {} kept in the keychain", target.key());
                    s.failed.remove(&target);
                    s.known.insert(target.clone());
                    s.held.insert(target, secret);
                    s.confirmed += 1;
                }
                Err(f) => {
                    tracing::warn!(
                        "sign-ins: {} couldn't be written to the keychain ({f}); kept in the settings",
                        target.key()
                    );
                    if f == Fault::Locked {
                        s.kept = Some(Kept::Locked);
                    }
                    s.failed.insert(target, secret);
                }
            }
        }
        let sweep: Vec<Target> = {
            let mut s = self.lock();
            if std::mem::take(&mut s.sweep_due) && usable {
                s.known.difference(&s.wanted).cloned().collect()
            } else {
                Vec::new()
            }
        };
        self.sweep(&sweep);
    }

    /// Delete the entries `gone`, which the list on the disk no longer names. One that can't be
    /// deleted is tried once: it does no harm where it is.
    fn sweep(&self, gone: &[Target]) {
        for target in gone {
            match self.store.delete(&target.service, &target.account) {
                Ok(()) => {
                    tracing::info!("sign-ins: {} removed from the keychain", target.key());
                    self.lock().held.remove(target);
                }
                Err(f) => tracing::warn!(
                    "sign-ins: {} couldn't be removed from the keychain ({f})",
                    target.key()
                ),
            }
            self.lock().known.remove(target);
        }
    }

    /// Every entry of the service, whichever data folder wrote it: how many went.
    pub fn forget_all(&self) -> Result<usize, Fault> {
        let mut n = 0;
        for account in self.store.list(&self.service)? {
            self.store.delete(&self.service, &account)?;
            n += 1;
        }
        Ok(n)
    }
}

/// One save's secrets.
pub struct Pass<'a> {
    vault: &'a Vault,
    wanted: HashSet<Target>,
    work: bool,
}

impl Pass<'_> {
    /// What the settings write for the secret `key` (`debrid/3`): its reference once the
    /// keychain holds it, else None (the caller seals it as before) and the keychain is asked
    /// to take it. `label` names it in the system's own UI.
    pub fn secret(
        &mut self,
        key: &str,
        label: &dyn Fn() -> String,
        secret: &str,
    ) -> Option<String> {
        let v = self.vault;
        let mut s = v.lock();
        if secret.is_empty() {
            // Unread: the reference stays, and the secret comes back once the keyring opens.
            let kept = s.unread.get(key).cloned()?;
            if let Some(t) = Target::parse(&kept) {
                self.wanted.insert(t);
            }
            return Some(kept);
        }
        // A portable copy keeps them in its settings (a reference read from elsewhere moves
        // there; its entry stays where it is).
        if !v.writes {
            return None;
        }
        // This folder's own place (a reference from another folder's settings, copied here,
        // moves to it).
        let target = v.target(key);
        self.wanted.insert(target.clone());
        if s.held.get(&target).is_some_and(|h| h == secret) {
            return Some(target.reference());
        }
        let failed = s.failed.get(&target).is_some_and(|f| f == secret);
        let refused = matches!(s.kept, Some(Kept::Locked | Kept::Missing));
        if !failed && !refused {
            s.queued.insert(target, (label(), secret.to_owned()));
            self.work = true;
        }
        None
    }

    /// The places these settings use: kept; the others may go after the next write.
    pub fn finish(self) {
        let v = self.vault;
        v.lock().wanted = self.wanted;
        if self.work {
            v.start();
        }
    }
}
