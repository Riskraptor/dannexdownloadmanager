//! WeTransfer: its links (`wetransfer.com/downloads/…`, the short `we.tl/t-…`) are a web page.
//! The page's Download button asks the site for the file's address of today, and so does this, as
//! a service account would (`crate::unlock`): again when that address stops working.
//!
//! Learned from the site's public answers, without signing in. What the page itself must ask (a
//! password, its terms) is left to the browser.

use futures::future::BoxFuture;
use reqwest::{StatusCode, header};
use tokio_util::sync::CancellationToken;
use url::Url;

use super::{Refusal, within};
use crate::unlock::{ServiceFault, Unlocked, Unlocker};
use crate::{Error, Options};

const SITE: &str = "wetransfer.com";
const SHORT: &str = "we.tl";
/// The redirects a short link may take to its page.
const HOPS: usize = 5;
/// More than the site's answer ever is.
const ANSWER_MAX: usize = 256 << 10;

/// `url` is a link to a transfer, short or not.
pub(super) fn is_link(url: &Url) -> bool {
    short(url) || Transfer::of(url).is_some()
}

/// `https://we.tl/t-AbC123`.
fn short(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.domain() == Some(SHORT)
        && url
            .path()
            .strip_prefix("/t-")
            .is_some_and(|id| !id.is_empty())
}

/// What a transfer's page is asked for with.
#[derive(Debug, PartialEq, Eq)]
struct Transfer {
    id: String,
    /// Who it was sent to, in the link of an email.
    recipient: Option<String>,
    hash: String,
}

impl Transfer {
    /// `https://wetransfer.com/downloads/<id>[/<recipient>]/<hash>`, at a company's own name
    /// (`studio.wetransfer.com`) too.
    fn of(url: &Url) -> Option<Transfer> {
        if !matches!(url.scheme(), "http" | "https") || !within(url, SITE) {
            return None;
        }
        let mut parts: Vec<&str> = url.path_segments()?.collect();
        if parts.last() == Some(&"") {
            parts.pop();
        }
        let (id, recipient, hash) = match parts[..] {
            ["downloads", id, hash] => (id, None, hash),
            ["downloads", id, recipient, hash] => (id, Some(recipient), hash),
            _ => return None,
        };
        let plain =
            |s: &str| (4..=200).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric());
        ([id, hash].into_iter().chain(recipient).all(plain)).then(|| Transfer {
            id: id.to_owned(),
            recipient: recipient.map(str::to_owned),
            hash: hash.to_owned(),
        })
    }

    /// Where the page asks for the file's address: at the site itself, over a secure connection
    /// (on `page`'s own port in the tests).
    fn asked_at(&self, page: &Url) -> Option<Url> {
        let mut at = page.clone();
        at.set_host(Some(SITE)).ok()?;
        if at.port().is_none() {
            at.set_scheme("https").ok()?;
        }
        at.set_path(&format!("/api/v4/transfers/{}/download", self.id));
        at.set_query(None);
        at.set_fragment(None);
        let _ = at.set_username("");
        let _ = at.set_password(None);
        Some(at)
    }

    fn question(&self) -> String {
        let mut q = serde_json::json!({
            "intent": "entire_transfer",
            "security_hash": self.hash,
        });
        if let Some(r) = &self.recipient {
            q["recipient_id"] = r.as_str().into();
        }
        q.to_string()
    }
}

/// The file's address in the site's answer.
fn direct(answer: &[u8]) -> Option<Url> {
    let answer: serde_json::Value = serde_json::from_slice(answer).ok()?;
    let link = Url::parse(answer.get("direct_link")?.as_str()?).ok()?;
    matches!(link.scheme(), "http" | "https").then_some(link)
}

/// Asks with a download's connection settings.
#[derive(Debug)]
pub(super) struct Reader {
    pub(super) opts: Options,
}

impl Reader {
    async fn ask(&self, url: &Url) -> Result<Unlocked, ServiceFault> {
        let page = self.page(url).await?;
        // A short link whose transfer is over leads to a page that says so.
        let transfer = Transfer::of(&page).ok_or(ServiceFault::FileUnavailable)?;
        let at = transfer.asked_at(&page).ok_or(ServiceFault::FileRefused)?;
        let resp = crate::download::http_client(&self.opts, &at)
            .map_err(down)?
            .post(at)
            .header(header::CONTENT_TYPE, "application/json")
            .body(transfer.question())
            .send()
            .await
            .map_err(|e| down(e.into()))?;
        judge(resp.status())?;
        let mut resp = resp;
        let mut answer = Vec::new();
        while let Some(more) = resp.chunk().await.map_err(|e| down(e.into()))? {
            if answer.len() + more.len() > ANSWER_MAX {
                return Err(ServiceFault::FileRefused);
            }
            answer.extend_from_slice(&more);
        }
        Ok(Unlocked {
            url: direct(&answer).ok_or(ServiceFault::FileRefused)?,
            file_name: None,
            size: None,
            max_connections: None,
            headers: Default::default(),
        })
    }

