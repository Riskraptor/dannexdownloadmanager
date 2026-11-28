//! One download's search for other servers (`run`), in the background while it downloads from its
//! main address: candidates from the server's headers and its redirects, a known mirror
//! network's list, a Metalink beside the file, this DDM's other downloads and the plugged-in
//! finders; the file's hash where its project publishes one; then the candidates the user's
//! country first, a few looked at together (`probe`), the ones proven the same file
//! (`proof::verdict`) given one by one as they are (`Ask::early`), the quickest to answer first.

use std::collections::HashSet;
use std::time::Duration;

use rand::SeedableRng;
use reqwest::Client;
use reqwest::header::{self, HeaderMap};
use url::Url;

use super::proof::{self, Basis};
use super::{Candidate, FileFacts, Found, Origin, fetch, known, links, networks, probe};
use crate::download::Options;
use crate::verify::{Hash, Pieces};

/// The most candidates looked at.
const PROBE_MOST: usize = 6;

/// The most proven servers given back (the download uses a few, the others wait).
const PROVEN_MOST: usize = 8;

/// The longest a plugged-in finder may take.
const FIND_TIME: Duration = Duration::from_secs(5);

/// Samples compared with the main server.
const SAMPLES: usize = 2;

/// What the main server already sent, read from the disk: `n` windows of `len` bytes at random
/// places among them (each offset and its bytes), when there are enough.
pub(crate) type DiskSamples =
    std::sync::Arc<dyn Fn(usize, u64) -> Option<Vec<(u64, Vec<u8>)>> + Send + Sync>;

/// What the main server already sent at these offsets, `len` bytes each, read from the disk:
/// None unless all of them are there.
pub(crate) type DiskAt = std::sync::Arc<dyn Fn(&[u64], u64) -> Option<Vec<Vec<u8>>> + Send + Sync>;

/// The main server, to compare samples with: what it already sent (`disk`: a server that
/// allows few connections has none free to answer them; `disk_at`, at chosen places), else
/// asked of it with the download's own client, address and headers, and the validator its
/// range requests send (`If-Range`).
pub(crate) struct Main {
    pub(crate) disk: Option<DiskSamples>,
    pub(crate) disk_at: Option<DiskAt>,
    pub(crate) client: Client,
    pub(crate) url: Url,
    pub(crate) headers: HeaderMap,
    pub(crate) if_range: Option<String>,
}

/// What one download's search starts from.
pub(crate) struct Ask {
    /// The download's options: its proxy, DNS, adapter, User-Agent, finders.
    pub(crate) opts: Options,
    pub(crate) facts: FileFacts,
    /// The address the user gave and its headers, when the first request was redirected: the
    /// redirects are walked again to read their headers.
    pub(crate) walk_from: Option<(Url, HeaderMap)>,
    /// The first answer's headers (its own server's).
    pub(crate) first: HeaderMap,
    pub(crate) main: Main,
    /// A whole-file hash or piece hashes were known before.
    pub(crate) hashed: bool,
    /// Addresses already in use (the main address, a Metalink's mirrors): not looked at again.
    pub(crate) skip: Vec<Url>,
    /// Where the file's hashes and each proven server go as soon as they are known (the report
    /// has them too, at the end).
    pub(crate) early: Option<tokio::sync::mpsc::UnboundedSender<Early>>,
}

/// What a search gives as soon as it knows it (`Ask::early`).
#[derive(Debug)]
pub(crate) enum Early {
    /// The file's hash and piece hashes found (or none), before any server.
    Hashes(Option<Hash>, Option<Pieces>),
    Proven(Box<Proven>),
}

/// A candidate proven the same file (in the order they prove it: the quickest to answer first).
#[derive(Clone, Debug)]
pub(crate) struct Proven {
    pub(crate) cand: Candidate,
    /// How long its answers take, and what one connection received in its probe.
    pub(crate) setup: Duration,
    pub(crate) speed: u64,
}

