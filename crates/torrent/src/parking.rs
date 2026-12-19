//! Only the files ticked reach the torrent's folder. librqbit downloads whole pieces, and a piece
//! a ticked file shares with an unticked neighbour carries a little of that neighbour; its own
//! storage created every file of the torrent when it started and wrote those bytes into them, so
//! an unticked episode showed in the folder (at its full size when the shared piece was its last,
//! empty all the same). This storage, librqbit's own for the ticked files, keeps an unticked
//! file's bytes in DDM's torrent data instead (`parts/<hash>/`, as libtorrent's part file does):
//! the file isn't created, nor a folder only unticked files are in. Ticked later, the file is
//! made and what was kept goes into it; unticked once nothing but what its neighbours share is
//! in it (none of its own pieces downloaded), a file DDM made leaves the folder again. An
//! unticked file already there with something in it is opened as before when DDM made it (an
//! earlier choice's download); anyone else's (the person's own, or one DDM 2.0 made) is never
//! written, its shared parts kept aside like any unticked file's: a piece it shared with a ticked
//! neighbour wrote that piece's bytes over the person's file (seen on Linux, whose order of a
//! folder's files put the release notes after a ticked episode). An empty one (DDM 2.0 made
//! them) is taken away.
//!
//! What is kept of a file: its first piece's part ("head", from its start to the end of the piece
//! it starts in) and its last piece's ("tail"), the only pieces it can share; anything else
//! written to it while it is unticked (a piece downloaded just as it was unticked) goes to
//! "rest", at its place. Reads of what isn't there give zeros, as a sparse file does: a piece
//! there reads whole, one that isn't fails its check.

use std::any::TypeId;
use std::collections::{BTreeSet, HashMap};
use std::io::IoSlice;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock, Weak};

use anyhow::Context;
use librqbit::storage::filesystem::FilesystemStorageFactory;
use librqbit::storage::{BoxStorageFactory, StorageFactory, StorageFactoryExt, TorrentStorage};
use librqbit::{ManagedTorrentShared, TorrentMetadata};

/// The folder in a session's state folder (`Config::state_dir`) where the parts of pieces that
/// unticked files share with ticked ones are kept (`parking`), a folder per torrent.
pub(crate) const PARTS: &str = "parts";

/// Forget what was kept of `hash`'s unticked files (`parking`) in the session state folder
/// `state_dir`: the torrent is gone from the list.
pub fn discard_parts(state_dir: &Path, hash: &str) {
    let _ = std::fs::remove_dir_all(state_dir.join(PARTS).join(hash.to_ascii_lowercase()));
}

/// Which files each torrent downloads and where (`Torrents::add`, `choose`, the saved session),
/// read by its storage as it opens the files; and each open torrent's storage, for what changes
/// while it runs (`unpark`, `park`).
pub(crate) struct Registry {
    /// `<state>/parts`: a folder per torrent, by info hash.
    parts: PathBuf,
    wanted: Mutex<HashMap<String, Wanted>>,
    open: Mutex<HashMap<String, Weak<Shared>>>,
}

/// A torrent's chosen files (None: all; sorted, each once) and its folder (where they are,
/// `Meta::folder_in`).
#[derive(Clone, Debug)]
pub(crate) struct Wanted {
    pub files: Option<Vec<usize>>,
    pub folder: PathBuf,
}

impl Wanted {
    /// A search in the sorted list: a torrent of tens of thousands of files, all but one ticked,
    /// asked of each file as it opens, took seconds by scanning the list each time.
    fn chosen(&self, i: usize) -> bool {
        self.files
            .as_ref()
            .is_none_or(|f| f.binary_search(&i).is_ok())
    }
}

impl Registry {
    pub(crate) fn new(parts: PathBuf) -> Registry {
        Registry {
            parts,
            wanted: Default::default(),
            open: Default::default(),
        }
    }

