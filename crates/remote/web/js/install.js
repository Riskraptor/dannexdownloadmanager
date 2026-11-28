// The page as an app on the phone, and "Share from other apps". Android's share sheet lists an
// installed web app (Chrome installs it only from a page it trusts: DDM's certificate, once
// installed on the phone, makes it so). An iPhone has no such list for web apps: a shortcut that
// opens /share#<link> stands in, or the page's Paste.
'use strict';

let installPrompt = null;
// The page's worker registered: the phone trusts DDM's certificate (a browser refuses a worker
// from a page whose certificate it warned about).
let trusted = false;

function installed() {
  return window.matchMedia('(display-mode: standalone)').matches || navigator.standalone === true;
}

if ('serviceWorker' in navigator) {
  navigator.serviceWorker.register('sw.js').then(() => { trusted = true; showApps(false); }).catch(() => { trusted = false; });
}

window.addEventListener('beforeinstallprompt', (ev) => {
  ev.preventDefault();
  installPrompt = ev;
  showApps(false);
});
window.addEventListener('appinstalled', () => { installPrompt = null; showApps(false); });

// The steps for this phone as it is now (`open`: show the window).
function showApps(open) {
  const dlg = $('apps');
  // An iPhone never offers to install (Safari has no such prompt): its shortcut's steps.
  const state = installed() ? 'installed'
    : SYSTEM === 'ios' ? 'ios'
    : installPrompt ? 'install'
    : SYSTEM === 'android' && !trusted ? 'trust'
    : SYSTEM;
  for (const part of dlg.querySelectorAll('[data-for]')) part.hidden = !part.dataset.for.split(' ').includes(state);
  $('apps-address').textContent = location.origin + '/share#';
  if (open && !dlg.open) dlg.showModal();
}

$('apps-open').addEventListener('click', () => {
  $('menu-list').hidden = true;
  showApps(true);
});
$('apps-install').addEventListener('click', async () => {
  if (!installPrompt) return;
  installPrompt.prompt();
  try { await installPrompt.userChoice; } catch (e) { /* closed */ }
  installPrompt = null;
  showApps(false);
});
$('apps-copy').addEventListener('click', async () => {
  try {
    await navigator.clipboard.writeText(location.origin + '/share#');
    toast(T('Copied.'));
  } catch (e) {
    const r = document.createRange();
    r.selectNodeContents($('apps-address'));
    const sel = window.getSelection();
    sel.removeAllRanges();
    sel.addRange(r);
  }
});
