//! `install-video-helper`, `install-join-helper`, `install-gallery-helper`: the helpers installed,
//! checked against their publishers' signatures or checksums, and named by what they do.

use super::*;

/// How the helpers are fetched: as the app fetches them, through Options' proxy, DNS and adapter.
fn net(way: &Way) -> Options {
    way.options(mdm_tools::net(way.proxy.clone()))
}

/// `install-video-helper`.
pub(super) async fn ytdlp(json: bool, way: &Way) -> anyhow::Result<()> {
    let dir = mdm_tools::tools_dir().ok_or_else(|| anyhow::anyhow!("no data folder"))?;
    let i = mdm_tools::install_latest(&dir, &net(way), None).await?;
    if json {
        emit(json!({ "tool": "video-helper", "version": i.version, "path": i.exe }));
    } else {
        println!(
            "The video helper {} verified and installed: {}",
            i.version,
            i.exe.display()
        );
    }
    Ok(())
}

/// `install-join-helper`.
pub(super) async fn ffmpeg(json: bool, way: &Way) -> anyhow::Result<()> {
    let dir = mdm_tools::tools_dir().ok_or_else(|| anyhow::anyhow!("no data folder"))?;
    let i = mdm_tools::ffmpeg::install_latest(&dir, &net(way), None).await?;
    if json {
        emit(json!({ "tool": "join-helper", "version": i.version, "path": i.exe }));
    } else {
        println!(
            "The joining and converting helper {} verified and installed: {}",
            i.version,
            i.exe.display()
        );
    }
    Ok(())
}

/// `install-gallery-helper`.
pub(super) async fn gallery_dl(json: bool, way: &Way) -> anyhow::Result<()> {
    let dir = mdm_tools::tools_dir().ok_or_else(|| anyhow::anyhow!("no data folder"))?;
    let i = mdm_tools::gallery::install_latest(&dir, &net(way), None).await?;
    if json {
        emit(json!({ "tool": "gallery-helper", "version": i.version, "path": i.exe }));
    } else {
        println!(
            "The gallery helper {} verified and installed: {}",
            i.version,
            i.exe.display()
        );
    }
    Ok(())
}
