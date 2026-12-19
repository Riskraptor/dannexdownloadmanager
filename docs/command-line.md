# Command line and automation

[← Back to docs index](README.md)

DDM can be driven without its window in three ways:

- **The app's own command line**, the same switches as IDM's: hand a download to the running app from a script, a batch file or another program.
- **`dannexdownloadmanager-cli`**, a separate command-line tool: download files, videos and torrents in a terminal, with progress, without the app.
- **The automation API**: other programs list the running app's downloads (as JSON) and pause, start, remove or delete them, over a local, token-protected channel. AI assistants use it through DDM's MCP server: see [AI assistants](ai-assistants.md).

To run the whole app without a window, on a home server or a NAS, see [Run DDM on a server](server.md) (`dannexdownloadmanager --headless`); to control it from a phone, [Control DDM from your phone](remote-control.md).

The examples use Windows' paths; on macOS and Linux the programs have the same names without `.exe`.

## The app's command line

```
dannexdownloadmanager.exe /d URL [/p folder] [/f name] [/a] [/n] [/s]
```

| Switch | What it does |
|---|---|
| `/d URL` | The address to download. When DDM isn't running yet, it starts in the notification area and only the download's own window opens. |
| `/p folder` | Save it in this folder (else the category's folder from **Options → Save to**). |
| `/f name` | Save it under this name. With **Download File Info** showing, the window still looks the address up (its size, whether it resumes) and keeps your name. |
| `/a` | Add it to the main download queue without starting it. |
| `/n` | Silent: no **Download File Info** window, the download starts (or is queued, with `/a`) at once. |
| `/s` | Start the main download queue. |
| `/exit` | Save and close the running app. The setup uses it before an upgrade; it reaches DDM even when the command channel can't. |
| `/startup` | Start in the notification area, the window hidden: what **Start Dannex Download Manager with the computer** starts DDM with when you sign in. Where no notification area shows DDM's icon (some Linux desktops), DDM starts minimized. A running DDM stays as it is. |
| *a `.torrent` file or `magnet:` link* | Open it in **Add torrent** (what Windows passes when DDM opens torrents). |
| *a Metalink file (`.metalink`, `.meta4`)* | Open it: its one file in **Download File Info**, or its files in **Add Metalink**. See [Metalinks](adding-downloads.md#metalinks). |
| *an `ed2k://` link* | A file's opens in **Download File Info**, as `/d` with it does; a server's or a server list's adds its servers to **Options → eD2k** (what the system passes when DDM opens eD2k links). See [eD2k links](ed2k.md). |
| `--version`, `--help` | Print DDM's version, or the commands of `dannexdownloadmanager-cli`, in the terminal, and end: no window. |
| `--install-helpers` | Get the video helpers (the page reader, and on Windows the one that joins picture and sound) that are missing from DDM's data folder, checked as always, and close: no window, and nothing handed to a running DDM. It prints its progress, one line at a time (`get <helper> 1 2`, `progress 250`, `ready <helper> <version>`, `failed <helper> <why>`), and ends with exit code 0 once nothing is missing. The setup runs it after copying the files; DDM itself gets missing helpers in the background anyway. |

Switches can start with `/` or `-`, in any case. If DDM is running, the command goes to it; if not, DDM starts and carries it out. For example:

```
dannexdownloadmanager.exe /d https://example.com/files/report.pdf /p D:\Reports /n
dannexdownloadmanager.exe /d https://example.com/big.iso /a
dannexdownloadmanager.exe /s
```

## dannexdownloadmanager-cli

It comes with every download of DDM, next to the app (the installer puts it in DDM's folder). It works on its own: the app needn't run, except for `status` and `api`.

Every command that reaches the network, torrents, eD2k and the helpers too, goes through the network adapter chosen in **Options → Proxy / Socks**, if any. While that adapter isn't connected, the command sends nothing and says so.

Downloads, videos, galleries and DDM's helpers go through the proxy chosen there too (or its configuration script's), and look servers up with the DNS of **Options → Connection**. `--proxy` says otherwise for one command, before or after it: `--proxy none` goes straight to the servers, `--proxy system` through the system's proxy, `--proxy http://host:port` or `socks5://host:port` through that one. For a proxy with a login, write its name in the address (`http://name@host:port`) and put the password in the environment variable `DDM_PROXY_PASSWORD`: other programs on the computer can read a command line. Torrents and eD2k files always go as **Options** say.

| Command | What it does |
|---|---|
| `get URL [-o folder\|file] [-c connections] [-H "Header: value"]... [--checksum hash] [--dns choice] [--adapter name] [--networks [names]] [--one-server]` | Download a file with up to 8 connections (`-c`, 1 to 128), showing progress. `Ctrl+C` pauses it; `resume` continues. `--checksum` checks the finished file: hex MD5, SHA-1, SHA-256, SHA-512 or CRC32, optionally named (`sha256:…`). Like the app's own downloads, it goes through the proxy (a configuration script too), DNS, network adapter and User-Agent set in the app's **Options** (read from its settings, whether or not the app runs). `--dns` picks the DNS for this download: `system`; a service and how to ask it, `cloudflare-https`, `quad9-tls`, `google-plain`, `adguard-https`, `nextdns-tls`; DNS servers' addresses, `9.9.9.9,149.112.112.112`; or a DNS-over-HTTPS address (without it, the one in **Options → Connection**). It never falls back to the system's DNS. `--adapter` sends every connection through one network adapter, by its name (`Ethernet`, `wg0`) or one of its addresses (without it, the one in **Options → Proxy / Socks**, if any); when it isn't connected, nothing is sent and the download fails. `--networks` downloads over several internet connections at once, each with up to `-c` connections: their names, kinds or addresses separated by commas (`--networks "Wi-Fi,Ethernet"`, `--networks phone`), or, alone, those ticked in **Options → Connection → Internet connections**; without it, as set there ([Several internet connections at once](connections-and-speed.md#several-internet-connections-at-once)). What comes this way isn't counted against a connection's data limit, so one with a limit is used only when you name it. A link from a file host that one of your debrid accounts (**Options → Accounts**) supports goes through that account, as in the app, and `get` says `through Real-Debrid`; `--direct` downloads the address itself ([Debrid service accounts](debrid.md)). Other servers with the same file help, as in the app, once proven to have it; `--one-server` takes the address's server alone. An eD2k file's link (`"ed2k://\|file\|…\|/"`, quoted) downloads from the eD2k network through the servers given with `--ed2k-server host:port` (repeatable) or `--ed2k-server-met address`, and the sources in the link; `--seconds N` stops it after N seconds; `Ctrl+C` stops it, and the same command again goes on from what is there ([eD2k links](ed2k.md#command-line)). |
| `resume file.ddm.json [-c connections] [-H ...] [--direct] [--one-server]` | Continue a paused or broken download from the `.ddm.json` file next to it, through the app's proxy, DNS, adapter and User-Agent as `get`. Through a debrid account, as `get`: the service gives a new link when the old one expired; `--direct` continues from the address itself. |
| `install-gallery-helper` | Install or update DDM's gallery helper, for image galleries: its checksum list is checked against its author's signing key, the program against that list (Windows and Linux x86-64; elsewhere install it with your system's packages, as DDM's note says). |
| `gallery-get URL [-o folder] [--limit N] [-c N] [--adapter name]` | Download a gallery's pictures (a Wikimedia Commons category, a Flickr album, ...) into a folder named after it inside `-o`: DDM lists them and its downloader brings them in, `-c` at once (8 by default, as `get`'s connections); `--limit` takes at most that many, the first the site lists. Started again, it fetches only the new ones. `--adapter` sends all its connections through one network adapter, as for `get`. |
| `post-info URL` | A social site's post (Facebook, Instagram, X, TikTok, ...): every photo, video and sound in it, one line each (its place, kind, size when known, the file name it gets, its address), then what it holds. DDM's video and gallery helpers read it at once ([Posts](posts.md)). |
| `post-get URL [-o folder] [-f selector] [-c pieces]` | Download every photo and video in a post: several into a folder named after the post inside `-o`, one into `-o` itself, each named after the post ("author - words-2"). `-f` is the quality of its videos, as for `video-get` (up to 1080p by default); `-c` as for `video-get`. |
| `video-info URL` | What video a page holds (YouTube, Vimeo, ...), and the qualities to choose from. |
| `playlist-info URL [--from N] [--count N]` | A playlist's or channel's videos, one line each as they're listed: its place, length, title and address. `--from` is the first one (counted from 1), `--count` how many at most. |
| `playlist-get URL [-f selector] [-o folder] [-c pieces] [--from N] [--count N]` | Download a playlist's or channel's videos one after another, into a folder named after the list inside `-o`. `-f` is one quality for all, as for `video-get` (by default each video's best; `bv*[height<=720]+ba/b[height<=720]` = up to 720p; `ba` = the original sound; `mp3:320`, `opus:`, `flac:` as for `video-get`). `-c` as for `video-get`. |
| `video-get URL [-f selector] [-o folder] [-c pieces] [--subs langs] [--auto-subs] [--embed-subs] [--adapter name] [--section START-END [--exact-cut]] [--live-from-start]` | Download a video, in its best quality: the best picture joined with the best sound (without the joining and converting helper, the best file that has both). `-f` takes another quality's selector from `video-info` (`b` = the best single file; `ba` = the sound alone as the site has it, not converted; `mp3:320`, `mp3:256`, `mp3:192` or `mp3:128` = the sound as an MP3 at that bitrate, `mp3:0` at its best variable one; `opus:` = as Opus; `flac:` = as FLAC, lossless but no better than the site's sound; conversions need the joining and converting helper). `-c`: DDM's own downloader brings each stream DDM finds over this many connections (8 by default, 1 to 128), a stream in pieces (HLS, DASH) this many pieces at once. `--subs` saves subtitles beside it: language codes from `video-info` (`en,fr`), or `all` for every one the uploader gave; `--auto-subs` takes the site's automatic captions instead; `--embed-subs` puts them into the video (needs the joining and converting helper, MP4 or MKV). `--adapter` sends all the download's connections, the helpers' too, through one network adapter, as for `get`; when it isn't connected, nothing starts. `--section 1:00-2:30` saves only that part (`h:mm:ss`, `m:ss` or seconds; `1:00-` to the end, `-0:45` from the start; needs the joining and converting helper), its file name marked with it (`Talk (1m00s-2m30s).mp4`); `--exact-cut` cuts exactly at the times instead of the nearest keyframes (slower). A live broadcast is recorded from now, or from its start with `--live-from-start`; Ctrl+C stops the recording and keeps what came ([Record a live broadcast](video.md#record-a-live-broadcast)). |
| `install-video-helper`, `install-join-helper` | Install or update the helpers videos need: the page reader (checked against its publisher's signing key) and the one that joins picture and sound and converts sound (Windows, checked against its published checksums; on macOS and Linux DDM uses the system's). |
| `torrent-info SOURCE` | A torrent's name, files (numbered) and size; `SOURCE` is a magnet link or a `.torrent` file. |
| `torrent-get SOURCE [-o folder] [--files 0,2] [--use-existing]` | Download a torrent, or only some of its files. If some of its files are already in the folder, it stops and names them; `--use-existing` uses them instead (what matches is kept, the rest downloaded). |
| `torrent-create PATH -o file.torrent` | Make a `.torrent` of a file or folder (peers find it through the DHT). |
| `status` | The running app's downloads, as JSON, with their ids (the automation API must be on). |
| `pause ID...`, `start ID...` | Pause running downloads, or start (resume) stopped, queued or failed ones, in the running app. |
| `remove ID...`, `delete ID...` | Take downloads off the running app's list: `remove` keeps their files, `delete` deletes them too. A running download is paused first (`pause`). |
| `refresh ID...` | **Refresh download address** for downloads whose link expired, in the running app: it looks for a new link on the page each came from, then waits for one (see [Resume a broken download](guide-resume-broken-download.md#when-the-link-has-expired)). |
| `api on`, `api off` | Turn the running app's automation API on or off, as **Options → Remote → Automation API** does. |

`dannexdownloadmanager-cli help <command>` shows every option. A command that fails (the app isn't running, it answers with an error, a download breaks) exits with code 1. For example:

```
dannexdownloadmanager-cli get https://example.com/big.iso -o D:\Downloads -c 16 --checksum sha256:9f86d0…
dannexdownloadmanager-cli video-get "https://www.youtube.com/watch?v=aqz-KE-bpKQ" -f "b[height=720]"
dannexdownloadmanager-cli torrent-get "magnet:?xt=urn:btih:…" --files 0
```

### JSON for scripts and programs

With `--json` (before or after the command), every command prints JSON instead of text, one object per line, for scripts and AI agents to read:

| Command | Prints |
|---|---|
| `get`, `resume` | `{"event": "through", "service"}` first when the download goes through a debrid account, then a `{"event": "progress", "downloaded", "size", "speed", "connections", "segments"}` line every half second, then `{"event": "done", "path", "size", "seconds", "doubt"}` (`doubt`: `null`; `"size"` when the server never said how long the file is, so a part of it may be missing; `"checksum"` when the checksum the server sent isn't the file's), or `{"event": "paused", "state"}` after `Ctrl+C` (`state` is the file `resume` takes). |
| `video-get` | `{"event": "progress", "downloaded", "size", "speed"}` lines, then `{"event": "done", "path", "subtitles", "subtitle_problems"}`: the subtitle files saved beside it, and the languages the site refused (`{"code", "name", "reason", "beside"}`; `beside`: they came on a second try, beside the video instead of in it). |
| `torrent-get` | `{"event": "progress", "phase", "downloaded", "size", "speed", "peers", "peers_seen"}` lines, then `{"event": "done", "path", "size"}`, or `{"event": "stopped", "downloaded", "seconds"}` with `--seconds`. |
| `video-info` | `{"title", "choices": [{"label", "format", "size"}], "subtitles": [{"code", "name", "automatic"}]}`; a choice's `format` is what `video-get -f` takes, a subtitle's `code` what `--subs` takes. |
| `torrent-info` | `{"name", "info_hash", "size", "files": [{"index", "size", "path"}]}`. |
| `torrent-create` | `{"info_hash", "path"}`. |
| `install-video-helper`, `install-join-helper`, `install-gallery-helper` | `{"tool", "version", "path"}`; `tool` is `video-helper`, `join-helper` or `gallery-helper`. |
| `status`, `pause`, `start`, `remove`, `delete`, `api` | The app's answer, which is JSON already (see below). |

Sizes are in bytes (`null` while unknown), speeds in bytes per second. A failure prints `{"error": "…"}` and exits with code 1. For example:

```
dannexdownloadmanager-cli --json get https://example.com/big.iso -o D:\Downloads
{"event":"progress","downloaded":4194304,"size":1073741824,"speed":52428800,"connections":8,"segments":8}
…
{"event":"done","path":"D:\\Downloads\\big.iso","size":1073741824,"seconds":20.4,"doubt":null}
```

## The automation API

Other programs can ask the running app what it is downloading, and pause, start, remove or delete downloads. The API is **off by default**; turn it on in **Options → Remote → Automation API: let programs on this computer control DDM**, or with `dannexdownloadmanager-cli api on` (and off with `api off`). Either applies at once.

### How a program talks to DDM

1. While it runs, DDM listens on a port of `127.0.0.1` (this computer only) and writes the port and a secret token to `ipc.json` in its data folder:
   - Windows: `%APPDATA%\dannexdownloadmanager\ipc.json`
   - macOS: `~/Library/Application Support/dannexdownloadmanager/ipc.json`
   - Linux: `~/.local/share/dannexdownloadmanager/ipc.json`
   - A [portable copy](portable.md): `data\ipc.json` next to the program.

   The token changes at every start; only programs that can read your data folder (yours) can use it.
2. Connect to that port and send one line of JSON: the token and the command's fields, e.g. `{"token": "<token>", "query": "list"}`.
3. DDM answers with one line: `ok` for a command, or a JSON object for a question.

### What it understands

| Fields (besides `token`) | Answer |
|---|---|
| `{"query": "list"}` | Every download and the total speed: `{"downloads": [{"id", "file", "url", "path", "status", "size", "downloaded", "speed", "added", "category", "error"}], "speed": bytes per second, "queues": [{"name", "running", "ids"}], "categories": [{"key", "name"}], "free": bytes}`. `status` is `Queued`, `Downloading`, `Stopped`, `Complete` or `Error`; `size` is `null` while unknown; `error` (why it failed) is there only for a download in `Error`; `category` is a category's `key`; `free` is the free space where downloads go (`null` when unknown). Only while the API is on. |
| `{"action": "pause", "ids": [3, 4]}` | Acts on downloads by id: `"pause"`, `"start"`, `"remove"` (file kept), `"delete"` (file deleted too), `"folder"` (shows the file in its folder, as **Open folder** does) or `"refresh"` (**Refresh download address**: DDM looks for a new link on the page the download came from, then waits for one; see [Resume a broken download](guide-resume-broken-download.md#when-the-link-has-expired)). Answers `{"done": [3], "skipped": [{"id": 4, "why": "not running"}]}`; a running download must be paused before it is removed or deleted. Only while the API is on. |
| `{"action": "start_queue", "queue": "Main download queue"}` | Starts (or with `"stop_queue"`, stops) the queue of that name (a name from the list's `queues`). Answers `{"done": [], "skipped": []}`, or `{"error": …, "code": "unknown-queue"}`. Only while the API is on. |
| `{"api": true}` / `{"api": false}` | Turns the API on or off: `{"api": true}`. |
| `{"url": "https://…", "dir": "D:\\Files", "name": "a.zip", "silent": true}` | Adds a download, as the command line's `/d /p /f /n` do (`"later": true` is `/a`); `ok`. `"category"` (a key from the list's `categories`) puts it in that category's folder instead of the one its type picks; `"queue"` (a queue's name) is the queue it waits in with `"later"`. Also with the API off, like the command line. |
| `{"start_queue": true}` | Starts the main download queue; `ok`. |

An unknown question or action is answered `{"error": "…"}`, as is a question while the API is off (then with `"code": "api-off"`, for programs to check: the error text may change). A wrong token is answered `denied`.

Every request and answer is described, field by field, in a JSON Schema: [automation-api.schema.json](automation-api.schema.json) (also at `https://dannex.kavangi.co.ke/automation-api.schema.json`). It is made from the code the app answers with, so it stays exact; programs can check what they send and read against it, or generate their types from it.

### Examples

PowerShell (Windows):

```powershell
$ep = Get-Content "$env:APPDATA\dannexdownloadmanager\ipc.json" | ConvertFrom-Json
$client = New-Object Net.Sockets.TcpClient("127.0.0.1", $ep.port)
$stream = $client.GetStream()
$writer = New-Object IO.StreamWriter($stream); $reader = New-Object IO.StreamReader($stream)
$writer.WriteLine((@{ token = $ep.token; query = "list" } | ConvertTo-Json -Compress))
$writer.Flush()
$reader.ReadLine() | ConvertFrom-Json | Select-Object -ExpandProperty downloads | Format-Table file, status, downloaded, size
$client.Close()
```

Python:

```python
import json, os, socket

ipc = os.path.join(os.environ["APPDATA"], "dannexdownloadmanager", "ipc.json")  # see above elsewhere
ep = json.load(open(ipc))
with socket.create_connection(("127.0.0.1", ep["port"])) as s:
    s.sendall((json.dumps({"token": ep["token"], "query": "list"}) + "\n").encode())
    answer = json.loads(s.makefile().readline())
for d in answer["downloads"]:
    print(d["file"], d["status"], d["downloaded"], d["size"])
```

To add a download instead, send `{"token": "…", "url": "https://example.com/a.zip", "silent": true}`.