/// What a search found.
#[derive(Debug)]
pub(crate) struct Report {
    /// In the order they were proven.
    pub(crate) proven: Vec<Proven>,
    /// The file's hash and piece hashes, when an authority published them.
    pub(crate) hash: Option<Hash>,
    pub(crate) pieces: Option<Pieces>,
    /// What proves the servers (candidates named later are proven the same way).
    pub(crate) basis: Basis,
    /// What happened, for the download's log.
    pub(crate) notes: Vec<String>,
}

impl Default for Report {
    fn default() -> Self {
        Report {
            proven: Vec::new(),
            hash: None,
            pieces: None,
            basis: Basis::Samples,
            notes: Vec::new(),
        }
    }
}

/// The options a candidate's connections are made with: the download's, but trusting only the
/// authorities it brings when it brings some (another DDM's: its connections carry that pair's
/// token), and no proxy for one on the local network.
pub(crate) fn own_options(opts: &Options, c: &Candidate) -> Options {
    if c.roots.is_empty() && !c.local {
        return opts.clone();
    }
    let mut o = opts.clone();
    o.trust_only = c.roots.clone();
    if c.local {
        o.proxy = crate::download::Proxy::None;
    }
    o
}

/// Keeps the stronger of two hashes.
fn better(have: &mut Option<Hash>, new: Option<Hash>) {
    if let Some(n) = new
        && have
            .as_ref()
            .is_none_or(|h| links::strength(n.algo) > links::strength(h.algo))
    {
        *have = Some(n);
    }
}

fn place(u: &Url) -> String {
    let host = u.host_str().unwrap_or("?");
    match u.port() {
        Some(p) => format!("{host}:{p}"),
        None => host.to_owned(),
    }
}

/// Searches, probes and proves (see the module).
pub(crate) async fn run(ask: &Ask) -> Report {
    let mut r = Report::default();
    let facts = &ask.facts;
    let final_url = &facts.final_url;
    let main_https = final_url.scheme() == "https";
    let mut cands: Vec<Candidate> = Vec::new();
    let mut hops = vec![facts.url.clone()];
    // The built-in ways, when other servers are asked for (`Options::multi_source`); the
    // plugged-in finders whatever it says.
    if ask.opts.multi_source {
        builtin(ask, &mut r, &mut cands, &mut hops).await;
    } else {
        hops.push(final_url.clone());
    }
    // Plugged-in finders.
    let facts_now = FileFacts {
        hash: facts.hash.clone().or_else(|| r.hash.clone()),
        ..facts.clone()
    };
    for f in &ask.opts.finders {
        if let Ok(found) = tokio::time::timeout(FIND_TIME, f.find(&facts_now)).await {
            if !found.candidates.is_empty() {
                r.notes.push(format!(
                    "{}: {} server(s) with this file",
                    f.name(),
                    found.candidates.len()
                ));
            }
            cands.extend(found.candidates);
            better(&mut r.hash, found.hash);
            if r.pieces.is_none() {
                r.pieces = found.pieces.filter(|p| p.fits(facts.size));
            }
        }
    }

    let hashed = ask.hashed || r.hash.is_some() || r.pieces.is_some();
    let basis = if hashed { Basis::Hash } else { Basis::Samples };
    r.basis = basis;
    let cands = tidy(cands, &ask.skip, &hops, facts, basis, main_https);
    if cands.is_empty() {
        return r;
    }
    r.notes.push(format!(
        "Looking at {} other server(s) with this file",
        cands.len()
    ));
    // The whole-file candidates are compared at the same places; one that holds only parts of
    // the file at places of its own (`look`).
    let whole = cands.iter().any(|c| c.holds().is_none());
    let (offsets, main) = if whole {
        main_bytes(&ask.main, facts.size, basis == Basis::Samples).await
    } else {
        (Vec::new(), None)
    };
    if whole && main.is_none() && basis == Basis::Samples && cands.iter().all(|c| c.have.is_none())
    {
        r.notes.push(
            "The main server didn't answer the comparison: other servers not used".to_owned(),
        );
        return r;
    }
    // The file's hashes first: what proves the servers that follow.
    if let Some(tx) = &ask.early {
        let _ = tx.send(Early::Hashes(r.hash.clone(), r.pieces.clone()));
    }
    // Looked at together; each one proven is given at once (`Ask::early`), the quickest to
    // answer first, without waiting for the slowest.
    let mut looks: futures::stream::FuturesUnordered<_> = cands
        .iter()
        .map(|c| {
            let (offsets, main) = (&offsets, main.as_deref());
            async move { (c, look(ask, basis, c, offsets, main).await) }
        })
        .collect();
    let mut refused = Vec::new();
    while let Some((c, p)) = futures::StreamExt::next(&mut looks).await {
        let p = match p {
            Ok(p) => p,
            Err(why) => {
                refused.push(format!("{}: {why}", shown(c)));
                continue;
            }
        };
        if r.proven.len() >= PROVEN_MOST {
            continue;
        }
        if let Some(tx) = &ask.early {
            let _ = tx.send(Early::Proven(Box::new(p.clone())));
        }
        r.proven.push(p);
    }
    for line in refused.iter().take(3) {
        r.notes.push(format!("Other server {line}; not used"));
    }
    if refused.len() > 3 {
        r.notes.push(format!(
            "{} more other server(s) not used",
            refused.len() - 3
        ));
    }
    r
}

