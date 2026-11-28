//! One account, signed in: its token (refreshed when it expires) and the service's calls made
//! with it.

use super::*;

/// One account, signed in: its access token in memory (Real-Debrid's device flow gives tokens
/// that expire; a pasted token doesn't).
pub(super) struct Session {
    pub(super) account: Account,
    pub(super) http: Arc<Http>,
    pub(super) access: tokio::sync::Mutex<Option<(String, Instant)>>,
}

impl Session {
    /// A token to call with: the pasted one, or the device flow's access token, refreshed five
    /// minutes before it expires (or when `stale`, after a sign-in error).
    pub(super) async fn token(&self, stale: bool) -> Result<String, Fault> {
        match &self.account.credential {
            Credential::Token { token } => Ok(token.clone()),
            Credential::Oauth {
                client_id,
                client_secret,
                refresh_token,
            } => {
                let mut access = self.access.lock().await;
                if let Some((t, until)) = access.as_ref()
                    && !stale
                    && *until > Instant::now()
                {
                    return Ok(t.clone());
                }
                let t =
                    realdebrid::token(&self.http, client_id, client_secret, refresh_token).await?;
                let until =
                    Instant::now() + Duration::from_secs(t.expires_in.saturating_sub(300).max(60));
                *access = Some((t.access_token.clone(), until));
                Ok(t.access_token)
            }
        }
    }

    /// `call` with a token; once more with a fresh one after a sign-in error.
    pub(super) async fn with_token<T, F, Fut>(&self, call: F) -> Result<T, Fault>
    where
        F: Fn(String) -> Fut,
        Fut: std::future::Future<Output = Result<T, Fault>>,
    {
        match call(self.token(false).await?).await {
            Err(Fault::Service(ServiceFault::SignIn))
                if matches!(self.account.credential, Credential::Oauth { .. }) =>
            {
                call(self.token(true).await?).await
            }
            r => r,
        }
    }

