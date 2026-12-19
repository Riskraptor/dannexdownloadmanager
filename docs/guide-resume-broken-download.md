# Tutorial: resume a broken download

[← Back to docs index](README.md)

A download that stopped halfway doesn't have to start over. DDM keeps what it has and continues from there.

## After a cut connection

When the connection drops, DDM retries on its own. In the progress window, the connection table shows **Retrying** and the reason. Usually the download goes on by itself once the connection is back.

When the network stays away longer (the Wi-Fi gone, the server restarting), the download shows **Error** and its log says **The network failed; trying again in 5 s**. DDM starts it again by itself, waiting a little longer each time (5, 10, 20 seconds, then every half minute), and it goes on from where it stopped. After an hour without the network it tries every two minutes, for as long as it takes: a night without the internet needs nobody at the computer in the morning. The moment the computer has a network again, every waiting download goes on at once. The same happens after the computer wakes from sleep.

A short break doesn't cost speed either: the connections that gave up during it are opened again once the server answers, so the rest of the download has all of them.

To go on at once, without waiting:

1. Select the download in the list.
2. Click **Resume** on the toolbar (or right-click → **Resume Download**).

## After a crash or a restart

DDM saves each download's progress as it goes, so a Windows crash, a power cut or closing DDM loses at most the last moments.

1. Start DDM. The download is in the list under **Unfinished**.
2. Select it and click **Resume**.

## When the link has expired

Many sites hand out links that only work for a while, or only while you are signed in. Resuming then fails, because the old address no longer answers: the server refuses it (**403**), no longer has it (**404**, **410**), sends a web page instead of the file, or the link's own time is up (a signed address that says when it ends). DDM then looks for a new link by itself, at once, on the page the download came from; when it finds one the download goes on, at night too. When it finds none the download stays failed, and its progress window has a **Refresh download address** button right beside the error. (It doesn't look by itself when **Options → Downloads → When a download fails, try again** is **Never**.)

1. Click **Refresh download address** (in the progress window, or right-click the download in the list).
2. DDM first looks by itself. For a download from your browser, while the browser is open, it asks the browser for its cookies for that site now and tries the same link with them: a link that stopped only because your sign-in ran out mid-download goes on at once. Otherwise it opens the web page the download came from in the background, with the cookies it has, and looks for a link to a file of the same name, in the page's scripts too. When the server of such a link confirms the same size, DDM takes it and the download goes on from where it stopped. The list says **Looking for a new address...** meanwhile.
3. When there is none (many sites make the link only when you click), DDM opens that page in the browser the download came from (or your default browser) and the download waits: its **Status** says **Waiting for a new address**, and a notice in the corner of DDM's window says what to do.
4. On the page, click the download link again (or copy it). DDM takes the new address for the waiting download and goes on from where it stopped: no **Download File Info**, no second download. The new link's cookies and page go with it, and the download's log says **New address taken: resuming** and its name.

Instead of the browser you can also **copy** the new link (DDM looks at copied links while a download waits, even with the clipboard monitor off), give it to **Add URL**, send it from your phone, or click **Paste a link instead...** in the notice and paste it there.

DDM checks each new link before it takes it: the same name as the site gives it, and the same size from the server (and the same version, when the server says which). A link to another file goes on as a new download, as it would have. A link to a file of the same name but another size asks first: **Use it and start again** downloads that file from the beginning; **Keep waiting** leaves the download waiting, and the link becomes a download of its own.

Several downloads can wait at once; each takes the link to its own file. A download waits 15 minutes; then it stops waiting and the notice says so (**Cancel** in the notice stops at once). Choose **Refresh download address** again to try once more.

You can still change the address by hand in the download's **File Properties** (**Address**), then **Resume**. The new address has to point at the same file. If it doesn't, DDM stops with **the file changed on the server**.

![File Properties with the download's address](images/help/resume-properties.webp)
*Paste the new link into Address, then resume.*

A video's or a picture gallery's address is its page: **Refresh download address** (or **Resume**) looks the page up again for today's addresses, and a video's stream whose address dies on the way is looked up again by itself.

## When the file changed on the server

If the site replaced the file with a new version, the parts DDM has don't fit any more. Right-click the download and choose **Redownload** to start again from the beginning. A finished file is only replaced when the new download completes.

## When resuming isn't possible

Look at **Can resume** in the progress window. **No** means the server can't send a file in parts. DDM then uses one connection, and a download that stops has to start over: **Resume** starts it again from the beginning, and its log says so (**The server can't resume downloads: starting again from the beginning**). For such servers, avoid stopping the download, and avoid a very low speed limit, which can make the server drop the connection.

A server that sent parts of the file before but no longer does (it was set up again, or a different server now answers for it) can't continue what DDM has. DDM then downloads the same file again from the beginning, on one connection, and says so in the download's log: **The server no longer sends parts of the file: downloading it again from the start**. If the file itself changed meanwhile, it stops with **the file changed on the server** instead, and never mixes the two.

## When the unfinished file was deleted

If another program deleted or moved the unfinished download's part file, there's nothing left to continue. **Resume** then starts it again from the beginning, and its log says why.

DDM keeps unfinished downloads in its own temporary folder (see [Options → Save to](options.md#save-to)), so a download's folder can be cleaned up, or even deleted, while it waits: DDM makes the folder again when the file is done. A download on a USB drive or a network folder that is unplugged stops with **the folder … is not available**, keeping what it has; plug it back in and click **Resume**.

## Next steps

- [Connections and resuming in detail →](connections-and-speed.md#resuming)
- [Troubleshooting →](troubleshooting.md)
- [Back to the docs index →](README.md)
