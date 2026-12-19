//! `install-video-helper`, `install-join-helper`, `install-gallery-helper`: the helpers installed,
//! checked against their publishers' signatures or checksums, and named by what they do.

use super::*;

/// How the helpers are fetched: as the app fetches them, through `route`.
fn net(route: mdm_engine::Route) -> Options {
    Options {
        route,
        ..mdm_tools::net(Proxy::System)
    }
}

/// `install-video-helper`.
pub(super) async fn ytdlp(json: bool, route: mdm_engine::Route) -> anyhow::Result<()> {
    let dir = mdm_tools::tools_dir().ok_or_else(|| anyhow::anyhow!("no data folder"))?;
    let i = mdm_tools::install_latest(&dir, &net(route), None).await?;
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
pub(super) async fn ffmpeg(json: bool, route: mdm_engine::Route) -> anyhow::Result<()> {
    let dir = mdm_tools::tools_dir().ok_or_else(|| anyhow::anyhow!("no data folder"))?;
    let i = mdm_tools::ffmpeg::install_latest(&dir, &net(route), None).await?;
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
pub(super) async fn gallery_dl(json: bool, route: mdm_engine::Route) -> anyhow::Result<()> {
    let dir = mdm_tools::tools_dir().ok_or_else(|| anyhow::anyhow!("no data folder"))?;
    let i = mdm_tools::gallery::install_latest(&dir, &net(route), None).await?;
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
