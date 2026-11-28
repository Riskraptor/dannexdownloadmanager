//! Keychains for tests: one in memory, and one that answers slowly.

use super::*;

/// A keychain in memory, for tests.
#[derive(Default)]
pub struct Memory {
    pub entries: Mutex<HashMap<(String, String), (String, String)>>,
    /// Every call fails so.
    pub fault: Mutex<Option<Fault>>,
}

impl Memory {
    fn check(&self) -> Result<(), Fault> {
        self.fault.lock().unwrap().clone().map_or(Ok(()), Err)
    }
}

/// A keychain that takes `delay` to answer each call, and answers as `inner` does: one that
/// hangs (a stopped gnome-keyring) until the Secret Service's timeout, for tests.
pub struct Slow {
    pub inner: Arc<Memory>,
    pub delay: std::time::Duration,
    pub calls: std::sync::atomic::AtomicU32,
}

impl Slow {
    fn call(&self) {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        std::thread::sleep(self.delay);
    }
}

impl Store for Arc<Slow> {
    fn probe(&self, service: &str) -> Result<(), Fault> {
        self.call();
        self.inner.probe(service)
    }
    fn read(&self, service: &str, account: &str) -> Result<Option<String>, Fault> {
        self.call();
        self.inner.read(service, account)
    }
    fn write(&self, service: &str, account: &str, label: &str, secret: &str) -> Result<(), Fault> {
        self.call();
        self.inner.write(service, account, label, secret)
    }
    fn delete(&self, service: &str, account: &str) -> Result<(), Fault> {
        self.call();
        self.inner.delete(service, account)
    }
    fn list(&self, service: &str) -> Result<Vec<String>, Fault> {
        self.call();
        self.inner.list(service)
    }
}

impl Store for Arc<Memory> {
    fn probe(&self, _: &str) -> Result<(), Fault> {
        self.check()
    }
    fn read(&self, service: &str, account: &str) -> Result<Option<String>, Fault> {
        self.check()?;
        let e = self.entries.lock().unwrap();
        Ok(e.get(&(service.into(), account.into()))
            .map(|(_, s)| s.clone()))
    }
    fn write(&self, service: &str, account: &str, label: &str, secret: &str) -> Result<(), Fault> {
        self.check()?;
        let mut e = self.entries.lock().unwrap();
        e.insert(
            (service.into(), account.into()),
            (label.into(), secret.into()),
        );
        Ok(())
    }
    fn delete(&self, service: &str, account: &str) -> Result<(), Fault> {
        self.check()?;
        self.entries
            .lock()
            .unwrap()
            .remove(&(service.into(), account.into()));
        Ok(())
    }
    fn list(&self, service: &str) -> Result<Vec<String>, Fault> {
        self.check()?;
        let e = self.entries.lock().unwrap();
        Ok(e.keys()
            .filter(|(s, _)| s == service)
            .map(|(_, a)| a.clone())
            .collect())
    }
}
