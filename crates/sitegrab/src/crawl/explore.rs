//! The grab itself: pages explored level by level a few at a time, their links followed or
//! collected, then the files' sizes asked.

use super::fetch::{Fetched, Job, Kind, fetch, length, robots_path};
use super::*;

/// What a grab collects, and the files it has.
struct Collector<'a> {
    spec: &'a Spec,
    start: &'a Url,
    types: Types,
    include: Patterns,
    exclude: Patterns,
    /// Each address collected (and each that led to one), and where its file is in the list.
    index: HashMap<String, usize>,
    /// The most files collected before this grab, and so the most in all.
    limit: usize,
    shared: &'a Mutex<Inner>,
}

impl Collector<'_> {
    /// Collect `url` named `name`, found on `page`, when it is a file to collect: of a type
    /// chosen, matching an include pattern (if any), on a site allowed, not collected yet, and
    /// room left for it.
    fn file(
        &mut self,
        url: &Url,
        name: &str,
        page: Option<&Url>,
        size: Option<u64>,
        kind: FoundKind,
    ) -> bool {
        if self.full()
            || !self.types.wants(name)
            || self.exclude.matches(url.as_str())
            || (!self.include.is_empty() && !self.include.matches(url.as_str()))
            || (!self.spec.files_anywhere && !self.spec.scope.allows(self.start, url))
            || self.index.contains_key(url.as_str())
        {
            return false;
        }
        let mut guard = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        let inner = &mut *guard;
        self.index.insert(url.to_string(), inner.files.len());
        inner.files.push(Found {
            url: url.to_string(),
            page: page.map(Url::to_string).unwrap_or_default(),
            name: mdm_engine::naming::sanitize(name),
            size,
            kind,
            also: Vec::new(),
        });
        inner.status.files = inner.files.len();
        true
    }

    /// Collect the page read at `at`, asked for as `asked` (the same, or the address the server
    /// sent on from): under the address it is at, `asked` noted as another way to it.
    fn page(&mut self, at: &Url, asked: &Url, page: Option<&Url>, size: u64) {
        let name = filter::page_name(at);
        let known = self.index.get(at.as_str()).copied();
        let added = known.is_none() && self.file(at, &name, page, Some(size), FoundKind::Page);
        let Some(i) = known.or_else(|| added.then(|| self.index[at.as_str()])) else {
            return;
        };
        if asked != at && !self.index.contains_key(asked.as_str()) {
            self.index.insert(asked.to_string(), i);
            let mut inner = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(f) = inner.files.get_mut(i) {
                f.also.push(asked.to_string());
            }
        }
    }

    fn full(&self) -> bool {
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .files
            .len()
            >= self.limit
    }
}

/// Whether a page at `url` may be explored: in the scope chosen, and under the start address's
/// folder when the grab keeps there.
fn explorable(spec: &Spec, start: &Url, url: &Url) -> bool {
    spec.scope.allows(start, url) && (!spec.below || crate::filter::below(start, url))
}

