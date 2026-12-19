//! Readers a player reads a file through while it downloads (#44): the service's link read with
//! HTTP ranges ([`Ranged`]: a seek is a new range asked), or the file on the disk as it comes
//! ([`Growing`]: a read past what has come waits for it).

use std::future::Future;
use std::io::SeekFrom;
use std::path::PathBuf;
use std::pin::Pin;
use std::task::{Context, Poll, ready};
use std::time::Duration;

use bytes::Bytes;
use futures::future::BoxFuture;
use futures::stream::BoxStream;
use futures::{FutureExt, StreamExt};
use tokio::io::{AsyncRead, AsyncSeek, ReadBuf};
use url::Url;

/// What a player reads a file through: it reads, and seeks.
pub trait Reader: AsyncRead + AsyncSeek + Send + Unpin {}
impl<T: AsyncRead + AsyncSeek + Send + Unpin> Reader for T {}

fn other(e: impl std::fmt::Display) -> std::io::Error {
    std::io::Error::other(e.to_string())
}

/// Where a seek lands in a file of `size` bytes.
fn landing(pos: SeekFrom, now: u64, size: u64) -> std::io::Result<u64> {
    let to = match pos {
        SeekFrom::Start(p) => Some(p),
        SeekFrom::End(d) => size.checked_add_signed(d),
        SeekFrom::Current(d) => now.checked_add_signed(d),
    };
    to.ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "a seek before 0"))
}

/// A file read from `url` with ranges: `bytes=<pos>-` from wherever it is, asked again after a
/// seek (or when an answer ends early).
pub struct Ranged {
    client: reqwest::Client,
    url: Url,
    size: u64,
    pos: u64,
    asking: Option<BoxFuture<'static, reqwest::Result<reqwest::Response>>>,
    body: Option<BoxStream<'static, reqwest::Result<Bytes>>>,
    left: Bytes,
    /// Answers that ended before anything came, in a row (a link gone: an error, not a loop).
    empty: u32,
}

impl Ranged {
    pub fn new(client: reqwest::Client, url: Url, size: u64) -> Self {
        Ranged {
            client,
            url,
            size,
            pos: 0,
            asking: None,
            body: None,
            left: Bytes::new(),
            empty: 0,
        }
    }
}

impl AsyncRead for Ranged {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let me = &mut *self;
        loop {
            if !me.left.is_empty() {
                let n = me.left.len().min(buf.remaining());
                buf.put_slice(&me.left.split_to(n));
                me.pos += n as u64;
                me.empty = 0;
                return Poll::Ready(Ok(()));
            }
            if me.pos >= me.size {
                return Poll::Ready(Ok(()));
            }
            if let Some(body) = me.body.as_mut() {
                match ready!(body.poll_next_unpin(cx)) {
                    Some(Ok(b)) => me.left = b,
                    Some(Err(e)) => return Poll::Ready(Err(other(e))),
                    // Ended before the file's end: asked again from here.
                    None => me.body = None,
                }
                continue;
            }
            if me.asking.is_none() {
                me.empty += 1;
                if me.empty > 3 {
                    return Poll::Ready(Err(other("the service's link stopped answering")));
                }
                let req = me
                    .client
                    .get(me.url.clone())
                    .header(reqwest::header::RANGE, format!("bytes={}-", me.pos));
                me.asking = Some(req.send().boxed());
            }
            let r = ready!(me.asking.as_mut().expect("asked").poll_unpin(cx));
            me.asking = None;
            let r = r.map_err(other)?;
            // A range answered as asked; or the whole file, from its start.
            let fits = r.status().as_u16() == 206 || (me.pos == 0 && r.status().is_success());
            if !fits {
                return Poll::Ready(Err(other(format!(
                    "the service's link answered {}",
                    r.status().as_u16()
                ))));
            }
            me.body = Some(r.bytes_stream().boxed());
        }
    }
}

impl AsyncSeek for Ranged {
    fn start_seek(mut self: Pin<&mut Self>, pos: SeekFrom) -> std::io::Result<()> {
        let to = landing(pos, self.pos, self.size)?;
        if to != self.pos {
            // What was asked from the old place goes.
            self.asking = None;
            self.body = None;
            self.left = Bytes::new();
            self.pos = to;
        }
        Ok(())
    }

    fn poll_complete(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<u64>> {
        Poll::Ready(Ok(self.pos))
    }
}

/// What of a file can be read from a place on, while it downloads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OnDisk {
    /// Nothing yet (it hasn't started, or that place hasn't come).
    Nothing,
    /// Its part file, which can be read up to here.
    Coming(PathBuf, u64),
    /// Done: the whole file.
    Whole(PathBuf),
    /// It won't come any more (its download is gone): the read fails.
    Gone,
}