    pub(super) async fn unlock(
        &self,
        link: &Url,
        note: &(dyn Fn(String, Option<f32>) + Send + Sync),
        cancel: &CancellationToken,
    ) -> Result<Option<Unlocked>, Fault> {
        let not_a_file = || {
            Fault::Service(ServiceFault::Other(
                "the service gave no file for this link".into(),
            ))
        };
        match self.account.service {
            ServiceKind::AllDebrid => {
                let key = self.token(false).await?;
                let u = match alldebrid::unlock(&self.http, &key, link).await {
                    Ok(u) => u,
                    Err(Fault::Unsupported) => return Ok(None),
                    Err(e) => return Err(e),
                };
                // Some links take time to generate: ask every 5 s or more, up to 10 minutes,
                // saying so in the event log, and stop as soon as the download is stopped.
                let mut direct = u.link.clone();
                if let Some(id) = u.delayed {
                    let until = Instant::now() + Duration::from_secs(600);
                    loop {
                        let d = alldebrid::delayed(&self.http, &key, id).await?;
                        match d.status {
                            2 => {
                                direct = d.link.unwrap_or_default();
                                break;
                            }
                            3 => return Err(Fault::Service(ServiceFault::FileUnavailable)),
                            _ => {}
                        }
                        if Instant::now() >= until {
                            return Err(Fault::Service(ServiceFault::ServiceDown));
                        }
                        note(
                            format!(
                                "AllDebrid is preparing the link (about {} s)",
                                d.time_left.max(0)
                            ),
                            None,
                        );
                        let wait = Duration::from_secs((d.time_left.max(0) as u64 / 4).max(5));
                        tokio::select! {
                            _ = tokio::time::sleep(wait) => {}
                            _ = cancel.cancelled() => {
                                return Err(Fault::Service(ServiceFault::Other("cancelled".into())));
                            }
                        }
                    }
                }
                let url = Url::parse(&direct).map_err(|_| not_a_file())?;
                Ok(Some(Unlocked {
                    url,
                    file_name: u.filename.filter(|n| !n.trim().is_empty()),
                    size: (u.filesize > 0).then_some(u.filesize as u64),
                    max_connections: None,
                    headers: Default::default(),
                }))
            }
            ServiceKind::Premiumize => {
                let key = self.token(false).await?;
                let d = match premiumize::direct(&self.http, &key, link).await {
                    Ok(d) => d,
                    Err(Fault::Unsupported) => return Ok(None),
                    Err(e) => return Err(e),
                };
                // One file per host link; several are a folder (a later phase: the grabber).
                let [entry] = d.content.as_slice() else {
                    return Err(not_a_file());
                };
                let url = Url::parse(&entry.link).map_err(|_| not_a_file())?;
                let name = entry.path.rsplit('/').next().unwrap_or("").to_owned();
                Ok(Some(Unlocked {
                    url,
                    file_name: Some(name).filter(|n| !n.trim().is_empty()),
                    size: (entry.size > 0).then_some(entry.size as u64),
                    max_connections: None,
                    headers: Default::default(),
                }))
            }
            ServiceKind::TorBox => {
                use torbox::Kind;
                let key = self.token(false).await?;
                let id = match torbox::create(&self.http, &key, Kind::Web, "link", link.as_str())
                    .await
                {
                    Ok(id) => id,
                    Err(Fault::Unsupported) => return Ok(None),
                    Err(e) => return Err(e),
                };
                // TorBox fetches the file to its servers first (at once when it has it already):
                // asked every 5 s, up to an hour, said in the event log, stopped with the download.
                let until = Instant::now() + Duration::from_secs(3600);
                let mut said = String::new();
                let item = loop {
                    let i = torbox::item(&self.http, &key, Kind::Web, id).await?;
                    match torbox::state(&i) {
                        None => break i,
                        Some(torrents::Status::Failed(f)) => return Err(Fault::Service(f)),
                        Some(torrents::Status::Working { progress, what }) => {
                            let line = format!(
                                "TorBox is fetching the file: {what}, {}%",
                                (progress.unwrap_or(0.0) * 100.0) as u32 / 10 * 10
                            );
                            if line != said {
                                note(line.clone(), progress);
                                said = line;
                            }
                        }
                        Some(torrents::Status::Ready { .. }) => unreachable!("state() never says"),
                    }
                    if Instant::now() >= until {
                        return Err(Fault::Service(ServiceFault::ServiceDown));
                    }
                    tokio::select! {
                        _ = tokio::time::sleep(Duration::from_secs(5)) => {}
                        _ = cancel.cancelled() => {
                            return Err(Fault::Service(ServiceFault::Other("cancelled".into())));
                        }
                    }
                };
                // One file per host link; several are a folder (as Premiumize: not a file).
                let [file] = item.files.as_slice() else {
                    return Err(not_a_file());
                };
                let url = torbox::link(&self.http, &key, Kind::Web, id, file.id).await?;
                let name = if file.short_name.trim().is_empty() {
                    file.name.rsplit('/').next().unwrap_or("").to_owned()
                } else {
                    file.short_name.clone()
                };
                Ok(Some(Unlocked {
                    url,
                    file_name: Some(name).filter(|n| !n.trim().is_empty()),
                    size: (file.size > 0).then_some(file.size),
                    max_connections: None,
                    headers: Default::default(),
                }))
            }
            ServiceKind::RealDebrid => {
                let u = match self
                    .with_token(
                        |t| async move { realdebrid::unrestrict(&self.http, &t, link).await },
                    )
                    .await
                {
                    Ok(u) => u,
                    Err(Fault::Unsupported) => return Ok(None),
                    Err(e) => return Err(e),
                };
                // A multi-link answer (a video site) has no single `download`: not a file.
                let Some(url) = u.download.as_deref().and_then(|d| Url::parse(d).ok()) else {
                    return Err(Fault::Service(ServiceFault::Other(
                        "the service gave no file for this link".into(),
                    )));
                };
                Ok(Some(Unlocked {
                    url,
                    file_name: u.filename.filter(|n| !n.trim().is_empty()),
                    size: (u.filesize > 0).then_some(u.filesize as u64),
                    max_connections: (u.chunks >= 1).then_some(u.chunks as u32),
                    headers: Default::default(),
                }))
            }
        }
    }
}
