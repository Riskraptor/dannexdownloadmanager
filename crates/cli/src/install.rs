//! `install-ytdlp`, `install-ffmpeg`, `install-gallery-dl`: the helpers installed, checked against
//! their publishers' signatures or checksums.

use super::*;

/// `install-ytdlp`.
pub(super) async fn ytdlp(json: bool) -> anyhow::Result<()> {
    let dir = mdm_tools::tools_dir().ok_or_else(|| anyhow::anyhow!("no data folder"))?;
    let i = mdm_tools::install_latest(&dir, &mdm_tools::net(Proxy::System), None).await?;
    if json {
        emit(json!({ "tool": "yt-dlp", "version": i.version, "path": i.exe }));
    } else {
        println!(
            "yt-dlp {} verified and installed: {}",
            i.version,
            i.exe.display()
        );
    }
    Ok(())
}

/// `install-ffmpeg`.
pub(super) async fn ffmpeg(json: bool) -> anyhow::Result<()> {
    let dir = mdm_tools::tools_dir().ok_or_else(|| anyhow::anyhow!("no data folder"))?;
    let i = mdm_tools::ffmpeg::install_latest(&dir, &mdm_tools::net(Proxy::System), None).await?;
    if json {
        emit(json!({ "tool": "ffmpeg", "version": i.version, "path": i.exe }));
    } else {
        println!(
            "ffmpeg {} verified and installed: {}",
            i.version,
            i.exe.display()
        );
    }
    Ok(())
}

/// `install-gallery-dl`.
pub(super) async fn gallery_dl(json: bool) -> anyhow::Result<()> {
    let dir = mdm_tools::tools_dir().ok_or_else(|| anyhow::anyhow!("no data folder"))?;
    let i = mdm_tools::gallery::install_latest(&dir, &mdm_tools::net(Proxy::System), None).await?;
    if json {
        emit(json!({ "tool": "gallery-dl", "version": i.version, "path": i.exe }));
    } else {
        println!(
            "gallery-dl {} verified and installed: {}",
            i.version,
            i.exe.display()
        );
    }
    Ok(())
}