/// The built-in ways of finding other servers (see the module): the answers' headers, a mirror
/// network's list, a Metalink beside the file, this DDM's other downloads. Their candidates go
/// into `cands`, the redirects' addresses into `hops`, the file's hashes into `r`.
async fn builtin(ask: &Ask, r: &mut Report, cands: &mut Vec<Candidate>, hops: &mut Vec<Url>) {
    let facts = &ask.facts;
    let final_url = &facts.final_url;
    let main_https = final_url.scheme() == "https";
    // A hash counts from an answer over https, or when the main address is plain http itself
    // (then nothing is safer than what it sends anyway).
    let trusted = |u: &Url| u.scheme() == "https" || !main_https;
    let mut metas = Vec::new();
    // The first answer's own headers.
    let first = links::all(&ask.first, final_url);
    cands.extend(links::duplicates(&first));
    metas.extend(links::metalinks(&first));
    if trusted(final_url) {
        better(&mut r.hash, links::hash_of(&ask.first));
    }
    // The redirects again, each one's headers.
    if let Some((from, headers)) = &ask.walk_from {
        let walked = fetch::walk(&ask.opts, from, headers).await;
        // Where the redirects ended this time, when it is another server than the download's
        // (a redirector picks one per request): it vouches for that one too.
        let chosen = walked
            .last()
            .map(|(u, _)| u.clone())
            .filter(|l| walked.len() > 1 && l.host_str() != final_url.host_str());
        for (url, h) in &walked {
            let ls = links::all(h, url);
            cands.extend(links::duplicates(&ls));
            metas.extend(links::metalinks(&ls));
            if trusted(url) {
                better(&mut r.hash, links::hash_of(h));
            }
            if chosen.as_ref() != Some(url) {
                hops.push(url.clone());
            }
        }
        if let Some(last) = chosen {
            cands.push(Candidate::new(last, Origin::Duplicate));
        }
    }
    hops.push(final_url.clone());

    // A known mirror network.
    if let Some(plan) = networks::plan(hops) {
        metas.extend(plan.metalink.clone());
        let listed = match &plan.list {
            Some(list) => fetch::list(&ask.opts, list).await,
            None => Some(String::new()),
        };
        if let Some(text) = listed {
            let found = networks::candidates(&plan, &text, final_url.scheme());
            if !found.is_empty() {
                r.notes.push(format!(
                    "{}: {} server(s) with this file listed",
                    plan.network,
                    found.len()
                ));
            }
            cands.extend(found);
        }
        if r.hash.is_none()
            && !cands.is_empty()
            && let Some(file) = plan.hash_file.as_ref().filter(|u| trusted(u))
            && let Some(text) = fetch::text(&ask.opts, file, 1 << 20).await
            && let Some(h) = networks::hash_in(&text, &facts.name)
        {
            r.notes
                .push(format!("The file's {} from {}", h.algo.name(), place(file)));
            better(&mut r.hash, Some(h));
        }
    }
    // A Metalink beside the file: mirrors, and its hashes.
    let mut seen_meta = HashSet::new();
    for m in metas
        .iter()
        .filter(|m| seen_meta.insert(m.as_str().to_owned()))
        .take(2)
    {
        if let Some(found) = metalink_beside(&ask.opts, m, facts).await {
            cands.extend(found.candidates);
            if trusted(m) {
                better(&mut r.hash, found.hash);
                if r.pieces.is_none() {
                    r.pieces = found.pieces;
                }
            }
        }
    }
    // This DDM's other downloads of the same file.
    cands.extend(known::lookup(
        &facts.name,
        facts.size,
        final_url.host_str().unwrap_or(""),
    ));
}

