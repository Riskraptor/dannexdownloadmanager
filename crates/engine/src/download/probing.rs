//! The probe before a download: size, ranges, validators and name, an answer kept for the download
//! that follows (`KeptAnswer`), and a link a debrid account unlocks.

use super::*;

/// What a quick look at a URL tells before downloading (for "Download File Info").
#[derive(Clone, Debug)]
pub struct ProbeInfo {
    pub final_url: Url,
    pub size: Option<u64>,
    /// Suggested local name (Content-Disposition, else URL).
    pub file_name: String,
    /// Where the server is, as the look saw it (#140).
    pub server: Option<crate::Server>,
}

/// The open answer of a look (`probe_kept`), for the download that follows it to read (#28): a
/// one-time link, or a host that allows one download at a time, refuses the download asking
/// again. Dropping it closes the connection.
pub struct KeptAnswer {
    /// The address asked: only a download of the same address takes it.
    pub(super) url: Url,
    /// The network adapter it came through: only a download through the same one takes it.
    pub(super) route: crate::net::Route,
    pub(super) client: Client,
    pub(super) as_get: AsGet,
    pub(super) head: Head,
    pub(super) body: Body,
    /// The browser-like connection it came through, when only that one got past the site's
    /// bot check (#668): the download goes on with it.
    pub(super) browser: Option<Arc<crate::browserlike::Browser>>,
    pub(super) headers: HeaderMap,
    pub(super) took: Duration,
    pub(super) at: std::time::Instant,
    /// The service's direct link it was asked at (#44), with its connection cap and name.
    pub(super) unlocked: Option<crate::unlock::Unlocked>,
    /// What its client learnt of the server (#140): the download goes on with it.
    pub(super) seen: Arc<crate::server::ServerSeen>,
    /// The User-Agent it was asked with: the download's other connections ask with it too.
    pub(super) asked: Asked,
}

impl std::fmt::Debug for KeptAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeptAnswer")
            .field("url", &self.url.as_str())
            .field("status", &self.head.status)
            .field("browser_like", &self.browser.is_some())
            .finish_non_exhaustive()
    }
}

/// How long a kept answer is worth taking: a server ends an idle connection after a while,
/// and the download then asks again (as when it isn't kept).
pub(super) const KEEP_ANSWER_FOR: Duration = Duration::from_secs(15 * 60);

/// What a look asks, and for whom its answers are noted.
struct LookAt<'a> {
    url: &'a Url,
    headers: &'a HeaderMap,
    as_get: &'a AsGet,
    seen: &'a Arc<crate::server::ServerSeen>,
    no_page: bool,
}

type Looked = (Client, Result<(Response, HeaderMap, Duration), Error>);

impl LookAt<'_> {
    async fn with(&self, opts: &Options) -> Result<Looked, Error> {
        let client = client(opts, self.url, self.as_get, self.seen)?;
        let asked = get(
            &client,
            self.url.clone(),
            self.headers.clone(),
            opts.cookies.as_deref(),
            opts.post.as_ref(),
            opts.site_agent(),
            self.no_page,
            self.seen,
            &CancellationToken::new(),
        )
        .await;
        Ok((client, asked))
    }

    /// A browser's User-Agent refused (#372), or hung up on: asked once more as DDM.
    async fn as_either(&self, opts: &Options) -> Result<(Looked, Asked), Error> {
        let mut plain = opts.clone();
        let mut asked_as = Asked::Given;
        if opts.agent_fallback.is_some() && crate::sites::wants_programs(self.url) {
            asked_as = Asked::Own;
            asked_as.apply(&mut plain);
        }
        let looked = self.with(&plain).await?;
        let Some(name) = looked
            .1
            .as_ref()
            .err()
            .and_then(|e| other_name(e, &plain, self.seen))
        else {
            return Ok((looked, asked_as));
        };
        name.apply(&mut plain);
        Ok((self.with(&plain).await?, name))
    }
}

