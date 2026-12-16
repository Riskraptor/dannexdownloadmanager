use super::*;

fn base() -> Url {
    Url::parse("https://cdn.example/v/720p/index.m3u8?sig=1").unwrap()
}

#[test]
fn a_playlist_is_read_as_hlsnative_reads_it() {
    let text = "#EXTM3U\n#EXT-X-VERSION:6\n#EXT-X-MEDIA-SEQUENCE:7\n\
        #EXT-X-MAP:URI=\"init.mp4\"\n\
        #EXTINF:4.0,\nseg7.m4s\n\
        #EXT-X-KEY:METHOD=AES-128,URI=\"https://keys.example/k?id=2\",IV=0x0000000000000000000000000000000A\n\
        #EXTINF:4.0,\nseg8.m4s\n\
        #EXT-X-KEY:METHOD=AES-128,URI=\"key.bin\"\n\
        #EXTINF:4.0,\n/abs/seg9.m4s\n\
        #EXT-X-KEY:METHOD=NONE\n\
        #EXTINF:4.0,\nhttps://other.example/seg10.m4s\n\
        #EXT-X-ENDLIST\n";
    let p = hls(text, &base(), Some("tok=a"), Some("kt=b")).unwrap();
    let urls: Vec<&str> = p.iter().map(|p| p.url.as_str()).collect();
    assert_eq!(
        urls,
        [
            "https://cdn.example/v/720p/init.mp4?tok=a",
            "https://cdn.example/v/720p/seg7.m4s?tok=a",
            "https://cdn.example/v/720p/seg8.m4s?tok=a",
            "https://cdn.example/abs/seg9.m4s?tok=a",
            "https://other.example/seg10.m4s?tok=a",
        ]
    );
    assert_eq!(p[0].key, None);
    assert_eq!(p[1].key, None);
    let k = p[2].key.as_ref().unwrap();
    assert_eq!(k.uri.as_str(), "https://keys.example/k?id=2&kt=b");
    assert_eq!(k.iv[15], 10);
    // No IV given: the piece's sequence number (the third piece is number 9).
    let k = p[3].key.as_ref().unwrap();
    assert_eq!(k.uri.as_str(), "https://cdn.example/v/720p/key.bin?kt=b");
    assert_eq!(k.iv, sequence_iv(9));
    assert_eq!(&k.iv[..8], &[0; 8]);
    assert_eq!(p[4].key, None);
}

#[test]
fn byte_ranges_follow_on() {
    let text = "#EXTM3U\n#EXT-X-MAP:URI=\"all.mp4\",BYTERANGE=\"720@0\"\n\
        #EXT-X-BYTERANGE:1000@720\n#EXTINF:4,\nall.mp4\n\
        #EXT-X-BYTERANGE:500\n#EXTINF:4,\nall.mp4\n#EXTINF:4,\nother.ts\n#EXT-X-ENDLIST";
    let p = hls(text, &base(), None, None).unwrap();
    let ranges: Vec<_> = p.iter().map(|p| p.range).collect();
    assert_eq!(
        ranges,
        [Some((0, 720)), Some((720, 1000)), Some((1720, 500)), None]
    );
}

#[test]
fn what_isnt_listed() {
    assert_eq!(
        hls("#EXTM3U\n#EXTINF:4,\na.ts\n", &base(), None, None),
        Err(Unlisted::Live)
    );
    assert_eq!(
        hls(
            "#EXTM3U\n#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://x\"\n#EXTINF:4,\na.ts\n#EXT-X-ENDLIST",
            &base(),
            None,
            None
        ),
        Err(Unlisted::Protected("SAMPLE-AES".into()))
    );
    assert_eq!(
        hls(
            "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\nv.m3u8\n#EXT-X-ENDLIST",
            &base(),
            None,
            None
        ),
        Err(Unlisted::NoPieces)
    );
    assert_eq!(
        hls("#EXTM3U\n#EXT-X-ENDLIST", &base(), None, None),
        Err(Unlisted::NoPieces)
    );
}

#[test]
fn dash_pieces_from_yt_dlp() {
    let f = serde_json::json!({
        "fragment_base_url": "https://cdn.example/dash/v1/",
        "fragments": [
            {"path": "init.mp4"},
            {"url": "https://cdn.example/x/seg1.m4s", "duration": 4},
            {"path": "seg2.m4s", "byte_range": {"start": 10, "end": 20}},
            {"path": "seg3.m4s", "range": "20-29"}
        ]
    });
    let p = dash(&f).unwrap();
    assert_eq!(p[0].url.as_str(), "https://cdn.example/dash/v1/init.mp4");
    assert_eq!(p[1].url.as_str(), "https://cdn.example/x/seg1.m4s");
    assert_eq!(p[2].range, Some((10, 10)));
    assert_eq!(p[3].range, Some((20, 10)));
    assert!(dash(&serde_json::json!({"fragments": []})).is_none());
    assert!(dash(&serde_json::json!({"fragments": [{"path": "a"}]})).is_none());
}