/// Explore from the start page (or from where an earlier grab stopped): every page within
/// reach, breadth-first, `spec.connections` at a time. Returns how it ended, and where it stood.
pub(super) async fn explore(
    spec: &Spec,
    ctx: &Arc<Ctx>,
    shared: &Mutex<Inner>,
    cancel: &CancellationToken,
    from: Option<(Vec<Found>, Frontier)>,
) -> (End, Frontier) {
    let start = ctx.start.clone();
    let mut col = Collector {
        spec,
        start: &start,
        types: spec.types(),
        include: Patterns::parse(&spec.include),
        exclude: Patterns::parse(&spec.exclude),
        index: HashMap::new(),
        limit: spec.max_files as usize,
        shared,
    };
    let mut queue: VecDeque<Job> = VecDeque::new();
    // Addresses queued or explored already.
    let mut visited: HashSet<String> = HashSet::new();
    let mut pages_before = 0;
    match from {
        None => {
            visited.insert(start.to_string());
            queue.push_back(Job {
                url: start.clone(),
                depth: 0,
                kind: Kind::Html,
                page: None,
            });
        }
        Some((found, frontier)) => {
            for (i, f) in found.iter().enumerate() {
                col.index.insert(f.url.clone(), i);
                for also in &f.also {
                    col.index.insert(also.clone(), i);
                }
            }
            col.limit += found.len();
            pages_before = frontier.pages;
            {
                let mut inner = shared.lock().unwrap_or_else(|e| e.into_inner());
                inner.status.files = found.len();
                inner.status.pages = pages_before;
                inner.files = found;
            }
            visited.extend(frontier.seen);
            for w in &frontier.waiting {
                if let Some(job) = Job::of(w) {
                    visited.insert(job.url.to_string());
                    queue.push_back(job);
                }
            }
        }
    }
    let mut tasks: JoinSet<Fetched> = JoinSet::new();
    // The jobs under way, by address: put back in the frontier when it ends early.
    let mut flying: HashMap<String, Job> = HashMap::new();
    // Pages that got no answer (a timeout, a dropped connection): asked again by a grab that
    // goes on from this one.
    let mut retry: Vec<Waiting> = Vec::new();
    let mut started_pages = 0u32;
    let set =
        |f: &dyn Fn(&mut Status)| f(&mut shared.lock().unwrap_or_else(|e| e.into_inner()).status);
    let frontier = |queue: &VecDeque<Job>,
                    flying: &HashMap<String, Job>,
                    retry: &[Waiting],
                    visited: &HashSet<String>| {
        let mut waiting: Vec<Waiting> = flying.values().map(Job::waiting).collect();
        waiting.extend(queue.iter().map(Job::waiting));
        waiting.extend(retry.iter().cloned());
        let pages = shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .status
            .pages;
        Frontier {
            waiting,
            seen: visited.iter().cloned().collect(),
            pages,
        }
    };
    loop {
        while tasks.len() < spec.connections as usize {
            // Style sheets aren't pages: once Most pages is reached they are still read (the
            // fonts and pictures they name are the pages' own files); only pages wait.
            let next = if started_pages >= spec.max_pages {
                queue
                    .iter()
                    .position(|j| j.kind != Kind::Html)
                    .and_then(|i| queue.remove(i))
            } else {
                queue.pop_front()
            };
            let Some(job) = next else { break };
            if job.kind == Kind::Html {
                started_pages += 1;
            }
            let shown = job.url.to_string();
            set(&|s| s.current = Some(shown.clone()));
            flying.insert(shown, job.clone());
            tasks.spawn(fetch(ctx.clone(), job, cancel.clone()));
        }
        let waiting = queue.iter().filter(|j| j.kind == Kind::Html).count() as u32;
        set(&|s| s.waiting = waiting);
        if tasks.is_empty() {
            let end = if queue.is_empty() {
                End::Finished
            } else {
                End::MaxPages
            };
            return (end, frontier(&queue, &flying, &retry, &visited));
        }
        let next = tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                return (End::Stopped, frontier(&queue, &flying, &retry, &visited));
            }
            r = tasks.join_next() => r,
        };
        let Some(Ok(fetched)) = next else { continue };
        let job_url = match &fetched {
            Fetched::Page { job, .. }
            | Fetched::File { job, .. }
            | Fetched::Skipped(job)
            | Fetched::Failed(job, _) => job.url.to_string(),
        };
        flying.remove(&job_url);
        match fetched {
            Fetched::Skipped(job) => {
                if job.first() && pages_before == 0 {
                    return (End::Failed(Fault::Robots), Frontier::default());
                }
                set(&|s| s.robots_skipped += 1);
            }
            Fetched::Failed(job, fault) => {
                if job.first() && pages_before == 0 {
                    return (End::Failed(fault), Frontier::default());
                }
                if matches!(fault, Fault::Network(_)) {
                    retry.push(job.waiting());
                }
                set(&|s| s.failed += 1);
            }
            Fetched::File { job, name, size } => {
                let first = job.first() && pages_before == 0;
                let taken = col.file(&job.url, &name, job.page.as_ref(), size, FoundKind::File);
                if first && !taken {
                    return (End::Failed(Fault::NotPage), Frontier::default());
                }
            }
            Fetched::Page { job, at, body } => match job.kind {
                Kind::Html => {
                    set(&|s| s.pages += 1);
                    visited.insert(at.to_string());
                    // Redirected off the sites explored (a sign-in page elsewhere): not read.
                    if !spec.scope.allows(&start, &at) {
                        continue;
                    }
                    if col.types.has(Group::Pages) {
                        col.page(&at, &job.url, job.page.as_ref(), body.len() as u64);
                    }
                    let links = extract::html_links(&body);
                    let base = links
                        .base
                        .as_deref()
                        .and_then(|b| extract::resolve(&at, b))
                        .unwrap_or_else(|| at.clone());
                    for link in links.links {
                        let Some(u) = extract::resolve(&base, &link.href) else {
                            continue;
                        };
                        if col.exclude.matches(u.as_str()) {
                            continue;
                        }
                        let name = filter::last_segment(&u);
                        match link.kind {
                            LinkKind::Page if filter::may_be_page(&u) => {
                                if job.depth < spec.depth
                                    && explorable(spec, &start, &u)
                                    && visited.insert(u.to_string())
                                {
                                    queue.push_back(Job {
                                        url: u,
                                        depth: job.depth + 1,
                                        kind: Kind::Html,
                                        page: Some(at.clone()),
                                    });
                                }
                            }
                            LinkKind::Page | LinkKind::Resource => {
                                col.file(&u, &name, Some(&at), None, FoundKind::File);
                            }
                            LinkKind::Style => {
                                col.file(&u, &style_name(name), Some(&at), None, FoundKind::Style);
                                if spec.scope.allows(&start, &u) && visited.insert(u.to_string()) {
                                    queue.push_back(Job {
                                        url: u,
                                        depth: job.depth,
                                        kind: Kind::Style,
                                        page: Some(at.clone()),
                                    });
                                }
                            }
                        }
                    }
                }
                Kind::Style => {
                    for (href, kind) in extract::css_links(&body) {
                        let Some(u) = extract::resolve(&at, &href) else {
                            continue;
                        };
                        if col.exclude.matches(u.as_str()) {
                            continue;
                        }
                        let name = filter::last_segment(&u);
                        if kind == LinkKind::Style {
                            col.file(
                                &u,
                                &style_name(name),
                                job.page.as_ref(),
                                None,
                                FoundKind::Style,
                            );
                            if spec.scope.allows(&start, &u) && visited.insert(u.to_string()) {
                                queue.push_back(Job {
                                    url: u,
                                    depth: job.depth,
                                    kind: Kind::Style,
                                    page: job.page.clone(),
                                });
                            }
                        } else {
                            col.file(&u, &name, job.page.as_ref(), None, FoundKind::File);
                        }
                    }
                }
            },
        }
        if col.full() {
            return (End::MaxFiles, frontier(&queue, &flying, &retry, &visited));
        }
    }
}

