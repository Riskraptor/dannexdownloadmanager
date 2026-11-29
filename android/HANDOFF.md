# DDM Android Handoff

## 1. Desktop Integration & Protocol Requirements

The Android app talks to the desktop remote HTTPS server (`crates/remote`) using single-CA pinning (`GET /ca.crt`), `Authorization: Bearer <token>`, and no `Origin` header. Two optional/new desktop capabilities are designed with clean fallbacks:

### A. mDNS / DNS-SD Advertisement (`_ddm._tcp.`)

- **Service type**: `_ddm._tcp.`
- **Port**: Desktop remote HTTPS port (e.g. `8463`).
- **TXT records**:
  - `ca=<64-char lowercase hex SHA-256 of CA DER>`: Primary matcher used by `NsdDiscoveryManager` to match a paired computer even if its display name was edited on the phone.
  - `id=<computer_id>`: Secondary matcher matching the `id` returned by `POST /api/pair`.
- **Why**: When DHCP or switching between Wi-Fi and Ethernet changes the desktop's LAN IP, Android automatically resolves `_ddm._tcp.` and updates the computer's stored `host`/`port` in Room without requiring re-pairing.
- **Fallback**: If `_ddm._tcp.` is not advertised yet, `DesktopRepository` marks the computer unreachable after exponential backoff (`2, 4, 8, 16, 32, 60s`) and prompts the user to re-scan if needed.

### B. Streaming Completed Desktop Media into Dannex Player

- **Method & Path**: `GET /api/file/{id}` (where `{id}` is `DownloadInfo.id` from `GET /api/list`)
- **Request Headers**:
  - `Authorization: Bearer <token>`
  - `Range: bytes=<start>-<end>` (optional; standard HTTP byte-range for seeking)
- **Response**:
  - `200 OK` or `206 Partial Content` with `Content-Type`, `Content-Length`, `Accept-Ranges: bytes`, and `Content-Range` when ranged.
  - `404 Not Found` if the file was moved/deleted on disk; `401 {"code":"not-paired"}` if unpaired.
- **Why**: Lets Dannex Player (`OkHttpDataSource.Factory` with the computer's pinned CA client and Bearer token) stream completed video/audio files directly from the paired computer without duplicating them to the phone first.
- **Fallback**: If the desktop returns `404` or `501`, ExoPlayer surfaces a clean playback error without crashing, and the user can still use Desktop → "Send to phone" (`/get/{id}/{key}/{name}`).

## 2. Implemented & Verified

- **Clean-room & FOSS-only**: Zero proprietary SDKs (Firebase, Google Play services, ML Kit, analytics removed). Only Apache-2.0, MIT, BSD, and SIL OFL 1.1 libraries bundled.
- **Branding & Localization**: App name `"Dannex Download Manager"`, launcher label `"DDM"`, `applicationId = "ke.co.kavangi.dannex"`, About screen shows `"Copyright © 2026 Riskraptor"` and `GPL-3.0-or-later`. Every user-visible string resides in `res/values/strings.xml` with translator comments and `<plurals>`.
- **Pairing & Security**:
  - `PairingLink`: Parses `https://HOST:PORT/#pair=CODE&ca=SHA256` and legacy links without `&ca=`, plus manual `host:port` + 8-digit code.
  - `TrustFactory`: One-off bootstrap client for `GET /ca.crt`, constant-time SHA-256 verification, single-CA `X509TrustManager`, and SAN IP/DNS `HostnameVerifier` supporting leaf cert rotation under the same CA.
  - `TokenVault`: Android Keystore AES-256-GCM encrypted token storage.
  - CameraX + ZXing QR scanner (`PairComputerScreen`) with torch toggle and paste-link shortcut.
- **Phone Download Engine**:
  - Multi-connection HTTP/HTTPS range splitting (`DownloadPlanner`), persistent per-segment byte offsets in Room for crash/reboot resume, cooperative `SpeedLimiter`, Wi-Fi-only gating, Battery Saver awareness, exponential retry backoff, `MediaStore.Downloads` scoped storage + SAF tree support, and APK install prompt (`REQUEST_INSTALL_PACKAGES`).
- **Torrents & Dannex Player**:
  - `LibtorrentController` (`libtorrent4j`) with magnet/.torrent intake, file selection, mobile-data port gating (off by default), upload limit, seeding toggle, and `TorrentStreamPlanner` + `TorrentStreamDataSource` for sequential streaming (first + last pieces prioritized first).
  - Media3 `DannexPlayerScreen` + `PlaybackService` with gestures (horizontal seek, left brightness, right volume, double-tap ±10s), buffered seek bar, sidecar `.srt`/`.vtt`/`.ass` subtitles (preferred language first), audio tracks, playback speed, resume position, next episode, and Picture-in-Picture.
- **Tests**:
  - `NamingAndPlannerTest`: Unit tests for `FileTypes`, `TitleFormatter`, `PairingLink`, `DownloadPlanner`, `TorrentStreamPlanner`, `SidecarSubtitleFinder`.
  - `FakeDdmServerTest`: OkHttp `MockWebServer` + `okhttp-tls` end-to-end TLS CA tests covering pairing, `wrong-code`/`no-code`/`too-soon`/`not-paired`/`no-answer`, leaf cert rotation under the same CA, `/api/list`, `/api/add`, `/api/torrent`, `/api/act`, `/api/queue`, `/api/share`, `/api/sent/done`, and `/api/forget`.
  - `ExampleRobolectricTest`: Robolectric Compose UI tests verifying branding, About copyright/GPL notice, and Licenses screen.

## 3. Environment Notes / Known Gaps

- This cloud build environment does not contain the desktop Rust workspace (`crates/`) or a live Android Emulator / ADB device, so desktop-side integration tests (`cargo build` + `adb reverse` + device `screencap`) must be executed on the local Windows workstation with `D:\Projects\Dannex Download Manager`.
- Because `minSdk` is `26` and `compileSdk` / `targetSdk` match the AI Studio Gradle toolchain (`36`), verify `assembleRelease` APK size and run `androidTest` instrumented screenshot capture on the local headless emulator after placing this project under `android\`.
