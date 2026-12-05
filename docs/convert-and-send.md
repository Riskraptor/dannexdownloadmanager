# Convert and send

Turn a finished video or song into the file you need, and put it where you want it: on your
phone, or in OneDrive, Google Drive, Dropbox or iCloud Drive. By hand from the list, or by itself
when a download finishes.

## Convert

Right-click a finished video or sound file → **Convert to**:

| Choice | What you get |
|---|---|
| **MP3 · 320 / 192 / 128 kbps** | The sound as an MP3 every player reads. |
| **M4A (sound only)** | The sound as AAC. From a video whose sound is AAC already, it is copied out: seconds, whatever the length. |
| **MP4 for phones** | An MP4 (H.264 and AAC, up to 1920 pixels a side) that every phone and TV plays. A file that is H.264 and AAC already in another box (an MKV) is only repacked, without losing anything. |
| **Smaller video** | The same video at 720p and a lower quality, to share or keep. If it wouldn't be smaller, the original stays as it is. |

The new file goes beside the original, which stays unless you untick **Keep the original** in
the same menu (it then goes to the Recycle Bin, and the download in the list is the new file).
The list shows **Converting 45%** while it works, in the background; the download's log (its
tooltip) says how it went.

Video is converted on your graphics card when it can (NVIDIA, Intel, AMD, Apple, Windows' own
encoder), which is several times faster; otherwise on the processor. DDM's own joining and
converting helper does the work; while DDM is still getting it, the conversion waits (**Getting
ready...**). On Linux and macOS, install it with your system's package manager: DDM's note says
which package when it is missing.

## Send

Right-click a finished download → **Send to**:

- **Phone**: the phones you paired ([Control DDM from your phone](remote-control.md)) show it on
  DDM's page, under **Sent to this phone**, with **Save**. A save cut off by the network goes on
  where it stopped. It stays offered for a day.
- **OneDrive**, **Google Drive**, **Dropbox**, **iCloud Drive**: the ones set up on this computer.
  DDM puts the file in their folder and their own app uploads it. A copy, unless you tick
  **Move to cloud folders instead of copying**.
- **Other folder...**: any folder, such as a shared folder or a USB drive.

## Automatically

Right-click a download that is still downloading → **Convert to** or **Send to**: it happens
once it finishes (the menu shows the choice ticked; choose it again to take it back).

For every download of a category: **Convert to** (or **Send to**) → **Automatically...** (or
**Options → Save to → Convert and send...**), then
choose for each category what it is converted to and where it is sent, for example every video
to **MP4 for phones** and then to **Phone**.
