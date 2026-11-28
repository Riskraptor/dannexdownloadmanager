// The proxy case's parts (#42): a forward proxy on 127.0.0.1, files through it, stand-in VPN and
// folder extensions, and Chromium's half of the case.
import fs from "node:fs";
import http from "node:http";
import net from "node:net";
import path from "node:path";
import { work, PORT, PROXY_PORT, PROXY_HOST, proxyLog, PAC, sleep, until } from "./base.mjs";
import { arrived, clickLink, keptNothing } from "./app.mjs";

// A forward proxy on 127.0.0.1 (#42): plain requests in absolute form and CONNECT tunnels, the
// name lab.mdm.test sent to the lab server, every request logged ({method, target}).
export function startProxy() {
  const to = (host, port) => (host === PROXY_HOST ? ["127.0.0.1", PORT] : [host, Number(port) || 80]);
  const server = http.createServer((req, res) => {
    // Its PAC script, as a VPN extension may set one by its address (Chromium's pac_script.url).
    if (req.url === "/mdm.pac") {
      res.writeHead(200, { "content-type": "application/x-ns-proxy-autoconfig" }).end(PAC);
      return;
    }
    proxyLog.push({ method: req.method, target: req.url });
    let u;
    try {
      u = new URL(req.url);
    } catch {
      res.writeHead(400).end();
      return;
    }
    const [host, port] = to(u.hostname, u.port);
    const up = http.request({ host, port, method: req.method, path: u.pathname + u.search, headers: req.headers }, (r) => {
      res.writeHead(r.statusCode || 502, r.headers);
      r.pipe(res);
    });
    up.on("error", () => (res.headersSent ? res.destroy() : res.writeHead(502).end()));
    req.pipe(up);
  });
  server.on("connect", (req, client, head) => {
    proxyLog.push({ method: "CONNECT", target: req.url });
    const [h, p] = req.url.split(":");
    const [host, port] = to(h, p);
    const up = net.connect(port, host, () => {
      client.write("HTTP/1.1 200 Connection Established\r\n\r\n");
      up.write(head);
      up.pipe(client);
      client.pipe(up);
    });
    up.on("error", () => client.destroy());
    client.on("error", () => up.destroy());
  });
  server.listen(PROXY_PORT, "127.0.0.1");
  return server;
}

// One file through the lab's host (lab.mdm.test, known to the test proxy only): how many of its
// requests went through the proxy (the browser's own first; DDM's when it got the proxy).
async function throughProxy(t, label, wantMdm) {
  proxyLog.length = 0;
  const file = `e2e-proxy-${t.name}-${label}.xz`;
  await clickLink(t, `http://${PROXY_HOST}:${PORT}/gen/1M/${file}`);
  if (wantMdm) await arrived(file, 1 << 20, "");
  else await sleep(8000);
  await keptNothing(t.dl);
  return proxyLog.filter((e) => e.target.includes(file)).length;
}

// With the switch on and a proxy set: an ordinary .zip link on the lab's own address (127.0.0.1,
// which the browser itself never sends to a proxy) still reaches DDM. How many of its requests
// went through the proxy.
export async function plainWhileProxied(t) {
  proxyLog.length = 0;
  const file = `e2e-proxyon-${t.name}.zip`;
  await clickLink(t, `/gen/1M/${file}`);
  await arrived(file, 1 << 20);
  await keptNothing(t.dl);
  return proxyLog.filter((e) => e.target.includes(file)).length;
}

// A stand-in VPN extension: it has the "proxy" permission and sets the browser's proxy
// (chrome.proxy.settings.set, from its page), as real VPN and proxy extensions do.
function vpnExtension() {
  const dir = path.join(work, "vpn-extension");
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(
    path.join(dir, "manifest.json"),
    JSON.stringify({ manifest_version: 3, name: "DDM e2e stand-in VPN", version: "1.0", permissions: ["proxy"] }),
  );
  // Its page, driven over DevTools by e2e.mjs.
  fs.writeFileSync(path.join(dir, "page.html"), "<!doctype html><title>stand-in VPN</title>");
  return dir;
}