    /// `hash`'s files and folder, for the next time its files are opened.
    pub(crate) fn want(&self, hash: &str, files: Option<Vec<usize>>, folder: PathBuf) {
        let files = files.map(|mut f| {
            f.sort_unstable();
            f.dedup();
            f
        });
        lock(&self.wanted).insert(hash.to_ascii_lowercase(), Wanted { files, folder });
    }

    pub(crate) fn wanted(&self, hash: &str) -> Option<Wanted> {
        lock(&self.wanted).get(&hash.to_ascii_lowercase()).cloned()
    }

    fn opened(&self, hash: &str) -> Option<Arc<Shared>> {
        lock(&self.open)
            .get(&hash.to_ascii_lowercase())
            .and_then(Weak::upgrade)
    }

    /// The folder of `hash`'s kept bytes.
    pub(crate) fn dir(&self, hash: &str) -> PathBuf {
        self.parts.join(hash.to_ascii_lowercase())
    }

    /// Files ticked now: each one kept aside gets its own file (librqbit's, as the others), with
    /// what was kept of it, before any of its pieces is asked for.
    pub(crate) fn unpark(
        &self,
        hash: &str,
        files: &[usize],
        shared: &ManagedTorrentShared,
        metadata: &TorrentMetadata,
    ) -> anyhow::Result<()> {
        match self.opened(hash) {
            Some(s) => s.unpark(files, shared, metadata),
            None => Ok(()),
        }
    }

    /// Files unticked now: each one DDM made that holds nothing but what its ticked neighbours
    /// share (`have`: the torrent's pieces there) leaves the folder, what they share kept aside.
    /// Returns the files taken out.
    pub(crate) fn park(&self, hash: &str, files: &[usize], have: &[bool]) -> Vec<usize> {
        let (Some(s), Some(w)) = (self.opened(hash), self.wanted(hash)) else {
            return Vec::new();
        };
        s.park(files, have, &w.folder)
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The session's storage for every torrent (`SessionOptions::default_storage_factory`).
#[derive(Clone)]
pub(crate) struct Factory(pub(crate) Arc<Registry>);

impl StorageFactory for Factory {
    type Storage = Storage;

    fn create(
        &self,
        shared: &ManagedTorrentShared,
        metadata: &TorrentMetadata,
    ) -> anyhow::Result<Storage> {
        let hash = shared.info_hash.as_string();
        let real: Box<dyn TorrentStorage> =
            Box::new(FilesystemStorageFactory::default().create(shared, metadata)?);
        let piece = u64::from(metadata.info.lengths().default_piece_length());
        let spans: Vec<Span> = metadata
            .file_infos
            .iter()
            .map(|f| Span::new(f.offset_in_torrent, f.len, piece))
            .collect();
        let n = spans.len();
        let dir = self.0.dir(&hash);
        let made = read_made(&dir);
        let s = Arc::new(Shared {
            dir,
            spans,
            piece,
            names: metadata
                .file_infos
                .iter()
                .map(|f| f.relative_filename.clone())
                .collect(),
            routes: RwLock::new(Routes {
                kind: vec![Route::Real; n],
                extra: HashMap::new(),
            }),
            made: Mutex::new(made),
        });
        let mut open = lock(&self.0.open);
        open.retain(|_, w| w.strong_count() > 0);
        open.insert(hash.clone(), Arc::downgrade(&s));
        drop(open);
        Ok(Storage {
            real,
            shared: s,
            registry: self.0.clone(),
            hash,
        })
    }

    /// Seen as librqbit's own: its saved session keeps only torrents on the file system.
    fn is_type_id(&self, type_id: TypeId) -> bool {
        type_id == TypeId::of::<FilesystemStorageFactory>() || type_id == TypeId::of::<Factory>()
    }

    fn clone_box(&self) -> BoxStorageFactory {
        self.clone().boxed()
    }
}

/// Where a file's reads and writes go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Route {
    /// Its file, opened with the others (librqbit's storage).
    Real,
    /// Kept aside (unticked when its files were opened).
    Parked,
    /// Its own file, made when it was ticked later (`Routes::extra`).
    Extra,
}

struct Routes {
    kind: Vec<Route>,
    extra: HashMap<usize, Box<dyn TorrentStorage>>,
}

/// A file's place in the torrent's pieces: its length, where its first piece ends and where its
/// last one starts (from the file's start; both within it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Span {
    offset: u64,
    len: u64,
    head: u64,
    tail: u64,
}

