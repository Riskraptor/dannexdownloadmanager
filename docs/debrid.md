# Debrid service accounts

A debrid service, such as Real-Debrid, AllDebrid, Premiumize or TorBox, is a paid account that downloads files from file hosts
on its own servers. It hands back a plain direct link, without the host's waits, speed caps
and captchas. With your account in DDM, a link from a host your service supports is unlocked
through the service, then downloaded by DDM like any file: all its connections, pause and
resume.

DDM supports four services: **Real-Debrid**, **AllDebrid**, **Premiumize** and **TorBox**.

> **Experimental:** built from each service's public API documentation, not yet confirmed with a
> real paid account. AllDebrid's answers were also checked against its real API with the public
> demo key from its documentation, which answers with sample data, not a real file. If something
> doesn't work with your account, please
> [open an issue](https://github.com/Riskraptor/dannexdownloadmanager/issues) (never paste your
> token or key in it).

## Add your account

1. **Options → Accounts → Add...**
2. Pick the service, then either:
   - **Sign in in the browser** (Real-Debrid, AllDebrid and TorBox): DDM shows a code and opens
     the service's page (TorBox's is also at `tor.box/link`). Type the code there (AllDebrid's
     page already has it) and allow DDM. The dialog notices on its own.
   - or paste your **API token** (**Find my token** opens the service's page that shows it),
     then **Use the token**. Premiumize signs in this way only: paste the API key from its
     Account page.
3. DDM checks the account and shows its name and whether it is premium. **OK** keeps it.

The list's order is the order accounts are asked: a link goes through the first account
whose service supports its host. **Up** and **Down** change it.

**Download supported file-host links through these accounts** turns it all off and on.

## Torrents through the service

Tick **Send torrents and magnet links to the first account instead of to peers** in
**Options → Accounts**. A magnet link (Add URL, the browser, the clipboard, a drop) or a
`.torrent` file (Add torrent's **Download Now** or **Later**) then goes to the first account in
the list:

1. The service downloads the torrent on its own servers. The list shows how far it is, such as
   **45% at Real-Debrid**. A torrent the service already has is ready at once.
2. DDM then downloads its files from the service over HTTP, as any download, into the
   **Torrents** folder. A torrent of several files gets a folder of its own there.
3. Once every file is here, DDM removes the torrent from the account's list. On Premiumize,
   only the transfer's record goes: its files stay in your cloud.

- Your computer never connects to the torrent's peers.
- A `.torrent` file is sent as its magnet link (its hash, its name and its trackers). Every file
  you ticked in Add torrent is downloaded. Real-Debrid is asked for those alone; the other services
  fetch the whole torrent, and DDM takes the ticked files from them.
- Stopped, or after a restart, the download continues where it was: the service isn't sent the
  torrent again, and files already downloaded aren't downloaded again.
- A file of something else that already has one of the torrent's names stays as it is: the
  torrent's own is saved with a number.
- A torrent the service calls ready but lists no files for is asked about again for a while. If the
  list never comes, the download says so, and the torrent stays at the service.
- A file name that would land outside the torrent's folder (`../`) stops the download, and
  nothing is written.
- If the service can't get the torrent (no peers, too big, refused), the list says why.

### Torrents the service already has

**Take torrents the service already has from it (they start at once)**, in **Options →
Accounts**, is on by default once you have an account that can tell. Before a torrent goes to
peers, DDM asks the first such account whether it has that torrent already:

- Every magnet link is asked about (Add URL, the browser, the clipboard, a drop), and so is a
  `.torrent` file's **Download Now** or **Later** in Add torrent.
- If the service has it, the torrent goes through the service: it is ready there at once, and its
  files come over HTTP at your account's speed. Until its first file starts, the list says where
  it comes from, such as **From TorBox's cache**.
- If it doesn't, the torrent goes to peers as before. So does one whose answer takes more than 3
  seconds, or fails. The answer usually comes in well under a second: that is all a torrent the
  service doesn't have waits.
- A `.torrent` file with some of its files unticked goes to peers: the service always fetches
  every file of a torrent.

How each service is asked:

| Service | How DDM asks |
|---|---|
| TorBox | Whether the torrent's hash is in its cache. |
| Premiumize | Whether the magnet link is in its cache. |
| AllDebrid | DDM adds the magnet, and AllDebrid says whether it is ready. One that isn't is taken away again at once; one that is gets downloaded as it is, so nothing is sent twice. |
| Real-Debrid | It can't be asked: Real-Debrid no longer says which torrents it has. Its torrents go to peers, unless the choice below sends them all to the service. |

With **Send torrents and magnet links to the first account instead of to peers** ticked, every
torrent goes to the service anyway, and this choice is greyed out.

### Play while downloading

A torrent coming from the service plays while it downloads: click **Play while downloading** in
its progress window, or right-click it and choose it, the menu's first item. The Dannex Player
reads each file from the service's own link, so skipping ahead plays at once, wherever DDM's
download has got to. A link that can't skip (the service doesn't take ranges for it) plays from
the file DDM is downloading instead, as it comes. Files already downloaded play from the disk.

## What happens to a link

- Add URL, the clipboard, the browser's **Download with DDM** link menu,
  and batch downloads go through the account when its service supports
  the link's host.
- A download the browser had already started (DDM took it over from the browser) is
  downloaded as it is: the host is already sending the file.
- The command line's `get` and `resume` use the same accounts, and say `through Real-Debrid`;
  `--direct` downloads the address itself ([command line](command-line.md)).
- The list keeps the host's link. The direct link is never shown or copied: the services
  forbid sharing it. It lives only in the download's resume data, and when it expires DDM asks
  the service for a new one.
- A link the service can't give says why in the list: sign in again, premium needed, the host
  is down (DDM tries again later), the file is gone, and so on.
- AllDebrid sometimes needs a while to prepare a link. DDM waits for it, up to 10 minutes,
  and the list says so.
- TorBox first downloads the file to its own servers (at once when it has it already). DDM
  waits for it, up to an hour, and the list says how far it is, such as **40% at TorBox**.
  Once the download is done, or taken off DDM's list, it leaves your account's list of web
  downloads on TorBox; a paused one keeps its place there, to go on with.
- DDM asks each service well under its request limit: Real-Debrid at most 120 times a minute
  (it allows 250), AllDebrid 300 (it allows 600), Premiumize 60 (it publishes no limit), TorBox
  120 (it allows 300 a minute, and 60 new web downloads an hour). When a service says it's
  asked too often, DDM waits.

## Download one link directly instead

- **Download File Info** says which account a link goes through: **Download through
  Real-Debrid (your account)**, ticked. Untick it to download that one link directly, without
  the service. DDM looks the address up again the new way, so the name and size shown are the
  ones you will get. A download the browser had already started shows it unticked.
- For a download already in the list, **File Properties** has the same choice beside the login:
  **Through Real-Debrid**. It can be changed while the download isn't running. The next start
  goes the new way, and continues from what is already downloaded when the file is the same.
- DDM keeps the choice with the download, after a restart too.

## Your account, your rules

- Use only your own account. Sharing an account or its links breaks the services' terms and
  can get the account suspended.
- DDM sends the service only the links you download through it, and your account's token or
  key. Nothing else.
- DDM ships no list of hosts or links; the service says which hosts it supports.

## Where the sign-in is kept

In the system's keychain, as are Sites Logins' passwords and the proxy's. DDM's settings keep
only a reference to it. **Options → Accounts** says where they are on your computer.

- **Windows**: in **Windows Credential Manager** (Control Panel → Credential Manager → Windows
  Credentials), as entries named `Dannex Download Manager/…`, for your Windows account. They
  roam with your profile, as DDM's settings folder does.
- **Linux**: in the system keyring through the Secret Service (GNOME Keyring, KeePassXC, KDE's
  wallet with its Secret Service on), its default collection, as items labelled
  `Dannex Download Manager: …`. DDM never unlocks a locked keyring and never asks for its
  password: when the keyring is locked (some desktops that log in on their own leave it
  locked) or there is none (many tiling window managers), the sign-ins stay in DDM's settings,
  in a data folder only you may read (0700), as before.
- **macOS**: in the login keychain (**Keychain Access**), service `Dannex Download Manager`.
  macOS may ask once whether DDM may use them, after an update.
- **A portable copy** writes nothing outside its folder: it keeps them in its own settings
  (Windows: encrypted for your Windows account).

Sign-ins saved by an earlier version move to the keychain on the next start; the settings keep
the old copy until the keychain has it. When the keychain can't be read (a locked keyring), the
account shows **in the locked keyring** and comes back once the keyring is unlocked and DDM
starts again. A removed account's entry leaves the keychain with it.

**Uninstalling** on Windows with **remove the download list and settings** removes DDM's
entries from Credential Manager too. Elsewhere, or to remove them yourself:
`dannexdownloadmanager --forget-sign-ins` (only DDM's own entries).

DDM never writes the token to its event log, crash reports, the automation API or the
command line's output.