/// How a candidate is named in the log: its label (a peer's computer name), else its place.
fn shown(c: &Candidate) -> String {
    c.label.clone().unwrap_or_else(|| place(&c.url))
}

/// A candidate named after the search (`Finder::later`), proven as the search's were (`basis`):
/// probed, compared with the main server where it needs to be. Err: why it isn't used.
pub(crate) async fn prove(ask: &Ask, basis: Basis, c: &Candidate) -> Result<Proven, String> {
    let (offsets, main) = if c.holds().is_none() {
        main_bytes(&ask.main, ask.facts.size, basis == Basis::Samples).await
    } else {
        (Vec::new(), None)
    };
    look(ask, basis, c, &offsets, main.as_deref())
        .await
        .map_err(|why| format!("Other server {}: {why}; not used", shown(c)))
}

/// One candidate looked at (`probe`) and judged (`proof::verdict`): at the whole-file
/// candidates' places (`offsets`, the main server's bytes there `main`), or, when it holds only
/// parts of the file, at random places inside them, compared with the main server's bytes there.
async fn look(
    ask: &Ask,
    basis: Basis,
    c: &Candidate,
    offsets: &[u64],
    main: Option<&[Vec<u8>]>,
) -> Result<Proven, &'static str> {
    let facts = &ask.facts;
    let main_https = facts.final_url.scheme() == "https";
    let opts = own_options(&ask.opts, c);
    let client = crate::download::http_client(&opts, &c.url).map_err(|_| "no answer")?;
    let own;
    let (offsets, main) = match c.holds() {
        None => (offsets.to_vec(), main),
        Some(held) => {
            let len = probe::SAMPLE.min(facts.size);
            let usable: Vec<(u64, u64)> = held.into_iter().filter(|(a, b)| b - a >= len).collect();
            let windows = {
                let mut rng = rand::rngs::StdRng::from_os_rng();
                proof::spot_windows(&usable, SAMPLES, len, &mut rng)
            };
            if windows.is_empty() {
                return Err("it holds too little of the file yet");
            }
            let offs: Vec<u64> = windows.iter().map(|(a, _)| *a).collect();
            own = match basis {
                Basis::Samples => main_at(&ask.main, &offs, facts.size).await,
                Basis::Hash => None,
            };
            (offs, own.as_deref())
        }
    };
    let p = probe::probe(&client, &c.url, &c.headers, facts.size, &offsets, main)
        .await
        .ok_or("no answer")?;
    proof::verdict(basis, facts.size, main_https, c.needs_hash, &p.checked)?;
    Ok(Proven {
        cand: c.clone(),
        setup: p.setup,
        speed: p.speed,
    })
}

/// The main server's bytes at `offsets` (`probe::SAMPLE` each): what it already sent, from the
/// disk, when all of them are there (`Main::disk_at`); else asked of it.
async fn main_at(main: &Main, offsets: &[u64], size: u64) -> Option<Vec<Vec<u8>>> {
    if let Some(d) = main.disk_at.clone() {
        let offs = offsets.to_vec();
        let len = probe::SAMPLE.min(size);
        if let Ok(Some(bytes)) = tokio::task::spawn_blocking(move || d(&offs, len)).await {
            return Some(bytes);
        }
    }
    probe::main_samples(
        &main.client,
        &main.url,
        &main.headers,
        main.if_range.as_deref(),
        offsets,
        size,
    )
    .await
}

/// How long the comparison waits for the main server's bytes on the disk when it doesn't
/// answer them itself (a server whose few connections are all taken).
const DISK_WAIT: Duration = Duration::from_secs(4);