#[test]
fn aes_128_pieces_decrypt_as_yt_dlp_decrypts_them() {
    use aws_lc_rs::cipher::{
        AES_128, EncryptionContext, PaddedBlockEncryptingKey, UnboundCipherKey,
    };
    let key = *b"0123456789abcdef";
    let iv = sequence_iv(42);
    let plain: Vec<u8> = (0..1000u32).map(|i| (i * 7) as u8).collect();
    let k = PaddedBlockEncryptingKey::cbc_pkcs7(UnboundCipherKey::new(&AES_128, &key).unwrap())
        .unwrap();
    let mut sealed = plain.clone();
    k.less_safe_encrypt(&mut sealed, EncryptionContext::Iv128(iv.into()))
        .unwrap();
    assert_ne!(sealed[..16], plain[..16]);
    assert_eq!(decrypt(&sealed, &key, &iv).unwrap(), plain);
    // The wrong IV spoils the first block only (CBC); not whole blocks: none.
    let wrong = decrypt(&sealed, &key, &sequence_iv(41)).unwrap();
    assert_ne!(wrong[..16], plain[..16]);
    assert_eq!(wrong[16..], plain[16..]);
    assert_eq!(decrypt(&sealed[..15], &key, &iv), None);
    assert_eq!(iv_of("0x1"), Some(sequence_iv(1)));
    assert_eq!(iv_of("12"), None);
}

