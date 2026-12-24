//! Download video while the helpers come, or change.

use super::*;

/// #743: Download video takes the helpers as found beside the window (`found_tools`, read
/// there): a new answer is taken, a looked-up video's qualities following ffmpeg (the merged
/// ones once it is there, as when the window read it on its own thread after an install). The
/// same answer again changes nothing, and the older one, still standing while the folder is
/// read again after an install, doesn't undo what the install read on its own thread.
#[test]
fn the_helpers_found_beside_the_window_are_taken() {
    let mut d = looked_up(false);
    let v = d.video.as_ref().unwrap().0.clone();
    let choices = |d: &VideoDialog| d.video.as_ref().unwrap().1.clone();
    assert_eq!(choices(&d), mdm_tools::resolve::choices(&v, false));
    let tool = |exe: &str| mdm_tools::Installed {
        version: "1".into(),
        exe: PathBuf::from(exe),
    };
    let old: Tools = (None, Some(tool("yt-dlp")), None);
    d.take_tools(Some(old.clone()));
    assert_eq!(d.tools, Some(old.clone()));
    assert_eq!(choices(&d), mdm_tools::resolve::choices(&v, false));
    // ffmpeg installed, the helpers read after it on the install's thread.
    let new: Tools = (None, Some(tool("yt-dlp")), Some(tool("ffmpeg")));
    d.set_tools(new.clone());
    assert_eq!(choices(&d), mdm_tools::resolve::choices(&v, true));
    // The older answer, still standing: not taken back.
    d.take_tools(Some(old));
    d.take_tools(None);
    assert_eq!(d.tools, Some(new.clone()));
    // The folder read again, as the install read it: the same.
    d.take_tools(Some(new.clone()));
    assert_eq!(d.tools, Some(new));
    assert_eq!(choices(&d), mdm_tools::resolve::choices(&v, true));
}

/// What the person chose while a helper was still being got stays chosen once it is there: the
/// quality (its merged kind now), the kinds behind "More choices...", the sound, the name typed.
#[test]
fn a_choice_stays_when_the_helpers_come() {
    let tool = |exe: &str| mdm_tools::Installed {
        version: "1".into(),
        exe: PathBuf::from(exe),
    };
    let bare: Tools = (None, Some(tool("yt-dlp")), None);
    let whole: Tools = (None, Some(tool("yt-dlp")), Some(tool("ffmpeg")));
    let label = |d: &VideoDialog| d.video.as_ref().unwrap().1[d.chosen].label.clone();
    let row = |d: &VideoDialog, starts: &str| {
        let all = &d.video.as_ref().unwrap().1;
        let at = all.iter().position(|c| c.label.starts_with(starts));
        at.unwrap_or_else(|| panic!("{starts}: {all:?}"))
    };

    // Nothing chosen: the best there is now.
    let mut d = VideoDialog::blank(PathBuf::from("Videos"));
    d.tools = Some(bare.clone());
    d.show_sample_dubbed();
    assert_eq!(d.chosen, 0);
    d.set_tools(whole.clone());
    assert_eq!(d.chosen, 0);

    // A lower quality, another name.
    let mut d = VideoDialog::blank(PathBuf::from("Videos"));
    d.tools = Some(bare.clone());
    d.show_sample_dubbed();
    let at = row(&d, "720p");
    choose(&mut d, at);
    d.name = "Harbour.mp4".into();
    d.set_tools(whole.clone());
    assert!(label(&d).starts_with("720p"), "{}", label(&d));
    assert_eq!(d.name, "Harbour.mp4");

    // One of the kinds under the list, and the list stays open to them.
    let mut d = VideoDialog::blank(PathBuf::from("Videos"));
    d.tools = Some(bare);
    d.show_sample_dubbed();
    d.show_more();
    let kind = label(&d);
    let long = d.video.as_ref().unwrap().1.len();
    d.set_tools(whole);
    assert_eq!(label(&d), kind);
    assert_eq!(d.video.as_ref().unwrap().1.len(), long);
    assert!(d.more.is_empty());
}
