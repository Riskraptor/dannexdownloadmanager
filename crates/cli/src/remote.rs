//! The running app's downloads through its automation API (`status`, `pause`, `api`…), and a new
//! pairing code (`pair`).

use super::*;

/// Ask the running app (automation API) and print its answer, which is JSON already; an
/// `{"error"}` answer fails the command.
pub(super) fn ask(cmd: mdm_ipc::Command) -> anyhow::Result<()> {
    let answer = mdm_ipc::request(&cmd)
        .map_err(|e| anyhow::anyhow!("Dannex Download Manager isn't running ({e})"))?;
    println!("{answer}");
    if serde_json::from_str::<mdm_ipc::api::ErrorAnswer>(&answer).is_ok() {
        return Err(Reported.into());
    }
    Ok(())
}

/// `pair`: a new pairing code from the running app, printed for a person.
pub(super) fn pair() -> anyhow::Result<()> {
    let answer = mdm_ipc::request(&mdm_ipc::Command {
        pair: true,
        ..Default::default()
    })
    .map_err(|e| anyhow::anyhow!("Dannex Download Manager isn't running ({e})"))?;
    match mdm_ipc::api::parse::<mdm_ipc::api::PairAnswer>(&answer).map_err(anyhow::Error::msg)? {
        Ok(a) => {
            println!("{}", a.qr);
            println!(
                "Open {} on the phone (or scan the code above),",
                a.urls.join("  or  ")
            );
            println!(
                "then enter the code {} {} (it works once, for {} minutes).",
                a.code.get(..4).unwrap_or_default(),
                a.code.get(4..).unwrap_or_default(),
                a.minutes
            );
            Ok(())
        }
        Err(e) => {
            eprintln!("{}", e.error);
            Err(Reported.into())
        }
    }
}

/// An automation API action on the running app's downloads; prints its answer.
pub(super) fn act(action: &str, ids: Vec<u64>) -> anyhow::Result<()> {
    ask(mdm_ipc::Command {
        action: Some(action.into()),
        ids,
        ..Default::default()
    })
}
