//! A WebSocket (RFC 6455) on `/jsonrpc`, as AriaNg and aria2's browser add-ons open one to aria2:
//! each text message a request (or a batch), answered with a text message. Pings are answered and
//! a close is closed; no extensions, and no notifications are sent (DDM's clients ask the list).

use std::sync::Arc;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// The largest message taken (a .torrent sent in base64 fits).
const MAX_MESSAGE: u64 = 16 << 20;

/// `Sec-WebSocket-Accept` for a client's `Sec-WebSocket-Key`.
pub fn accept_key(key: &str) -> String {
    use base64::Engine;
    use sha1::Digest;
    let mut h = sha1::Sha1::new();
    h.update(key.trim().as_bytes());
    h.update(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    base64::engine::general_purpose::STANDARD.encode(h.finalize())
}

/// One frame: whether it ends its message, its opcode, its payload (unmasked).
async fn read_frame<R: AsyncRead + Unpin>(r: &mut R) -> std::io::Result<(bool, u8, Vec<u8>)> {
    let bad = |what: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, what.to_owned());
    let mut head = [0u8; 2];
    r.read_exact(&mut head).await?;
    let fin = head[0] & 0x80 != 0;
    if head[0] & 0x70 != 0 {
        return Err(bad("no extension was agreed"));
    }
    let op = head[0] & 0x0f;
    // A client masks every frame it sends.
    if head[1] & 0x80 == 0 {
        return Err(bad("an unmasked frame from a client"));
    }
    let len = match head[1] & 0x7f {
        126 => u64::from(r.read_u16().await?),
        127 => r.read_u64().await?,
        n => u64::from(n),
    };
    if len > MAX_MESSAGE {
        return Err(bad("a message too large"));
    }
    let mut mask = [0u8; 4];
    r.read_exact(&mut mask).await?;
    let mut payload = vec![0u8; len as usize];
    r.read_exact(&mut payload).await?;
    for (i, b) in payload.iter_mut().enumerate() {
        *b ^= mask[i % 4];
    }
    Ok((fin, op, payload))
}

/// A frame from the server (never masked), whole.
async fn write_frame<W: AsyncWrite + Unpin>(
    w: &mut W,
    op: u8,
    payload: &[u8],
) -> std::io::Result<()> {
    let mut frame = vec![0x80 | op];
    match payload.len() {
        n if n < 126 => frame.push(n as u8),
        n if n <= 0xffff => {
            frame.push(126);
            frame.extend((n as u16).to_be_bytes());
        }
        n => {
            frame.push(127);
            frame.extend((n as u64).to_be_bytes());
        }
    }
    frame.extend_from_slice(payload);
    w.write_all(&frame).await?;
    w.flush().await
}

/// Serve one WebSocket: each message's answer from `answer` (run off the async threads: it asks
/// the app and waits).
pub async fn serve<S>(mut io: S, answer: Arc<dyn Fn(Vec<u8>) -> Vec<u8> + Send + Sync>)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut message: Vec<u8> = Vec::new();
    loop {
        let Ok((fin, op, payload)) = read_frame(&mut io).await else {
            return;
        };
        match op {
            // Text, or what continues it.
            0x1 | 0x0 => {
                if message.len() as u64 + payload.len() as u64 > MAX_MESSAGE {
                    let _ = write_frame(&mut io, 0x8, &1009u16.to_be_bytes()).await;
                    return;
                }
                message.extend(payload);
                if !fin {
                    continue;
                }
                let body = std::mem::take(&mut message);
                let answer = answer.clone();
                let Ok(reply) = tokio::task::spawn_blocking(move || answer(body)).await else {
                    return;
                };
                if write_frame(&mut io, 0x1, &reply).await.is_err() {
                    return;
                }
            }
            // Binary: not a request (1003: a kind of data not taken).
            0x2 => {
                let _ = write_frame(&mut io, 0x8, &1003u16.to_be_bytes()).await;
                return;
            }
            0x8 => {
                let _ = write_frame(&mut io, 0x8, &payload[..payload.len().min(2)]).await;
                return;
            }
            // A ping, answered with its pong.
            0x9 if write_frame(&mut io, 0xA, &payload).await.is_err() => return,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 6455's own example of a key and its answer.
    #[test]
    fn the_handshakes_answer() {
        assert_eq!(
            accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
    }

    /// A masked text message in two frames is answered in one, a ping with a pong, a close
    /// with a close.
    #[tokio::test]
    async fn messages_pings_and_a_close() {
        let (mut client, server) = tokio::io::duplex(1 << 16);
        let answer: Arc<dyn Fn(Vec<u8>) -> Vec<u8> + Send + Sync> =
            Arc::new(|body: Vec<u8>| [b"echo:".as_slice(), &body].concat());
        let served = tokio::spawn(serve(server, answer));
        let masked = |first: u8, payload: &[u8]| {
            let mask = [1u8, 2, 3, 4];
            let mut f = vec![first, 0x80 | payload.len() as u8];
            f.extend(mask);
            f.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
            f
        };
        client.write_all(&masked(0x01, b"{\"a\"")).await.unwrap();
        client.write_all(&masked(0x80, b":1}")).await.unwrap();
        let mut head = [0u8; 2];
        client.read_exact(&mut head).await.unwrap();
        assert_eq!(head[0], 0x81);
        let mut body = vec![0u8; head[1] as usize];
        client.read_exact(&mut body).await.unwrap();
        assert_eq!(body, b"echo:{\"a\":1}");
        client.write_all(&masked(0x89, b"hi")).await.unwrap();
        let mut pong = [0u8; 4];
        client.read_exact(&mut pong).await.unwrap();
        assert_eq!(pong, [0x8A, 2, b'h', b'i']);
        client
            .write_all(&masked(0x88, &1000u16.to_be_bytes()))
            .await
            .unwrap();
        let mut close = [0u8; 4];
        client.read_exact(&mut close).await.unwrap();
        assert_eq!(close, [0x88, 2, 0x03, 0xe8]);
        served.await.unwrap();
    }
}
