# Downloads on your Android phone

[DDM for Android](https://dannex.kavangi.co.ke/android.html) downloads on the phone itself:
several connections per file, torrents, pause and resume. This page is about what a phone does to
a long download, and what to allow so that it finishes by itself. Sending downloads to your
computer is in [Control DDM from your phone](remote-control.md).

## What you can do while it downloads

- **Turn the screen off, or use another app.** The download goes on. A notification shows how far
  it is, with **Pause**.
- **Swipe DDM away from the recent apps.** The download goes on on most phones. On some (Tecno,
  Infinix, itel, Xiaomi, Oppo, vivo, Huawei and others) a swipe or the battery saver stops the app:
  see [Keep downloads running](#keep-downloads-running).
- **Restart the phone.** Downloads go on from where they were once it has started, without opening
  DDM. To have them wait instead, turn off **Settings → Network and battery → Go on after a
  restart**.
- **Force stop DDM** in the phone's settings. Android then starts nothing of it until you open
  it; downloads go on from where they were when you do.

Nothing that was downloaded is lost in any of these cases, as long as the server lets a download
be resumed (nearly all do).

## Keep downloads running

Many phones close apps in the background to save the battery. When that happened to DDM in the
middle of a download, its **Downloads** tab says so in a card: **The phone stopped DDM while a
download was running**. **Show me how** opens the steps for your phone, each with a button that
opens the right screen. They are always in **Settings → Network and battery → Keep downloads
running** too.

| Phone | What to allow |
|---|---|
| All phones | Android asks once whether DDM may run without battery limits: choose **Allow** |
| Tecno, Infinix, itel | **Phone Master → Auto-start management**: turn on Dannex Download Manager |
| Xiaomi, Redmi, POCO | **Autostart** (or **Background autostart**): on. In the app's **Battery saver**: **No restrictions** |
| Oppo, realme, OnePlus | The app's page → **Battery usage**: **Allow background activity** and **Allow auto launch** |
| vivo, iQOO | **Autostart**: on. **Battery → Background power consumption management**: let it use power in the background |
| Huawei, Honor | **App launch**: switch off "manage automatically" for it, and leave all three choices on |
| Samsung | **Battery → Background usage limits → Never sleeping apps**: add it |

The names differ a little between versions. On most of these phones you can also open the recent
apps, press and hold DDM's card and tap the padlock: a swipe then doesn't stop it.

### "Downloads may pause now and then"

Newer Androids let an app download in the background freely only for a while: without the **Allow**
above, Android 12 and later may not let DDM keep its downloads' notification once it had to start
again by itself, and Android 15 and later end it after six hours of downloading in one day. DDM then
goes on as an ordinary background task, just as fast, but Android may pause it for a while: when its
time for background work is used up, when the network changes, or while the phone sleeps. It goes
on by itself from where it was, and a quiet notification says so. Open DDM once: it goes on without
pauses, and the six hours start again.

## Wi-Fi and mobile data

When the phone goes from Wi-Fi to mobile data or back, the running connections move to the new
network within seconds and go on from the byte they were at.

- With **Wi-Fi only** on, downloads wait on mobile data ("Waiting for Wi-Fi") and go on by
  themselves on the next Wi-Fi, also with the app closed.
- On a Wi-Fi that asks you to sign in first (a hotel, an airport), downloads wait: "Waiting: sign
  in to the Wi-Fi". The sign-in page is never saved in place of your file.
- When the file on the server changed since the download began, its first half wouldn't fit the
  second: DDM notices and starts it again.

## Where files are saved

**Download/Dannex** on the phone, or the folders you choose in **Settings → Saving files**, a memory
card's included.

- **The same file again**: the new one is numbered, `film (1).mp4`, also when the first is from before
  you installed DDM again (Android no longer shows DDM that file, but keeps its name).
- **No room**: said before the download begins. DDM sets the whole file's room aside then, so the
  phone filling up meanwhile doesn't stop it (on a memory card the file grows as it comes instead).
  If it runs out of room all the same, the download waits and goes on by itself once there is room.
- **The memory card is taken out**, or DDM may no longer write in the folder: the download waits
  ("Waiting for its folder") with what it has, and goes on when the folder is back.
- **Files over 4 GB on a memory card**: many cards are formatted as FAT32, which holds no file that
  large. DDM says so before it downloads anything. Choose a folder on the phone, or format the card
  as exFAT (this erases it).
- **Straight to a memory card**, a file comes over one connection and is written from front to
  back: cards are slow at anything else, and a large file would first be filled with zeros.
- **Long names** are shortened to what the phone's storage takes, the ending (`.mp4`) kept.

## It still stops?

1. Look at **Settings → Network and battery**: **Run in the background** must read "Allowed".
2. Go through **Keep downloads running** again: some phones turn the choices off after an update.
3. Turn off the phone's power saving mode while it downloads: it may hold back every app.
4. Tell us the phone's model and Android version on
   [GitHub](https://github.com/Riskraptor/dannexdownloadmanager/issues): **Settings → Privacy
   and data → Share a report for support** collects what helps, without addresses or file names.
