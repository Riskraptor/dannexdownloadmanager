//! A stream's address from yt-dlp (#769): the engine's unlocker, which looks the page up again
//! when the address dies.

use super::*;

pub(crate) fn header_map(headers: &[(String, String)]) -> HeaderMap {
    let mut map = HeaderMap::new();
    for (k, v) in headers {
        if let (Ok(k), Ok(v)) = (
            HeaderName::from_bytes(k.as_bytes()),
            HeaderValue::from_str(v),
        ) {
            map.insert(k, v);
        }
    }
    map
}

/// Looks the page up again for a format as yt-dlp gives it today (blocking: yt-dlp runs).
pub type Relink = Arc<dyn Fn(&str) -> Result<Value, String> + Send + Sync>;

/// A stream's address, from yt-dlp (#769): the engine's [`Unlocker`] for a stream. The first ask
/// takes the address this run's look-up gave; every later one (the address died, the download
/// continues after a stop) looks the page up again for the same format's.
pub struct StreamLink {
    format_id: String,
    size: Option<u64>,
    first: Mutex<Option<Unlocked>>,
    relink: Relink,
}

impl std::fmt::Debug for StreamLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "StreamLink({})", self.format_id)
    }
}

fn unlocked(url: Url, headers: &[(String, String)], size: Option<u64>) -> Unlocked {
    Unlocked {
        url,
        file_name: None,
        size,
        max_connections: None,
        headers: header_map(headers),
    }
}

impl StreamLink {
    pub fn new(s: &Stream, relink: Relink) -> StreamLink {
        let size = s.exact.then_some(s.size).flatten();
        StreamLink {
            format_id: s.format_id.clone(),
            size,
            first: Mutex::new(Some(unlocked(s.url.clone(), &s.headers, size))),
            relink,
        }
    }
}

impl Unlocker for StreamLink {
    fn name(&self) -> &str {
        // Shown in errors and the list's status: DDM's, never the helper's (crate::words).
        "DDM"
    }

    fn unlock<'a>(
        &'a self,
        _url: &'a Url,
        note: &'a (dyn Fn(String, Option<f32>) + Send + Sync),
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<Option<Unlocked>, ServiceFault>> {
        Box::pin(async move {
            if let Some(u) = self.first.lock().unwrap().take() {
                return Ok(Some(u));
            }
            note(
                format!("Looking the page up again for format {}", self.format_id),
                None,
            );
            let (relink, id) = (self.relink.clone(), self.format_id.clone());
            let got = tokio::task::spawn_blocking(move || relink(&id))
                .await
                .map_err(|_| ServiceFault::Other("the look-up stopped".into()))?;
            match got.map(|f| stream_of(&f)) {
                Ok(Some(s)) => {
                    if let Some(wait) = left(s.available_at) {
                        let _ = tokio::time::timeout(wait, cancel.cancelled()).await;
                    }
                    Ok(Some(unlocked(s.url, &s.headers, self.size)))
                }
                Ok(None) => Err(ServiceFault::Other(format!(
                    "the page gave no address for format {}",
                    self.format_id
                ))),
                Err(e) => Err(ServiceFault::Other(e)),
            }
        })
    }

    fn noted(&self, u: &Unlocked) -> String {
        format!(
            "New address for format {}: from {}",
            self.format_id,
            u.url.host_str().unwrap_or("?")
        )
    }
}
