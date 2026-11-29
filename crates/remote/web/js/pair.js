// Pairing: the code DDM shows (typed, or filled from its QR code) gives this device its token.
'use strict';

function guessName() {
  const ua = navigator.userAgent;
  for (const [re, name] of [[/iPhone/, 'iPhone'], [/iPad/, 'iPad'], [/Android/, 'Android'], [/Windows/, 'Windows'], [/Mac OS X|Macintosh/, 'Mac'], [/CrOS/, 'ChromeOS'], [/Linux/, 'Linux']]) {
    if (re.test(ua)) return name;
  }
  return '';
}

function showPair() {
  stopPolling();
  $('main').hidden = true;
  $('menu').hidden = true;
  $('summary').textContent = '';
  $('pair').hidden = false;
  if (!$('name').value) $('name').value = guessName();
  // A code from the QR code DDM shows (#pair=12345678, then the phone app's &ca=…): filled in,
  // never sent anywhere else.
  const m = /^#pair=(\d{8})(?:&[\w=&-]*)?$/.exec(location.hash);
  if (m) { $('code').value = m[1].slice(0, 4) + ' ' + m[1].slice(4); history.replaceState(null, '', location.pathname); }
  ($('code').value ? $('name') : $('code')).focus();
}

function signedOut() {
  token = null;
  store.drop('ddm-token');
  showPair();
}

$('pair-form').addEventListener('submit', async (ev) => {
  ev.preventDefault();
  const err = $('pair-error');
  err.textContent = '';
  try {
    const j = await api('pair', { json: { code: $('code').value, name: $('name').value } });
    token = j.token;
    store.set('ddm-token', token);
    $('code').value = '';
    showMain();
  } catch (e) {
    if (e.code === 'wrong-code' && e.body && e.body.left > 0) err.textContent = F('Wrong code. Tries left: {n}', { n: e.body.left });
    else if (e.code === 'wrong-code') err.textContent = T('Wrong code. Show a new code in DDM and try again.');
    else if (e.code === 'no-code') err.textContent = T('DDM shows no code now. Click Pair a device there first.');
    else if (e.code === 'too-soon') err.textContent = T('Wait a moment, then try again.');
    else err.textContent = T('DDM does not answer. Check that it is running and on the same network.');
  }
});