/// A style sheet's name: with `.css` when its address names none (`/styles?v=3`), so it is
/// collected as one and opens as one.
fn style_name(name: String) -> String {
    if filter::extension(&name).is_some() {
        name
    } else if name.is_empty() {
        "style.css".to_owned()
    } else {
        format!("{name}.css")
    }
}

/// Ask each file without a size for it (HEAD), `spec.connections` at a time. None: it ran to
/// the end; Some(Stopped) when Stop cut it short.
pub(super) async fn ask_sizes(
    spec: &Spec,
    ctx: &Arc<Ctx>,
    shared: &Mutex<Inner>,
    cancel: &CancellationToken,
) -> Option<End> {
    let todo: Vec<(usize, Url)> = {
        let inner = shared.lock().unwrap_or_else(|e| e.into_inner());
        inner
            .files
            .iter()
            .enumerate()
            .filter(|(_, f)| f.size.is_none())
            .filter_map(|(i, f)| Some((i, Url::parse(&f.url).ok()?)))
            .collect()
    };
    let total = todo.len();
    if total == 0 {
        return None;
    }
    let set_phase = |done| {
        let mut inner = shared.lock().unwrap_or_else(|e| e.into_inner());
        inner.status.phase = Phase::Sizing { done, total };
    };
    set_phase(0);
    let mut todo = todo.into_iter();
    let mut tasks: JoinSet<(usize, Option<u64>)> = JoinSet::new();
    let mut done = 0;
    loop {
        while tasks.len() < spec.connections as usize {
            let Some((i, url)) = todo.next() else { break };
            let (ctx, cancel) = (ctx.clone(), cancel.clone());
            tasks.spawn(async move {
                let rules = ctx.rules(&url, &cancel).await;
                if !rules.allows(&robots_path(&url)) {
                    return (i, None);
                }
                ctx.wait_turn(&url, Some(&rules), &cancel).await;
                let Ok(req) = ctx.request(reqwest::Method::HEAD, &url) else {
                    return (i, None);
                };
                let size = match tokio::time::timeout(HEAD_TIMEOUT, req.send()).await {
                    Ok(Ok(r)) if r.status().is_success() => length(r.headers()),
                    _ => None,
                };
                (i, size)
            });
        }
        if tasks.is_empty() {
            return None;
        }
        let next = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Some(End::Stopped),
            r = tasks.join_next() => r,
        };
        if let Some(Ok((i, size))) = next {
            done += 1;
            let mut guard = shared.lock().unwrap_or_else(|e| e.into_inner());
            let inner = &mut *guard;
            if let Some(f) = inner.files.get_mut(i) {
                f.size = size;
                inner.status.current = Some(f.url.clone());
            }
            inner.status.phase = Phase::Sizing { done, total };
        }
    }
}