impl Span {
    fn new(offset: u64, len: u64, piece: u64) -> Span {
        if len == 0 || piece == 0 {
            return Span {
                offset,
                len,
                head: len,
                tail: len,
            };
        }
        let head = len.min(piece - offset % piece);
        let last = (offset + len - 1) / piece * piece;
        let tail = last.saturating_sub(offset).clamp(head, len);
        Span {
            offset,
            len,
            head,
            tail,
        }
    }

    /// The parts of `[at, at + n)` in each kept region: (region, offset in its file, offset in
    /// the range, length).
    fn split(&self, at: u64, n: usize) -> Vec<(Region, u64, usize, usize)> {
        let end = at + n as u64;
        let mut out = Vec::new();
        for (region, from, to, base) in [
            (Region::Head, 0, self.head, 0),
            (Region::Rest, self.head, self.tail, 0),
            (Region::Tail, self.tail, self.len.max(end), self.tail),
        ] {
            let (a, b) = (at.max(from), end.min(to));
            if a < b {
                out.push((region, a - base, (a - at) as usize, (b - a) as usize));
            }
        }
        out
    }

    /// The pieces wholly inside it, outside its first and last (only its own data is there).
    fn own_pieces(&self, piece: u64) -> std::ops::Range<usize> {
        if piece == 0 || self.tail <= self.head {
            return 0..0;
        }
        let first = (self.offset + self.head) / piece;
        let end = (self.offset + self.tail) / piece;
        first as usize..end as usize
    }

