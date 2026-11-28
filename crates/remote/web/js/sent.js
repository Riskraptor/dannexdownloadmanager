// Files DDM sent to this phone (right-click → Send to phone on the computer): saved by the
// phone's own download (which picks up where it was when the network drops), or dismissed.
'use strict';

function renderSent(list) {
  const card = $('sent');
  const box = $('sent-list');
  card.hidden = list.length === 0;
  const key = JSON.stringify(list.map((x) => x.id));
  if (box.dataset.key === key) return;
  box.dataset.key = key;
  box.textContent = '';
  for (const x of list) {
    const li = document.createElement('li');
    const name = document.createElement('span');
    name.className = 'name';
    name.dir = 'auto';
    name.textContent = x.name;
    const detail = document.createElement('span');
    detail.className = 'muted';
    detail.textContent = size(x.size);
    const save = document.createElement('a');
    save.className = 'button primary';
    save.href = x.url;
    save.download = x.name;
    save.textContent = T('Save');
    const drop = document.createElement('button');
    drop.type = 'button';
    drop.className = 'icon';
    drop.setAttribute('aria-label', T('Dismiss'));
    drop.title = T('Dismiss');
    drop.textContent = '×';
    drop.addEventListener('click', async () => {
      li.remove();
      try { await api('sent/done', { json: { id: x.id } }); } catch (e) { /* shown again next time */ }
      refresh();
    });
    const text = document.createElement('div');
    text.className = 'grow';
    text.append(name, detail);
    li.append(text, save, drop);
    box.append(li);
  }
}
