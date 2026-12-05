# eD2k links

[← Back to docs index](README.md)

DDM downloads files from eD2k links, the links of the eDonkey2000 network that eMule and aMule use. An eD2k download sits in the same list as other downloads and can be queued, scheduled, paused and resumed like them. Only download files you have the right to download: many free software projects and archives publish eD2k links next to their other links.

A file's eD2k link looks like this:

```
ed2k://|file|debian-12.iso|658505728|0123456789ABCDEF0123456789ABCDEF|/
```

It names the file, its size and its eD2k hash. The hash says exactly which file it is: DDM checks every part as it arrives and the whole file at the end.

## Before your first eD2k download: add a server

The eD2k network has no address book of its own: DDM asks an eD2k server which computers have the file. DDM comes with no servers, because servers come and go and some are run by people you may not want to trust. Add a server you trust in **Options → eD2k**:

- Type its address and port in the box under **Servers** (`203.0.113.5:4661`) and click **Add**; or
- Type the web address of a server list (a `server.met` file) under it and click **Update**. DDM downloads it with its own downloader (your Proxy / Socks settings apply) and adds its servers after the ones you have.

A server's link (`ed2k://|server|203.0.113.5|4661|/`) and a server list's link (`ed2k://|serverlist|https://example.org/server.met|/`) do the same when you click them, paste them in **Add URL** or copy them: DDM says how many servers it added. DDM tries the servers in their order in the list, one at a time.

A link can also carry the computers that have the file (`/|sources,203.0.113.7:4662|/` after it). DDM asks those first, even with no server.

## Add an eD2k download

An eD2k link of a file goes wherever any address goes:

- **Add URL** (Tasks → Add new download): paste the link and click **OK**. **Download File Info** opens with the file's name and size, read from the link.
- **Copy the link**: with **Options → General → Watch the clipboard** on, DDM offers it as it does any copied address.
- **Your browser**: right-click an eD2k link and choose **Download with DDM** (once the extension offers it on eD2k links). Clicking an eD2k link goes to the program your system opens eD2k links with (below).
- **The command line**: `dannexdownloadmanager /d "ed2k://|file|…|/"`, as for any address.
- **Drop it** on DDM's window or its drop target.
- **`dannexdownloadmanager-cli get "ed2k://|file|…|/" -o <folder>`**: see [Command line](#command-line).

### DDM opens eD2k links

To make DDM the program that opens eD2k links on your computer, tick **Options → eD2k → Open eD2k links with Dannex Download Manager** and click **OK**. It is off until you turn it on.

- On Windows, DDM is made the default where no other app was chosen. If you chose another app in Windows' settings, Windows' **Default apps** opens on DDM, where one click makes it the default: Windows lets no program change your choice by itself.
- On Linux, DDM becomes the desktop's default for eD2k links (`xdg-mime`).
- On macOS this isn't possible yet; the page says so.

Under the switch, DDM says which app opens eD2k links now. When you asked for DDM and another app took them since, **Make DDM the default** asks again. Unticking it gives them back: what points at DDM goes, another program's entries stay. DDM never takes them back from another app by itself.

## While it downloads

The **Status** column says what an eD2k download waits for before data comes:

| Status | What it means |
|---|---|
| Searching... | DDM is logging in to a server, asking it for the file's sources, and trying the computers it named. |
| No eD2k server | No server in **Options → eD2k** and no source in the link: add a server. |
| Queued #12 | Every computer that has the parts DDM needs is busy sending to others; DDM waits in their upload queues. 12 is its best place (1 is next). eD2k clients send to the ones that waited longest and to those who share. |

Once data comes, the percentage, speed and time left show as for any download. The progress window lists each computer DDM receives from or waits for: **Receiving data...**, or **Waiting in its queue: #4**. Its **Server** row, and File Properties', show the eD2k server DDM is logged in to and how many sources it knows of and is connected to; the address shown is the whole link.

A "low ID" next to the server means the server couldn't reach DDM: other computers can't connect to it, and DDM can only download from computers that take connections themselves. See **Take incoming connections** below.

## Resume and check

An eD2k download stopped, paused or cut off goes on from where it was: DDM keeps its part file and its state next to the file, as for any download (`.ddm.part`, `.ddm.json`). eD2k files are checked in parts of 9.28 MB: each part's hash is checked as soon as it is complete, and a part that doesn't match is downloaded again. At the end the whole file is checked against the link's hash before it gets its name. If the file still doesn't match, the download fails with "the file's eD2k hash isn't the link's".

A finished eD2k file is marked as downloaded from the internet (the Mark of the Web), with no single website named: it came from many computers.

## Options → eD2k

| Setting | What it does |
|---|---|
| Servers | The servers DDM asks for a file's sources, tried in order. **Add** a server typed as host:port; **Remove** the one selected. |
| Server list (server.met) | A server list's web address; **Update** downloads it and adds its new servers. |
| Port | The TCP port DDM tells others to connect to (4662 by default). |
| Take incoming connections (high ID) | On by default. Other computers can connect to DDM, and many more can be downloaded from. Windows may ask to let DDM through its firewall the first time. Off, servers give DDM a "low ID". |
| Upload limit (KB/s, 0 = share nothing) | eD2k clients send faster to those who share. While a file downloads, the parts DDM has already checked are shared with others at most this fast (32 KB/s by default), and only those parts. 0 shares nothing, and other clients then keep DDM waiting longer. |
| Open eD2k links with Dannex Download Manager | See [DDM opens eD2k links](#ddm-opens-ed2k-links). |

DDM logs in to a server only while an eD2k download runs, and logs out a minute after the last one stops: nothing listens or connects for people who never use eD2k. eD2k connections go through the network adapter chosen in **Options → Proxy / Socks** when one is; if it isn't connected, the download stops with that error (nothing goes around the adapter). The servers and the upload limit take effect at once; the port and incoming connections when DDM next logs in.

## Command line

```
dannexdownloadmanager-cli get "ed2k://|file|<name>|<size>|<hash>|/" -o <folder> --ed2k-server 203.0.113.5:4661
```

- `--ed2k-server host:port` (repeatable) and `--ed2k-server-met <address>` give the servers; the app's Options aren't read.
- `-o` is a folder (the file takes the link's name) or a file path.
- `--seconds N` stops after N seconds, for a test.
- Ctrl+C stops it where it is; running the same command again goes on from what is there.
- `--json` prints `progress` lines (phase, bytes, speed, peers, sources, queue place, the server, whether DDM is logged in to it and with a low ID), then `done` or `stopped`.

The command line takes no incoming connections (it has a low ID).

## Not done yet

- **Kad**, the serverless half of the network: DDM finds sources through servers and the link only.
- **Protocol obfuscation**: DDM's connections are plain eD2k; clients and servers that only accept obfuscated connections aren't reached.
- **Source exchange** between clients, and the link's **web sources** (`s=`, kept with the link).
- **Search**: DDM downloads links; it doesn't search the network.
- **Sharing finished files**: DDM shares a file's parts only while it downloads.
- **Import of a list of eD2k links** (Tasks → Import): add them one at a time, or with the command line.

DDM's eD2k client is its own, written from the public descriptions of the protocol; it contains no other client's code.