/// One plain `GET` (or `Options::post`'s POST) to learn the final URL, size and name, through
/// the redirects `get` follows (a waiting page's look reads up to `PAGE_PEEK` of it and keeps its
/// wait); the file's own body is not read.
pub async fn probe(url: Url, headers: HeaderMap, opts: &Options) -> Result<ProbeInfo, Error> {
    probe_kept(url, headers, opts).await.map(|(info, _)| info)
}

/// `probe`, keeping its answer open when its body is the file from byte 0 (200, or 206 from
/// 0), for `Download::start_with`. Not for FTP, whose look is a separate command.
pub async fn probe_kept(
    url: Url,
    headers: HeaderMap,
    opts: &Options,
) -> Result<(ProbeInfo, Option<KeptAnswer>), Error> {
    if crate::ftp::is_ftp(&url) {
        let site = crate::ftp::Site::new(&url, &headers, opts)?;
        let facts = site.check().await?;
        return Ok((
            ProbeInfo {
                file_name: naming::file_name(None, &url),
                final_url: url,
                size: facts.size,
                server: None,
            },
            None,
        ));
    }
    let as_get = AsGet::default();
    let mut opts = opts.clone();
    read_by_site(&mut opts, &url);
    // Through a service account (#44): its direct link is looked at instead, without the host's
    // cookies or logins.
    let unlocked = unlock_origin(&opts, &url, None, &CancellationToken::new()).await?;
    let (target, headers) = match &unlocked {
        Some(u) => (u.url.clone(), HeaderMap::new()),
        None => (url.clone(), headers),
    };
    let seen = Arc::new(crate::server::ServerSeen::default());
    let expects = Expects::of(opts.expected_type.as_deref(), None, &url);
    // Where the look asked, and with what: asked again there if the site refuses (#668).
    let (asked_at, asked_with) = (target.clone(), headers.clone());
    if opts.family.is_none() {
        opts.family = target.host_str().and_then(crate::family::for_host);
    }
    let look_at = LookAt {
        url: &target,
        headers: &headers,
        as_get: &as_get,
        seen: &seen,
        no_page: expects.no_page,
    };
    let mut looked = look_at.as_either(&opts).await?;
    // Refused over IPv6 or IPv4: once more over the other (`other_family`).
    if let Err(e) = &looked.0.1
        && let Some(family) = other_family(&opts, &seen, e, &CancellationToken::new()).await?
    {
        let over = Options {
            family: Some(family),
            ..opts.clone()
        };
        if let Ok(again) = look_at.as_either(&over).await
            && again.0.1.is_ok()
        {
            remember_family(family, &asked_at, &seen);
            (looked, opts) = (again, over);
        }
    }
    let ((client, asked), asked_as) = looked;
    let opts = &opts;
    let (mut head, body, browser, headers, took) = match asked {
        Ok((resp, headers, took)) => (Head::of(&resp), Body::Http(resp), None, headers, took),
        // #668: the site refused DDM's connection as a program's (`refused_as_a_program`):
        // looked at once more the way a browser connects, its answer kept for the download
        // (which then asks no more).
        Err(e) if refused_as_a_program(&e) && unlocked.is_none() && opts.post.is_none() => {
            let cancel = CancellationToken::new();
            let (b, (head, body, headers, took)) =
                browser_ask(opts, &asked_at, &asked_with, &expects, &cancel)
                    .await
                    .map_err(|other| match other {
                        Error::Cancelled | Error::Adapter(_) => other,
                        _ => e,
                    })?;
            (head, body, Some(b), headers, took)
        }
        Err(e) => return Err(e),
    };
    // A video stream's playlist is no file (`Options::streams`): one that may be is looked into,
    // its answer then not kept (the download asks again).
    let (body, keep) = match playlist::looks(&head.url, &head.headers) {
        _ if !opts.streams || opts.post.is_some() => (Some(body), true),
        playlist::Looks::Playlist => return Err(Error::GotStream),
        playlist::Looks::Maybe => match body {
            Body::Http(resp) => {
                let cancel = CancellationToken::new();
                let start = read_up_to(resp, playlist::PLAYLIST_PEEK as usize, &cancel).await?;
                if playlist::is_playlist(&start) {
                    return Err(Error::GotStream);
                }
                (None, false)
            }
            other => (Some(other), true),
        },
        playlist::Looks::File => (Some(body), true),
    };
    // A page, or a few words of the site's, under the film's or the archive's own name.
    let body = match body {
        Some(body) => {
            let cancel = CancellationToken::new();
            Some(look(&mut head, body, &expects, &cancel).await?.0)
        }
        None => None,
    };
    let final_url = head.url.clone();
    let (size, from_zero) = match head.status {
        StatusCode::PARTIAL_CONTENT => {
            let (start, _, total) = parse_content_range(&head.headers)?;
            (total, start == 0)
        }
        StatusCode::OK => (head.len, true),
        _ => (head.len, false),
    };
    let file_name = name_for(&head.headers, &final_url, unlocked.as_ref());
    let info = ProbeInfo {
        final_url,
        size: size.or(unlocked.as_ref().and_then(|u| u.size)),
        file_name,
        server: seen.get(),
    };
    let kept = body.filter(|_| from_zero && keep).map(|body| KeptAnswer {
        url,
        route: opts.route.clone(),
        client,
        seen,
        as_get,
        head,
        body,
        browser,
        headers,
        took,
        at: std::time::Instant::now(),
        unlocked,
        asked: asked_as,
    });
    Ok((info, kept))
}