/// The main server's bytes at `SAMPLES` places of the file (`size` bytes) and those places:
/// what it already sent, from the disk, when it has sent enough; else asked of it at random
/// places; when it doesn't answer and the comparison is `needed` (no hash), from the disk again
/// as soon as there is enough (within `DISK_WAIT`). None: no comparison possible.
async fn main_bytes(main: &Main, size: u64, needed: bool) -> (Vec<u64>, Option<Vec<Vec<u8>>>) {
    let from_disk = || async {
        let d = main.disk.clone()?;
        let found = tokio::task::spawn_blocking(move || d(SAMPLES, probe::SAMPLE))
            .await
            .ok()
            .flatten()?;
        let offsets: Vec<u64> = found.iter().map(|(o, _)| *o).collect();
        Some((
            offsets,
            found.into_iter().map(|(_, b)| b).collect::<Vec<_>>(),
        ))
    };
    if let Some((offsets, bytes)) = from_disk().await {
        return (offsets, Some(bytes));
    }
    let offsets = {
        let mut rng = rand::rngs::StdRng::from_os_rng();
        proof::sample_offsets(size, probe::SAMPLE, SAMPLES, &mut rng)
    };
    let asked = probe::main_samples(
        &main.client,
        &main.url,
        &main.headers,
        main.if_range.as_deref(),
        &offsets,
        size,
    )
    .await;
    if asked.is_some() || main.disk.is_none() || !needed {
        return (offsets, asked);
    }
    let until = tokio::time::Instant::now() + DISK_WAIT;
    while tokio::time::Instant::now() < until {
        tokio::time::sleep(Duration::from_millis(250)).await;
        if let Some((offsets, bytes)) = from_disk().await {
            return (offsets, Some(bytes));
        }
    }
    (offsets, None)
}

/// The candidates worth a look, in the order they are looked at: http(s) only, each address once,
/// none on a server already in use (the main one, a hop, `skip`), none that can't be proven
/// (plain http while the main address is https, without a hash), the user's country first,
/// then the file's own server's word, then their priority; at most `PROBE_MOST`.
fn tidy(
    cands: Vec<Candidate>,
    skip: &[Url],
    hops: &[Url],
    facts: &FileFacts,
    basis: Basis,
    main_https: bool,
) -> Vec<Candidate> {
    let busy: HashSet<String> = skip
        .iter()
        .chain(hops.iter().skip(1))
        .chain(std::iter::once(&facts.final_url))
        .map(place)
        .collect();
    let mut seen = HashSet::new();
    let mut out: Vec<Candidate> = cands
        .into_iter()
        .filter(|c| matches!(c.url.scheme(), "http" | "https") && c.url.host_str().is_some())
        .filter(|c| !busy.contains(&place(&c.url)))
        .filter(|c| basis == Basis::Hash || !c.needs_hash)
        .filter(|c| basis == Basis::Hash || !main_https || c.url.scheme() == "https")
        .filter(|c| seen.insert(place(&c.url)))
        .collect();
    let home = facts.country.as_deref();
    out.sort_by_key(|c| {
        (
            !(home.is_some() && c.country.as_deref() == home),
            c.origin.rank(),
            c.priority,
        )
    });
    out.truncate(PROBE_MOST);
    out
}

/// The Metalink at `url`, for the file of `facts`' size (and name, when it describes several):
/// its sources and hashes.
async fn metalink_beside(opts: &Options, url: &Url, facts: &FileFacts) -> Option<Found> {
    let text = fetch::text(opts, url, fetch::TEXT_MOST).await?;
    let m = crate::metalink::parse_bytes(text.as_bytes(), url).ok()?;
    let sized: Vec<_> = m
        .files
        .iter()
        .filter(|f| f.size == Some(facts.size))
        .collect();
    let file = match sized.as_slice() {
        [only] => *only,
        many => *many.iter().find(|f| {
            f.name
                .as_deref()
                .and_then(|n| n.rsplit('/').next())
                .is_some_and(|n| n == facts.name)
        })?,
    };
    Some(Found {
        candidates: file
            .sources
            .iter()
            .map(|s| Candidate {
                priority: s.priority,
                country: s.location.as_deref().and_then(links::country_code),
                ..Candidate::new(s.url.clone(), Origin::Described)
            })
            .collect(),
        hash: file.checksum.clone(),
        pieces: file.pieces.clone().filter(|p| p.fits(facts.size)),
    })
}

