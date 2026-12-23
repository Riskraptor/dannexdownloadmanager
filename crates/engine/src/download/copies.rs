//! One file on several servers of a site, each with a date or an ETag of its own: the machines of
//! a CDN that were given the file at different times, a cluster that writes its tags from each
//! disk. `If-Range` then takes every one of them but the first for another version of the file,
//! and sends it whole.
//!
//! Such an answer of the same length is looked into before it is called a change: a few places
//! that are on disk already are asked of the server again and compared. Equal bytes: that copy's
//! date and ETag are noted beside the file's own (`Validators::copies`, kept for a resume) and the
//! download goes on with all of them; from then on each answer's own date and ETag are looked at,
//! as `If-Range` can name one only. Different bytes, or a date after the download's start: the file
//! changed.

use super::*;

/// How many places are compared, and the bytes of each (less when less is on disk).
const PLACES: usize = 3;
const PLACE: u64 = 16 << 10;
/// The least on disk in one piece that says anything.
const LEAST: u64 = 1 << 10;

/// What an answer says its copy of the file is.
pub(super) fn tag_of(h: &HeaderMap) -> CopyTag {
    let own = |name| header_str(h, name).map(|v| v.trim().to_owned());
    CopyTag {
        etag: own(header::ETAG),
        modified: own(header::LAST_MODIFIED),
    }
}

/// How a whole answer to a request for a part, held to the file's version (`held`: an `If-Range`
/// went with it), differs from the file being downloaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Differs {
    /// It doesn't, or nothing in it tells.
    No,
    /// The same length under another date or ETag: another server's copy, or another file.
    Tag,
    /// Another length too: the file changed.
    Length,
}

pub(super) fn differs(v: &Validators, held: bool, size: u64, head: &Head) -> Differs {
    let tag = tag_of(&head.headers);
    if !held || tag == CopyTag::default() || v.knows(&tag) {
        return Differs::No;
    }
    match head.len {
        Some(n) if n == size => Differs::Tag,
        Some(_) => Differs::Length,
        None => Differs::No,
    }
}

/// Compares the copy of the file whose answer had `headers` with the bytes on disk. Ok: the same
/// file, noted. `FileChanged`: its bytes differ. With nothing on disk yet, an error that asks
/// again a little later.
pub(super) async fn prove(
    ctx: &Ctx,
    id: WorkerId,
    target: &Target,
    headers: &HeaderMap,
) -> Result<(), Error> {
    let theirs = tag_of(headers);
    // One connection at a time: the others find the copy noted.
    let _one = cancellable(&ctx.cancel, async { Ok(ctx.comparing.lock().await) }).await?;
    {
        let v = ctx.validators.lock().unwrap();
        if v.knows(&theirs) {
            return Ok(());
        }
        if v.replaced_since(&theirs, header_str(headers, header::DATE)) {
            return Err(Error::FileChanged);
        }
    }
    let places = {
        let foreign = ctx.sources.foreign_ranges();
        let written = ctx.shared.with_planner(|p| p.save());
        let written: Vec<(u64, u64)> = written.iter().map(|s| (s.start, s.cursor)).collect();
        let own = without(&written, &foreign);
        use rand::SeedableRng;
        let mut rng = rand::rngs::StdRng::from_os_rng();
        crate::sources::proof::spot_windows(&own, PLACES, PLACE, &mut rng)
    };
    if places.is_empty() {
        return Err(Error::RangesUnavailable);
    }
    let mut seen = vec![theirs];
    for (from, to) in places {
        let (head, mut body) = ask(ctx, id, target, from, to, None).await?;
        match head.status {
            StatusCode::PARTIAL_CONTENT => {}
            s if matches!(s.as_u16(), 429 | 503) => {
                return Err(Error::Throttled(s, retry_after(&head.headers)));
            }
            StatusCode::OK => return Err(whole_for_a_part(ctx)),
            s => return Err(Error::Status(s)),
        }
        let (start, _, total) = parse_content_range(&head.headers)?;
        if start != from || total.is_some_and(|t| t != ctx.size) {
            return Err(Error::FileChanged);
        }
        let wanted = (to - from) as usize;
        let mut theirs = Vec::with_capacity(wanted);
        while theirs.len() < wanted {
            let more = cancellable(&ctx.cancel, async {
                match tokio::time::timeout(ctx.opts.read_timeout, body.chunk()).await {
                    Ok(chunk) => chunk,
                    Err(_) => Err(silent_error()),
                }
            });
            match more.await? {
                Some(chunk) => theirs.extend_from_slice(&chunk),
                None => return Err(Error::ShortBody),
            }
        }
        let file = ctx.file.clone();
        let ours = beside(move || read_at(&file, from, wanted)).await??;
        if ours[..] != theirs[..wanted] {
            return Err(Error::FileChanged);
        }
        seen.push(tag_of(&head.headers));
    }
    let first = {
        let mut v = ctx.validators.lock().unwrap();
        let first = v.copies.is_empty();
        v.learn(seen);
        first
    };
    if first {
        ctx.shared.event(
            "The site's servers give the file different dates or tags, but the same bytes: \
             going on",
        );
    }
    Ok(())
}

