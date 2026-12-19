use super::*;

#[test]
fn form_bodies() {
    let url = form_fields(
        Some("application/x-www-form-urlencoded"),
        b"token=abc&note=hello+world",
    );
    assert_eq!(url[0], ("token".into(), "abc".into()));
    assert_eq!(url[1], ("note".into(), "hello world".into()));
    let body = "--XyZ\r\nContent-Disposition: form-data; name=\"note\"\r\n\r\nhi\r\nthere\r\n\
                    --XyZ\r\ncontent-disposition: form-data; name=\"token\"\r\n\r\nabc\r\n--XyZ--\r\n";
    let mp = form_fields(Some("multipart/form-data; boundary=XyZ"), body.as_bytes());
    assert_eq!(
        mp,
        vec![
            ("note".into(), "hi\r\nthere".into()),
            ("token".into(), "abc".into())
        ]
    );
    let plain = form_fields(Some("text/plain"), b"token=abc\r\nnote=x\r\n");
    assert!(plain.contains(&("token".into(), "abc".into())));
    assert!(form_fields(Some("multipart/form-data"), body.as_bytes()).is_empty());
}

#[test]
fn file_query_and_disposition() {
    let q = split_query("seed=3&cd=report%20final.pdf&rate=1K").unwrap();
    assert_eq!(q.seed, 3);
    assert_eq!(q.faults.rate, Some(1024));
    assert_eq!(
        content_disposition(&q, Some("x.bin")).unwrap(),
        "attachment; filename=\"report final.pdf\""
    );
    let q = split_query("cdstar=r%C3%A9sum%C3%A9%20(1).pdf&inline=1").unwrap();
    assert_eq!(
        content_disposition(&q, None).unwrap(),
        "inline; filename=\"fallback-name.zip\"; filename*=UTF-8''r%C3%A9sum%C3%A9%20%281%29.pdf"
    );
    let q = split_query("inline=1").unwrap();
    assert_eq!(content_disposition(&q, None).unwrap(), "inline");
    assert!(content_disposition(&split_query("").unwrap(), None).is_none());
    assert!(content_disposition(&split_query("inline=bare").unwrap(), Some("a.pdf")).is_none());
    assert!(split_query("inline=maybe").is_err());
    assert!(split_query("cd=a%0Ab").is_err());
    assert_eq!(mime_type("A.PDF"), "application/pdf");
    assert_eq!(mime_type("x.mp3"), "audio/mpeg");
    assert_eq!(mime_type("noext"), "application/octet-stream");
}

#[test]
fn a_clients_own_treatment() {
    let c = Client::parse("line=2M&gone_after=5M&cut=1&max_conns=2").unwrap();
    assert_eq!((c.line, c.gone_after), (Some(2 << 20), Some(5 << 20)));
    assert!(c.cut);
    assert_eq!(c.faults.max_conns, Some(2));
    assert_eq!(Client::parse("").unwrap(), Client::default());
    assert!(Client::parse("line=fast").is_err());
    // Its line takes its own time, whatever it carries, and is dead after so many bytes.
    let line = Line::new(&c);
    assert_eq!(line.chunk(u64::MAX), (2 << 20) / 20);
    assert!(line.dead().is_none());
    line.sent.store(5 << 20, Ordering::SeqCst);
    assert!(matches!(line.dead(), Some(Dead::Cut)));
}