    /// Whether something that came for it is in its file, so that unticked it stays: one of its
    /// own pieces, or, for a file lying in its neighbours' pieces alone (none of its own: short,
    /// or between two piece edges, as episode 3 of a pack was in macOS's order), all of them
    /// (it is whole). `have`: the torrent's pieces (empty: not known, and it stays).
    fn came(&self, piece: u64, have: &[bool]) -> bool {
        let own = self.own_pieces(piece);
        if own.is_empty() && self.len > 0 && piece > 0 {
            let first = (self.offset / piece) as usize;
            let end = ((self.offset + self.len - 1) / piece) as usize + 1;
            return have.get(first..end).is_none_or(|p| p.iter().all(|h| *h));
        }
        have.get(own).is_none_or(|p| p.iter().any(|h| *h))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Region {
    Head,
    Rest,
    Tail,
}

/// What a torrent's storage and its copies (librqbit takes a new one at each pause) share.
struct Shared {
    dir: PathBuf,
    spans: Vec<Span>,
    piece: u64,
    /// Each file's path in the torrent's folder.
    names: Vec<PathBuf>,
    routes: RwLock<Routes>,
    /// Files DDM makes (they weren't there when it opened them; each is made by its first write):
    /// only those leave the folder when unticked (`park`), never one that was there already.
    made: Mutex<BTreeSet<usize>>,
}

const MADE: &str = "made";

pub(crate) fn read_made(dir: &Path) -> BTreeSet<usize> {
    std::fs::read_to_string(dir.join(MADE))
        .map(|t| {
            t.split_whitespace()
                .filter_map(|n| n.parse().ok())
                .collect()
        })
        .unwrap_or_default()
}

impl Shared {
    fn file(&self, i: usize, region: Region) -> PathBuf {
        self.dir.join(format!(
            "{i}.{}",
            match region {
                Region::Head => "head",
                Region::Rest => "rest",
                Region::Tail => "tail",
            }
        ))
    }

    fn span(&self, i: usize) -> anyhow::Result<Span> {
        self.spans.get(i).copied().context("no such file")
    }

    fn read(&self, i: usize, at: u64, buf: &mut [u8]) -> anyhow::Result<()> {
        let span = self.span(i)?;
        buf.fill(0);
        for (region, off, from, n) in span.split(at, buf.len()) {
            read_at(&self.file(i, region), off, &mut buf[from..from + n])?;
        }
        Ok(())
    }

    fn write(&self, i: usize, at: u64, data: &[u8]) -> anyhow::Result<()> {
        let span = self.span(i)?;
        for (region, off, from, n) in span.split(at, data.len()) {
            write_at(&self.file(i, region), off, &data[from..from + n])?;
        }
        Ok(())
    }

    /// Whether anything is kept of file `i`.
    fn has(&self, i: usize) -> bool {
        [Region::Head, Region::Rest, Region::Tail]
            .iter()
            .any(|r| self.file(i, *r).is_file())
    }

    /// What is kept of file `i` written into `to` (its storage now), then no longer kept.
    fn move_into(&self, i: usize, to: &dyn TorrentStorage) -> anyhow::Result<()> {
        let span = self.span(i)?;
        for (region, base) in [
            (Region::Head, 0),
            (Region::Rest, 0),
            (Region::Tail, span.tail),
        ] {
            let path = self.file(i, region);
            let Ok(f) = std::fs::File::open(&path) else {
                continue;
            };
            let len = f.metadata()?.len();
            let mut buf = vec![0u8; 1 << 20];
            let mut at = 0;
            while at < len {
                let n = ((len - at) as usize).min(buf.len());
                read_exact_at(&f, &mut buf[..n], at)?;
                to.pwrite_all(i, base + at, &buf[..n])?;
                at += n as u64;
            }
            drop(f);
            std::fs::remove_file(&path)?;
        }
        Ok(())
    }

    fn discard(&self, i: usize) {
        for r in [Region::Head, Region::Rest, Region::Tail] {
            let _ = std::fs::remove_file(self.file(i, r));
        }
    }

    fn set_made(&self, f: impl FnOnce(&mut BTreeSet<usize>) -> bool) {
        let mut made = lock(&self.made);
        if !f(&mut made) {
            return;
        }
        let text: Vec<String> = made.iter().map(|n| n.to_string()).collect();
        let _ = std::fs::create_dir_all(&self.dir);
        let _ = std::fs::write(self.dir.join(MADE), text.join("\n"));
    }

    fn routes(&self) -> std::sync::RwLockReadGuard<'_, Routes> {
        self.routes.read().unwrap_or_else(|e| e.into_inner())
    }

    fn routes_mut(&self) -> std::sync::RwLockWriteGuard<'_, Routes> {
        self.routes.write().unwrap_or_else(|e| e.into_inner())
    }

    fn unpark(
        &self,
        files: &[usize],
        shared: &ManagedTorrentShared,
        metadata: &TorrentMetadata,
    ) -> anyhow::Result<()> {
        let mut routes = self.routes_mut();
        for &i in files {
            if routes.kind.get(i) != Some(&Route::Parked) {
                continue;
            }
            // librqbit's storage, opening this file alone (the others as padding).
            let only = with_padding(metadata, |k| k != i);
            let mut fs: Box<dyn TorrentStorage> =
                Box::new(FilesystemStorageFactory::default().create(shared, &only)?);
            fs.init(shared, &only)?;
            self.move_into(i, &*fs)?;
            routes.extra.insert(i, fs);
            routes.kind[i] = Route::Extra;
            self.set_made(|m| m.insert(i));
        }
        Ok(())
    }

