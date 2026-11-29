# Dannex Download Manager (Android)

Standalone Kotlin + Jetpack Compose companion and standalone download manager for **Dannex Download Manager (DDM)**, licensed under **GPL-3.0-or-later**.

## Build & Test

```bash
# Compile debug APK and run all unit & Robolectric tests
gradle assembleDebug testDebugUnitTest

# Run Android Lint
gradle lintDebug

# Build R8-minified release APK (debug-signed in local workspace; sign with release key for distribution)
gradle assembleRelease
```

## Architecture

- `com.example.naming`: `FileTypes` (`typed`, `extOfType`, `Content-Disposition`) and `TitleFormatter` (`niceTitle`).
- `com.example.remote`: `PairingLink`, `TrustFactory` (single-CA pinning + SAN IP/DNS verification), `TokenVault` (Android Keystore AES-256-GCM), `DesktopRemoteClient`, `NsdDiscoveryManager` (`_ddm._tcp.`), `DesktopRepository`.
- `com.example.downloads`: `PhoneDownloadManager`, `PhoneDownloadWorker` (WorkManager + `dataSync` foreground service, multi-connection ranges, MediaStore scoped storage), `DownloadPlanner`, `SpeedLimiter`, `NotificationHelper`.
- `com.example.torrent`: `LibtorrentController` (`libtorrent4j`), `TorrentStreamPlanner` (header + footer + sequential lookahead pieces).
- `com.example.player`: `PlaybackService` (`MediaSessionService`), `TorrentStreamDataSource`, `SidecarSubtitleFinder`, `DannexPlayerScreen` (Media3).
- `com.example.ui`: Material 3 DDM theme (`#60CDFF` dark / `#0078D4` light), adaptive `NavigationBar`/`NavigationRail`, Phone, Computers, Pair, Share sheet, Player, Settings, About, and Licenses screens.
