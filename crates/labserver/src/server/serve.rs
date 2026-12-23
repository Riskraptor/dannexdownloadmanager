//! A generated file served for one request (`/gen`, `/form`, the fake Google Drive's files): the
//! faults it is given, its headers and range, its body handed to a `Transfer`.

use super::*;

/// Serves the generated file `size`/`name` for a request whose log entry is `entry`.
pub(crate) async fn serve(
    shared: Arc<Shared>,
    mut entry: LogEntry,
    method: &Method,
    size_param: &str,
    name: Option<&str>,
    query: &str,
) -> Response {
    let n = shared.requests.fetch_add(1, Ordering::SeqCst) + 1;
    let Some(size) = content::parse_size(size_param) else {
        shared.record(entry, 404, "error");
        return (StatusCode::NOT_FOUND, "bad size\n").into_response();
    };

    // `seed` selects the content; the file params shape the headers; every other query key is
    // a fault override.
    let q = match split_query(query) {
        Ok(v) => v,
        Err(msg) => {
            shared.record(entry, 400, "error");
            return (StatusCode::BAD_REQUEST, msg).into_response();
        }
    };
    let seed = q.seed;
    let lies = shared
        .faults()
        .overridden_by(&q.faults)
        .lie_after
        .is_some_and(|k| n > k);
    // The bytes it sends: another file's once it lies (`lie_after`); its headers stay.
    let content_seed = if lies { seed.wrapping_add(1) } else { seed };
    let used_up = q.uses.is_some_and(|uses| {
        let key = format!("{}?{query}", entry.path);
        let mut served = shared.link_uses.lock().unwrap();
        let n = served.entry(key).or_insert(0);
        *n += 1;
        *n > uses
    });
    // A link with a byte budget: its counter, shared by every request for it.
    let budget = q.budget.map(|limit| {
        let key = format!("{}?{query}", entry.path);
        let mut all = shared.link_bytes.lock().unwrap();
        (all.entry(key).or_default().clone(), limit)
    });
    let spent = budget
        .as_ref()
        .is_some_and(|(served, limit)| served.load(Ordering::SeqCst) >= *limit);
    if used_up
        || spent
        || q.expires.is_some_and(|t| unix_ms() > t)
        || q.opens.is_some_and(|t| unix_ms() < t)
    {
        shared.record(entry, 403, "expired");
        return (StatusCode::FORBIDDEN, "link expired\n").into_response();
    }
    if let Some(most) = q.most
        && !entry
            .range
            .as_deref()
            .is_some_and(|r| asks_at_most(r, most))
    {
        shared.record(entry, 403, "most");
        return (StatusCode::FORBIDDEN, "ask for less\n").into_response();
    }
    let f = shared.faults().overridden_by(&q.faults);
    let (f, line) = match shared.client(entry.peer.ip()) {
        Some((own, line)) => (f.overridden_by(&own), Some(line)),
        None => (f, None),
    };
    // Its line is dead: no answer, until the client gives up or its line is set again.
    if line.as_ref().is_some_and(|l| l.dead().is_some()) {
        let changed = shared.faults_changed.notified();
        if matches!(line.as_ref().and_then(|l| l.dead()), Some(Dead::Silent)) {
            changed.await;
        }
        shared.record(entry, 0, "fault:gone");
        return Body::from_stream(futures::stream::once(async {
            Err::<Bytes, _>(io::Error::other("fault: gone"))
        }))
        .into_response();
    }

    // The bot check stands in front of the site, as Cloudflare's does: before its own checks.
    let a_program = entry.sec_fetch_mode.is_none() || entry.browser_tls == Some(false);
    if let Some(status) = f
        .refuse_programs
        .and_then(|c| StatusCode::from_u16(c).ok())
        .filter(|s| a_program && (s.is_client_error() || s.is_server_error()))
    {
        shared.record(entry, status.as_u16(), "fault:refuse_programs");
        return (status, [(header::RETRY_AFTER, "0")]).into_response();
    }
    if f.browser_only == Some(true) && a_program {
        shared.record(entry, 403, "fault:browser_only");
        return (
            StatusCode::FORBIDDEN,
            [
                ("cf-mitigated", "challenge"),
                ("content-type", "text/html; charset=UTF-8"),
            ],
            "<!DOCTYPE html><title>Just a moment...</title>\n",
        )
            .into_response();
    }
    if let Some(want) = &f.require_cookie
        && !has_cookie(entry.cookie.as_deref(), want)
    {
        shared.record(entry, 403, "fault:require_cookie");
        return (StatusCode::FORBIDDEN, format!("cookie {want} required\n")).into_response();
    }
    if let Some(want) = &f.require_referer
        && !entry
            .referer
            .as_deref()
            .is_some_and(|r| r.starts_with(want.as_str()))
    {
        shared.record(entry, 403, "fault:require_referer");
        return (StatusCode::FORBIDDEN, format!("referer {want}… required\n")).into_response();
    }
    if let Some(want) = &f.refuse_agent
        && entry
            .user_agent
            .as_deref()
            .is_some_and(|ua| ua.contains(want.as_str()))
    {
        shared.record(entry, 403, "fault:refuse_agent");
        return (StatusCode::FORBIDDEN, format!("agent {want} refused\n")).into_response();
    }
    if let Some(status) = f
        .refuse
        .and_then(|c| StatusCode::from_u16(c).ok())
        .filter(|s| s.is_client_error() || s.is_server_error())
    {
        shared.record(entry, status.as_u16(), "fault:refuse");
        return status.into_response();
    }
    if let Some(ms) = f.latency_ms {
        tokio::time::sleep(Duration::from_millis(ms)).await;
    }
    if let Some(ms) = f.range_latency_ms.filter(|_| entry.range.is_some()) {
        tokio::time::sleep(Duration::from_millis(ms)).await;
    }
    if every(n, f.fail_every) {
        shared.record(entry, 503, "fault:fail_every");
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    if f.fail_first.is_some_and(|k| n <= k) {
        shared.record(entry, 503, "fault:fail_first");
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    if f.die_after
        .is_some_and(|d| shared.sent_total.load(Ordering::SeqCst) >= d)
    {
        shared.record(entry, 503, "fault:died");
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    if f.html == Some(true) {
        shared.record(entry, 200, "fault:html");
        return (
            [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
            "<!doctype html><title>Sign in</title><form>Please sign in</form>\n",
        )
            .into_response();
    }
    let slot = {
        let mut active = shared.active.lock().unwrap();
        let slots = active.entry(entry.peer.ip()).or_default();
        if f.max_conns.is_some_and(|max| slots.len() >= max as usize) {
            entry.held = slots.iter().map(|u| u.held()).collect();
            drop(active);
            shared.record(entry, 503, "fault:max_conns");
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
        ActiveSlot::take_locked(&shared, slots, entry.peer.ip())
    };
    if f.once == Some(true) {
        let key = format!("{}?{query}", entry.path);
        if !shared.used_once.lock().unwrap().insert(key) {
            drop(slot);
            shared.record(entry, 410, "fault:once");
            return (StatusCode::GONE, "this link was already used\n").into_response();
        }
    }

    let version = f.etag_change_every.filter(|k| *k > 0).map_or(0, |k| n / k);
    let generation = version + f.copies.filter(|k| *k > 0).map_or(0, |k| n % k);
    let content_seed = match f.new_bytes {
        Some(true) => content_seed.wrapping_add(version),
        _ => content_seed,
    };
    let etag = match f.etag.as_deref() {
        Some("weak") => Some(format!("W/\"{seed:x}-{size:x}-{generation}\"")),
        Some("per-request") => Some(format!("\"{seed:x}-{size:x}-{generation}-r{n}\"")),
        Some("none") => None,
        _ => Some(format!("\"{seed:x}-{size:x}-{generation}\"")),
    };
    let last_modified =
        httpdate::fmt_http_date(UNIX_EPOCH + Duration::from_secs(1_790_000_000 + generation * 60));

    // Decide the byte range to send.
    let if_range_ok = entry
        .if_range
        .as_deref()
        .is_none_or(|v| Some(v) == etag.as_deref() || v == last_modified);
    let mut range = None;
    // A syntactically invalid Range is ignored (RFC 9110 §14.2), as is a multi-range request.
    if f.no_range != Some(true)
        && !every(n, f.no_range_every)
        && if_range_ok
        && let Some(r) = entry.range.as_deref()
        && let Ok(parsed) = http_range_header::parse_range_header(r)
    {
        match parsed.validate(size) {
            Ok(v) if v.len() == 1 => range = Some((*v[0].start(), *v[0].end() + 1)),
            Ok(_) => {}
            Err(_) => {
                drop(slot);
                shared.record(entry, 416, "error");
                let mut resp = StatusCode::RANGE_NOT_SATISFIABLE.into_response();
                resp.headers_mut().insert(
                    header::CONTENT_RANGE,
                    HeaderValue::from_str(&format!("bytes */{size}")).unwrap(),
                );
                return resp;
            }
        }
    }
    let (start, end, status) = match range {
        Some((s, e)) => (s, e, StatusCode::PARTIAL_CONTENT),
        None => (0, size, StatusCode::OK),
    };
    entry.body_start = start;
    entry.body_len = end - start;

    let file_name = q.cdstar.as_deref().or(q.cd.as_deref()).or(name);
    let content_type = match q.disposition {
        Disposition::Attachment => "application/octet-stream",
        _ => mime_type(file_name.unwrap_or("")),
    };
    let mut builder = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CONTENT_LENGTH, end - start)
        .header(header::LAST_MODIFIED, &last_modified);
    if f.no_range != Some(true) {
        builder = builder.header(header::ACCEPT_RANGES, "bytes");
    }
    if let Some(etag) = &etag {
        builder = builder.header(header::ETAG, etag);
    }
    if status == StatusCode::PARTIAL_CONTENT {
        builder = builder.header(
            header::CONTENT_RANGE,
            format!("bytes {start}-{}/{size}", end - 1),
        );
    }
    if let Some(cd) = content_disposition(&q, name) {
        builder = builder.header(header::CONTENT_DISPOSITION, cd);
    }
    if !q.dups.is_empty() || q.described.is_some() {
        let mut links = HeaderMap::new();
        crate::mirrors::link_headers(&mut links, &q.dups, q.described.as_deref());
        for v in links.get_all(header::LINK) {
            builder = builder.header(header::LINK, v);
        }
    }
    if q.digest {
        builder = builder.header("digest", crate::mirrors::digest_header(seed, size));
    }

    if method == Method::HEAD {
        drop(slot);
        shared.record(entry, status.as_u16(), "head");
        return builder.body(Body::empty()).unwrap();
    }

    let rate = if every(n, f.slow_every) {
        f.slow_rate.or(f.rate)
    } else if entry.range.is_some() {
        f.range_rate.or(f.rate)
    } else {
        f.rate
    };
    let drop_at = f
        .drop_after
        .filter(|_| f.drop_every.is_none() || every(n, f.drop_every));
    // A silent stall: this response stops after `stall_after` bytes and never goes on.
    let silent_at = every(n, f.stall_every).then(|| f.stall_after.unwrap_or(0));
    entry.rate = rate;
    entry.drop_at = drop_at;
    entry.status = status.as_u16();
    slot.begins(start);

    let transfer = Transfer {
        shared: shared.clone(),
        entry: Some(entry),
        seed: content_seed,
        pos: start,
        end,
        rate,
        line,
        drop_at,
        // A URL's own stall stays; the server's is lifted with `set_faults`.
        stall_at: f.stall_at.filter(|at| (start..end).contains(at)),
        stall_lifts: q.faults.stall_at.is_none(),
        silent_at,
        corrupt_at: f.corrupt_at,
        die_after: f.die_after,
        budget,
        started: Instant::now(),
        sent: 0,
        dropped: false,
        slot: Some(slot),
    };
    builder
        .body(Body::from_stream(transfer.into_stream()))
        .unwrap()
}

/// Whether a `Range` (`bytes=A-B`) asks for `most` bytes at most.
fn asks_at_most(range: &str, most: u64) -> bool {
    let ends = (range.strip_prefix("bytes=")).and_then(|r| r.split_once('-'));
    let Some((Ok(first), Ok(last))) = ends.map(|(a, b)| (a.parse::<u64>(), b.parse::<u64>()))
    else {
        return false;
    };
    last.checked_sub(first).is_some_and(|more| more < most)
}