// #578's stand-in for an extension that saves files in folders of its own (Save In): it starts
// a download with `downloads.download` and a `filename` in a folder. Its page, driven over DevTools.
export function folderExtension() {
  const dir = path.join(work, "folder-extension");
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(
    path.join(dir, "manifest.json"),
    JSON.stringify({ manifest_version: 3, name: "DDM e2e stand-in Save In", version: "1.0", permissions: ["downloads"], host_permissions: ["<all_urls>"] }),
  );
  fs.writeFileSync(path.join(dir, "page.html"), "<!doctype html><title>stand-in Save In</title>");
  return dir;
}

// Firefox's stand-in VPN add-on: it sends the lab's host (lab.mdm.test) through the test proxy
// per request (proxy.onRequest), leaving the browser's proxy settings alone.
export function firefoxVpnExtension() {
  const dir = path.join(work, "vpn-addon");
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(
    path.join(dir, "manifest.json"),
    JSON.stringify({
      manifest_version: 2,
      name: "DDM e2e stand-in VPN",
      version: "1.0",
      permissions: ["proxy", "<all_urls>"],
      background: { scripts: ["background.js"] },
      browser_specific_settings: { gecko: { id: "vpn-e2e@dannexdownloadmanager.com" } },
    }),
  );
  fs.writeFileSync(
    path.join(dir, "background.js"),
    `browser.proxy.onRequest.addListener((d) => (new URL(d.url).hostname === ${JSON.stringify(PROXY_HOST)} ? { type: "http", host: "127.0.0.1", port: ${PROXY_PORT} } : { type: "direct" }), { urls: ["<all_urls>"] });`,
  );
  return dir;
}

