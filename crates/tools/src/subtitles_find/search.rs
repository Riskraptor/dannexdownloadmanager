//! The providers asked in parallel, each within its time (one down never holds the others), the
//! answers kept a while, then ranked; and a candidate's file got, unpacked and checked.

use super::{
    Candidate, Config, Found, Problem, Provider, Query, Subtitle, archive, cache, gestdown,
    opensubtitles, rank, text,
};

/// Provider `p`'s address in `cfg`.
fn base(cfg: &Config, p: Provider) -> Option<String> {
    match p {
        Provider::Gestdown => cfg.gestdown.clone(),
        Provider::OpenSubtitles => cfg.opensubtitles.as_ref().map(|o| o.base.clone()),
    }
}

/// Ask one provider (its answer kept, or the one kept used).
async fn one(cfg: &Config, p: Provider, q: &Query) -> Result<Vec<Candidate>, Problem> {
    let at = base(cfg, p).unwrap_or_default();
    let key = cache::key(p, &at, q);
    if let Some(kept) = cache::get(cfg.cache.as_deref(), &key) {
        return Ok(kept);
    }
    // The whole search (a show looked up, then each language) within twice one request's time.
    let work = async {
        match p {
            Provider::Gestdown => gestdown::search(cfg, &at, q).await,
            Provider::OpenSubtitles => match &cfg.opensubtitles {
                Some(os) => opensubtitles::search(cfg, os, q).await,
                None => Ok(Vec::new()),
            },
        }
    };
    let found = tokio::time::timeout(cfg.timeout * 2, work)
        .await
        .unwrap_or(Err(Problem::Unavailable))?;
    cache::put(cfg.cache.as_deref(), &key, &found);
    Ok(found)
}

/// Every provider in `cfg` asked for `q` at once; the candidates ranked ([`rank`]).
pub async fn search(cfg: &Config, q: &Query) -> Found {
    let asked = cfg.providers();
    let answers = futures::future::join_all(asked.iter().map(|p| one(cfg, *p, q))).await;
    let mut all = Vec::new();
    let mut problems = Vec::new();
    for (p, a) in asked.iter().zip(answers) {
        match a {
            Ok(v) => all.extend(v),
            Err(e) => problems.push((*p, e)),
        }
    }
    let (candidates, clear) = rank::rank(q, all);
    Found {
        candidates,
        problems,
        clear,
    }
}

/// Candidate `c`'s subtitle: downloaded, unpacked (a season pack's episode picked), converted
/// to UTF-8 and checked to be SubRip, ASS/SSA or WebVTT.
pub async fn fetch(cfg: &Config, q: &Query, c: &Candidate) -> Result<Subtitle, Problem> {
    let at = base(cfg, c.provider).ok_or(Problem::Unavailable)?;
    let bytes = match c.provider {
        Provider::Gestdown => gestdown::fetch(cfg, &at, c).await?,
        Provider::OpenSubtitles => {
            let os = cfg.opensubtitles.as_ref().ok_or(Problem::KeyRefused)?;
            opensubtitles::fetch(cfg, os, c).await?
        }
    };
    let episode = c.episode.or(q.name.episode);
    let (file, _) = archive::unpack(&bytes, episode)?;
    let (text, format) = text::subtitle_text(&file, &c.lang)?;
    Ok(Subtitle {
        text,
        format,
        lang: c.lang.clone(),
    })
}
