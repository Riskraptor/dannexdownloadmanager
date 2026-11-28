// Dannex Download Manager's remote control page (#141): what every part of it uses. Served by
// DDM itself; no other site is reached. Every text shown goes through T() (the app's
// translations, /api/texts): the English texts in these scripts are the catalog's keys
// (crates/app/src/remote.rs lists them for the catalog). The scripts run in index.html's order,
// in one scope.
'use strict';

const $ = (id) => document.getElementById(id);
let TX = {};
let LANG = 'en';
let token = null;

// The device's token; kept as 'mdm-token' up to Dannex 0.6.5: moved to today's name, so a phone
// paired then stays paired.
try {
  token = localStorage.getItem('ddm-token');
  const before = localStorage.getItem('mdm-token');
  if (!token && before) {
    token = before;
    localStorage.setItem('ddm-token', token);
  }
  localStorage.removeItem('mdm-token');
} catch (e) { token = token || null; }

// Kept on the phone (a private window may refuse): read and written without failing.
const store = {
  get(k) { try { return localStorage.getItem(k); } catch (e) { return null; } },
  set(k, v) { try { localStorage.setItem(k, v); } catch (e) { /* this visit only */ } },
  drop(k) { try { localStorage.removeItem(k); } catch (e) { /* nothing kept */ } },
};

// A text to translate, shown later through T().
function N(s) { return s; }
function T(s) { return TX[s] || s; }
function F(s, args) { return T(s).replace(/\{(\w+)\}/g, (m, k) => (k in args ? String(args[k]) : m)); }
function unit(tpl, n) { return (TX['unit:' + tpl] || tpl).replace('{n}', n); }
function num(n, digits) {
  try {
    return new Intl.NumberFormat(LANG, { maximumFractionDigits: digits, minimumFractionDigits: digits, numberingSystem: 'latn' }).format(n);
  } catch (e) { return n.toFixed(digits); }
}
function size(n) {
  if (n == null) return '?';
  if (n < 1048576) return unit('{n} KB', num(n / 1024, n < 10240 ? 1 : 0));
  if (n < 1073741824) return unit('{n} MB', num(n / 1048576, 1));
  return unit('{n} GB', num(n / 1073741824, 2));
}
function speed(n) {
  if (n < 1048576) return unit('{n} KB/sec', num(n / 1024, 1));
  return unit('{n} MB/sec', num(n / 1048576, 1));
}

async function loadTexts() {
  const langs = (navigator.languages && navigator.languages.length ? navigator.languages : [navigator.language || 'en']).join(',');
  try {
    const r = await fetch('api/texts?lang=' + encodeURIComponent(langs), { cache: 'no-store' });
    const j = await r.json();
    TX = j.texts || {};
    LANG = j.lang || 'en';
    document.documentElement.lang = LANG;
    document.documentElement.dir = j.rtl ? 'rtl' : 'ltr';
  } catch (e) { /* English, as written */ }
  for (const el of document.querySelectorAll('[data-t]')) el.textContent = T(el.dataset.t);
  for (const el of document.querySelectorAll('[data-ta]')) { el.setAttribute('aria-label', T(el.dataset.ta)); el.title = T(el.dataset.ta); }
  for (const el of document.querySelectorAll('[data-tp]')) el.placeholder = T(el.dataset.tp);
}

class ApiError extends Error {
  constructor(code, body) { super(code); this.code = code; this.body = body; }
}

// DDM couldn't be reached at all (another network, the computer asleep): not an answer.
function unreachable(e) { return !(e instanceof ApiError); }

async function api(path, opts) {
  opts = opts || {};
  const headers = Object.assign({}, opts.headers || {});
  if (token) headers.Authorization = 'Bearer ' + token;
  let body = opts.body;
  if (opts.json !== undefined) { headers['Content-Type'] = 'application/json'; body = JSON.stringify(opts.json); }
  const r = await fetch('api/' + path, { method: body !== undefined || opts.post ? 'POST' : 'GET', headers, body, cache: 'no-store', credentials: 'omit' });
  let j = null;
  try { j = await r.json(); } catch (e) { j = null; }
  if (r.status === 401) { signedOut(); throw new ApiError('not-paired', j); }
  if (!r.ok || (j && j.error)) throw new ApiError((j && j.code) || String(r.status), j);
  return j;
}

let toastTimer = null;
function toast(text, bad) {
  const t = $('toast');
  t.textContent = text;
  t.classList.toggle('bad', !!bad);
  t.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { t.hidden = true; }, bad ? 6000 : 3000);
}

// Which phone this is, for the right steps.
const SYSTEM = /iPhone|iPad|iPod/.test(navigator.userAgent) || (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1)
  ? 'ios'
  : /Android/.test(navigator.userAgent) ? 'android' : 'computer';