/// Whether a download's first request carried a login or cookies: its redirects aren't walked
/// again (a session's link isn't a mirror network's, and asking it again may count).
pub(crate) fn private(headers: &HeaderMap) -> bool {
    headers.contains_key(header::COOKIE) || headers.contains_key(header::AUTHORIZATION)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(url: &str, origin: Origin, priority: u32, country: Option<&str>) -> Candidate {
        Candidate {
            priority,
            country: country.map(str::to_owned),
            ..Candidate::new(url.parse().unwrap(), origin)
        }
    }

    fn facts() -> FileFacts {
        FileFacts {
            url: "https://get.example/f.iso".parse().unwrap(),
            final_url: "https://main.example/pub/f.iso".parse().unwrap(),
            name: "f.iso".into(),
            size: 10 << 20,
            hash: None,
            country: Some("DE".into()),
            etag: None,
            modified: None,
        }
    }

    #[test]
    fn candidates_are_tidied_and_ordered() {
        let hops: Vec<Url> = vec![
            "https://get.example/f.iso".parse().unwrap(),
            "https://redirector.example/f.iso".parse().unwrap(),
            "https://main.example/pub/f.iso".parse().unwrap(),
        ];
        let cands = vec![
            cand("https://net1.example/f.iso", Origin::Network, 0, None),
            cand("http://plain.example/f.iso", Origin::Duplicate, 1, None),
            cand("https://main.example/other/f.iso", Origin::Network, 0, None),
            cand(
                "https://redirector.example/x/f.iso",
                Origin::Duplicate,
                0,
                None,
            ),
            cand("https://dup.example/f.iso", Origin::Duplicate, 2, None),
            cand("https://de.example/f.iso", Origin::Network, 9, Some("DE")),
            cand("https://net1.example/again/f.iso", Origin::Network, 1, None),
            cand("ftp://ftp.example/f.iso", Origin::Duplicate, 0, None),
        ];
        let got = tidy(cands.clone(), &[], &hops, &facts(), Basis::Samples, true);
        let hosts: Vec<_> = got.iter().map(|c| c.url.host_str().unwrap()).collect();
        assert_eq!(hosts, vec!["de.example", "dup.example", "net1.example"]);
        // With a hash, plain http mirrors are fine (the hash checks them).
        let with = tidy(cands, &[], &hops, &facts(), Basis::Hash, true);
        assert!(with.iter().any(|c| c.url.scheme() == "http"));
        // A peer needs the hash.
        let mut peer = cand("https://192.168.1.5:8000/f.iso", Origin::Peer, 0, None);
        peer.needs_hash = true;
        assert!(
            tidy(
                vec![peer.clone()],
                &[],
                &hops,
                &facts(),
                Basis::Samples,
                true
            )
            .is_empty()
        );
        assert_eq!(
            tidy(vec![peer], &[], &hops, &facts(), Basis::Hash, true).len(),
            1
        );
    }

    /// A candidate that brings its own authority (another DDM, whose requests carry its pair's
    /// token) is trusted by that authority alone: a server whose certificate comes from any
    /// other is refused, even one the download itself trusts.
    #[tokio::test]
    async fn a_peer_is_trusted_by_its_own_authority_alone() {
        let lab = mdm_labserver::LabServer::start(mdm_labserver::Config {
            tls: true,
            ..Default::default()
        })
        .await
        .unwrap();
        let lab_ca = lab.ca_der().unwrap();
        let url: Url = lab.url("/gen/16K?seed=1").parse().unwrap();
        let opts = Options {
            extra_roots: vec![lab_ca.clone()],
            ..Options::default()
        };
        let other_ca = {
            let mut p = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
            p.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
            let key = rcgen::KeyPair::generate().unwrap();
            p.self_signed(&key).unwrap().der().to_vec()
        };
        let get = |o: Options| {
            let url = url.clone();
            async move {
                crate::download::http_client(&o, &url)
                    .unwrap()
                    .get(url)
                    .send()
                    .await
            }
        };
        assert!(get(opts.clone()).await.is_ok(), "the download trusts it");
        let peer = |roots| Candidate {
            roots,
            local: true,
            ..Candidate::new(url.clone(), Origin::Peer)
        };
        assert!(
            get(own_options(&opts, &peer(vec![other_ca])))
                .await
                .is_err(),
            "a peer's connection trusts its authority alone"
        );
        assert!(get(own_options(&opts, &peer(vec![lab_ca]))).await.is_ok());
    }

    #[test]
    fn the_stronger_hash_stays() {
        let md5 = Hash {
            algo: crate::verify::Algo::Md5,
            value: vec![0; 16],
        };
        let sha = Hash {
            algo: crate::verify::Algo::Sha256,
            value: vec![1; 32],
        };
        let mut h = None;
        better(&mut h, Some(md5.clone()));
        better(&mut h, Some(sha.clone()));
        better(&mut h, Some(md5));
        assert_eq!(h, Some(sha));
        let mut cookie = HeaderMap::new();
        cookie.insert(header::COOKIE, "a=1".parse().unwrap());
        assert!(private(&cookie));
        assert!(!private(&HeaderMap::new()));
    }

    /// The search alone for real files (no download): what each finds, proves and why not.
    /// `cargo test -p mdm-engine --lib real_searches -- --ignored --nocapture`. Polite: the
    /// redirects walked with HEAD, a list or a Metalink, two 16 KiB ranges per candidate.
    #[tokio::test]
    #[ignore = "real network"]
    async fn real_searches() {
        let files = [
            // MirrorCache: the Metalink beside it.
            (
                "https://download.opensuse.org/distribution/leap/15.6/repo/oss/noarch/arphic-bkai00mp-fonts-20001125-1.21.noarch.rpm",
                4_933_788u64,
            ),
            // mirrorbits: ?mirrorlist and ?sha256 on the redirector.
            (
                "https://download.videolan.org/pub/videolan/vlc/3.0.21/win64/vlc-3.0.21-win64.exe",
                0,
            ),
        ];
        let opts = Options::default();
        for (url, size) in files {
            let url: Url = url.parse().unwrap();
            // Where it leads and its size, as the download's first request learns them.
            let client = crate::download::http_client(&opts, &url).unwrap();
            let first = client
                .get(url.clone())
                .header(header::RANGE, "bytes=0-0")
                .send()
                .await
                .unwrap();
            let final_url = first.url().clone();
            let total = crate::download::parse_content_range(first.headers())
                .ok()
                .and_then(|(_, _, t)| t)
                .unwrap_or(size);
            let name = final_url.path().rsplit('/').next().unwrap().to_owned();
            let ask = Ask {
                opts: opts.clone(),
                facts: FileFacts {
                    url: url.clone(),
                    final_url: final_url.clone(),
                    name,
                    size: total,
                    hash: None,
                    country: None,
                    etag: None,
                    modified: None,
                },
                walk_from: Some((url.clone(), HeaderMap::new())),
                first: first.headers().clone(),
                main: Main {
                    disk: None,
                    disk_at: None,
                    client,
                    url: final_url.clone(),
                    headers: HeaderMap::new(),
                    if_range: None,
                },
                hashed: false,
                skip: vec![final_url.clone()],
                early: None,
            };
            let started = std::time::Instant::now();
            let r = run(&ask).await;
            println!(
                "\n{url} ({total} bytes) -> {final_url}, {:?}",
                started.elapsed()
            );
            for n in &r.notes {
                println!("  {n}");
            }
            println!("  hash: {:?}", r.hash.as_ref().map(|h| h.display()));
            println!("  pieces: {:?}", r.pieces.as_ref().map(|p| p.count()));
            for p in &r.proven {
                println!("  proven: {} ({:?}, {} B/s)", p.cand.url, p.setup, p.speed);
            }
        }
    }
}
