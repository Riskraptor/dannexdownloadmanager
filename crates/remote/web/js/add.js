// Adding: an address or a magnet link typed or pasted, or a .torrent file from the phone, in
// the category and queue chosen. A video's page asks for its quality first (js/share.js).
'use strict';

let chosenFile = null;

$('file').addEventListener('change', () => {
  const f = $('file').files[0];
  chosenFile = null;
  $('file-name').hidden = true;
  if (!f) return;
  if (f.size > 10 * 1024 * 1024) { toast(T('This file is too large to be a torrent.'), true); $('file').value = ''; return; }
  chosenFile = f;
  $('url').value = '';
  $('file-name').textContent = f.name;
  $('file-name').hidden = false;
});
$('url').addEventListener('input', () => {
  if ($('url').value) { chosenFile = null; $('file').value = ''; $('file-name').hidden = true; }
});
document.querySelector('label.file').addEventListener('keydown', (ev) => {
  if (ev.key === 'Enter' || ev.key === ' ') { ev.preventDefault(); $('file').click(); }
});

// Paste: what another app copied (an iPhone's way to send a link: copy it, open DDM, Paste).
if (navigator.clipboard && navigator.clipboard.readText) {
  $('paste').hidden = false;
  $('paste').addEventListener('click', async () => {
    try {
      const text = (await navigator.clipboard.readText()).trim();
      if (!text) { toast(T('Nothing to paste.'), true); return; }
      $('url').value = text;
      $('url').dispatchEvent(new Event('input'));
      $('add').requestSubmit();
    } catch (e) { $('url').focus(); }
  });
}

// A torrent DDM reads before it adds it: why, when it isn't added after all (`PostLook`).
async function followTorrent(id) {
  const until = Date.now() + 10 * 60 * 1000;
  for (let wait = 1000; Date.now() < until; wait = Math.min(wait * 1.5, 5000)) {
    await new Promise((done) => { setTimeout(done, wait); });
    let l;
    try { l = await api('share/' + encodeURIComponent(id)); } catch (e) {
      // DDM was closed, or this phone forgotten: nothing more is said of it.
      if (e.code === 'no-such-look' || e.code === 'not-paired') return;
      continue;
    }
    if (l.state === 'looking') continue;
    if (l.state !== 'found') {
      toast({
        timeout: T('The torrent was not added: nobody who shares it answered. Try again later, or send its .torrent file.'),
        exists: T('The torrent was not added: its files are on the computer already.'),
      }[l.reason] || T('The torrent was not added: DDM could not read it.'), true);
    }
    refresh();
    return;
  }
}

function clearAdd() {
  $('url').value = '';
  $('file').value = '';
  chosenFile = null;
  $('file-name').hidden = true;
}

$('add').addEventListener('submit', async (ev) => {
  ev.preventDefault();
  const category = $('category').value;
  const queue = $('when').value;
  const start = queue === '';
  const url = $('url').value.trim();
  if (!url && !chosenFile) { $('url').focus(); return; }
  const button = $('add').querySelector('button[type=submit]');
  button.disabled = true;
  try {
    let j;
    if (chosenFile) {
      const q = new URLSearchParams({ category, queue, start: String(start) });
      j = await api('torrent?' + q, { body: await chosenFile.arrayBuffer(), headers: { 'Content-Type': 'application/x-bittorrent' } });
    } else {
      j = await api('add', { json: { url, category, queue, start } });
    }
    if (j && j.video) {
      clearAdd();
      chooseQuality({ title: '', text: '', url }, { category, start });
      return;
    }
    toast(j && j.pending ? T('Added. DDM is reading the torrent: it joins the list in a moment.') : T('Added.'));
    if (j && j.torrent) followTorrent(j.torrent);
    clearAdd();
  } catch (e) {
    if (e.code === 'unsupported') toast(T('DDM cannot download this address.'), true);
    else if (e.code === 'not-a-torrent') toast(T('This is not a torrent file.'), true);
    else if (e.code !== 'not-paired') toast(T('DDM could not add it.'), true);
  } finally {
    button.disabled = false;
  }
  refresh();
});
