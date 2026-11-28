use super::*;

/// A code waiting for the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code {
    /// What the user types.
    pub shown: String,
    /// Where (the page's address; AllDebrid's has the PIN in it already).
    pub page: String,
    /// Ask every this many seconds, until this many have gone by.
    pub interval: u64,
    pub expires_in: u64,
    inner: Inner,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Inner {
    Rd(realdebrid::DeviceCode),
    Ad(alldebrid::Pin),
    Tb(torbox::DeviceCode),
}

/// Step 1: a code from `service` (one that signs in by code).
pub async fn start(http: &Http, service: ServiceKind) -> Result<Code, Fault> {
    match service {
        ServiceKind::RealDebrid => {
            let c = realdebrid::device_code(http).await?;
            own_page(service, &c.verification_url)?;
            Ok(Code {
                shown: c.user_code.clone(),
                page: c.verification_url.clone(),
                interval: c.interval.max(1),
                expires_in: c.expires_in,
                inner: Inner::Rd(c),
            })
        }
        ServiceKind::AllDebrid => {
            let p = alldebrid::pin(http).await?;
            own_page(service, &p.user_url)?;
            Ok(Code {
                shown: p.pin.clone(),
                page: p.user_url.clone(),
                // The docs: ask every 5 seconds or more.
                interval: 5,
                expires_in: p.expires_in,
                inner: Inner::Ad(p),
            })
        }
        ServiceKind::TorBox => {
            let c = torbox::device_start(http).await?;
            let left = c
                .expires_at
                .as_deref()
                .and_then(torbox::unix_of)
                .map(|t| t - now_unix())
                .filter(|l| *l > 0);
            own_page(service, &c.verification_url)?;
            Ok(Code {
                shown: c.code.clone(),
                page: c.verification_url.clone(),
                // The docs: ask every `interval` seconds; 5 or more, as the others.
                interval: c.interval.max(5),
                expires_in: left.map_or(600, |l| l as u64),
                inner: Inner::Tb(c),
            })
        }
        ServiceKind::Premiumize => Err(Fault::Service(ServiceFault::Other(
            "Premiumize signs in with its API key".into(),
        ))),
    }
}

/// The page DDM opens in the browser for the user to type the code at comes from the
/// service's answer: it is opened only on the service's own site, over https. Anything else
/// is a service that isn't answering as it should.
fn own_page(service: ServiceKind, page: &str) -> Result<(), Fault> {
    let site = match service {
        ServiceKind::RealDebrid => "real-debrid.com",
        ServiceKind::AllDebrid => "alldebrid.com",
        ServiceKind::Premiumize => "premiumize.me",
        ServiceKind::TorBox => "torbox.app",
    };
    let ok = url::Url::parse(page).is_ok_and(|u| {
        u.scheme() == "https"
            && u.username().is_empty()
            && u.password().is_none()
            && u.port().is_none()
            && u.host_str()
                .is_some_and(|h| h == site || h.ends_with(&format!(".{site}")))
    });
    if ok {
        Ok(())
    } else {
        Err(ServiceFault::ServiceDown.into())
    }
}

/// Step 2, every `interval` seconds until `expires_in`: the credential once allowed.
pub async fn poll(http: &Http, code: &Code) -> Result<Option<Credential>, Fault> {
    match &code.inner {
        Inner::Rd(c) => {
            let Some(cr) = realdebrid::device_credentials(http, &c.device_code).await? else {
                return Ok(None);
            };
            let t =
                realdebrid::token(http, &cr.client_id, &cr.client_secret, &c.device_code).await?;
            Ok(Some(Credential::Oauth {
                client_id: cr.client_id,
                client_secret: cr.client_secret,
                refresh_token: t.refresh_token,
            }))
        }
        Inner::Ad(p) => Ok(alldebrid::pin_check(http, p)
            .await?
            .map(|token| Credential::Token { token })),
        Inner::Tb(c) => Ok(torbox::device_token(http, &c.device_code)
            .await?
            .map(|token| Credential::Token { token })),
    }
}

#[cfg(test)]
mod page_tests {
    use super::{ServiceKind, own_page};

    #[test]
    fn only_the_services_own_site_over_https() {
        let rd = ServiceKind::RealDebrid;
        let ad = ServiceKind::AllDebrid;
        assert!(own_page(rd, "https://real-debrid.com/device").is_ok());
        assert!(own_page(rd, "https://www.real-debrid.com/device").is_ok());
        assert!(own_page(ad, "https://alldebrid.com/pin/?pin=ABCD").is_ok());
        for bad in [
            "http://real-debrid.com/device",
            "https://real-debrid.com.example.net/device",
            "https://notreal-debrid.com/device",
            "https://example.com/real-debrid.com",
            "https://user@real-debrid.com/device",
            "https://real-debrid.com:8443/device",
            "file:///C:/Windows/system32/calc.exe",
            "javascript:alert(1)",
            "real-debrid.com/device",
            "",
        ] {
            assert!(own_page(rd, bad).is_err(), "{bad}");
        }
        assert!(own_page(ad, "https://real-debrid.com/device").is_err());
        let tb = ServiceKind::TorBox;
        assert!(
            own_page(
                tb,
                "https://torbox.app/oauth/device?app=DannexDownloadManager"
            )
            .is_ok()
        );
        assert!(own_page(tb, "https://real-debrid.com/device").is_err());
    }
}