    /// The transfer's page: where a short link leads, without loading it.
    async fn page(&self, url: &Url) -> Result<Url, ServiceFault> {
        let mut url = url.clone();
        for _ in 0..HOPS {
            if !within(&url, SHORT) && !within(&url, SITE) {
                break;
            }
            if Transfer::of(&url).is_some() {
                return Ok(url);
            }
            let client = crate::download::hop_client(&self.opts, &url).map_err(down)?;
            let resp = client
                .get(url.clone())
                .send()
                .await
                .map_err(|e| down(e.into()))?;
            let to = resp.headers().get(header::LOCATION);
            let to = to.and_then(|v| v.to_str().ok());
            match to.and_then(|to| url.join(to).ok()) {
                Some(next) if resp.status().is_redirection() => url = next,
                _ => {
                    judge(resp.status())?;
                    break;
                }
            }
        }
        Err(ServiceFault::FileUnavailable)
    }
}

/// The site can't be asked now.
fn down(_: Error) -> ServiceFault {
    ServiceFault::ServiceDown
}

fn judge(status: StatusCode) -> Result<(), ServiceFault> {
    match status.as_u16() {
        200..=299 => Ok(()),
        404 | 410 => Err(ServiceFault::FileUnavailable),
        429 => Err(ServiceFault::TooManyRequests(None)),
        500..=599 => Err(ServiceFault::ServiceDown),
        _ => Err(ServiceFault::FileRefused),
    }
}

impl Unlocker for Reader {
    fn name(&self) -> &str {
        "WeTransfer"
    }

    fn unlock<'a>(
        &'a self,
        url: &'a Url,
        _note: &'a (dyn Fn(String, Option<f32>) + Send + Sync),
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<Option<Unlocked>, ServiceFault>> {
        Box::pin(async move {
            tokio::select! {
                r = self.ask(url) => r.map(Some),
                _ = cancel.cancelled() => Err(ServiceFault::Other("cancelled".into())),
            }
        })
    }

    fn noted(&self, u: &Unlocked) -> String {
        format!(
            "WeTransfer's page gave the file's address, at {}",
            u.url.host_str().unwrap_or("?")
        )
    }

    /// A password, or terms to agree to: the page asks, so the browser is where to go on.
    fn refusal(&self, fault: ServiceFault) -> Refusal {
        match fault {
            ServiceFault::FileRefused => Refusal::NeedsBrowser {
                site: self.name().to_owned(),
            },
            fault => Refusal::Service {
                service: self.name().to_owned(),
                fault,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn its_links_are_known() {
        let of = |s: &str| Transfer::of(&url(s));
        let one = of("https://wetransfer.com/downloads/0a1b2c/9f8e7d?utm_source=x").unwrap();
        assert_eq!((one.id.as_str(), one.hash.as_str()), ("0a1b2c", "9f8e7d"));
        assert_eq!(one.recipient, None);
        let sent = of("https://studio.wetransfer.com/downloads/0a1b2c/55aa55/9f8e7d/").unwrap();
        assert_eq!(sent.recipient.as_deref(), Some("55aa55"));
        assert_eq!(sent.hash, "9f8e7d");
        assert!(is_link(&url("https://we.tl/t-AbC123xyz0")));
        for other in [
            "https://wetransfer.com/",
            "https://wetransfer.com/downloads/0a1b2c",
            "https://wetransfer.com/downloads/0a1b2c/..%2f..%2fx",
            "https://wetransfer.com.example.org/downloads/0a1b2c/9f8e7d",
            "https://notwetransfer.com/downloads/0a1b2c/9f8e7d",
            "https://download.wetransfer.com/eu/0a1b2c/film.zip?token=x",
            "https://we.tl/",
            "https://we.tl/t-",
            "ftp://wetransfer.com/downloads/0a1b2c/9f8e7d",
        ] {
            assert!(!is_link(&url(other)), "{other}");
        }
    }

    #[test]
    fn the_site_itself_is_asked_over_a_secure_connection() {
        for page in [
            "http://studio.wetransfer.com/downloads/0a1b2c/55aa55/9f8e7d?x=1#y",
            "https://wetransfer.com/downloads/0a1b2c/55aa55/9f8e7d",
        ] {
            let page = url(page);
            let t = Transfer::of(&page).unwrap();
            assert_eq!(
                t.asked_at(&page).unwrap().as_str(),
                "https://wetransfer.com/api/v4/transfers/0a1b2c/download"
            );
            let q: serde_json::Value = serde_json::from_str(&t.question()).unwrap();
            assert_eq!(q["recipient_id"], "55aa55");
            assert_eq!(q["security_hash"], "9f8e7d");
        }
    }

    #[test]
    fn only_a_web_address_is_taken_from_the_answer() {
        let link = direct(br#"{"direct_link":"https://download.wetransfer.com/a/b.zip?token=1"}"#);
        assert_eq!(link.unwrap().path(), "/a/b.zip");
        for other in [
            &br#"{"message":"no"}"#[..],
            br#"{"direct_link":"file:///c:/x"}"#,
            br#"{"direct_link":7}"#,
            b"<html>",
            b"",
        ] {
            assert_eq!(direct(other), None);
        }
    }
}
