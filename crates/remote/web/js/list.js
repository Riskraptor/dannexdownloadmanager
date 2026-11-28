// The list: every download with its progress, the queues, and their actions; asked again every
// 1.5 s while the page is shown.
'use strict';

let filter = 'all';
let data = null;
let timer = null;
let failures = 0;
const rows = new Map();

function showMain() {
  $('pair').hidden = true;
  $('main').hidden = false;
  $('menu').hidden = false;
  refresh();
}

function stopPolling() { clearTimeout(timer); timer = null; }

function schedule() {
  stopPolling();
  if (document.visibilityState !== 'visible' || !token) return;
  timer = setTimeout(refresh, failures ? Math.min(10000, 1500 * (failures + 1)) : 1500);
}

async function refresh() {
  if (!token) return;
  try {
    data = await api('list');
    failures = 0;
    $('offline').hidden = true;
    render();
    sendWaiting();
  } catch (e) {
    if (e.code === 'not-paired') return;
    failures++;
    $('offline').textContent = T('DDM does not answer. Trying again...');
    $('offline').hidden = false;
  }
  schedule();
}

const STATUS = { Queued: 'Queued', Downloading: 'Downloading', Stopped: 'Stopped', Complete: 'Complete', Error: 'Error' };

function fillSelect(sel, options) {
  const key = JSON.stringify(options);
  if (sel.dataset.key === key) return;
  const was = sel.value;
  sel.textContent = '';
  for (const [value, label] of options) {
    const o = document.createElement('option');
    o.value = value;
    o.textContent = label;
    sel.append(o);
  }
  sel.dataset.key = key;
  if (options.some(([v]) => v === was)) sel.value = was;
}

function render() {
  const d = data;
  const running = d.downloads.filter((x) => x.status === 'Downloading').length;
  const parts = [];
  if (running) parts.push(speed(d.speed));
  if (d.free != null) parts.push(F('{size} free', { size: size(d.free) }));
  $('summary').textContent = parts.join(' · ');

  fillSelect($('category'), [['', T('Automatic (by file type)')]].concat(d.categories.map((c) => [c.key, T(c.name)])));
  fillSelect($('when'), [['', T('Start now')]].concat(d.queues.map((q) => [q.name, F('Wait in {queue}', { queue: T(q.name) })])));

  renderSent(d.sent || []);

  const chips = $('queues');
  chips.textContent = '';
  for (const q of d.queues) {
    const chip = document.createElement('div');
    chip.className = 'chip' + (q.running ? ' on' : '');
    const label = document.createElement('span');
    label.textContent = T(q.name) + ' (' + q.ids.length + ')';
    const b = document.createElement('button');
    b.type = 'button';
    b.textContent = q.running ? T('Stop') : T('Start');
    b.addEventListener('click', () => queueAction(q.name, !q.running));
    chip.append(label, b);
    chips.append(chip);
  }

  const shown = d.downloads.filter((x) => filter === 'all' || (filter === 'done') === (x.status === 'Complete'));
  const list = $('list');
  const keep = new Set();
  for (const x of shown) {
    keep.add(x.id);
    let li = rows.get(x.id);
    if (!li) {
      li = $('item').content.firstElementChild.cloneNode(true);
      li.querySelector('.toggle').addEventListener('click', () => toggle(li.dataset.id));
      li.querySelector('.remove').addEventListener('click', () => askRemove(li.dataset.id));
      rows.set(x.id, li);
    }
    li.dataset.id = x.id;
    fillRow(li, x);
    list.append(li);
  }
  for (const [id, li] of rows) if (!keep.has(id)) { li.remove(); rows.delete(id); }
  $('empty').hidden = shown.length > 0;
}

function fillRow(li, x) {
  li.querySelector('.name').textContent = x.file;
  const state = li.querySelector('.state');
  state.textContent = T(STATUS[x.status] || x.status);
  state.className = 'state s-' + x.status.toLowerCase();
  const pct = x.size ? Math.min(100, (100 * x.downloaded) / x.size) : (x.status === 'Complete' ? 100 : 0);
  li.querySelector('.bar-fill').style.width = pct + '%';
  li.querySelector('.bar-track').hidden = x.status === 'Complete';
  let detail;
  if (x.status === 'Complete') detail = size(x.size != null ? x.size : x.downloaded);
  else if (x.size) detail = num(pct, 1) + '% · ' + F('{done} of {size}', { done: size(x.downloaded), size: size(x.size) });
  else detail = size(x.downloaded);
  if (x.status === 'Downloading' && x.speed) detail += ' · ' + speed(x.speed);
  li.querySelector('.detail').textContent = detail;
  const toggleBtn = li.querySelector('.toggle');
  toggleBtn.hidden = x.status === 'Complete';
  toggleBtn.textContent = x.status === 'Downloading' ? T('Pause') : T('Start');
  const err = li.querySelector('.error-text');
  err.hidden = !x.error;
  err.textContent = x.error || '';
}

function byId(id) { return data && data.downloads.find((x) => String(x.id) === String(id)); }

async function act(action, ids) {
  return api('act', { json: { action, ids } });
}

async function toggle(id) {
  const x = byId(id);
  if (!x) return;
  try {
    await act(x.status === 'Downloading' ? 'pause' : 'start', [x.id]);
  } catch (e) { toast(T('DDM could not do it.'), true); }
  refresh();
}

let removing = null;
function askRemove(id) {
  const x = byId(id);
  if (!x) return;
  removing = x;
  $('confirm-text').textContent = F('Remove {name} from the list?', { name: x.file });
  $('confirm-file').checked = false;
  $('confirm').showModal();
}

$('confirm').addEventListener('close', async () => {
  const x = removing;
  removing = null;
  if (!x || $('confirm').returnValue !== 'ok') return;
  try {
    if (x.status === 'Downloading') await act('pause', [x.id]);
    const j = await act($('confirm-file').checked ? 'delete' : 'remove', [x.id]);
    if (j.skipped && j.skipped.length) toast(T('DDM could not do it.'), true);
  } catch (e) { toast(T('DDM could not do it.'), true); }
  refresh();
});

async function queueAction(name, start) {
  try { await api('queue', { json: { name, start } }); } catch (e) { toast(T('DDM could not do it.'), true); }
  refresh();
}

for (const tab of document.querySelectorAll('[data-filter]')) {
  tab.addEventListener('click', () => {
    filter = tab.dataset.filter;
    for (const t of document.querySelectorAll('[data-filter]')) t.setAttribute('aria-selected', String(t === tab));
    if (data) render();
  });
}