/// What says what of a file is on the disk, from the place asked.
pub type Asked = Box<dyn FnMut(u64) -> OnDisk + Send + Sync>;

/// How often what hasn't come is looked for again.
const AGAIN: Duration = Duration::from_millis(100);

/// A file read from the disk as it downloads: a read of what hasn't come waits until it comes
/// ([`AGAIN`]). The file opened stays the one read: a part file renamed once done is still read
/// through it.
pub struct Growing {
    size: u64,
    pos: u64,
    on_disk: Asked,
    file: Option<tokio::fs::File>,
    /// Where the open file is (a seek is made there before reading elsewhere).
    file_pos: u64,
    seeking: bool,
    wait: Option<Pin<Box<tokio::time::Sleep>>>,
}

impl Growing {
    pub fn new(size: u64, on_disk: Asked) -> Self {
        Growing {
            size,
            pos: 0,
            on_disk,
            file: None,
            file_pos: 0,
            seeking: false,
            wait: None,
        }
    }
}

impl AsyncRead for Growing {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let me = &mut *self;
        loop {
            if me.size > 0 && me.pos >= me.size {
                return Poll::Ready(Ok(()));
            }
            if let Some(w) = me.wait.as_mut() {
                ready!(w.as_mut().poll(cx));
                me.wait = None;
            }
            let (path, have, whole) = match (me.on_disk)(me.pos) {
                OnDisk::Whole(p) => (Some(p), u64::MAX, true),
                OnDisk::Coming(p, n) => (Some(p), n, false),
                OnDisk::Nothing => (None, 0, false),
                OnDisk::Gone => return Poll::Ready(Err(other("the download is gone"))),
            };
            if have <= me.pos || (me.file.is_none() && path.is_none()) {
                me.wait = Some(Box::pin(tokio::time::sleep(AGAIN)));
                continue;
            }
            if me.file.is_none() {
                let path = path.expect("checked above");
                let f = std::fs::File::open(&path)?;
                me.file = Some(tokio::fs::File::from_std(f));
                me.file_pos = 0;
            }
            let file = me.file.as_mut().expect("opened above");
            if me.file_pos != me.pos {
                if !me.seeking {
                    Pin::new(&mut *file).start_seek(SeekFrom::Start(me.pos))?;
                    me.seeking = true;
                }
                let at = ready!(Pin::new(&mut *file).poll_complete(cx))?;
                me.seeking = false;
                me.file_pos = at;
                continue;
            }
            // Only what has come.
            let room = buf.remaining().min((have - me.pos).min(1 << 20) as usize);
            let mut part = ReadBuf::new(buf.initialize_unfilled_to(room));
            ready!(Pin::new(&mut *file).poll_read(cx, &mut part))?;
            let n = part.filled().len();
            if n == 0 && whole {
                // The whole file is read.
                return Poll::Ready(Ok(()));
            }
            if n == 0 {
                // What the part file said had come isn't readable yet: a moment later.
                me.wait = Some(Box::pin(tokio::time::sleep(AGAIN)));
                continue;
            }
            buf.advance(n);
            me.pos += n as u64;
            me.file_pos += n as u64;
            return Poll::Ready(Ok(()));
        }
    }
}

impl AsyncSeek for Growing {
    fn start_seek(mut self: Pin<&mut Self>, pos: SeekFrom) -> std::io::Result<()> {
        let size = self.size;
        self.pos = landing(pos, self.pos, size)?;
        Ok(())
    }

    fn poll_complete(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<u64>> {
        Poll::Ready(Ok(self.pos))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncSeekExt};

    #[tokio::test]
    async fn a_growing_file_is_read_as_it_comes() {
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("v.mkv.ddm.part");
        let data: Vec<u8> = (0..4096u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&part, &data[..1000]).unwrap();
        let have = std::sync::Arc::new(std::sync::Mutex::new(OnDisk::Coming(part.clone(), 1000)));
        let h = have.clone();
        let mut r = Growing::new(4096, Box::new(move |_| h.lock().unwrap().clone()));
        assert_eq!(r.seek(SeekFrom::End(0)).await.unwrap(), 4096);
        r.seek(SeekFrom::Start(900)).await.unwrap();
        let mut first = vec![0; 100];
        r.read_exact(&mut first).await.unwrap();
        assert_eq!(first, data[900..1000]);
        // Past what has come: it waits, and reads it once it is there.
        let (p, h) = (part.clone(), have.clone());
        let rest = data.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            std::fs::write(&p, &rest).unwrap();
            *h.lock().unwrap() = OnDisk::Whole(p);
        });
        let mut tail = Vec::new();
        r.read_to_end(&mut tail).await.unwrap();
        assert_eq!(tail, data[1000..]);
    }
}
