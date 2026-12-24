# Video downloads

[← Back to docs index](README.md)

DDM downloads videos from their web pages: YouTube, Vimeo, Dailymotion, Twitch, TikTok, X, Instagram, Facebook, Reddit, SoundCloud and well over a thousand other sites. DDM's video helper, a free, open-source program whose community keeps it working as sites change, finds the video on the page; DDM's own downloader then brings it in, the way it downloads any file.

## Start a video download

- Give the video's page address to **Add URL** (**Ctrl+N**). DDM recognises video pages and opens the video window, already looking the page up.
- Or choose **Tasks → Download video from a page...**, paste the address into **Page address** and click **Look up**.

Any other page address that turns out to be a web page, not a file, is offered to the video window too.

<!-- steps -->

1. ![Download video from a page, with the Page address box and Look up](images/help/video-lookup.webp)
   *Paste the page's address and click Look up.*
2. ![The video window after Look up: the qualities with their sizes, Save to, File name and Subtitles](images/help/video-qualities.webp)
   *Pick a quality, then Download Now.*
3. ![A video's progress window while DDM brings it in](images/help/video-progress.webp)
   *It downloads like any other file, in its own row and window.*

## The video tools

DDM's two video tools come with it: nothing to click. On Windows they are inside the setup and
the zips, so videos work from the first click, offline too, in every quality and with sound. DDM
on Linux and macOS gets them by itself the first time it starts. DDM downloads them, and their
updates, from their official releases with its own downloader, so a cut connection resumes, and
uses your proxy settings:

- **Videos from pages**, DDM's video helper (about 24 MB), looks the page up and finds where the video and its sound come from; DDM downloads them ([How a video comes down](#how-a-video-comes-down)). DDM checks the download against the signature the helper's developers publish before it uses it. On Windows and macOS DDM takes the helper's folder build and unpacks it once, so it starts in about half the time at each look-up and download (the single-program build unpacks itself every time it starts). A copy installed by an earlier DDM keeps working, and the helper's next update replaces it with the folder build.
- **Joining and converting**, the helper that joins picture and sound (about 80 MB), joins a video and its sound when a site keeps them apart, which most sites do for the higher qualities, and turns the sound into an MP3, Opus or FLAC file. DDM checks it against the checksums its release publishes. On Linux and macOS DDM uses the system's own package for it: install it with your system's package manager (or Homebrew); DDM's note says which package when it is missing.
- **YouTube's part** (about 45 MB): YouTube gives its videos' addresses with a script, and this part reads it. DDM downloads it by itself, checked against the checksum its release publishes, the first time you look up a YouTube video and the computer has nothing that does the job. It isn't inside the setup.

The ones that came with DDM are in a `helpers` folder beside the program; the ones DDM
downloads (a newer video helper, or a tool that was missing) in a `tools` folder in DDM's data
folder. DDM uses the newer of the two. **Update now** takes the smaller update when your copy
already has the tools: an update keeps them.

**A tool missing?** (Deleted, or DDM on Linux and macOS that hasn't been online yet.) DDM gets
it itself once it is online:
right away when the network comes back, and again a little later if a download fails, without
asking. The status strip under the list says **Getting ready...** while they come. A video you
ask for meanwhile waits (its status says **Waiting**) and starts by itself as soon as the video
helper is there. **Download video from a page** says **Getting ready...** too, and looks the page up once
it can; **Try again** beside **Almost ready: this finishes by itself once you're online** tries
at once. While the tool that joins picture and sound is missing, the browser's quality menu opens
**Download video from a page** instead of a shorter list: it says it is getting ready and lists
every quality once the tool is there. **Helpers...** shows which copy of each tool DDM uses.

### Use your own copies

On Linux and macOS, DDM finds the helper programs (for videos from pages, for joining and converting, and for galleries) on your `PATH` and in the usual package-manager folders, including Homebrew's. A program you selected yourself takes priority, followed by DDM's own installed copy. The system copy is used when neither is present, and your package manager keeps it up to date: DDM never downloads over it on its own. If your distribution's video helper is old, **Use DDM's own copy** beside **Videos from pages** in Helpers downloads DDM's, which keeps itself current and is used from then on.

Already have one of these helpers for another program? Use it instead of a second copy: in **Download video from a page**, click **Helpers...**, then **Use another program...** beside **Videos from pages** or **Joining and converting**, and choose the program. DDM runs it once to check that it is that program, and uses it from then on, the command line too. DDM doesn't update a program you chose: keep it up to date yourself (with its own update command, or your package manager). **Use DDM's own copy** goes back to the one DDM downloads and checks.

![The Helpers window: Videos from pages, Joining and converting and Galleries, each with the copy DDM uses, Use another program... and Use DDM's own copy](images/help/video-helpers.webp)
*Helpers...: use your own copy of a helper instead.*

## Choose the quality

1. Wait for the list. It shows each resolution with its size, best first (an upright video's is its width: 1080 × 1920 is 1080p), then the sound alone:
   - **Audio only, original**: the site's own file, not converted (M4A, or WebM with Opus inside, as the site serves it). The best sound there is, in the smallest file.
   - **Audio only MP3** at its best variable bitrate (VBR) and at 320, 256, 192 and 128 kbps, for players that only take MP3.
   - **Audio only OPUS**: an `.opus` file. When the site's sound is Opus already (YouTube's usually is), it's only moved into that file, not converted, so nothing is lost.
   - **Audio only FLAC**: a lossless `.flac` file, for a library or a program that wants FLAC. It can't add quality: the site's sound is already compressed with losses, and FLAC keeps it exactly as it came, in a file several times bigger. The window says so when you choose it.
2. Pick one. Without the helper that joins picture and sound, only the qualities that come with their sound are listed, and no MP3, Opus or FLAC (that helper makes them).
3. Check **Save to** (the Video category's folder by default) and **File name**, which comes from the video's title.
4. Choose **Subtitles** if you want them (see below).
5. Click **Download Now**, or **Later** to add it to the list without starting.

The video then downloads like any other file, with its own row in the list and its progress window.

**For a TV or an older phone.** Some sites send their largest pictures in newer kinds (AV1, VP9, HEVC) that older devices can't play. Where that is so, the list has one more row for the best picture every device plays: *1080p MP4, plays on TVs and older phones too*.

**More choices...**, the last row of the list, shows every kind of picture the page has: H.264, HEVC, VP9 or AV1, HDR, 50 or 60 pictures a second. Under them are the largest one as an **MKV**, a file that holds any kind of picture, sound and subtitles, the picture **without sound**, and the **subtitles only**, in the languages ticked in the Subtitles list. Where a site sends its stream as MPEG-TS, each quality can also be saved as the **TS** file it is sent as.

![The video window with every kind of picture listed, the Sound list and One file per chapter too](images/help/video-kinds.webp)
*A dubbed video with chapters, after More choices: every kind of picture, and the language it is heard in.*

**Sound.** A video that can be heard in several languages (a dubbed one) has a **Sound** list. Tick the language you want, or several: they all go into one file, and the player's sound menu switches between them. DDM remembers your choice for the next such video.

**Chapters.** The chapters a page lists go into the file (MP4, MKV, WebM, MP3, M4A, Opus), so a player shows them in its menu and on its seek bar. For a long talk or an album, tick **One file per chapter too**: besides the whole file, each chapter is saved as a file of its own, numbered and named after it, in a folder beside it. A song starts exactly at its chapter; a picture starts at the keyframe just before it.

**A song's cover.** With the sound alone, **The video's picture as its cover** puts the picture the site shows for the video into the song's file (MP3, M4A, Opus or FLAC). When the page names the song and its artist, the file gets those too. DDM remembers whether you want covers.

### From the Download video button in your browser

The browser extension's **Download video** button over a video opens the same qualities in a menu over the page ([Browser integration](browser-integration.md)). Looking a video up takes a few seconds, so the menu doesn't wait for it when the page already says what it holds:

- **A stream the player loaded: DDM's own, at once.** When the page's player plays an HLS (`.m3u8`) or DASH (`.mpd`) stream, DDM reads that stream itself as soon as the button shows over it (or the video starts playing), in a fraction of a second, without the video helper: the menu opens with its qualities and their sizes already there. The one you pick is downloaded by DDM itself too, never by the video helper: no program to start, the page never read again. Its requests carry your browser's cookies, the page as the referrer, the page's origin and your browser's User-Agent, as the player's do. A quality whose picture and sound come apart (most streams' higher qualities) is marked **joined** in the menu: DDM joins the picture and the sound into one file, and only then. A stream of one piece kind is the file it makes, named for what it holds: MPEG-TS pieces make a `.ts` file (every player opens it), fMP4 pieces an `.mp4`.
- **At once from the page.** On YouTube the player itself lists the video's formats, and on other sites the HLS or DASH stream the player loaded lists its qualities. The menu shows them straight away, the way DDM will list them: each resolution with its size, then the sound. A thin line moving along the menu's top edge means DDM is still checking. When DDM's own look-up comes, its list takes the place of the page's, row for row: sizes are corrected and any quality the page didn't name is added, while the row under the pointer stays where it is. The page's sizes are written as estimates (**~128.4 MB**) until then; DDM's are those of the very formats it will download (on YouTube, its AV1 or VP9 picture and its Opus sound, not the largest file of each height), with **~** only where the site gives no exact size (a stream sized from its bitrate, a conversion to MP3, Opus or FLAC). If the page says nothing DDM can use (a live stream, a protected video, a site that names no qualities), the menu says **Looking up the qualities...** and shows DDM's list when it comes, as before.
- **The file the page played, first.** When the video's player loaded the video's own file (TikTok's player does, and so does any page playing an MP4 or WebM), the menu lists that file first, as soon as it opens, worded like any other quality (its picture's height, its type and size: *1024p MP4*). Pick it and DDM downloads that very file, as it downloads a link: **Download File Info** opens, then DDM's own downloader brings it in over several connections. It goes with your browser's cookies for the file's server, the page as the referrer and your browser's User-Agent, as the player fetched it, and nothing is looked up, so it works even when the site turns DDM's look-up away (TikTok does, to an address that asked it often). It is named after the video's title once DDM's look-up has found it, else after the page. When the look-up finds that same file, it keeps its one line. A file the player was fed in pieces is offered only once its first bytes show that it is that player's video: the same length and picture size. In a feed, where two videos of the same length may play side by side, neither is offered then, and the menu waits for DDM's look-up as before.
- **In a feed too.** A video in a feed (a timeline, a profile, a home page) whose player loaded its own stream goes with that stream, without opening its post: on X, the stream whose address carries the id its picture carries, else the one stream exactly as long as the video. Its qualities show at once, and DDM reads that stream, never the site's own pages.
- **A sound with no video.** On a music site, a podcast or a radio's page, the button stands on the page's player bar as **Download audio** ([Music, podcasts and radio](browser-integration.md#music-podcasts-and-radio)); its menu opens on the **Audio** tab, and so does a YouTube Music song's: the sound as the site has it, MP3 and the other conversions.
- **Copy-protected.** Over media a page decrypts (DRM), the button says **Protected** and its click says that it can't be saved: nothing is looked up.
- **Picked before DDM is done.** A quality picked from the page's list stays marked until DDM's list comes, then downloads by itself. If DDM doesn't offer that quality after all, the menu says so and shows what it does offer.
- **Ready before you click.** When the pointer reaches the button, or rests for a moment over the video on that video's own page (a YouTube watch page, for example, never a feed or YouTube Shorts), DDM starts looking the video up already, so its list is often ready when the menu opens. One look-up at a time. It starts only while DDM isn't looking up another video, and stops when you leave the page. In a private window nothing is looked up before you click.

Whichever list you pick from, DDM downloads the quality from its own look-up of the video, with its video helper, exactly as from the **Download video from a page** window. A stream DDM read itself, and the file the page played, are the exceptions: they come down without the video helper. **Download video from a page** reads a stream itself too, the same way: one whose address ends in `.m3u8` or `.mpd`, and, opened from the button's **Open in Dannex Download Manager...**, the stream the player loaded whatever its address (many sites' have no `.m3u8` or `.mpd` in it). The video helper is left only what no player handed over (a video's page: YouTube, most sites), a live stream, and a stream DDM can't read (several periods in one DASH manifest).

## How a video comes down

DDM reads the page and picks the quality's video and sound. DDM's own downloader then brings each of them in, one after the other, the way it downloads any file:

- **Over several connections**: as many as **Options → Connection** gives a file. The progress window's connections table shows each one, and the segment map shows the video and then its sound.
- **A stream sent in many small pieces** (HLS, DASH, as most sites other than YouTube send theirs) comes down that many pieces at once, each kept on disk as it arrives, then joined in order into one file, as the video helper joins them. Pieces encrypted with AES-128 are decrypted with the key the stream's playlist names. When their addresses expire, DDM asks its video helper for the stream's new list and carries on with the pieces still missing.
- **Under your speed limits**: the **Speed Limiter**'s, the video's own (its progress window's **Speed Limiter** tab), and the limit for all downloads together. A change applies at once.
- **Paused and resumed** like a file, also after quitting DDM: it carries on from the bytes already saved.
- **When an address stops working**: a video's addresses are signed and expire after a few hours (YouTube's after six). DDM asks its video helper for a fresh one for the same quality and carries on from where it stopped.

### A stream that never gives up

A stream in pieces comes down even when the site and the network make it hard:

- **The network gone for a while.** A piece that fails for a network reason (no connection, a connection dropped, no answer) is tried again, longer and longer apart (up to 30 seconds), for as long as the network is down, and the other pieces go on meanwhile. The download's log says **waiting for the network to come back** once, and **The network is back** when it is. Only after half an hour with no byte at all does DDM stop, saying so, with every piece kept.
- **Pieces that pretend to be something else.** Some sites name their pieces like pictures (`s_200.jpg`) and serve them as pictures (`image/jpeg`), as web pages (`.html`), even behind a real picture's first bytes, often from another server than the page's. DDM takes each piece by what it holds, not by its name or its type, and a web page sent in place of a piece ("Access denied") is never saved as one: it is asked for again.
- **Resume goes on with the stream it had.** Stopped, after DDM was closed, or after the computer slept, a stream continues from the pieces on disk with the very stream it had: the same pieces' addresses and the same key, kept beside them (never the browser's cookies). Neither the page nor the playlist is asked again unless the pieces' addresses have died; then DDM asks the stream's playlist, then the stream again, and only then the page.
- **A site that turns programs away.** A piece or a playlist refused to DDM is asked for again the way a browser connects, as a download is. DDM solves no check: a site that wants one answered still refuses.
- **A piece that isn't there.** When a piece is gone from its server for good, while the server still has the others, the video is saved without those few seconds, and the download's log says so. When more than a few are gone (one in a hundred of a long video), the download fails and says so.
- **A page that is gone.** Some sites' player pages work once (the next visit answers "not found"). When a stream's addresses have expired and its page is gone, the download says so in plain words, keeps every piece, and goes on from them as soon as you give it a new link: open the video's page again in your browser, and give its address (or the stream's) to **Refresh download address** (right-click the download).

Then DDM finishes the file: it joins the video and its sound into one MP4, saves or embeds the subtitles, and converts the sound for an MP3, Opus or FLAC choice.

YouTube serves each connection's long requests slowly, so DDM asks for the video in pieces of 10 MB at most, as the video helper does, and several at once.

Some videos DDM's video helper still downloads by itself, over its own connection, and the progress window says so:

- a live stream still being recorded;
- a stream sent over RTMP, RTSP, MMS or FTP;
- the rare streams in pieces of other kinds (Adobe's HDS, Microsoft's Smooth Streaming), and one whose key the site hands the video helper directly.

For those, a new speed limit starts the download again with it, from where it was ([Speed limits](#speed-limits)).

## Subtitles

When the video has subtitles, the **Subtitles** list offers them: the uploader's own languages first (and **All the uploader's** when there are several), then the site's automatic captions, marked *automatic*. Tick as many as you want: the list stays open while you tick, and shows the ones ticked once closed. A language ticked twice, the uploader's and the automatic one, comes as the uploader's. Of the automatic ones, those in the language spoken, in your preferred languages, in English and in your interface language are listed. For a video DDM takes straight from its player's stream, they are the ones the player's own menu shows, when the stream lists them.

On YouTube the automatic captions come in more than a hundred other languages too, translated by YouTube from the language spoken: *Croatian (auto-translated from French)*. They are listed after the real ones; **More languages...** at the end of the list shows them all, with a search box that finds a language by its own name or by its name in yours.

![The Subtitles list of the video window, with Put them into the video](images/help/video-subtitles.webp)
*Tick the subtitles you want; tick Put them into the video to keep them inside the file.*

- Saved beside the video, they get its name and the language: `My video.fr.srt`. Players such as VLC and MPV pick them up on their own. With the joining and converting helper they're always SRT; without it, the site's own format (often WebVTT, `.vtt`).
- **Put them into the video** puts them inside the file instead, as tracks you switch on in the player. It needs the joining and converting helper, and an MP4 or MKV video.
- A sound-only choice (**Audio only**, MP3, Opus, FLAC) has no subtitles.

**Languages ticked for you.** Choose the languages you always want in **Options → Regional → Subtitles with videos**: they are ticked for every video that has them, every playlist and every subscription, and you can change them in the window each time. Until you choose some, a video starts with no subtitles ticked, so that nothing slows down to ask for them.

**Translated subtitles a site refuses.** YouTube refuses its translations to programs much of the time. DDM asks for them one at a time and not one right after another, however many videos download at once, and again a little later when they are refused. If they still don't come, the captions in the language spoken are saved in their place, and DDM says so. To get a translation that keeps being refused, turn the captions on in YouTube's own player for a moment (any language), then click the **Download video** button: DDM then asks for the translation the way the player asked for its captions.

A site may also refuse subtitles when it's asked too often. The video is saved all the same. DDM asks for the subtitles once more after 20 seconds, and if they still don't come, the **Download complete** window and the download's log say which ones are missing and why. Try them again later. When subtitles meant to go inside the video only come on that second try, they're saved beside it instead.

## Save part of a video

Under the qualities, **From** and **To** say which part of the video to save. They start at the video's beginning and its end (the whole video); type other times as `h:mm:ss`, `m:ss` or seconds (`1:02:03`, `2:30`, `90`). Leave **To** empty to save to the end.

![The video window with From 1:00 To 2:30 and Exact cut ticked](images/help/video-part.webp)
*From 1:00 to 2:30, cut exactly: the file name says which part.*

- The file name gets the part, `My talk (1m00s-2m30s).mp4`, so several parts of one video never take each other's name. Edit the name as you like: the part's mark follows the times.
- By default the part is cut at the nearest keyframes, which is quick and loses nothing, but may start a second or two before **From**. **Exact cut (slower)** cuts exactly at the times: the pictures around the cuts are made again, which takes longer.
- Only the part comes down: a two-minute part of a three-hour video is about two minutes' worth. Its size in the list is its share of the whole, an estimate until it's saved.
- DDM's own downloader brings in whole streams, so a part is the video helper's to download, with the joining and converting helper cutting it as it comes. **From** and **To** are greyed out until that helper is there. A stopped part starts again from its beginning.
- The window says when a time can't be taken (**To** before **From**, a time past the video's end, something that isn't a time), and **Download Now** waits until it can.

From the command line: `video-get URL --section 1:00-2:30` (add `--exact-cut` to cut exactly; `1:00-` to the end, `-0:45` from the start).

## Record a live broadcast

When the page is a live broadcast going on now, the window offers where its recording begins instead of **From** and **To**:

![The video window for a live broadcast, with From the start chosen](images/help/video-live.webp)
*A live broadcast: recorded from its start, or from now.*

- **From now** records from the moment you click **Download Now**.
- **From the start** records the broadcast from its beginning, as far back as the site keeps it (YouTube keeps a live broadcast from its start for a while; on a site that doesn't, it records from now).

While it records, the progress window says so with how long it has been recording ("Recording the live broadcast: 0:12:34"), and the list shows how much has come. It goes on until the broadcast ends, then the file is saved as usual. When the connection drops, or nothing more comes for a minute and a half, Dannex goes on by itself as soon as it can, for up to half an hour, and the window says that it waits and how many gaps the recording has; a few seconds may be missing at a gap, or be there twice. If the broadcast doesn't come back, what was recorded becomes the file, and the download's log says that it ended early and why. **Stop** ends the recording whenever you like and keeps what came as a file that plays: with the joining and converting helper, an MP4; without it, the recording as it came (a `.ts` file, which VLC and MPV play). When you chose only the sound (MP3, Opus, FLAC or the original), you get that file and no picture; if it can't be made, everything that came is kept and the download's log says so. When DDM is closed, what was recorded is kept: **Resume** records on from that moment, and the parts are joined into one file at the end. When the broadcast is over by then, what was recorded becomes the file. A new speed limit doesn't restart a recording.

From the command line, `video-get URL` records a live broadcast from now, `--live-from-start` from its start; **Ctrl+C** stops it and keeps what came.

## Playlists and channels

A whole playlist or channel comes down at once, in one quality and with the subtitles you choose, each playlist in its own folder. Step by step: [Download a whole playlist or channel](guide-whole-playlist.md).

Paste the address of a playlist (`youtube.com/playlist?list=…`) or a channel (`youtube.com/@name`) and click **Look up**, or come from the browser: the button over a video played from a playlist has **Whole playlist (6)** beside **This video**, and a playlist's own page has **Download this playlist (6 videos)** ([Browser integration](browser-integration.md#whole-playlists-and-channels)). Instead of one video's qualities, the window lists the list's videos, each with its length.

![The video window listing a playlist's videos, each with its length and a box to tick, and one quality for all](images/help/video-playlist.webp)
*A playlist: every video ticked, one quality for all.*

- A playlist is listed whole, as its videos come in: the line above the list says how far it is ("Listing the videos: 1,200 of 6,000"). **Stop listing** keeps the ones listed so far, and **List the rest** carries on from there. If the site stops answering part-way (YouTube may, when it's asked too often), the window says after how many videos and why, and **List the rest** tries again from there.
- **A channel** (`@name`, its Videos, Shorts, Live, Playlists or Podcasts page) lists its playlists, each with how many videos it has, and above them **All its videos**, **All its Shorts** and **All its live streams**, those it has. Tick one or several. **Choose videos...** lists the channel's videos one by one instead, to pick from them.
- A channel's videos opened that way are listed 50 at a time, newest first. **Load more** lists the next 50.
- Every video of a playlist starts ticked. Untick the ones you don't want, or use **Select all** and **Select none**. Private and deleted videos are greyed out and can't be ticked. The ones you downloaded before, whose files are still there, say **Downloaded already** and start unticked.
- **Quality** applies to every video: **Best quality**, **Up to** a quality (each video at that quality, or the nearest below it; the nearest above when it has nothing lower), **Audio only, original**, **Audio only MP3**, **Audio only OPUS** or **Audio only FLAC**. Without the joining and converting helper, only the qualities that come with their sound are offered, and no MP3, Opus or FLAC.
- **Subtitles** are chosen for every video at once, by language: several if you like, the uploader's or, with **Automatic ones where there are no others** ticked, the site's own where the uploader gave none. Each video takes what it has in those languages, beside the file or, with **Put them into the video**, inside it. A video that has none in a language is downloaded all the same, and counted.
- The videos go into a folder named after the list, inside **Save to**, each under its own title; a channel's playlists each into their own folder inside the channel's.
- **Number the files by their place in the list** (on for playlists; DDM remembers your choice) names them `01 - First video`, `02 - Second video`, so that they sort and play in order. All of a channel's videos have no fixed places, so they aren't numbered.
- **Keep it up to date** also subscribes to the playlist, the playlists or the channel: new videos are downloaded as they are published, in the same folder, quality and subtitles (**Tasks → Subscriptions**).

**Download Now** adds each video as its own download and starts the main queue, which runs as many at once as you set in the [Scheduler](queues-and-scheduler.md) (**Run N downloads at once**). **Later** adds them without starting. Adding more than 500 at once, or a list whose size the site doesn't say, asks first.

A channel's playlists are listed one after another while their videos already download. A small window says how far that is; hide it, and **Tasks → Adding the videos...** shows it again, with **Stop**. It goes on after DDM is closed and started again, from where it was. When the site stops answering, DDM tries again after half a minute, then later and later, and says so if a playlist couldn't be listed to its end.

Downloading the same list again adds only what you don't have: videos downloaded before whose files are still there, and videos already in the list of downloads, are skipped.

Once the last video is in, DDM says what is missing, if anything is: *Subtitles missing for 2 of 6 videos: Croatian*, or how many videos couldn't be downloaded.

DDM lists at most 20,000 videos of one list.

A page address that points at one video inside a playlist (for example `watch?v=…&list=…`) shows that one video, and above its qualities **This video is in the playlist ... (6 videos)** with **Download the whole playlist**. A mix, which YouTube makes up as you watch and which has no end, is never offered whole.

A post on a social site (Facebook, Instagram, X, TikTok, Reddit...) may hold several photos and videos at once: its address opens **Download a post**, which lists them all ([Posts](posts.md)). A post with one video comes back here.

## Speed limits

Videos keep to the [Speed Limiter](connections-and-speed.md#speed-limiter): the limit for one file, a video's own limit (the **Speed Limiter** tab of its progress window), and the limit for all downloads together, which they share with every other download. DDM's own downloader brings them in, so a change applies at once, as for a file.

A video DDM's video helper downloads by itself ([How a video comes down](#how-a-video-comes-down)) takes a limit only as it starts: when you turn the limiter on or off, change its settings or the video's own limit, DDM stops it and starts it again with the new limit, and it goes on from where it was (the log says "Stopped: the speed limit changed; starting again with it"). Under the limit for all downloads, such videos share it evenly: when another starts, the ones running with more than their share start again with it; when one ends, the others keep theirs. An image gallery's files that DDM's gallery helper downloads itself ([Image galleries](galleries.md#how-a-gallery-comes-down)) do the same, the helper skipping the files already saved; those DDM downloads keep to a new limit at once. Other changes (torrents taking more or less of the limit for all downloads, **Only while I'm using the computer**) apply to the next one that starts.

## Through a VPN's adapter

With **Options → Proxy / Socks → [Network adapter](options.md#proxy--socks)** set, video downloads go through that adapter too, with the same kill switch as other downloads. DDM's own downloader opens its connections through the adapter as for any file; for the video helper's look-ups (and what it downloads itself, with the joining and converting helper it starts) DDM hands it a proxy of its own on this computer, and opens every connection through the adapter, looking the names up with the DNS you chose in **Options → Connection** (without an adapter, the video helper uses the system's DNS). When the adapter disconnects, the video download stops, and it starts again when the adapter is back. Formats sent over RTMP, RTSP, MMS or FTP can't go through it and are refused.

## Sites that want you signed in

Some videos play only for a signed-in viewer: a member's or a private video, an age-restricted
one, and YouTube sometimes asks any viewer from an address it doubts to "Sign in to confirm
you're not a bot". DDM then needs your browser's cookies, the small files that keep you
signed in.

- **The Download video button over the video** passes that page's cookies, from the window and
  profile you're in (a private window, a Firefox container), for the look-up and the download.
  Nothing to set up. Each cookie goes with the domain the browser keeps it for, so a sign-in on
  YouTube Music (music.youtube.com) or YouTube's mobile site reaches www.youtube.com too.
- **A pasted address** (Add URL, Download video from a page, a playlist): choose your browser in
  **Options → Sites Logins → Cookies for video sites**. DDM then reads that browser's cookies
  on this computer for every video it looks up or downloads. When the extension passed the
  page's own cookies, those are used instead: they are that page's and that session's.

![Options, Sites Logins: Cookies for video sites, From browser: Firefox](images/help/options-logins.webp)
*Cookies for video sites: off, or a browser and its profile.*

Sign in to the site in that browser first. DDM never logs or shows the cookies; the download's
log names only the browser they came from.

### Which browsers

**From browser** lists the browsers DDM reads: Firefox, Chrome, Edge, Brave, Opera, Vivaldi,
Chromium and Whale, and Safari on macOS. **Profile** is optional: a profile's name (`Profile 1`)
or its folder; empty, the profile used last.

- **Firefox** works on every system. If you signed in only moments ago with Firefox open, close
  it once so it writes the sign-in to its files.
- **Chrome, Edge and Brave on Windows** lock their cookies to themselves (Chrome 127 and later,
  "app-bound encryption"), and DDM can't read them while the browser is open either. The
  window says so; choose Firefox, or use the button over the video, which works with any
  browser.
- **On Linux**, Chrome-family browsers keep the key to their cookies in the system's keyring
  (GNOME Keyring, KWallet); DDM asks it, so it must be unlocked.
- **Another browser built on Chromium** (Helium, Thorium, ungoogled-chromium...): choose
  **Chromium** and that browser's profile folder (its `Default` folder, or `Profile 1`...;
  under `~/.config` on Linux, `%LOCALAPPDATA%` on Windows). DDM reads the folder, but a browser that keeps its
  key under its own name in the keyring, or locks its cookies as Chrome does, can't be read
  this way: use its extension's button.

## When a video server can't be reached

Some sites, YouTube among them, send each viewer to a nearby video server, sometimes one inside the internet provider's own network. If that server can't be reached from your connection, a browser quietly switches to another one, but the video helper on its own would give up. Before each video download DDM checks the servers in the video's links and, if one doesn't answer, switches to the next one the site lists. The download's log says when this happens.

## If a video won't download

- Hover over the download's **Status**, or open its progress window: the status says in plain words what happened and what to do, and the log under it has the details (the video helper's own message among them, in DDM's words).
- **The page this video came from is gone** or **The video's stream addresses expired**: every piece already downloaded is kept. Open the video's page again in your browser, then right-click the download, choose **Refresh download address** and give it the page's address (or the stream's); the download goes on from its pieces.
- **The network stayed down too long**: every piece is kept; **Resume** goes on from them once you're online.
- **No video this can download on that page** means DDM found nothing on the page. Check that the address is the video's own page.
- **This video needs you to be signed in**, or the site wants you signed in: see [Sites that want you signed in](#sites-that-want-you-signed-in).
- **tiktok.com refused the connection (HTTP 403 Forbidden)**, or **says it was asked too often (HTTP 429)**: the site turned DDM's look-up away, as TikTok does for a while to an address that asked it often. Try again in a few minutes. A video playing in your browser can still be saved meanwhile: the button over it lists the file the page played first, which needs no look-up.
- Sites change often, and a newer video helper usually fixes it. DDM looks for a newer one once a session, the first time you open the video window or the **Download video** button's menu. To get the newest one now, run `dannexdownloadmanager-cli install-video-helper` ([Command line and automation](command-line.md#dannexdownloadmanager-cli)): it downloads the newest video helper into DDM's data folder (`%APPDATA%\dannexdownloadmanager`, or the `data` folder of a portable copy) and checks it as always.
- Videos and music protected with DRM (most paid streaming and music services: Netflix, Spotify, Apple Music) can't be downloaded, and DDM doesn't try. The browser extension's button over such a video or player says **Protected**, its click says it can't be saved, and it sends nothing.
- A page whose video the window can't find: play the video in your browser, then use the extension's button over it, or right-click the video → **Download with DDM**: either sends the stream the page loaded ([Videos a page plays](browser-integration.md#media-on-this-page)).
- Downloading may be against some sites' terms. Checking that is up to you.
- Still stuck? Use **Help → Report a problem** and include the page address.

## Next steps

- [Tutorial: download a video from a page →](guide-video-from-page.md)
- [Torrents →](torrents.md)
- [Troubleshooting →](troubleshooting.md)
