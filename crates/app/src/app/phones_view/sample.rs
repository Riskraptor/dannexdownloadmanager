//! Made-up phones and files the Phones view draws for its screenshots, off the screens only
//! (`/show phones:sending`: the sends; `/show phones:sample`: everything, no phone needed).

use std::path::PathBuf;

use mdm_remote::receiving::{Stage, UploadView, Via};
use mdm_remote::sent::{Going, SendView};

use super::{Data, Phone};

/// The made-up phone.
pub(super) const PHONE: &str = "Pixel 8";

/// A minute ago, an hour ago..., as Unix seconds.
fn ago(secs: i64) -> u64 {
    (mdm_remote::devices::now() - secs).max(0) as u64
}

/// Here, or away since `secs` ago.
fn presence(listening: bool, secs: i64) -> String {
    let now = mdm_remote::devices::now();
    let p = mdm_remote::transfers::Presence {
        listening,
        seen: now - secs,
    };
    crate::phones::presence_text(&p, now)
}

/// The sends: one going, one waiting for its first bytes, one delivered.
pub(super) fn sends() -> Vec<SendView> {
    let send = |id: &str, name: &str, going: Going, size: u64, at: u64| SendView {
        id: id.to_owned(),
        name: name.to_owned(),
        link: false,
        device: PHONE.to_owned(),
        going,
        size,
        folder: None,
        at,
    };
    vec![
        send(
            "s1",
            "holiday-video.mp4",
            Going::Sending(287_000_000, 812_000_000),
            812_000_000,
            ago(40),
        ),
        send("s2", "report.pdf", Going::Waiting, 2_400_000, ago(300)),
        send("s3", "song.mp3", Going::Delivered, 6_100_000, ago(3_600)),
    ]
}

/// Everything: two phones (one here, one away), a file coming, one stalled, one saved, the
/// sends, and what the phones sent.
pub(super) fn data() -> Data {
    let downloads = PathBuf::from("C:/Users/Me/Downloads");
    let phones = vec![
        Phone {
            id: PHONE.to_owned(),
            name: PHONE.to_owned(),
            here: true,
            presence: presence(true, 0),
        },
        Phone {
            id: "tab".to_owned(),
            name: "Galaxy Tab S9".to_owned(),
            here: false,
            presence: presence(false, 7_200),
        },
    ];
    let view = |id: &str, name: &str, stage: Stage, have: u64, size: u64, rate: u64| UploadView {
        id: id.to_owned(),
        device: PHONE.to_owned(),
        device_name: PHONE.to_owned(),
        name: name.to_owned(),
        folder: None,
        batch: None,
        batch_files: None,
        size,
        have,
        rate,
        left: (rate > 0).then(|| size.saturating_sub(have) / rate.max(1)),
        via: Some(Via::Local),
        stage,
        dest: downloads.join(name),
        at: ago(20),
        sha256: None,
        verified: stage == Stage::Saved,
    };
    let views = vec![
        view(
            "u1",
            "Beach day.mp4",
            Stage::Receiving,
            118_000_000,
            264_000_000,
            9_400_000,
        ),
        view("u2", "IMG_2041.jpg", Stage::Saved, 3_800_000, 3_800_000, 0),
    ];
    let received = |name: &str, size: u64, at: u64| mdm_remote::history::Received {
        device: PHONE.to_owned(),
        device_name: PHONE.to_owned(),
        name: name.to_owned(),
        size,
        path: downloads.join(name),
        at,
        via: Some("local".into()),
        ..Default::default()
    };
    let history = vec![
        received("IMG_2041.jpg", 3_800_000, ago(60)),
        received("Voice note 12.m4a", 1_200_000, ago(5_400)),
        received("Lecture notes.pdf", 8_700_000, ago(90_000)),
    ];
    Data {
        phones,
        views,
        asks: Vec::new(),
        sends: {
            let mut s = sends();
            s.push(SendView {
                id: "s4".into(),
                name: "https://example.com/talks/open-source".into(),
                link: true,
                device: PHONE.to_owned(),
                going: Going::Received,
                size: 0,
                folder: None,
                at: ago(86_400),
            });
            s
        },
        // Every made-up file still there but the oldest (a file gone: only Forget).
        gone: [downloads.join("Lecture notes.pdf")].into(),
        history,
    }
}