    fn park(&self, files: &[usize], have: &[bool], folder: &Path) -> Vec<usize> {
        let mut out = Vec::new();
        let made = lock(&self.made).clone();
        let mut routes = self.routes_mut();
        for &i in files {
            let Some(span) = self.spans.get(i).copied() else {
                continue;
            };
            if !made.contains(&i) || !matches!(routes.kind.get(i), Some(Route::Real | Route::Extra))
            {
                continue;
            }
            if span.came(self.piece, have) {
                continue;
            }
            let Some(name) = self.names.get(i) else {
                continue;
            };
            let path = folder.join(name);
            // What its ticked neighbours share: its first and last pieces' parts.
            let copied = (|| -> anyhow::Result<()> {
                for (region, from, to) in [
                    (Region::Head, 0, span.head),
                    (Region::Tail, span.tail, span.len),
                ] {
                    if to <= from {
                        continue;
                    }
                    let mut buf = vec![0u8; (to - from) as usize];
                    read_at(&path, from, &mut buf)?;
                    if buf.iter().any(|b| *b != 0) {
                        write_at(&self.file(i, region), 0, &buf)?;
                    }
                }
                Ok(())
            })();
            if let Err(e) = copied {
                tracing::warn!("torrents: an unticked file stays where it is: {e:#}");
                self.discard(i);
                continue;
            }
            routes.kind[i] = Route::Parked;
            routes.extra.remove(&i);
            if std::fs::remove_file(&path).is_ok() {
                remove_empty_parents(&path, folder);
            }
            self.set_made(|m| m.remove(&i));
            out.push(i);
        }
        out
    }
}

/// `metadata` with the files `padding` says flagged as padding: librqbit's storage then never
/// makes nor opens them.
fn with_padding(metadata: &TorrentMetadata, padding: impl Fn(usize) -> bool) -> TorrentMetadata {
    let mut file_infos = metadata.file_infos.clone();
    for (i, f) in file_infos.iter_mut().enumerate() {
        if padding(i) {
            f.attrs.padding = true;
        }
    }
    TorrentMetadata {
        info: metadata.info.clone(),
        torrent_bytes: metadata.torrent_bytes.clone(),
        info_bytes: metadata.info_bytes.clone(),
        file_infos,
    }
}

/// A torrent's storage: librqbit's for the files it opens, the kept bytes for the others.
pub(crate) struct Storage {
    real: Box<dyn TorrentStorage>,
    shared: Arc<Shared>,
    registry: Arc<Registry>,
    hash: String,
}

impl Storage {
    fn route(&self, i: usize) -> Route {
        self.shared
            .routes()
            .kind
            .get(i)
            .copied()
            .unwrap_or(Route::Real)
    }
}

impl TorrentStorage for Storage {
    fn init(
        &mut self,
        shared: &ManagedTorrentShared,
        metadata: &TorrentMetadata,
    ) -> anyhow::Result<()> {
        let wanted = self.registry.wanted(&self.hash);
        let made_before = lock(&self.shared.made).clone();
        let n = metadata.file_infos.len();
        let mut kind = vec![Route::Real; n];
        let mut absent = vec![false; n];
        if let Some(w) = &wanted {
            for (i, f) in metadata.file_infos.iter().enumerate() {
                if f.attrs.padding {
                    continue;
                }
                let path = w.folder.join(&f.relative_filename);
                let there = std::fs::metadata(&path).ok().filter(|m| m.is_file());
                absent[i] = there.is_none();
                if w.chosen(i) {
                    continue;
                }
                kind[i] = match there {
                    // Unticked, with something in it that DDM put there (an earlier choice's
                    // download): kept open.
                    Some(m) if m.len() > 0 && made_before.contains(&i) => Route::Real,
                    // Someone else's (the person's own file, or one DDM 2.0 made): never
                    // written; what it shares with ticked files is kept aside.
                    Some(m) if m.len() > 0 => Route::Parked,
                    // Empty: what librqbit made of an unticked file before (DDM 2.0): taken away.
                    Some(_) => {
                        if std::fs::remove_file(&path).is_ok() {
                            remove_empty_parents(&path, &w.folder);
                        }
                        Route::Parked
                    }
                    None => Route::Parked,
                };
            }
        }
        let opened = with_padding(metadata, |i| kind[i] == Route::Parked);
        self.real.init(shared, &opened)?;
        // Ticked now, kept aside before: what was kept goes into its file.
        for (i, k) in kind.iter().enumerate() {
            if *k == Route::Real && self.shared.has(i) {
                self.shared.move_into(i, &*self.real)?;
            }
        }
        let made: Vec<usize> = (0..n)
            .filter(|i| {
                absent[*i] && kind[*i] == Route::Real && !metadata.file_infos[*i].attrs.padding
            })
            .collect();
        if !made.is_empty() {
            self.shared.set_made(|m| {
                let before = m.len();
                m.extend(made);
                m.len() != before
            });
        }
        let mut routes = self.shared.routes_mut();
        routes.kind = kind;
        routes.extra.clear();
        Ok(())
    }