// #42 in Chrome and the other Chromium browsers: "proxy" is required there (Chrome can't make it
// optional), and the options page's switch is the extension's own setting, off as installed. A stand-in
// VPN extension sets the browser's proxy: a fixed server, then a PAC script (inline, then by its
// address). Off, DDM gets nothing of it (only the browser's request goes through the proxy); on,
// DDM downloads through the same proxy. Also: what Chrome warns about on install and update is
// the same with and without "proxy" (Chrome counts it as access to every site, which the
// extension already has), so the update doesn't switch the extension off to ask.
export async function proxyInChromium(t) {
  const s = t.session;
  const done = [];
  const ext = JSON.parse(
    await s.inExtension(`(async () => {
      const m = chrome.runtime.getManifest();
      // As a manifest on its own: its name in plain text, no locale folder to read.
      const plain = (perms, hosts = m.host_permissions) => JSON.stringify({ manifest_version: 3, name: "DDM", version: m.version, permissions: perms, host_permissions: hosts });
      const warn = (...a) => new Promise((r) => chrome.management.getPermissionWarningsByManifest(plain(...a), r));
      const without = m.permissions.filter((p) => p !== "proxy");
      return JSON.stringify({ api: typeof chrome.proxy, perms: m.permissions, optional: m.optional_permissions || [], with: await warn(m.permissions), without: await warn(without), alone: await warn(["proxy"], []) });
    })()`),
  );
  if (ext.api !== "object" || !ext.perms.includes("proxy") || ext.optional.includes("proxy")) throw new Error(`Chrome's proxy permission: ${JSON.stringify(ext)}`);
  if (JSON.stringify(ext.with) !== JSON.stringify(ext.without)) throw new Error(`"proxy" adds a warning: ${JSON.stringify(ext.with)} vs ${JSON.stringify(ext.without)}`);
  // The same check is no proof if Chrome said nothing for "proxy" at all: on its own, it warns.
  if (!ext.alone.length || !ext.with.includes(ext.alone[0])) throw new Error(`"proxy" alone: ${JSON.stringify(ext.alone)}`);
  done.push(`"proxy" required; Chrome's warnings with it ${JSON.stringify(ext.with)}, the same as without it ("proxy" alone: ${JSON.stringify(ext.alone)})`);

  const vpnPage = await s.loadExtension(vpnExtension(), "page.html");
  const vpn = vpnPage.evaluate;
  const setProxy = async (value) => {
    await vpn(`chrome.proxy.settings.set({ value: ${JSON.stringify(value)}, scope: "regular" }).then(() => "set")`);
    await sleep(500);
    // What our extension then reads: the other extension's.
    const seen = JSON.parse(await s.inExtension(`chrome.proxy.settings.get({}).then((d) => JSON.stringify(d))`));
    if (seen.levelOfControl !== "controlled_by_other_extensions" || seen.value.mode !== value.mode) throw new Error(`the browser's proxy as read: ${JSON.stringify(seen)}`);
    return seen;
  };
  const fixed = { mode: "fixed_servers", rules: { singleProxy: { scheme: "http", host: "127.0.0.1", port: PROXY_PORT } } };
  // The switch is on the options page (and in the toolbar button's panel).
  const popup = await s.tab(`${s.base}options.html`);
  try {
    await setProxy(fixed);
    await until("the popup", 10000, () =>
      popup.evaluate(`location.href.startsWith(${JSON.stringify(s.base)}) && document.readyState === "complete" && Boolean(document.getElementById("proxy-row"))`).catch(() => false),
    );
    await sleep(300);
    // As installed: the switch shown, off; nothing handed over.
    const shown = await popup.evaluate("[!document.getElementById('proxy-row').hidden, document.getElementById('proxy').checked, document.getElementById('proxy-row').title]");
    if (!shown[0] || shown[1]) throw new Error(`the switch as installed: ${JSON.stringify(shown)} (want shown, off)`);
    const off = await throughProxy(t, "off", false);
    if (off !== 1) throw new Error(`as installed: ${off} requests through the proxy (want the browser's only)`);
    done.push(`as installed: the switch shown, off; a VPN extension's proxy (controlled_by_other_extensions): the browser's request only`);

    // On, as a user clicks it: the setting stored, no permission asked.
    await popup.evaluate("document.getElementById('proxy').click()");
    await until("the switch on", 5000, async () => (await popup.evaluate("chrome.storage.local.get('proxyOn').then((v) => v.proxyOn === true)")));
    const on = await throughProxy(t, "on", true);
    if (on < 2) throw new Error(`on: only ${on} request(s) through the proxy`);
    done.push(`on, a fixed server: ${on} requests through it (the browser's, then DDM's)`);
    const local = await plainWhileProxied(t);
    if (local) throw new Error(`on: ${local} request(s) for 127.0.0.1 through the proxy (Chromium sends none there)`);
    done.push("on: an ordinary link on 127.0.0.1 taken, straight (the proxy bypassed, as the browser does)");

    await setProxy({ mode: "pac_script", pacScript: { data: PAC } });
    const pacData = await throughProxy(t, "pac-data", true);
    if (pacData < 2) throw new Error(`a PAC script (inline): only ${pacData} request(s) through the proxy`);
    done.push(`an inline PAC script: ${pacData} requests through its proxy`);

    await setProxy({ mode: "pac_script", pacScript: { url: `http://127.0.0.1:${PROXY_PORT}/mdm.pac` } });
    const pacUrl = await throughProxy(t, "pac-url", true);
    if (pacUrl < 2) throw new Error(`a PAC script (by its address): only ${pacUrl} request(s) through the proxy`);
    done.push(`a PAC script by its address: ${pacUrl} requests through its proxy`);

    // Off again: nothing more of it goes.
    await setProxy(fixed);
    await popup.evaluate("document.getElementById('proxy').click()");
    await until("the switch off", 5000, async () => (await popup.evaluate("chrome.storage.local.get('proxyOn').then((v) => v.proxyOn === false)")));
    const after = await throughProxy(t, "off-again", false);
    if (after !== 1) throw new Error(`switched off: ${after} requests through the proxy`);
    done.push("switched off: the browser's request only");
  } finally {
    await popup.close();
    await vpn(`chrome.proxy.settings.clear({ scope: "regular" }).then(() => "cleared")`).catch(() => {});
    await vpnPage.close();
  }
  // An ordinary download goes as before, with no proxy set. The console is replayed from the
  // worker's start: a download another extension started (`folders`, #578) is answered with the
  // name the browser refuses, which it logs as "Invalid filename"; a page's download adds none.
  const invalid = (list) => list.filter((e) => /Invalid filename/.test(e)).length;
  const before = invalid(await s.workerErrors());
  const file = `e2e-noproxy-${t.name}.zip`;
  await clickLink(t, `/gen/1M/${file}`);
  await arrived(file, 1 << 20);
  await keptNothing(t.dl);
  const all = await s.workerErrors();
  const errors = all.filter((e) => !/Invalid filename/.test(e));
  if (invalid(all) > before) errors.push("log: Unchecked runtime.lastError: Invalid filename (for a page's download)");
  if (errors.length) throw new Error(`the service worker's console: ${errors.join(" | ")}`);
  done.push("no proxy: a download as before; no error in the service worker's console");
  return done.join("; ");
}