/// What a piece holds is taken by its content: media from its first byte, media behind a
/// picture's header (taken off), a web page (refused).
#[test]
fn pieces_are_taken_by_their_content() {
    let mut ts = vec![0u8; 188 * 4];
    for k in 0..4 {
        ts[k * 188] = 0x47;
    }
    assert_eq!(held(&ts), Held::Media);
    let png: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\nIDATx\x9cc\0\x01\0\0\x05\0\x01\r\n-\xb4\0\0\0\0IEND\xaeB`\x82";
    let mut disguised = png.to_vec();
    disguised.extend(&ts);
    assert_eq!(held(&disguised), Held::After(png.len()));
    assert_eq!(taken(disguised).unwrap(), ts);
    let mut jpeg = b"\xff\xd8\xff\xe0\0\x10JFIF\0\x01\x01\0\0\x01\0\x01\0\0\xff\xd9".to_vec();
    let mut fmp4 = b"\0\0\0\x18stypmsdh\0\0\0\0msdhmsix".to_vec();
    fmp4.extend(b"\0\0\0\x10moof\0\0\0\0\0\0\0\0");
    jpeg.extend(&fmp4);
    assert_eq!(held(&jpeg), Held::After(22));
    assert_eq!(
        held(b"<!DOCTYPE html><title>Access denied</title>"),
        Held::Page
    );
    assert_eq!(held(b"  \n<html><body>Forbidden"), Held::Page);
    assert_eq!(held(b"{\"error\":\"token expired\"}"), Held::Page);
    // Bytes it can't tell are taken as they are (a sound's raw frames, another container).
    assert_eq!(held(&[1, 2, 3, 4, 5]), Held::Media);
    // A real picture with no media after it is taken as it is.
    assert_eq!(held(png), Held::Media);
}

/// A kept list reads back as it was written, its keys with it; a list from another version or
/// damaged is none.
#[test]
fn a_kept_list_reads_back() {
    let dir = tempfile::tempdir().unwrap();
    let p = hls(
        "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"k.bin\"\n#EXTINF:4,\na.ts\n#EXT-X-BYTERANGE:10@5\n#EXTINF:4,\nb.ts\n#EXT-X-ENDLIST",
        &base(),
        None,
        None,
    )
    .unwrap();
    let mut keys = HashMap::new();
    keys.insert(p[0].key.clone().unwrap().uri, Ok(*b"0123456789abcdef"));
    keys.insert(base().join("refused.bin").unwrap(), Err("403".into()));
    save(dir.path(), Some(&base()), &p, &keys);
    let s = saved_in(dir.path()).unwrap();
    assert_eq!(s.pieces, p);
    assert_eq!(s.source, Some(base()));
    let back = s.keys();
    assert_eq!(back.len(), 1, "a refused key isn't kept");
    assert_eq!(
        back.values().next().unwrap().as_ref().unwrap(),
        b"0123456789abcdef"
    );
    std::fs::write(
        dir.path().join("list.json"),
        b"{\"version\": 9, \"pieces\": []}",
    )
    .unwrap();
    assert!(saved_in(dir.path()).is_none());
}

/// The total while pieces come never stands still under what is still to come, even when the
/// estimate was far too low (the progress would stop at its end while bytes still came): each
/// piece not whole adds what is left of it.
#[test]
fn the_total_grows_past_a_low_estimate() {
    let s = Shared::default();
    let n = 10;
    *s.each.lock().unwrap() = vec![(0, None); n];
    // An estimate a tenth of the real size (10 pieces of 1000 bytes).
    assert_eq!(s.total(n, Some(1000)), Some(1000));
    assert_eq!(s.total(n, None), None);
    for i in 0..n {
        // Piece i under way, half in, its length said.
        s.each.lock().unwrap()[i] = (500, Some(1000));
        s.downloaded.fetch_add(500, Ordering::Relaxed);
        let t = s.total(n, Some(1000)).unwrap();
        let got = s.downloaded();
        assert!(t > got, "piece {i}: total {t} reached with {got} in");
        assert!((got as f64 / t as f64) < 0.999, "piece {i}: {got} of {t}");
        // Whole.
        s.each.lock().unwrap()[i] = (1000, Some(1000));
        s.downloaded.fetch_add(500, Ordering::Relaxed);
        s.whole.fetch_add(1, Ordering::Relaxed);
        s.whole_bytes.fetch_add(1000, Ordering::Relaxed);
        if i + 1 < n {
            assert!(
                s.total(n, Some(1000)).unwrap() > s.downloaded(),
                "after piece {i}"
            );
        }
    }
    assert_eq!(s.total(n, Some(1000)), Some(10_000));
}

/// A key the browser's page got is taken for its address: well formed only, as given.
#[test]
fn keys_the_browser_gave() {
    let u = "https://keys.example/given/k.bin?t=1";
    assert_eq!(
        give_keys(&[
            (u.into(), hex::encode(b"0123456789abcdef")),
            ("https://keys.example/short".into(), "00ff".into()),
            ("file:///c/k.bin".into(), hex::encode(b"0123456789abcdef")),
            ("not an address".into(), hex::encode(b"0123456789abcdef")),
        ]),
        1
    );
    assert_eq!(
        given(&Url::parse(u).unwrap(), None),
        Some(*b"0123456789abcdef")
    );
    assert_eq!(
        given(&Url::parse("https://keys.example/short").unwrap(), None),
        None
    );
}

/// #owner (Boomplay): every song's playlist names one key address, each song's key its own. A
/// key given with its playlist goes to that playlist alone (its address's query, a token that
/// changes at every play, aside), never to another song's; one given for any playlist still
/// goes to any.
#[test]
fn a_key_given_for_its_playlist_is_that_song_s_alone() {
    let shared = "https://music.example/resource/encrypt/getKey";
    let a = "https://music.example/10/aa/song-a.m3u8?token=1";
    let b = "https://music.example/10/bb/song-b.m3u8?token=2";
    assert_eq!(
        give_list_keys(&[
            (shared.into(), hex::encode(b"song-a-key-16byt"), a.into()),
            (shared.into(), hex::encode(b"song-b-key-16byt"), b.into()),
            (
                shared.into(),
                hex::encode(b"song-x-key-16byt"),
                "not a list".into()
            ),
        ]),
        2
    );
    let at = |s: &str| Url::parse(s).unwrap();
    let key = at(shared);
    assert_eq!(
        given(
            &key,
            Some(&at("https://music.example/10/aa/song-a.m3u8?token=9"))
        ),
        Some(*b"song-a-key-16byt")
    );
    assert_eq!(given(&key, Some(&at(b))), Some(*b"song-b-key-16byt"));
    assert_eq!(
        given(&key, Some(&at("https://music.example/10/cc/song-c.m3u8"))),
        None,
        "another song gets neither"
    );
    assert_eq!(given(&key, None), None);
    let any = "https://keys.example/any/k.bin";
    give_keys(&[(any.into(), hex::encode(b"any-list-key-16b"))]);
    assert_eq!(given(&at(any), Some(&at(a))), Some(*b"any-list-key-16b"));
}