    fn pread_exact(&self, file_id: usize, offset: u64, buf: &mut [u8]) -> anyhow::Result<()> {
        let routes = self.shared.routes();
        match routes.kind.get(file_id).copied().unwrap_or(Route::Real) {
            Route::Real => self.real.pread_exact(file_id, offset, buf),
            Route::Parked => self.shared.read(file_id, offset, buf),
            Route::Extra => routes
                .extra
                .get(&file_id)
                .context("no such file")?
                .pread_exact(file_id, offset, buf),
        }
    }

    fn pwrite_all(&self, file_id: usize, offset: u64, buf: &[u8]) -> anyhow::Result<()> {
        let routes = self.shared.routes();
        match routes.kind.get(file_id).copied().unwrap_or(Route::Real) {
            Route::Real => self.real.pwrite_all(file_id, offset, buf),
            Route::Parked => self.shared.write(file_id, offset, buf),
            Route::Extra => routes
                .extra
                .get(&file_id)
                .context("no such file")?
                .pwrite_all(file_id, offset, buf),
        }
    }

    fn pwrite_all_vectored(
        &self,
        file_id: usize,
        offset: u64,
        bufs: [IoSlice<'_>; 2],
    ) -> anyhow::Result<usize> {
        let routes = self.shared.routes();
        match routes.kind.get(file_id).copied().unwrap_or(Route::Real) {
            Route::Real => self.real.pwrite_all_vectored(file_id, offset, bufs),
            Route::Parked => {
                let data = [&bufs[0][..], &bufs[1][..]].concat();
                self.shared.write(file_id, offset, &data)?;
                Ok(data.len())
            }
            Route::Extra => routes
                .extra
                .get(&file_id)
                .context("no such file")?
                .pwrite_all_vectored(file_id, offset, bufs),
        }
    }

    fn remove_file(&self, file_id: usize, filename: &Path) -> anyhow::Result<()> {
        let route = self.route(file_id);
        let res = match route {
            Route::Parked => Ok(()),
            Route::Real => self.real.remove_file(file_id, filename),
            Route::Extra => match self.shared.routes().extra.get(&file_id) {
                Some(s) => s.remove_file(file_id, filename),
                None => Ok(()),
            },
        };
        self.shared.discard(file_id);
        res
    }

    fn remove_directory_if_empty(&self, path: &Path) -> anyhow::Result<()> {
        self.real.remove_directory_if_empty(path)
    }

    fn ensure_file_length(&self, file_id: usize, length: u64) -> anyhow::Result<()> {
        let routes = self.shared.routes();
        match routes.kind.get(file_id).copied().unwrap_or(Route::Real) {
            Route::Real => self.real.ensure_file_length(file_id, length),
            // Never grown: it isn't in the folder.
            Route::Parked => Ok(()),
            Route::Extra => match routes.extra.get(&file_id) {
                Some(s) => s.ensure_file_length(file_id, length),
                None => Ok(()),
            },
        }
    }

    /// Paused: no file of the torrent stays open, one ticked later neither.
    fn close_files(&self) -> anyhow::Result<()> {
        let mut closed = self.real.close_files();
        for s in self.shared.routes().extra.values() {
            let this = s.close_files();
            closed = closed.and(this);
        }
        closed
    }

    fn on_file_completed(&self, file_id: usize) -> anyhow::Result<()> {
        let routes = self.shared.routes();
        match routes.kind.get(file_id).copied().unwrap_or(Route::Real) {
            Route::Real => self.real.on_file_completed(file_id),
            Route::Parked => Ok(()),
            Route::Extra => match routes.extra.get(&file_id) {
                Some(s) => s.on_file_completed(file_id),
                None => Ok(()),
            },
        }
    }

    fn take(&self) -> anyhow::Result<Box<dyn TorrentStorage>> {
        Ok(Box::new(Storage {
            real: self.real.take()?,
            shared: self.shared.clone(),
            registry: self.registry.clone(),
            hash: self.hash.clone(),
        }))
    }
}

/// Empty folders above `path` (a file taken away), up to `top` (the torrent's folder, kept).
pub(crate) fn remove_empty_parents(path: &Path, top: &Path) {
    let mut at = path.parent();
    while let Some(dir) = at {
        if dir == top || !dir.starts_with(top) || std::fs::remove_dir(dir).is_err() {
            break;
        }
        at = dir.parent();
    }
}

/// `buf` from `path` at `at`; zeros where the file has nothing (missing, or shorter).
fn read_at(path: &Path, at: u64, buf: &mut [u8]) -> std::io::Result<()> {
    buf.fill(0);
    let f = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let len = f.metadata()?.len();
    if at >= len {
        return Ok(());
    }
    let n = ((len - at) as usize).min(buf.len());
    read_exact_at(&f, &mut buf[..n], at)
}

fn write_at(path: &Path, at: u64, data: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let f = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)?;
    write_all_at(&f, data, at)
}

