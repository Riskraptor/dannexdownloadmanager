// Firefox for Android: downloads handed to Dannex for Android, the app on this same phone, once
// the person said they have it (the switch on the status and options pages; off until then, so a
// phone without the app keeps its downloads in Firefox). There is no host on a phone: the
// download goes as a link only Dannex opens (`dannex://add?url=…&title=…`, read by the app's
// BrowserLink.kt), which Firefox asks about first ("Open in Dannex?") unless told to always open
// links in apps. The app then shows its own sheet (download it on the phone, or on a paired
// computer). Only the address goes: a form's download (POST) stays in Firefox, and so does a
// private tab's (the app keeps a list of what it downloaded). Without the app, Firefox opens the
// website's page about it instead.

const PHONE_PACKAGE = "ke.co.kavangi.dannex";
// Firefox opens one app link from a page every 2 seconds at most: several at once go one by one.
const PHONE_GAP = 2200;

// Whether downloads go to the phone's app: on Firefox for Android, switched on.
async function phoneApp() {
  if (!(await ANDROID)) return false;
  const { phoneApp: on } = await ext.storage.local.get({ phoneApp: false });
  return Boolean(on);
}

// The link that opens Dannex for Android's sheet for `url`, named `title` (or nothing).
function phoneLink(url, title) {
  const query = `url=${encodeURIComponent(url)}${title ? `&title=${encodeURIComponent(String(title).slice(0, 300))}` : ""}`;
  return `intent://add?${query}#Intent;scheme=dannex;package=${PHONE_PACKAGE};S.browser_fallback_url=${encodeURIComponent(ANDROID_PAGE)};end`;
}

// Whether `message` (as `native` is given it) can go to the phone's app: one file's or magnet's
// address, from a normal tab, without a form's body.
function phoneTakes(message) {
  if (typeof message.url !== "string" || !/^(https?:\/\/|magnet:\?)/i.test(message.url)) return false;
  if (message.private || message.post || message.video || message.videoPick || message.panel) return false;
  return true;
}

let phoneNext = 0;
// Hand `message` to the phone's app: {ok} once Firefox was asked to open it.
async function phoneSend(message) {
  if (!phoneTakes(message)) return { ok: false, why: "android" };
  const wait = phoneNext - Date.now();
  phoneNext = Math.max(Date.now(), phoneNext) + PHONE_GAP;
  if (wait > 0) await new Promise((r) => setTimeout(r, wait));
  let tab;
  try {
    tab = await ext.tabs.create({ url: phoneLink(message.url, message.title || message.filename || ""), active: true });
  } catch {
    return { ok: false, why: "android" };
  }
  // The tab it was opened in stays empty once the app took it: closed.
  setTimeout(() => closeEmptyPhoneTab(tab && tab.id), 5000);
  return { ok: true };
}

async function closeEmptyPhoneTab(id) {
  if (!(id >= 0)) return;
  try {
    const tab = await ext.tabs.get(id);
    const at = tab.url || "";
    if (!at || at === "about:blank" || at.startsWith("intent:") || at.startsWith("dannex:")) await ext.tabs.remove(id);
  } catch {
    // Closed already.
  }
}

// The status and options pages' switch.
async function setPhoneApp(on) {
  await ext.storage.local.set({ phoneApp: Boolean(on) });
  await refreshRules();
  await showStatus();
  return { ok: true };
}
