// The page's start: a link shared to it taken first (before pairing may change the address),
// then the list, or pairing for a device not paired yet.
'use strict';

const sharedNow = takeShared();

$('menu').addEventListener('click', (ev) => {
  ev.stopPropagation();
  const open = $('menu-list').hidden;
  $('menu-list').hidden = !open;
  $('menu').setAttribute('aria-expanded', String(open));
});
document.addEventListener('click', () => { $('menu-list').hidden = true; $('menu').setAttribute('aria-expanded', 'false'); });
$('forget').addEventListener('click', async () => {
  if (!confirm(T('Forget this device? It needs a new code to connect again.'))) return;
  try { await api('forget', { post: true }); } catch (e) { /* unpaired here anyway */ }
  signedOut();
});

document.addEventListener('visibilitychange', () => {
  if (document.visibilityState === 'visible' && token) refresh(); else stopPolling();
});
window.addEventListener('online', () => { if (token) refresh(); });

loadTexts().then(() => {
  if (sharedNow && !token) {
    // Paired first; the link waits on the phone meanwhile.
    keepWaiting(waiting().concat([sharedNow]));
    showShared('waiting', sharedNow, T('Pair this phone with DDM first: the link goes once it is paired.'));
  }
  if (token) {
    showMain();
    if (sharedNow) sendShared(sharedNow);
  } else {
    showPair();
  }
});
