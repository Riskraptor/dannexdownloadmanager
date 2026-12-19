# Programs made for aria2

Many programs and browser add-ons are made to send downloads to [aria2](https://aria2.github.io/), a download program you control over the network: AriaNg (a web page that shows aria2's list), and add-ons that hand the browser's downloads to aria2. DDM can stand in for aria2: they send their downloads to DDM instead, and AriaNg shows DDM's list, as they would aria2's. It's off until you turn it on.

## Turn it on

1. Open **Options → Remote** and click **aria2 programs...**.
2. Tick **Let programs made for aria2 send downloads to DDM**. DDM makes a secret at once (20 letters and digits).
3. Click **OK**. The **Status** says where it listens: `127.0.0.1:6800`, aria2's own port.

![Options → Remote → aria2 programs, on, with its address and secret](images/help/options-aria2.webp)
*Give the program this address and the secret.*

Then set up the program as for aria2:

- **AriaNg**: **AriaNg Settings → RPC**: address `127.0.0.1`, port `6800`, path `/jsonrpc`, protocol HTTP or WebSocket, and the **Secret Token**.
- **A browser add-on**: its aria2 address, `http://127.0.0.1:6800/jsonrpc`, and the secret (some call it the RPC token).

If aria2 itself runs on this computer, it holds port 6800: the **Status** says the port is used by another program. Choose another **Port** (and give the program the same one), or stop aria2.

## What they can do

| aria2's request | In DDM |
|---|---|
| `aria2.addUri` | Adds the address as a link handed to DDM, started at once (or added to the main queue with aria2's `pause` option). aria2's `dir` and `out` say where and under what name; its `header` (`Cookie`, `Referer`, `User-Agent`), `referer` and `user-agent` go with the request. Several addresses are one file's mirrors to aria2: DDM takes the first. A video page is downloaded as a video, a magnet link as a torrent. |
| `aria2.addTorrent` | Adds the `.torrent` file (in base64). Its GID is `0000000000000000` while DDM looks up its files; it joins the list once they're known. |
| `aria2.tellStatus`, `aria2.tellActive`, `aria2.tellWaiting`, `aria2.tellStopped`, `aria2.getFiles`, `aria2.getUris`, `aria2.getOption`, `aria2.getGlobalStat` | DDM's list, in aria2's words: a downloading download is `active`, a queued one `waiting`, a stopped one `paused`, a finished one `complete`, a failed one `error`. |
| `aria2.pause`, `aria2.unpause`, `aria2.pauseAll`, `aria2.unpauseAll` | Stop and Resume. |
| `aria2.remove`, `aria2.removeDownloadResult`, `aria2.purgeDownloadResult` | Takes the download off the list, its file kept (as aria2 does); a running one is stopped first. |
| `aria2.getVersion`, `aria2.getSessionInfo`, `aria2.saveSession`, `system.listMethods`, `system.listNotifications`, `system.multicall` | As aria2 answers them (`getVersion` also says DDM's version, as `dannex`). |

Everything else (aria2's own options, peers, servers, changing a download's position) isn't DDM's to change: `aria2.getGlobalOption` answers no options, and the other requests answer *No such method*. DDM sends no notifications: AriaNg asks for the list as it does anyway. A download added this way gets the categories, queues, speed limits and adapter of any other, and its Properties say it came from an aria2 program.

## The address and the secret

- `POST /jsonrpc` takes one request or several in an array; a WebSocket on `/jsonrpc` takes them as text messages. aria2's `GET /jsonrpc?method=…` form isn't taken.
- Every call starts with the secret, as for aria2: `"params": ["token:SECRET", …]`. A wrong or missing one is answered `{"code": 1, "message": "Unauthorized"}`. An address that tries ten different wrong ones within a minute waits until that minute is over: the right one is refused too until then.
- **New** makes another secret; the programs then need the new one.

For example, with the secret `s3cret`:

```sh
curl -s http://127.0.0.1:6800/jsonrpc -d '{"jsonrpc":"2.0","id":"1","method":"aria2.addUri","params":["token:s3cret",["https://example.com/file.zip"],{"dir":"D:\\Downloads"}]}'
```

```json
{"jsonrpc":"2.0","id":"1","result":"000000000000002a"}
```

The result is the download's GID: its DDM id (42 here) in 16 hexadecimal digits, as aria2 writes its GIDs.

## Security

- It listens on this computer only (`127.0.0.1`), unless you tick **Also from other devices on the local network**, which needs a secret of 12 characters or more (DDM's own has 20). Then any device on the network that has the secret can add downloads and see the list, the folders included.
- Web pages in your browser can't use it behind your back. On `127.0.0.1` a request must be sent to this computer's own name (`127.0.0.1`, `localhost`): a page can't point a name of its own at it. Without a secret, only programs on this computer and browser add-ons are let in, never a web page; with a secret, a page that has it can (that's how AriaNg works, from its site or a file).
- Empty the secret only if every program you use asks for none and runs on this computer.

## Next steps

- [Control DDM from your phone](remote-control.md): DDM's own page and app for phones and computers.
- [Command line and automation](command-line.md): DDM's own automation API.