/// The file's name: the server's (Content-Disposition), else the service's (#44), else the
/// address's; with its type's extension when it has none, or a server script's
/// (`naming::typed`: `abc123` sent as an APK is `abc123.apk`).
pub(super) fn name_for(
    headers: &HeaderMap,
    url: &Url,
    unlocked: Option<&crate::unlock::Unlocked>,
) -> String {
    let cd = header_text(headers, header::CONTENT_DISPOSITION);
    let name = match (&cd, unlocked.and_then(|u| u.file_name.as_deref())) {
        (None, Some(name)) if !name.trim().is_empty() => naming::sanitize(name),
        _ => naming::file_name(cd.as_deref(), url),
    };
    let mime = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok());
    naming::sanitize(&naming::typed(&name, mime))
}

/// `opts.unlocker`'s direct link for `url` (#44), noted in the event log (never the link
/// itself): None without an unlocker, for a form's POST, or when the service declines the host.
pub(super) async fn unlock_origin(
    opts: &Options,
    url: &Url,
    shared: Option<&Shared>,
    cancel: &CancellationToken,
) -> Result<Option<crate::unlock::Unlocked>, Error> {
    let Some(u) = &opts.unlocker else {
        return Ok(None);
    };
    if opts.post.is_some() || !matches!(url.scheme(), "http" | "https") {
        return Ok(None);
    }
    unlock_noted(u, url, shared, cancel)
        .await
        .map_err(|fault| Error::Refused(u.refusal(fault)))
}

/// A link that is a site's page whose button gives the file (`sites::reader`): asked as a
/// service account is, unless one takes the link already.
pub(super) fn read_by_site(opts: &mut Options, url: &Url) {
    if opts.unlocker.is_none() && opts.post.is_none() {
        opts.unlocker = crate::sites::reader(url, opts);
    }
}

/// `u`'s link for `url`, its waits told in the event log and the list's status ("40% at
/// TorBox") meanwhile, and the link it gave noted (never the link itself).
pub(super) async fn unlock_noted(
    u: &Arc<dyn crate::unlock::Unlocker>,
    url: &Url,
    shared: Option<&Shared>,
    cancel: &CancellationToken,
) -> Result<Option<crate::unlock::Unlocked>, crate::unlock::ServiceFault> {
    let note = |s: String, progress: Option<f32>| {
        if let Some(sh) = shared {
            sh.event(s);
            sh.view.lock().unwrap().at_service = Some((u.name().to_owned(), progress));
        }
    };
    let out = u.unlock(url, &note, cancel).await;
    if let Some(sh) = shared {
        sh.view.lock().unwrap().at_service = None;
        if let Ok(Some(x)) = &out {
            sh.event(u.noted(x));
        }
    }
    out
}
