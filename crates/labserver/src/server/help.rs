//! The index page (`GET /`): every route, parameter and fault.

/// The index page (`GET /`): every route, parameter and fault.
pub const HELP: &str = r#"labserver: an HTTP test server for Dannex Download Manager

FILES  deterministic content: byte i of seed s is the same on every request (src/content.rs)
GET|HEAD /gen/{size}[/{name}]?seed=N&<file params>&<faults>   size: 12345, 64K, 100M, 1G
  file params:
    cd=NAME        Content-Disposition: attachment; filename="NAME" (whatever the path's name;
                   UTF-8 is sent raw, as many servers do)
    cdstar=NAME    attachment; filename="fallback-name.zip"; filename*=UTF-8''<NAME %-encoded>
    inline=1       Content-Disposition: inline (filename: cdstar, cd or the path's name) and the
                   name's real Content-Type (.pdf application/pdf, .mp3 audio/mpeg, .mp4
                   video/mp4, ...): a browser displays or plays it
    inline=bare    the real Content-Type and no Content-Disposition at all
    dup=URL        Link: <URL>; rel=duplicate; pri=K (repeatable: the same file elsewhere, RFC 6249)
    digest=sha256  Digest: SHA-256=... of the whole file (RFC 3230)
    describedby=URL  Link: <URL>; rel=describedby; type="application/metalink4+xml"
    expires=UNIXMS 403 after that time (what /redirect?ttl_ms= adds)
    opens=UNIXMS   403 before that time (a link a site gives out ahead of time)
    most=SIZE      403 unless the request has a Range of SIZE bytes at most (a server that gives
                   its files out in small pieces only)
    uses=N         403 once this path and query has served N requests (what /redirect?uses= adds,
                   with a link= of its own)
    budget=SIZE    a signed link that expires once this path and query has served SIZE bytes in
                   all its requests together: the response under way is cut there, later ones
                   get 403 (what /fresh's links carry, each with a link= of its own)
  faults (also server-wide with --faults; per-URL values override):
    rate=SIZE slow_every=N slow_rate=SIZE max_conns=N drop_after=SIZE drop_every=N
    stall_every=N stall_after=SIZE  every Nth response goes silent after SIZE bytes (default 0)
                   and stays open, sending nothing, until the client gives up
    fail_every=N fail_first=N no_range=1 no_range_every=N html=1 etag_change_every=N
    new_bytes=1    with etag_change_every: the file's bytes change too
    copies=N       the file on N servers that answer in turn, each with an ETag and a date of its own
    etag=weak|per-request|none latency_ms=N range_latency_ms=N (only requests with a Range)
    range_rate=SIZE  the rate of answers to requests with a Range (instead of rate)
    stall_at=SIZE  never send the file's byte at that offset: a response stops there and waits
                   (until the server's faults change, from a test; a URL's own value stays)
    corrupt_at=SIZE  the file's byte at that offset goes out with every bit flipped (a mirror's
                   damaged copy)
    lie_after=N    after its Nth file request the server sends another file of the same size and
                   the same headers (a mirror whose first answers pass for the file)
    die_after=SIZE the server dies once it has sent SIZE bytes of files in all: answers under
                   way are cut, later ones get 503 (a mirror that dies mid-way: a server of its own)
    (--client 127.0.0.2:line=2M&gone_after=5M[&cut=1][&FAULTS]: one client address of its own: a
                   line its answers share, dead after so many bytes, and its own faults)
    require_cookie=NAME=VALUE|NAME   403 unless the Cookie header has it
    require_referer=PREFIX           403 unless the Referer starts with PREFIX (%-encode ? & =)
    refuse_agent=TEXT                403 when the User-Agent contains TEXT
    refuse=STATUS  every request answered with that 4xx or 5xx status, before any byte (a site
                   that turns away whatever isn't a browser: FileHippo's 412, #630)
    browser_only=1 a bot check: 403 with cf-mitigated: challenge and a challenge page unless the
                   request carries a browser's Sec-Fetch-Mode header and, over HTTPS (--tls),
                   came on a TLS handshake with GREASE, as Chrome's has (#668)
    refuse_programs=STATUS  the same check answering STATUS, empty (FileHippo's 412, #630)
    once=1         a one-time link: the first request for this path and query is served, every
                   later one (HEAD and ranges too) gets 410 Gone; vary seed= for a fresh link
  "every Nth" counts file requests (/gen and /form) only.
POST /form/{size}[/{name}]?need=FIELD=VALUE&see_other=1&<as /gen>
    the file, only for a POST whose form (urlencoded, multipart or text/plain) has FIELD=VALUE
    (default need=token=abc): 405 to other methods, 403 to a form without it;
    see_other=1: 303 to /gen/{size}/{name}?<the rest of the query> instead
GET /files/{name}[?no_range=1]   a real file from --files DIR (Range too, unless no_range=1;
                   404 without --files)
GET /redirect?to=URL[&ttl_ms=N][&uses=N][&code=3xx]   302 (or code) to URL (not logged); ttl_ms: a signed link expiring after N ms; uses: a new link each time, expiring after N requests
/rd/rest/1.0/{user,hosts/domains,unrestrict/link,disable_access_token}, /rd/oauth/v2/{device/code,device/credentials,token}
                                              a fake Real-Debrid (#44): tokens good (premium), free; links http://hoster.test/file/SIZE/NAME[?gone=1&down=1&chunks=N&ttl_ms=N&rate=SIZE]
/ad/v4/{user,hosts/domains,link/unlock,link/delayed,pin/check}, /ad/v4.1/pin/get      a fake AllDebrid: the same tokens and links, plus delayed=N
/pm/api/{account/info,services/list,transfer/directdl}      a fake Premiumize: the same tokens and links
/tb/v1/api/{user/me,user/auth/device/{start,token},webdl/hosters,webdl/createwebdownload,torrents/createtorrent,*/mylist,*/requestdl,*/control*}
                                              a fake TorBox: the same tokens and links (ready after 2 polls), and torrents
GET /hop?to=URL&how=meta|header[&wait=S][&cookie=N=V]   a page that sends the browser on to URL (meta refresh or Refresh header)
GET /fresh?file=PATH[&budget=SIZE][&script=1][&opaque=1]   a file host's download page whose link
                   (<a id=download>) is a fresh signed link to PATH each time the page is
                   fetched (PATH?budget=SIZE&link=K: it expires after SIZE bytes, 1M by default);
                   script=1: the page's script sets the link, it is not in the HTML; opaque=1: it
                   points at /fresh/go, which redirects to a fresh signed link
GET /fresh/go?file=PATH[&budget=SIZE]   302 to a fresh signed link to PATH (not logged)

RSS    made-up feeds for the RSS feeds window (#39); never real ones
GET /rss/shows.xml?upto=N&atom=1&torrent=URL   "Open Show" S01E01..N (default 3) in 1080p and 720p, and
                   "Other Show" 1x01..N: magnet links of made-up hashes, or every article URL
                   (a .torrent to download); atom=1: an Atom feed
GET /rss/dir.xml   the .torrent files in --rss-dir, newest first, linked to /rss/files/NAME

FILMS  a made-up film service, asked as The Movie Database is (any bearer token); never the real
       one. MDM_FILMS_AT=http://127.0.0.1:PORT/ has the app ask it
GET /3/search/{multi|movie|tv}?query=WORDS   open and public-domain films, and the series "Open
                   Show"; the word "slow" takes 3 s, "refused" is refused
GET /3/trending/all/week, /3/movie/now_playing..., /3/{movie|tv}/ID, /3/tv/ID/season/N
GET /t/p/SIZE/poster101.png, wide101.png   their pictures, drawn here

MIRRORS  as MirrorBrain and mirrorbits redirect; never real ones
GET|HEAD /mirrorbrain/{size}/{name}?seed=N&to=URL&to=URL...&pick=K&digest=0&meta4=1&links=0
    302 to mirror K (default 1) of the to=s, with Link: rel=duplicate for every one, Digest:
    SHA-256 of file seed N (digest=0: none), meta4=1: its Metalink as rel=describedby; links=0:
    a bare redirect. {name}.meta4 (same query, pieces=SIZE for piece hashes): that Metalink

METALINK  documents describing /gen files, for Metalink downloads; never real ones
GET /metalink/{name}?files=SIZE/NAME,...&seed=N&sources=K&fault1=F&loc1=CC&pieces=SIZE&hash=0&wrong=I
    a Metalink 4 document (3.0 when name ends in .metalink, or v=3) of the files listed (default
    64K/one.bin,256K/docs/two.bin; a NAME may have folders), file I's content seed N+I-1; each
    with K sources /gen/SIZE/NAME?seed=S (priority 1..K), source k with its own faults fault<k>
    (%-encoded: fault2=corrupt_at%3D1000) and country loc<k>; its SHA-256 (hash=0: none;
    wrong=I: file I's is wrong) and with pieces=SIZE its SHA-256 piece hashes

PAGES  for the browser extension's tests (tools/extension/e2e.mjs); styles and scripts are files
GET /page?<any of>
    link=PATH      <a id=link href=PATH>download</a>; again for more (#link2, #link3...)
    video=PATH|1   <video id=video controls> 640x360 (1: /gen/1M/clip.mp4?inline=1, also shown
                   when nothing else is asked for, or with muted_loop, iframe or shadow)
    w=PX h=PX      the videos' size
    muted_loop=1   the video muted, looping and autoplaying, without controls
    iframe=1       the video inside <iframe id=frame> (a /page of its own)
    shadow=1       the video inside the open shadow root of <div id=host> (declarative)
    several=N      N more videos #video1..N, each with its own <source> /gen/1M/clipK.mp4?seed=K
    audio=PATH|1   <audio id=audio controls> (1: /gen/512K/sound.mp3?inline=1)
    hls=1, dash=1, drm=1   a <video> and /assets/stream.js for each (#player, then #player2,
                   #player3), which fetches /hls/master.m3u8, /dash/manifest.mpd or
                   /dash/protected.mpd, the first variant's and the audio's playlists and every
                   segment, then sets <body data-stream=done> once all are (or error)
    hls2=1, dash2=1  the same for /hls2/playlist?id=lab and /dash2/manifest?id=lab (no .m3u8 or
                   .mpd, text/plain and octet-stream, #171); each player first fetches
                   /hls2/config?id=lab, a text/plain answer that is no manifest
    preroll=1      each stream's player first fetches an advert's short stream
                   (/hls/360p/ad.m3u8: one 4 s piece), as a site's pre-roll plays (#main)
    csp=strict    Content-Security-Policy: default-src 'none'; style-src 'self'; img-src 'self';
                   media-src 'self'; script-src 'self' (+ frame-src 'self' with iframe,
                   + connect-src 'self' and media-src blob: with hls or dash)
    the page's own players (/assets/player.js; nothing plays before window.labPlay(), which
    sets <body data-playing>; window.labPause()):
    bar=1          a music site's player bar fixed along the bottom (#bar: buttons, a link to
                   /page?track=lab-song); bar=queue: Boomplay's (the song's and its artist's
                   links, its play queue's songs hidden in the bar above it; song=NAME the
                   playing song's name)
    loose=PATH|1   a sound out of the document, new Audio(PATH) (1: /media/tone.mp3)
    hidden=PATH|1  <audio id=hidden> without controls in a player box of the page's own
    ranged=PATH    PATH fetched 64 KB at a time with Range, then played in #video from a blob:
                   (TikTok's way; <body data-ranged=BYTES>)
    session=TITLE|ARTIST   navigator.mediaSession.metadata
    title=TEXT     the page's own title (else labserver page)
    eme=video|loose        Clear Key MediaKeys set on #video or the loose sound (<body data-eme>)
GET /formpage?size=1M&name=report.zip&token=abc&with=QUERY   three forms posting to /form:
    #form (urlencoded) to /form/SIZE/NAME?seed=5, #multipart to /form/SIZE/multipart-NAME?seed=6,
    #see-other (urlencoded) to /form/SIZE/see-other-NAME?seed=7&see_other=1; each sends
    token=TOKEN and note=hello world; with=QUERY is added to each action (with=once%3D1)
GET /cookie?set=NAME=VALUE&httponly=NAME=VALUE&clear=NAME   (each repeatable) a small page with
    Set-Cookie: NAME=VALUE; Path=/ (; HttpOnly), or NAME=; Path=/; Max-Age=0
GET /assets/page.css  /assets/stream.js  /assets/player.js
GET /media/{tone.mp3|clip.mp4|clip.webm}?type=TYPE|none&pad=SIZE&icy=NAME   real media, made by
    assets/media/make.ps1 from ffmpeg's test sources (20 s MP3 tone; 16 s MP4, 8 s WebM test
    picture), in ranges; /media/ANY/PATH?file=NAME for an address naming no file. type: that
    Content-Type (none: no header); pad: an MP4 that much larger (a free box at its end); icy: a
    radio station's endless stream (no length, icy-name: NAME, ~4 KB/s)

SITE   a small web site for the site grabber (crates/sitegrab), every file one of /gen's
GET /site/          pages a few links deep (gallery.html, deep/level2.html, deep/level3.html,
                    docs/), style.css importing more.css, pictures in src, srcset, style and CSS,
                    a broken link, a download whose address names no file, links in a comment
                    and a script, and a page on http://other.test:PORT/ (map that name here)
GET /web/           a site to save for offline reading: real PNG pictures, CSS importing CSS,
                    a script, a PDF, pages linked every way (relative, root, //host, absolute,
                    fragment), about (no extension), docs/, blog/post?id=1|2, café/menü.html,
                    redirect-me -> moved/, slow.html (3 s), a <base href>, a refresh, srcset,
                    <picture>, data-src, style CSS, a frame, a picture on http://localhost:PORT/,
                    consent (sets a cookie) -> needs-consent.html, members/ (Cookie member=yes)
GET /web/big/       3000 pages, each linking back and to the next three
GET /robots.txt     keeps every robot out of /site/private/ and /web/private/

STREAMS  3 segments of 4 s per track. HLS: real MPEG-TS, AAC silence on every track (ffmpeg
    remuxes them); DASH: fake bytes
GET /hls/master.m3u8   two variants (720p: 1280x720, 1280000 b/s; 360p: 640x360, 640000 b/s)
    and an audio rendition (GROUP-ID="aud"): /hls/{720p,360p,audio}/index.m3u8 -> seg0..2.ts
    of 48128, 24064, 6016 bytes (application/vnd.apple.mpegurl, video/mp2t)
GET /dash/manifest.mpd  (application/dash+xml) the same tracks as Representations with a
    SegmentTemplate: /dash/{720p,360p,audio}/init.mp4 and seg1..3.m4s (video/mp4, audio/mp4)
GET /dash/protected.mpd  the same, each AdaptationSet marked encrypted (CENC, Widevine's
    ContentProtection), as a DRM-protected stream's manifest is
GET /hls2/playlist?id=ID  the HLS stream again with no .m3u8 anywhere, all text/plain (#171):
    variants playlist?id=ID&track={720p,360p,audio}, segments seg?id=ID&track=T&i=0..2
    (application/octet-stream)
GET /dash2/manifest?id=ID  the DASH manifest as application/octet-stream, no .mpd; segments
    /dash2/{720p,360p,audio}/init.mp4 and seg1..3.m4s
GET /hls2/config?id=ID  {"autoplay":false,"volume":0.8} as text/plain: not a manifest
GET /tube/_stream?id=ID&PARAMS   a streaming site's player page, answered once (then 404), whose
    HLS stream (/tube/ID/index.m3u8 or index.png, video.m3u8, key.bin) has its pieces on the
    other loopback name (localhost / 127.0.0.1) as s_N.jpg|png|html, typed as their names say.
    PARAMS (each of the stream's addresses carries them): pieces=K (12, at most 2000),
    ext=jpg|png|html|ts, prefix=png|jpg (a picture's header before each piece), outage=N:SECS
    (from the first ask for piece N, SECS s of dropped answers, logged fault:network-down),
    bad=N (piece N's first answer an HTML page), expire=SECS (pieces' addresses 403 after),
    once=0, manifest_once=1, aes=1, key_once=1, slow_ms=N, auth=TOKEN (the playlists and key
    answer only Authorization: Bearer TOKEN, which the page's player sends), key_player=1 (the
    key answers only X-Tube-Player: lab, which the page's player sends with its key requests,
    once for each read of video.m3u8), key_elsewhere=1 (key.bin answers no one, the page's
    player asks for the key at kk.bin), gone=N,N (those pieces 404 for ever), guard=1|plain|all
    (the pieces, or the playlists too, only for a browser's request), gzip=key|quiet|list|pieces
    (sent compressed unasked), file=1|whole|short (parts of one file, all.ts; its server ignores
    ranges; each part's first answer half of it), cut=N (piece N's first answer stops in the
    middle, no length said) (src/tube.rs)
GET /catch/sw?manifest=PATH  a player whose requests go through the page's service worker
    (/catch/sw.js): the browser sees them with no tab
GET /catch/srcdoc?manifest=PATH  a player in an inline frame (about:srcdoc)
GET /catch/button?file=PATH  a button whose script starts the download of PATH (src/catch.rs)
GET /players/  every kind of web player (progressive, HLS, AES-128 with no extensions, native,
    live, CMAF, DASH, once, signed pieces, frames, shadow DOM, a service worker, hidden, two,
    swapped), each page's media on the other host; /players/list.json what each should give
    (src/players.rs)
GET /page-data/post?id=ID  a social site's post (ID: 5-20 digits), its player playing from a
    blob:, its script asking GET|POST /page-data/api/graphql?id=ID (the post as JSON behind
    "for (;;);", naming /media/clip.mp4, /media/clip.webm and /hls/master.m3u8) and
    /page-data/api/feed?after=ID (another post, 5151515151); read by the extension when its host
    runs with MDM_PAGE_DATA_LAB (src/pagedata.rs)

LISTS  whole playlists of a made-up video site (src/lists.rs)
GET /lists/channel?playlists=K&videos=N   a feed of K playlists (3), each of N videos (6)
GET /lists/playlist?id=P&videos=N   a feed of its videos, in order
GET /lists/watch?v=P-I   a video's page: /media/clip.mp4 with French captions and their
    translations into hr and en
GET /lists/cover.png   a video's picture (8 by 8, blue)
GET /lists/captions.vtt?v=P-I&lang=fr[&tlang=hr][&fmt=srt]   the captions; a translation is refused
    (429) the first refuse=R times (1, or always), player=1: always but to pot=lab-player
    (refuse=, player= and subs=srt, captions as SubRip, on any of the pages are handed on to
    the addresses it names)

ON AIR  a live broadcast (src/on_air.rs)
GET /on-air/NAME/live.m3u8   a list of pieces (4 s of real MPEG-TS, silence) that moves on with the
    clock; each NAME a broadcast of its own. end=SECS: over after so long. at=N&times=K&how=H:
    the Nth time it is asked for and K-1 after (0: for good) it isn't given: hang, drop, or a
    status (503)

GOOGLE DRIVE  a fake one for the engine's tests, on Google's host names (resolve
    drive.google.com, drive.usercontent.google.com, docs.google.com, accounts.google.com and
    doc-0.docs.googleusercontent.com to this server); hand-made pages shaped like Drive's (src/drive.rs)
  IDs: KIND-SIZE[-FLAG...] padded with -000 to 25+ characters, e.g. big-8M-uuid-0000000000000
    small, uni   the file at once (uni: a non-ASCII name in filename*=)
    big          the virus-scan page unless the query has confirm= (flag uuid: and the page's uuid;
                 flag ttlN: its link expires after N ms); a Cookie SID=lab adds an at= input
    private      302 to accounts.google.com/ServiceLogin unless the Cookie has SID=lab, then as big
    quota, doc   the "Quota exceeded" page (doc: a Google Doc, as Drive's file host answers it)
    noaccess 403   rk 404 unless resourcekey=0-lab   gone 404
  drive.google.com          /file/d/ID/view (a 150 KB viewer page), /uc?id= (303 to the file
                            host), /open?id= (307 to the viewer, or a doc's editor)
  drive.usercontent.google.com  /download?id=&export=download[&confirm=&uuid=]   /uc (303)
  docs.google.com           /document|spreadsheets|presentation/d/ID/edit, .../export?format=
                            (307 to doc-0.docs.googleusercontent.com/export/tok/ID: chunked, no
                            length, ranges ignored)
  accounts.google.com       /ServiceLogin   the sign-in page

LOG
GET /_log   the request log as JSON: method, path, query, range, if_range, user_agent, cookie,
            referer, req_content_type, req_body_len, req_body_sha256, req_body_head, status,
            bytes_sent, outcome (complete, head, fault:*, ...)
DELETE /_log   clears it
"#;

pub(super) async fn help() -> &'static str {
    HELP
}
