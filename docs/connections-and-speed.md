# Connections and speed

[← Back to docs index](README.md)

## The progress window

Each running download has its own progress window. It opens when you start or resume the download. To open it again, right-click the download and choose **Show progress**, or choose it in **Downloads in progress** in the tray icon's menu. (With **On Double click → Open**, a double-click on an unfinished download opens it too.)

A queue's downloads start with their windows hidden, so a queue never fills the screen: open one the same way. **Options → Downloads → How DDM's windows open → Edit...** chooses how the window opens when you start a download yourself: **Normally**, **Minimized**, or **Hidden in the notification area**.

![The progress window](images/progress.webp)

The **Download status** tab shows:

- **Status** — **Connecting...**, **Receiving data...**, **Paused**, **Complete** or the error.
- **File size**, **Downloaded** and **Transfer rate**.
- **Time left**.
- **Can resume** — **Yes** if the server lets DDM continue the download later, **No** if it doesn't.
- **Server** — where the server is, and how near. See [Where the server is](#where-the-server-is).

**Show details >>** (open by default; the next window opens as you left the last one) adds the connection view:

- A bar of the whole file, showing where each connection started and how far it has got (**Each connection's part of the file**).
- A table with one row per connection: its number, how much it has downloaded, its speed, and what it is doing right now. Over [several internet connections](#several-internet-connections-at-once), the network it goes over too.

The buttons:

- **Pause** stops the download and keeps what it has; **Resume** continues it.
- **Cancel** stops the download and closes the window. The download stays in the list and can be resumed.
- The window's close box (**×**) does the same as **Cancel** while the download runs, as in IDM; for a finished or stopped download it just closes the window.
- **Hide to the notification area** (a short dash with an arrow down to the corner; on Windows in
  the title bar, left of Minimize) puts the window away and the download goes on; **Show
  progress** in the download's right-click menu, or **Downloads in progress** in the tray icon's
  menu, brings it back. **Esc** does the same. See [The tray icon](getting-started.md#the-tray-icon).

## Where the server is

**Download File Info**, the progress window and **Properties** show where a download's server is: its country's flag and name, then the time a round trip to it takes, such as **about 24 ms (near)**.

- **Near** (green): under 60 ms, usually the same country or the next one.
- **Medium** (amber): 60 to 150 ms, usually the same continent.
- **Far** (red): over 150 ms, usually another continent. A far server is often slower, and more connections help it most.

Hover over the line for the server's address and how the time was measured.

How DDM knows:

- **The country** comes from a table of address ranges that comes with DDM ([IP to Country Lite by DB-IP](https://db-ip.com), CC BY 4.0), looked up on your computer. DDM never sends the address anywhere to ask where it is. The table is updated with each release; an address that has moved since may show its old country.
- **The time** is measured from the download's own connections, as each one opens: DDM sends nothing extra to the server. It is an estimate (the time to open a connection, divided by its round trips: one for http, two for https), so it says **about**. The quickest connection counts.
- **A server on your computer or your local network** shows as such, with no flag.
- **Through a proxy**, DDM only sees the proxy, so it says **through a proxy** (with the proxy's country when it knows it) instead of guessing the server's. A VPN that works at the system level can't be seen: the country is then the server's, but the time includes the VPN's detour.
- **A content delivery network** (Cloudflare, Amazon CloudFront, Fastly, Akamai and others) serves a file from a server near you, not from the site owner's. The tooltip says so: the place is the network's server, not where the site is.
- Torrents, videos and galleries have no single server of DDM's own (peers, or DDM's helper programs'), so their windows don't show one. **Properties** says where they come from instead: a video's or a gallery's site (**youtube.com**), or **BitTorrent peers**.

**Properties** keeps what the last run saw, so a finished download still shows where it came from. A download that hasn't run yet has no **Server** line.

Two more tabs:

- **Speed Limiter** — a speed limit, and a number of connections, for this download only. See below.
- **When done** — shows where the file will be saved. Untick **Show the Download complete window** to skip the **Download complete** box for this file only.

**Hide tab** takes a tab off this download's window and goes back to **Download status**. To bring the tabs back, right-click the tab row and choose **Show hidden tabs**; closing the window and opening it again brings them back too.

## When a download finishes

**Download complete** shows the file's size, its address and where it was saved. Choose **Open**, **Open with...**, **Open folder** or **Close**. On Windows you can also drag the small box at the bottom right into Explorer, an email or a chat to drop a copy of the file there, or with **Shift** held to move it. The window shows above your other programs until you click it, without taking the keyboard from the one you're typing in.

When several downloads finish together (a playlist, files you started at once), their boxes come one at a time, in the same place, so they never cover the screen: the one shown says how many more are waiting, and **Close all** closes them together. Downloads a queue starts, and those of a grabber project, finish quietly, with no box, as IDM's queue downloads do.

Tick **Don't show this again** to stop seeing it. It can be turned back on in **Options → Downloads → Show the Download complete window**.

## Is it the file, and all of it?

Servers sometimes send something else under a file's name, or only a part of it. DDM looks:

- **A web page or a message in the file's place** ("this link has expired"), for a film, an archive, a program or another kind of file that is never text, is an error that shows the site's own words. It is not saved as the file.
- **A file the server compressed on the way** is saved unpacked, as it is on the server, also when the server does so without being asked. An archive that is itself compressed (`backup.tar.gz`) stays as it is.
- **No size.** When a server doesn't say how long a file is, a connection cut half-way looks like the file's end. DDM asks the server afterwards; when it can't confirm the size, the download says **Complete, size not confirmed**.
- **The checksum the server sends.** When a server sends one with the file and it isn't the file's, the download says **Complete, checksum differs**, and the file is kept: servers often get it wrong. A checksum you give yourself ([**Verify checksum**](download-list.md#opening-a-download)), or one from a list DDM read, is stricter: the download fails when the file doesn't match.

## How DDM uses connections

DDM splits a file into parts and downloads them over several connections at once:

- It uses **8 connections** by default. You can set 1 to 32 in **Options → Connection → Each download uses up to**, or up to 128 after ticking **Allow more than 32 connections** there. More connections help only when the server sends each one at a limited speed and allows that many from one address; most servers allow far fewer.
- A small file (up to 16 MB) starts on one connection. A moment later DDM opens the others, unless that one would finish before another could even start: some servers take a second or more to answer each new connection.
- Each connection is a connection of its own to the server, also with servers that speak HTTP/2 (GitHub's and Google's, for two), which could otherwise carry all of them over one.
- A download's connections share the file equally when it starts or is resumed. When a connection finishes its part, it takes over a share of the part that would be ready last, as much as both can finish together at the speed each one has, so no connection sits idle and a slow one doesn't hold the file up. Near the end, a part so small that it would arrive sooner on the connection that has it than on a new request is left to that connection.
- A connection that is far slower than the others beside it is dropped and opened again. When that doesn't make it faster, DDM leaves it alone for a while; the only connection is never dropped for being slow. One that stops receiving for a few seconds while the others go on is opened again too, instead of waiting for the server.
- Some servers allow only a few connections, and answer the others with *429 Too Many Requests* or *503 Service Unavailable*. DDM notices this and stops asking that server for more. What it has learned shows in **Options → Connection**, in the list of sites, marked **(auto)**. Now and then it tries one more: a server that was only busy for a while gets every connection back, one at a time.
- A limit DDM has learned, or the number you set for a site, counts the connections of every download from that site together: the second of two downloads from a server that allows four gets what the first leaves. A download a server turns away because others have all its connections waits its turn, instead of failing.
- A site that refuses a download over IPv6 is asked once more over IPv4, and the other way round: some links work only for the kind of address your browser had. What worked is remembered for the site.
- Connections that gave up during a network break (a Wi-Fi hiccup, a server restarting) are opened again a few seconds later, so the rest of the download never stays on fewer connections. A break teaches DDM no limit: only a server that answers "too many" or turns a connection away does.
- You can change the number for one download while it runs: the **Speed Limiter** tab of its progress window, **Connections to the server**. More connections open beside those it has; with fewer, the slowest end and the others take over their parts. Nothing is downloaded again, and the number is kept for that download when it is stopped and resumed. Clear the box to go back to what Options says.
- You can set a number for a site yourself, and its own User-Agent, proxy and headers: [**Options → Connection → New**](options.md#connection).

Each connection writes straight into the file's place in a part file, which waits in DDM's own temporary folder (or the one you chose in **Options → Save to**). When every part is done, DDM checks the size and moves the file into its folder. There is no joining step at the end.

When the internet is faster than the disk (a busy hard disk, a slow USB stick), the connections wait for the disk instead of filling the memory, and none of them is taken for a slow one meanwhile. A pause is answered without waiting until everything received is on the disk: what isn't yet is downloaded again when you resume.

## Why is it slow?

Right-click a running download and choose **Why is it slow?** (also in its progress window, next to the speed). DDM looks at what it measured and says what holds the download back, with a one-click fix where there is one:

- **Its own limits**: the Speed Limiter, the limit for all downloads together, or **Leave room for other apps** while a call or a game uses the line.
- **The server**: it allows only a few connections, it sends the file over one connection (no parts), it limits each connection (more connections help: **Use 16 connections** opens them at once, and is kept for the site), or it gives this download no more however many connections ask.
- **Your line or your Wi-Fi**: all downloads together get about the most your connection has given lately. On Wi-Fi, DDM also reads the signal and the link's rate: a weak signal, or a link already half used, is named as such.
- **Finding the server takes long**: looking up the server's address took a second or more, and every new connection waits for it. **DNS settings...** opens the choice of DNS server.
- **A proxy**: everything goes through your proxy, which may be what holds the speed. **Proxy settings...** opens them.
- **Your disk**, when the connections spend a quarter of their time or more waiting for it; **few peers** for a torrent; connections that keep dropping.

## Why doesn't it connect?

For a download that can't reach its server, the same menu item (and the link in its progress window) reads **Why doesn't it connect?** DDM asks a few places once, at most a few seconds each, and names the cause, with a button that opens the right settings where there is one:

- **This computer**: no network, the network adapter chosen in Options is off, an outbound rule of Windows' firewall against DDM, or another program (an antivirus, a firewall) that stops DDM while the system itself gets through.
- **The network**: a Wi-Fi that wants a sign-in first, a router without internet, a VPN that lets nothing back.
- **Your proxy**: it doesn't answer, it asks for a login, or it reaches nothing.
- **The DNS server**: it finds no names while the internet is there, or says this server doesn't exist.
- **The certificate**: this computer's clock is wrong, an antivirus or a company's network looks into secure connections (DDM names who signed the certificate), or the server's own is out of date, another site's, or from an unknown issuer (see [below](#a-server-with-its-own-certificate)).
- **The server**: everything else works, and it refuses or doesn't answer.

What it asks, and only when you open this window: the download's server (a connection, and the headers of its front page, never the file), the small test page your system itself uses to see whether there is internet (`www.msftconnecttest.com` on Windows, `captive.apple.com` on macOS, `nmcheck.gnome.org` on Linux), and only if neither opens, a connection to the public DNS servers offered in Options, with nothing sent. When a certificate comes from an unknown issuer, `github.com`'s is looked at beside it, to see whether the same one signs every site. Nothing is changed by itself, and DDM can't tell the name of the antivirus or firewall that stops it.

### A server with its own certificate

A storage box at home, or a company's server, often has a certificate it made itself: nobody your computer knows vouches for it, and DDM refuses it as browsers do. When the server is yours, or its owner told you the certificate's fingerprint, you can allow it:

1. Right-click the failed download and choose **Why doesn't it connect?**, then **Look at the certificate...**
2. Compare the **SHA-256** fingerprint with the one you know, and click **Allow it**. The download goes on.

DDM then takes that very certificate, from that server and no other. When the server shows another one, DDM refuses it and says in red that it isn't the one you allowed. A certificate its issuer took back, or one marked as untrusted on your computer, can't be allowed, and there is no switch that turns the checks off. To forget an allowed certificate, open **Options → Connection**, select the site, click **Edit** and untick **Take its certificate**.

This is for files over HTTPS that DDM downloads itself. Videos, galleries and torrents' trackers keep to your system's certificates, and a certificate behind a proxy can't be looked at.

## Resuming

A download resumes where it stopped: after you stop it, after the connection drops, or after Windows or DDM crashes. DDM saves how far each part has got as it goes.

- A connection that fails is retried on its own. The progress window's table shows **Retrying** and the reason.
- To continue a stopped download, select it and click **Resume** on the toolbar (or **File → Download Now**).
- Before continuing, DDM checks that the file on the server is still the same. If it changed, the download stops with **the file changed on the server**. Use **Redownload** to start again from the beginning.
- If **Can resume** is **No**, the server can't send a file in parts. DDM then downloads it over one connection, and a download that stops has to start over.
- A file whose length the server doesn't say may have no end at all, as a radio station's stream. **Stop and keep what has come**, beside **Can resume** in the progress window, ends it there and keeps it as the finished file.

[Resume a broken download](guide-resume-broken-download.md) covers expired links too.

## When a download fails

A download that failed on something that passes starts again by itself, from where it stopped:

| What failed | When it tries again |
| --- | --- |
| The network: no connection, or one that went quiet | After 5 seconds, then every half minute, after an hour every 2 minutes; at once when the network is back |
| The server is down or too busy (it answers 429, 502, 503, 504, or 520 to 530) | After half a minute, then 1, 2, 5 and 10 minutes, for about a day. When the server says how long to wait, DDM waits that long, up to an hour |
| The site's bot check turned DDM away | All downloads of that site wait 2 minutes, then 5, 15 and 30. When the wait is over one of them goes first, and the others follow once the site lets it through. After about a night they stay failed |

The **Status** column counts down to the next try (**Again in 1 min 25 sec**), and the download's progress window says what it waits for. **Resume Download** tries at once; **Stop Download** ends the waiting. A download the bot check turned away can also go to your browser meanwhile: right-click it → **Download with the browser**.

A link that ran out is looked for again on the page the download came from, once; with a new link found there the download goes on (see [When the link has expired](guide-resume-broken-download.md#when-the-link-has-expired)).

Anything else stays failed until you start it again: a file that isn't there, a wrong password, a full disk. How often DDM tries is in **Options → Downloads → When a download fails, try again**. Downloads in a running queue are tried again every 30 seconds, as often as the queue's own settings say.

## Several internet connections at once

A computer can have more than one way to the internet: Wi-Fi and a cable from two providers, or a phone sharing its mobile data. DDM can download one file over all of them together. Each brings its own parts of the file, and the speeds add up when the server has more to give than one connection can carry.

It is off until you turn it on:

1. Choose **Options → Connection → Internet connections...**.
2. Tick **Download over several internet connections at once**. The list shows every connection of this computer: its name, its address, whether it is the main one, and whether it is ready.
3. Tick the ones downloads may use. Wi-Fi and cable are ticked by themselves. A phone, mobile data, a VPN, a virtual adapter and any connection marked **metered** stay off until you tick them, because their data may cost money.

![Internet connections: Wi-Fi, a cable and a phone ticked, each with what it brought this month, and the name, colour, speed limit and data allowance of the one selected](images/help/networks.webp)
*Tick the connections downloads may use together.*

Each connection also has, when selected:

- **Limit its speed to** so many KBytes/sec, for everything DDM downloads over it in this way.
- **Use at most** so many MB **a day**, **a week** or **a month** (from the day your plan starts). When it is used up, downloads go on over the others, and that one rests until the next period.
- **Name** and **Colour**, as the progress window shows them.

![A download's progress window over three networks: 2.5x with 3 networks, the speed graph in their colours, and the network of each connection](images/help/progress-networks.webp)
*One download over Wi-Fi, a cable and a phone, and how much faster they are together.*

While a download runs:

- The progress window says how much faster they are together, such as **1.8x with 2 networks**, or that they are no faster than one of them.
- Its **Networks** tab has a row for each: what it is doing, its speed and its share of the file. Untick one to take it off this download; its parts go to the others. Tick it to bring it back.
- The bar of the file and the speed graph show each connection in its colour.
- **Download File Info** lists them with a tick for each, for this download only.
- **Downloads → Statistics** shows what each brought this month.

If one connection drops, the others take over its parts and the download goes on. DDM tries the lost one again every few seconds and uses it as soon as it answers. A slow connection is never dropped for being slow.

What to expect:

- **Two connections through the same router share one line.** Wi-Fi and a cable to the same router are no faster together; the window says so when it sees it.
- **Some servers are the limit themselves.** When one connection already gets all a server gives, others add nothing. A server that counts connections per address gives each network its own count, so there several networks help most.
- **Windows often leaves Wi-Fi when a cable is in.** Join it again by hand from the taskbar. If a policy of your organisation switches it off, the window says so.
- **The choice of a [network adapter](#through-your-vpn-only-the-network-adapter-and-its-kill-switch) always wins**, and so does a VPN that carries this computer's internet: while either is on, downloads stay inside it and use one connection.
- A link that works for one address only, or a site that lets only browsers through, downloads over one network.
- While a download uses several networks, it doesn't also use other servers with the same file.
- Torrents, video pages, image galleries and DDM's own downloads use the main connection.

## Through your VPN only: the network adapter and its kill switch

**Options → Proxy / Socks → Network adapter** holds every connection DDM opens to one network
adapter, usually your VPN's: downloads, FTP, torrents, video pages and galleries, DDM's own
downloads and the update check. It works as a kill switch: when the adapter disconnects, or the
VPN is switched off, nothing goes out through your normal connection. Running downloads stop with
**… is not connected**, and start again by themselves when the adapter is back. The line under
the list shows the adapter's address, or that it isn't connected. Details in
[Options → Proxy / Socks](options.md#proxy--socks) and, for torrents, in
[Torrents and your security](torrent-security.md).

## The DNS

**Options → Connection → DNS** chooses who turns the servers' names into addresses: the system's
DNS (the default), or an encrypted one (DNS over HTTPS or TLS) such as Cloudflare, Google, Quad9,
AdGuard, NextDNS or your own. With a network adapter chosen, DDM asks it through the adapter, so
the names stay inside your VPN too. See [Options → Connection](options.md#connection).

## Speed Limiter

The Speed Limiter keeps DDM from using all of your connection.

### For every download

1. Choose **Downloads → Speed Limiter → Settings...**.
2. Set **Limit each download to** in KBytes/sec. It starts at 10, so set it before you turn the limiter on.
3. Click **OK**.
4. Choose **Downloads → Speed Limiter → Turn on**. **Turn off** gives full speed again.

**Turn the limiter on whenever Dannex Download Manager starts** turns it on each time DDM starts.

A torrent counts as one file here: each torrent gets the limit of its own. So do a video and an image gallery ([Videos](video.md#speed-limits)). A download with a limit of its own (see [For one download](#for-one-download)) keeps that one.

### For all downloads together

In the same window, tick **Limit all downloads together to** and set the speed. This caps DDM as a whole, however many files are downloading, torrents included. When torrents and other downloads run at the same time, each side gets at least half of the speed, and more when the other side needs less: a torrent going slowly leaves the rest to the other downloads, and the other way round. It applies whenever it is ticked, whether the per-file limiter is on or off.

Tick **Only while I'm using the computer** to apply it only while you use the mouse or keyboard. After a minute without input, DDM goes back to full speed. Windows only for now: on Linux and macOS the box is greyed and the limit applies all the time.

![Speed Limiter settings](images/speed-limiter.webp)

### For one download

In the download's progress window, open the **Speed Limiter** tab:

1. Tick **Limit this download's speed**.
2. Set **Maximum download speed** in KBytes/sec. The new limit applies at once.
3. Tick **Keep this limit when the download is stopped and resumed** to keep this limit for the file: it applies again when you resume it later, even after restarting DDM.

A video or a gallery takes a limit of its own the same way. For a torrent, the limit is that torrent's alone; the others keep theirs. A torrent can't be held under 16 KBytes/sec: a lower limit gives it 16.

> Some servers drop the connection when the speed is very low. Avoid a tight limit for servers that can't resume (**Can resume: No**).

## Next steps

- [Keep some speed for everything else →](guide-keep-speed-for-everything-else.md)
- [Resume a broken download →](guide-resume-broken-download.md)
- [Connection settings in Options →](options.md)