/// A whole answer where a part was asked for: an edge that missed the range this time, or a server
/// that sends no parts at all.
pub(super) fn whole_for_a_part(ctx: &Ctx) -> Error {
    if ctx.ranges.load(Ordering::SeqCst) == RANGES_YES {
        return Error::RangesUnavailable;
    }
    ctx.learn_ranges(false);
    Error::NoRanges
}

/// The pieces of `ranges` (`[from, to)`, in order) outside `holes`, of at least `LEAST` bytes.
fn without(ranges: &[(u64, u64)], holes: &[(u64, u64)]) -> Vec<(u64, u64)> {
    let holes = crate::sources::proof::merged(holes.to_vec());
    let mut out = Vec::new();
    for &(from, to) in ranges {
        let mut at = from;
        for &(a, b) in holes.iter().filter(|(a, b)| *a < to && *b > from) {
            if a > at {
                out.push((at, a));
            }
            at = at.max(b);
        }
        if to > at {
            out.push((at, to));
        }
    }
    out.retain(|(a, b)| b - a >= LEAST);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(len: Option<u64>, etag: Option<&str>, modified: Option<&str>) -> Head {
        let mut headers = HeaderMap::new();
        for (name, v) in [(header::ETAG, etag), (header::LAST_MODIFIED, modified)] {
            if let Some(v) = v {
                headers.insert(name, v.parse().unwrap());
            }
        }
        Head {
            url: "https://files.example/a.zip".parse().unwrap(),
            status: StatusCode::OK,
            headers,
            len,
        }
    }

    const MONDAY: &str = "Mon, 02 Mar 2026 10:00:00 GMT";
    const FRIDAY: &str = "Fri, 06 Mar 2026 10:00:00 GMT";

    #[test]
    fn another_date_is_looked_into_and_another_length_is_a_change() {
        let mut v = Validators {
            etag: Some("\"a\"".into()),
            last_modified: Some(MONDAY.into()),
            ..Validators::default()
        };
        let d = |v: &Validators, h: &Head| differs(v, true, 100, h);
        assert_eq!(
            d(&v, &head(Some(100), Some("\"a\""), Some(MONDAY))),
            Differs::No
        );
        let other = head(Some(100), Some("\"b\""), Some(FRIDAY));
        assert_eq!(d(&v, &other), Differs::Tag);
        assert_eq!(
            d(&v, &head(Some(99), Some("\"b\""), Some(FRIDAY))),
            Differs::Length
        );
        // Nothing to tell by: no date, no tag, no length, or no version asked for.
        assert_eq!(d(&v, &head(Some(100), None, None)), Differs::No);
        assert_eq!(d(&v, &head(None, Some("\"b\""), None)), Differs::No);
        assert_eq!(differs(&v, false, 100, &other), Differs::No);
        // Compared once, it is one of the file's copies; a third one isn't.
        v.learn([tag_of(&other.headers)]);
        assert_eq!(d(&v, &other), Differs::No);
        assert_eq!(v.if_range(None), None, "If-Range can name one copy only");
        assert_eq!(
            d(&v, &head(Some(100), Some("\"c\""), Some(FRIDAY))),
            Differs::Tag
        );
    }

    #[test]
    fn only_what_the_site_itself_sent_is_compared() {
        let written = [(0, 10_000), (20_000, 20_500), (30_000, 50_000)];
        assert_eq!(without(&written, &[]), [(0, 10_000), (30_000, 50_000)]);
        let foreign = [(35_000, 40_000), (9_500, 12_000), (49_500, 60_000)];
        assert_eq!(
            without(&written, &foreign),
            [(0, 9_500), (30_000, 35_000), (40_000, 49_500)]
        );
    }
}
