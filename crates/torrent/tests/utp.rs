//! uTP lives through a peer that is gone. On Windows a UDP socket's next receive reports the
//! ICMP "port unreachable" a datagram to a closed port brought back (WSAECONNRESET); uTP's one
//! socket carries every connection, and that error used to end its dispatcher, so uTP was dead
//! for the whole session after one gone peer ("dispatcher dead"). Here a socket sends to closed
//! ports first, then still accepts a connection and carries data both ways.

use std::net::SocketAddr;
use std::time::Duration;

use librqbit_utp::UtpSocketUdp;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// A port on this computer nobody listens on: bound, then closed.
fn closed_port() -> SocketAddr {
    std::net::UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
}

#[tokio::test]
async fn utp_carries_data_after_peers_that_are_gone() {
    // This computer answers a datagram to a closed port as the test needs: on Windows the
    // sender's next receive fails with "connection reset", the error uTP met.
    #[cfg(windows)]
    {
        let probe = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        probe.send_to(b"ping", closed_port()).await.unwrap();
        let mut buf = [0u8; 16];
        let got = tokio::time::timeout(Duration::from_secs(5), probe.recv_from(&mut buf))
            .await
            .expect("the closed port's answer");
        let err = got.expect_err("an ICMP error, not a datagram");
        assert_eq!(err.kind(), std::io::ErrorKind::ConnectionReset, "{err}");
    }

    let local: SocketAddr = "127.0.0.1:0".parse().unwrap();
    let a = UtpSocketUdp::new_udp(local).await.unwrap();
    let b = UtpSocketUdp::new_udp(local).await.unwrap();

    // `a` tries peers that are gone: each SYN to a closed port comes back as an error on
    // `a`'s socket.
    for _ in 0..3 {
        let tried = tokio::time::timeout(Duration::from_millis(1500), a.connect(closed_port()));
        assert!(
            !matches!(tried.await, Ok(Ok(_))),
            "a closed port never answers"
        );
    }

    // `a` still accepts a connection and carries data both ways.
    let accepted = tokio::spawn({
        let a = a.clone();
        async move { a.accept().await }
    });
    let mut out = tokio::time::timeout(Duration::from_secs(10), b.connect(a.bind_addr()))
        .await
        .expect("uTP answers after peers that are gone")
        .unwrap();
    let mut inc = tokio::time::timeout(Duration::from_secs(10), accepted)
        .await
        .expect("accepted")
        .unwrap()
        .unwrap();

    let sent: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    let send = {
        let sent = sent.clone();
        tokio::spawn(async move {
            out.write_all(&sent).await.unwrap();
            out.flush().await.unwrap();
            let mut back = [0u8; 4];
            out.read_exact(&mut back).await.unwrap();
            back
        })
    };
    let mut got = vec![0u8; sent.len()];
    tokio::time::timeout(Duration::from_secs(20), inc.read_exact(&mut got))
        .await
        .expect("the data arrives")
        .unwrap();
    assert!(got == sent, "the bytes sent, in order");
    inc.write_all(b"done").await.unwrap();
    inc.flush().await.unwrap();
    let back = tokio::time::timeout(Duration::from_secs(10), send)
        .await
        .expect("the answer arrives")
        .unwrap();
    assert_eq!(&back, b"done");
}
