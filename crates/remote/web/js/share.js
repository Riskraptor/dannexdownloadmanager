// Links shared to DDM from another app: the phone's share sheet opens /share with what was
// shared (Android's installed app, from the manifest's share_target; an iPhone's shortcut opens
// /share#<link>). DDM finds the link in it (/api/share). Shared while DDM can't be reached (away
// from home, the computer asleep), it waits on the phone and goes once DDM answers. A video's
// page asks for its quality, unless one was chosen for every video.
'use strict';

const OUTBOX = 'ddm-outbox';
const QUALITY = 'ddm-quality';

const QUALITIES = [
  ['best', N('Best quality')],
  ['1080', '1080p'],
  ['720', '720p'],
  ['480', '480p'],
  ['mp3', N('Audio (MP3)')],
  ['audio', N('Audio (original)')],
  ['ask', N('Choose on the computer')],
];

function waiting() {
  try { return JSON.parse(store.get(OUTBOX) || '[]'); } catch (e) { return []; }
}
function keepWaiting(list) {
  if (list.length) store.set(OUTBOX, JSON.stringify(list.slice(-20))); else store.drop(OUTBOX);
}

// What the share sheet brought, taken off the address (a reload sends it once).
function takeShared() {
  if (location.pathname !== '/share') return null;
  const q = new URLSearchParams(location.search);
  let item = { title: q.get('title') || '', text: q.get('text') || '', url: q.get('url') || '' };
  // A shortcut's link after '#', as it was (its own '?' and '&' kept).
  if (location.hash.length > 1 && !/^#pair=/.test(location.hash)) {
    let raw = location.hash.slice(1);
    try { raw = decodeURIComponent(raw); } catch (e) { /* as it is */ }
    item.text = (item.text + ' ' + raw).trim();
  }
  history.replaceState(null, '', '/');
  if (!item.title && !item.text && !item.url) return null;
  item.at = Date.now();
  return item;
}

// `byDefault`: a video sent in the quality chosen for every video (it can be asked again).
function showShared(state, item, detail, byDefault) {
  const card = $('shared');
  card.hidden = false;
  card.dataset.state = state;
  $('shared-title').textContent = {
    sending: T('Sending to DDM...'),
    sent: T('Sent to DDM'),
    waiting: T('Waiting for DDM'),
    failed: T('No link to send'),
  }[state];
  let link = item ? (item.url || item.text || item.title) : '';
  try { link = decodeURI(link); } catch (e) { /* as it is */ }
  $('shared-link').textContent = link;
  $('shared-note').textContent = detail || '';
  $('shared-again').hidden = !byDefault;
}

$('shared-close').addEventListener('click', () => { $('shared').hidden = true; });
$('shared-again').addEventListener('click', () => {
  store.drop(QUALITY);
  $('shared-again').hidden = true;
  toast(T('DDM will ask for the quality of the next video.'));
});

// Send `item`; `opts` the category and start chosen in Add.
async function sendShared(item, opts) {
  opts = opts || {};
  showShared('sending', item);
  if (!item.quality && store.get(QUALITY)) item.quality = store.get(QUALITY);
  try {
    const j = await api('share', { json: { title: item.title, text: item.text, url: item.url, quality: item.quality || '', category: opts.category || '', start: opts.start !== false } });
    if (j && j.video) {
      $('shared').hidden = true;
      chooseQuality(item, opts);
      return true;
    }
    // A video's page answers with the quality it is downloaded in.
    const label = j && j.quality ? (QUALITIES.find(([k]) => k === j.quality) || [, ''])[1] : '';
    const note = label ? T(label) : (j && j.pending ? T('DDM is reading the torrent: it joins the list in a moment.') : '');
    showShared('sent', item, note, !!label && store.get(QUALITY) === j.quality);
    if (j && j.torrent) followTorrent(j.torrent);
    refresh();
    return true;
  } catch (e) {
    if (e.code === 'no-link' || e.code === 'unsupported') { showShared('failed', item, T('DDM found no link in what was shared.')); return true; }
    if (e.code === 'not-paired' || unreachable(e) || e.code === 'no-answer' || e.code === 'stopped') {
      const list = waiting();
      if (!list.some((x) => x.at === item.at)) list.push(item);
      keepWaiting(list);
      showShared('waiting', item, T('It goes to DDM as soon as this phone is on the same network as the computer.'));
      return false;
    }
    showShared('failed', item, T('DDM could not add it.'));
    return true;
  }
}

// The links waiting on the phone, sent in turn while DDM answers.
let flushing = false;
async function sendWaiting() {
  if (flushing || !token) return;
  flushing = true;
  try {
    for (const item of waiting()) {
      const done = await sendShared(item);
      if (!done) break;
      keepWaiting(waiting().filter((x) => x.at !== item.at));
    }
  } finally { flushing = false; }
}

// The quality of a video's page, asked once (or for every video, with "Always").
function chooseQuality(item, opts) {
  const dlg = $('quality');
  const box = $('quality-list');
  box.textContent = '';
  $('quality-link').textContent = item.url || item.text;
  $('quality-always').checked = false;
  for (const [key, label] of QUALITIES) {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = key === 'best' ? 'primary' : '';
    b.textContent = T(label);
    b.addEventListener('click', () => {
      if ($('quality-always').checked && key !== 'ask') store.set(QUALITY, key);
      dlg.close();
      item.quality = key;
      // Out of the waiting list: sent now, with its quality.
      keepWaiting(waiting().filter((x) => x.at !== item.at));
      sendShared(item, opts);
    });
    box.append(b);
  }
  dlg.showModal();
}
