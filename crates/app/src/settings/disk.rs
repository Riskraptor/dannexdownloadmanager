//! The settings as the list file writes them: each secret in the system's keychain, or sealed
//! (secrets.rs, `sealed`).

use super::*;

impl Settings {
    /// The settings as the list file writes them (#44, secrets.rs): each secret's field holds
    /// its keychain reference once the keychain holds it, else the secret sealed as before
    /// (and the keychain is asked to take it). Serialized inside `secrets::prepared`, where these
    /// fields go as they are. Also called at start: secrets from before go to the keychain then.
    pub fn for_disk(&self) -> Settings {
        let vault = crate::secrets::vault();
        let mut pass = vault.pass();
        let mut disk = self.clone();
        let mut keys = std::collections::HashSet::new();
        let mut kept = |key: String, label: &dyn Fn() -> String, secret: &str| {
            // A key once (two logins for the same site and user get one each).
            let mut k = key.clone();
            let mut n = 2;
            while !keys.insert(k.clone()) {
                k = format!("{key}-{n}");
                n += 1;
            }
            pass.secret(&k, label, secret)
                .unwrap_or_else(|| sealed::seal(secret))
        };
        // Their names in the system's keychain (Credential Manager, the keyring).
        disk.proxy_pass = kept(
            "proxy".into(),
            &|| {
                format!(
                    "Dannex Download Manager: {} {}:{}",
                    // i18n: the proxy's password in the system's keychain (Credential Manager, the keyring): its name there, followed by the proxy's address
                    crate::i18n::t("proxy server"),
                    self.proxy_host,
                    self.proxy_port
                )
            },
            &self.proxy_pass,
        );
        disk.vt_key = kept(
            "virustotal".into(),
            // A product's name: not translated.
            &|| "Dannex Download Manager: VirusTotal API key".to_owned(),
            &self.vt_key,
        );
        disk.archive_passwords = kept(
            "archives".into(),
            &|| {
                format!(
                    "Dannex Download Manager: {}",
                    // i18n: the passwords kept for locked archives, in the system's keychain (Credential Manager, the keyring): their name there
                    crate::i18n::t("archive passwords")
                )
            },
            &self.archive_passwords,
        );
        disk.films.key = kept(
            "films".into(),
            // A product's name: not translated.
            &|| "Dannex Download Manager: The Movie Database key".to_owned(),
            &self.films.key,
        );
        for (a, d) in self.debrid_accounts.iter().zip(&mut disk.debrid_accounts) {
            d.secret = kept(
                format!("debrid/{}", a.id),
                &|| format!("Dannex Download Manager: {} ({})", a.service.name(), a.user),
                &a.secret,
            );
        }
        // Torrent search's own indexers' API keys (crate::search::sources).
        for (ix, d) in self.search.indexers.iter().zip(&mut disk.search.indexers) {
            d.key = kept(
                format!("torznab/{:016x}", fnv(&ix.url)),
                &|| format!("Dannex Download Manager: Torznab {} ({})", ix.name, ix.url),
                &ix.key,
            );
        }
        for ((site, user, pw), d) in self.site_logins.iter().zip(&mut disk.site_logins) {
            d.2 = kept(
                format!(
                    "login/{:016x}",
                    fnv(&format!(
                        "{site}
{user}"
                    ))
                ),
                &|| format!("Dannex Download Manager: {site} ({user})"),
                pw,
            );
        }
        // Sites Logins by cookies: the pasted header and the file's cookies, each an entry.
        for (c, d) in self.site_cookies.iter().zip(&mut disk.site_cookies) {
            let key = format!("cookies/{:016x}", fnv(&c.site));
            let label = || format!("Dannex Download Manager: {} (cookies)", c.site);
            d.header = kept(format!("{key}/header"), &label, &c.header);
            d.file = kept(format!("{key}/file"), &label, &c.file);
        }
        pass.finish();
        disk
    }
}

/// FNV-1a: a stable hash (std's may change between builds), for keychain keys.
pub(crate) fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}