#[cfg(unix)]
fn read_exact_at(f: &std::fs::File, buf: &mut [u8], at: u64) -> std::io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(f, buf, at)
}

#[cfg(unix)]
fn write_all_at(f: &std::fs::File, data: &[u8], at: u64) -> std::io::Result<()> {
    std::os::unix::fs::FileExt::write_all_at(f, data, at)
}

#[cfg(windows)]
fn read_exact_at(f: &std::fs::File, mut buf: &mut [u8], mut at: u64) -> std::io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !buf.is_empty() {
        match f.seek_read(buf, at)? {
            0 => return Err(std::io::ErrorKind::UnexpectedEof.into()),
            n => {
                buf = &mut buf[n..];
                at += n as u64;
            }
        }
    }
    Ok(())
}

#[cfg(windows)]
fn write_all_at(f: &std::fs::File, mut data: &[u8], mut at: u64) -> std::io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !data.is_empty() {
        match f.seek_write(data, at)? {
            0 => return Err(std::io::ErrorKind::WriteZero.into()),
            n => {
                data = &data[n..];
                at += n as u64;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Span;

    const P: u64 = 16_384;

    /// macOS lists the test pack as the notes (900 bytes), episode 3, 2, 1 and the sample:
    /// episode 3 (900..30,901) lies in pieces 0 and 1, both shared, none its own. Downloaded
    /// whole and unticked, it was taken out of the folder as if nothing of it had come.
    #[test]
    fn a_file_in_shared_pieces_alone_stays_once_whole() {
        let e3 = Span::new(900, 30_001, P);
        assert!(e3.own_pieces(P).is_empty());
        assert!(e3.came(P, &[true, true, false]), "whole: it stays");
        assert!(
            !e3.came(P, &[false, true, true]),
            "only its neighbour's piece: it goes (its parts kept aside)"
        );
        assert!(e3.came(P, &[]), "pieces not known: it stays");
        // Pieces of its own: one there and it stays, whatever its shared ones.
        let e2 = Span::new(30_901, 50_000, P);
        assert_eq!(e2.own_pieces(P), 2..4);
        assert!(e2.came(P, &[false, false, true, false, false]));
        assert!(!e2.came(P, &[false, true, false, false, true]));
        // Empty: nothing comes for it, it goes.
        assert!(!Span::new(900, 0, P).came(P, &[true; 8]));
    }
}
