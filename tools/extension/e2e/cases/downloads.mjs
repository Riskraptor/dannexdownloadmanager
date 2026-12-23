// The cases (run.mjs runs them in order): links, forms, cookies, names, redirects, Alt and the keys,
// the menus, the proxy, another extension's folders, what the browser would show.
import fs from "node:fs";
import path from "node:path";
import { PORT, LAB, PROXY_PORT, PROXY_HOST, proxyLog, sleep, until, Skip, idmRunning } from "../base.mjs";
import { downloads, mdmList, arrived, requests, brief, clickLink, mdmRequests, sizeOf, keptNothing, ipc } from "../app.mjs";
import { rect } from "../button.mjs";
import { optionsReach, panelSettings, MENU_HAS } from "../options.mjs";
import { plainWhileProxied, folderExtension, firefoxVpnExtension, proxyInChromium } from "../proxy.mjs";

// The `form` case's steps (DDM numbers a name already in its list, instead of asking).
async function formCase(t) {
  const name = `e2e-form-${t.name}.zip`;
  await t.session.navigate(`${LAB}/formpage?size=1M&name=${encodeURIComponent(name)}`);
  await t.session.evaluate("document.getElementById('submit-form').click()");
  await arrived(name, 1 << 20);
  const posts = await mdmRequests(`/form/1M/${name}`);
  for (const e of posts) {
    if (e.method !== "POST") throw new Error(`DDM didn't post the form again: ${brief(e)}`);
    if (!/(^|&)token=abc(&|$)/.test(e.req_body_head || "")) throw new Error(`DDM's post without token=abc: ${e.req_body_head}`);
    if (e.status >= 400) throw new Error(`DDM's post refused: ${brief(e)}`);
  }
  await keptNothing(t.dl);
  // Posted, answered "303 See Other" with the file's address.
  const other = `see-other-${name}`;
  await t.session.navigate(`${LAB}/formpage?size=1M&name=${encodeURIComponent(name)}`);
  await t.session.evaluate("document.getElementById('submit-see-other').click()");
  await arrived(other, 1 << 20);
  const seen = [...(await requests(`/form/1M/${other}`)), ...(await requests(`/gen/1M/${other}`))].sort((a, b) => a.req - b.req);
  await keptNothing(t.dl);
  // The address the form's answer led to, then clicked as a plain link: asked for as a link is,
  // the form not sent again. (Counted in DDM's list: the browser may answer its own from its cache.)
  const at = `/gen/1M/${other}`;
  const forms = (await requests(`/form/1M/${other}`)).length;
  const asked = (await requests(at)).length;
  await clickLink(t, `${at}?seed=7`);
  await arrived(other.replace(/\.zip$/, " (1).zip"), 1 << 20);
  const plain = (await requests(at)).slice(asked);
  if (!plain.length || plain.some((e) => e.method !== "GET")) throw new Error(`the plain link asked for with: ${plain.map(brief).join("; ") || "nothing"}`);
  const again = (await requests(`/form/1M/${other}`)).slice(forms);
  if (again.length) throw new Error(`a plain link sent the form again: ${again.map(brief).join("; ")}`);
  await keptNothing(t.dl);
  return `posted again with token=abc (${posts.length} request(s)); a plain link to where it led sent no form (${plain.map(brief).join(", ")}); 303: ${seen.map((e) => `${e.method} ${e.path.split("/")[1]} ${e.status}`).join(", ")}`;
}

export const DOWNLOAD_CASES = {
  // #578: a download another extension starts in a folder of its own, of a type DDM doesn't
  // take, lands in that folder. Chromium only (Firefox has no onDeterminingFilename): DDM's
  // listener answers for every download, and an answer that names nothing must not empty the
  // other extension's name.
  async folders(t) {
    if (t.kind !== "chromium") throw new Skip("Chromium's onDeterminingFilename only");
    const page = await t.session.loadExtension(folderExtension(), "page.html", "downloads");
    try {
      const file = `e2e-folders-${t.name}.png`;
      const sub = path.join("Pic", "OthersW");
      const id = await page.evaluate(`chrome.downloads.download({ url: ${JSON.stringify(`${LAB}/gen/64K/${file}`)}, filename: ${JSON.stringify(`Pic/OthersW/${file}`)} })`);
      const want = path.join(t.dl, sub, file);
      const where = () => {
        const found = [];
        const walk = (d) => fs.readdirSync(d, { withFileTypes: true }).forEach((e) => (e.isDirectory() ? walk(path.join(d, e.name)) : found.push(path.relative(t.dl, path.join(d, e.name)))));
        walk(t.dl);
        return found;
      };
      try {
        await until(`${file} in the stand-in's folder`, 20000, () => fs.existsSync(want) && fs.statSync(want).size === 64 << 10);
      } catch {
        throw new Error(`the browser saved it as ${JSON.stringify(where())} (want ${path.join(sub, file)})`);
      }
      const mdm = (await mdmList().catch(() => [])).filter((d) => d.file === file);
      if (mdm.length) throw new Error(`DDM took it too: ${JSON.stringify(mdm)}`);
      const got = (await requests(`/gen/64K/${file}`)).map(brief);
      for (const f of fs.readdirSync(t.dl)) fs.rmSync(path.join(t.dl, f), { force: true, recursive: true });
      return `download ${id} saved in ${path.join(sub, file)}, DDM left it (the lab's log: ${got.join("; ")})`;
    } finally {
      await page.close();
    }
  },
  // #42: the browser behind a proxy (a VPN or proxy extension's). The file's host (lab.mdm.test) is
  // known to that proxy only, so DDM can download it only through the same proxy, which the
  // extension hands over with the download, once the user switched that on: the options page's switch
  // asks for the optional "proxy" permission (Firefox). Chrome can't make it optional, so its
  // extension has it from the install and the switch is its own setting (proxyInChromium).
  async proxy(t) {
    if (!t.session.inBrowser) return proxyInChromium(t);
    const s = t.session;
    const pref = (k, v) => s.inBrowser(`(Services.prefs.${typeof v === "number" ? "setIntPref" : typeof v === "boolean" ? "setBoolPref" : "setStringPref"}(${JSON.stringify(k)}, ${JSON.stringify(v)}), "set")`);
    // The browser's proxy, as a VPN extension sets it (Firefox's own setting: 127.0.0.1 itself
    // stays direct).
    await pref("network.proxy.http", "127.0.0.1");
    await pref("network.proxy.http_port", PROXY_PORT);
    await pref("network.proxy.type", 1);
    // The switch is on the options page (and the toolbar button's click).
    const popupUrl = `${s.base}options.html`;
    const granted = async (popup) => popup.evaluate("browser.permissions.contains({ permissions: ['proxy'] })");
    // One file through the lab's host: how many of its requests went through the proxy (the
    // browser's own first; DDM's when it got the proxy) after `wait` ms.
    const fetchFile = async (label, wantMdm) => {
      proxyLog.length = 0;
      const file = `e2e-proxy-${t.name}-${label}.xz`;
      await clickLink(t, `http://${PROXY_HOST}:${PORT}/gen/1M/${file}`);
      if (wantMdm) await arrived(file, 1 << 20, "");
      else await sleep(8000);
      await keptNothing(t.dl);
      return proxyLog.filter((e) => e.target.includes(file)).length;
    };
    const done = [];
    let perRequest = "";
    try {
      const popup = await s.tab(popupUrl);
      try {
        await until("the popup", 10000, () => popup.evaluate(`document.readyState === "complete" && Boolean(document.getElementById("proxy-row"))`).catch(() => false));
        // The switch is under More, closed as the page opens.
        await popup.evaluate(`(document.getElementById("more").open = true, true)`);
        await sleep(300);
        // As installed: the switch shown, off; nothing handed over.
        const shown = await popup.evaluate("[!document.getElementById('proxy-row').hidden, document.getElementById('proxy').checked]");
        if (!shown[0] || shown[1]) throw new Error(`the switch as installed: ${JSON.stringify(shown)} (want shown, off)`);
        if (await granted(popup)) throw new Error("the permission is granted as installed");
        const off = await fetchFile("off", false);
        if (off !== 1) throw new Error(`as installed: ${off} requests through the proxy (want the browser's only)`);
        done.push("as installed: off, the browser's request only");

        // Refused: the browser asks (its prompt), the user says no.
        await pref("extensions.webextOptionalPermissionPrompts", true);
        await popup.click("#proxy");
        const ids = await until("the browser's permission prompt", 10000, () =>
          s.inBrowser(`PopupNotifications._currentNotifications.map((n) => n.id)`).then((l) => l.length && l),
        );
        const refused = await s.inBrowser(`(() => {
          const n = PopupNotifications._currentNotifications.find((x) => /permissions/.test(x.id));
          if (!n) return "no prompt";
          n.secondaryActions[0].callback();
          PopupNotifications.remove(n);
          return "refused";
        })()`);
        if (refused !== "refused") throw new Error(`the prompt (${JSON.stringify(ids)}): ${refused}`);
        await until("the switch back off", 5000, async () => !(await popup.evaluate("document.getElementById('proxy').checked")));
        if (await granted(popup)) throw new Error("refused, yet granted");
        const no = await fetchFile("refused", false);
        if (no !== 1) throw new Error(`refused: ${no} requests through the proxy`);
        done.push(`refused at the prompt (${ids.join(", ")}): off, the browser's request only`);

        // Granted: the switch on, DDM downloads through the same proxy.
        await pref("extensions.webextOptionalPermissionPrompts", false);
        await popup.click("#proxy");
        await until("the permission granted", 10000, () => granted(popup));
        await until("the switch on", 5000, () => popup.evaluate("document.getElementById('proxy').checked"));
        const on = await fetchFile("on", true);
        if (on < 2) throw new Error(`granted: only ${on} request(s) through the proxy`);
        done.push(`granted: ${on} requests through the browser's proxy (the browser's, then DDM's)`);
        // An ordinary link on 127.0.0.1 is still taken (Firefox itself never proxies it; DDM
        // may, the test proxy passes it on: said, not failed).
        const local = await plainWhileProxied(t);
        done.push(`granted: an ordinary link on 127.0.0.1 taken (${local} of its requests through the proxy)`);

        // Granted, the proxy set per request by a VPN extension (proxy.onRequest, as Firefox's
        // proxy and VPN add-ons do) rather than in the browser's settings: DDM gets that one too.
        await pref("network.proxy.type", 0);
        // A failure here is said at the end, after the other steps.
        const vpn = await s.install(firefoxVpnExtension());
        try {
          await sleep(1000);
          const per = await fetchFile("onrequest", true);
          if (per < 2) throw new Error(`only ${per} request(s) through it`);
          done.push(`granted, a VPN add-on's per-request proxy (proxy.onRequest): ${per} requests through it`);
        } catch (e) {
          perRequest = `a VPN add-on's per-request proxy (proxy.onRequest): ${e.message}`;
          for (const f of fs.readdirSync(t.dl)) fs.rmSync(path.join(t.dl, f), { force: true, recursive: true });
        } finally {
          await s.uninstall(vpn).catch(() => {});
          await pref("network.proxy.type", 1);
        }

        // Revoked: the switch off again.
        await popup.click("#proxy");
        await until("the permission removed", 10000, async () => !(await granted(popup)));
        const after = await fetchFile("revoked", false);
        if (after !== 1) throw new Error(`revoked: ${after} requests through the proxy`);
        done.push("switched off: removed, the browser's request only");
      } finally {
        await popup.close();
      }
      // Nothing in the browser's console from the extension.
      const errors = await s.inBrowser(`Services.console.getMessageArray()
        .filter((m) => m instanceof Ci.nsIScriptError && !(m.flags & Ci.nsIScriptError.warningFlag) && String(m.sourceName).startsWith(${JSON.stringify(s.base)}))
        .map((m) => m.errorMessage)`);
      if (errors.length) throw new Error(`the extension's console: ${errors.join(" | ")}`);
      done.push("no error in the console");
      if (perRequest) throw new Error(`${perRequest} (the rest ok: ${done.join("; ")})`);
      return done.join("; ");
    } finally {
      await pref("network.proxy.type", 0).catch(() => {});
      await pref("extensions.webextOptionalPermissionPrompts", true).catch(() => {});
    }
  },

  // A .zip link, throttled (the browser's download is held while DDM is asked: Firefox pauses it)
  // and at full speed.
  async link(t) {
    const done = [];
    for (const [file, query] of [[`e2e-${t.name}-slow.zip`, "?rate=256K"], [`e2e-${t.name}.zip`, ""]]) {
      const url = `/gen/2M/${file}${query}`;
      const size = await sizeOf(LAB + url);
      await clickLink(t, url);
      await arrived(file, size);
      await keptNothing(t.dl);
      done.push(query ? "throttled" : "full speed");
    }
    return done.join(", ");
  },

  // #208: Firefox set to ask what to do with each new type (Waterfox's default): the download is
  // caught from the answer before the browser's "What should … do with this file?" dialog, which
  // never opens, and the browser doesn't download the file behind it. Firefox's family only.
  async ask(t) {
    if (!t.session.inBrowser) throw new Skip("Firefox's family only");
    const s = t.session;
    const always = JSON.stringify("browser.download.always_ask_before_handling_new_types");
    // As the run set it (E2E_FIREFOX_ASK), put back after.
    const was = await s.inBrowser(`Services.prefs.getBoolPref(${always}, false)`);
    await s.inBrowser(`(Services.prefs.setBoolPref(${always}, true), "set")`);
    try {
      const file = `e2e-ask-${t.name}.zip`;
      const url = `/gen/2M/${file}?rate=512K`;
      const size = await sizeOf(LAB + url);
      await clickLink(t, url);
      await arrived(file, size);
      const dialog = await s.inBrowser(
        `[...Services.wm.getEnumerator(null)].some((w) => Boolean(w.document.getElementById("unknownContentTypeWindow")))`,
      );
      if (dialog) throw new Error("the browser's dialog opened");
      await keptNothing(t.dl);
      // The browser's own request (the first) was stopped before it had the file.
      const [own] = (await requests(`/gen/2M/${file}`)).filter((e) => e.method === "GET");
      if (!own || own.bytes_sent >= size) throw new Error(`the browser downloaded the file itself: ${own ? brief(own) : "no request"}`);
      return `no dialog, DDM has it, the browser's request stopped after ${own.bytes_sent} bytes`;
    } finally {
      await s.inBrowser(`(Services.prefs.setBoolPref(${always}, ${was === true}), "set")`).catch(() => {});
    }
  },

  // Cookies and referrer: a file behind a session cookie and hotlink protection.
  async cookie(t) {
    await t.session.navigate(`${LAB}/cookie?set=sid=1`);
    const file = `e2e-c-${t.name}.zip`;
    const prefix = `${LAB}/page`;
    const link = `/gen/1M/${file}?require_cookie=sid%3D1&require_referer=${encodeURIComponent(prefix)}`;
    await clickLink(t, link);
    await arrived(file, 1 << 20);
    const mdm = await mdmRequests(`/gen/1M/${file}`);
    for (const e of mdm) {
      if (!/(^|;\s*)sid=1(;|$)/.test(e.cookie || "")) throw new Error(`DDM's request without the cookie: ${brief(e)} cookie=${e.cookie}`);
      if (!(e.referer || "").startsWith(prefix)) throw new Error(`DDM's request without the referrer: ${brief(e)} referer=${e.referer}`);
      if (e.user_agent !== t.ua) throw new Error(`DDM's User-Agent ${e.user_agent} is not the browser's ${t.ua}`);
      if (e.status >= 400) throw new Error(`DDM's request refused: ${brief(e)}`);
    }
    await keptNothing(t.dl);
    return `${mdm.length} request(s) with sid=1, the page as referrer, the browser's User-Agent`;
  },

  // Names from Content-Disposition: filename= and filename*= (UTF-8).
  async names(t) {
    const plain = `e2e-report-${t.name}.zip`;
    const star = `报告-e2e-${t.name}.zip`;
    await clickLink(t, `/gen/1M/download.php?cd=${encodeURIComponent(plain)}`);
    await arrived(plain, 1 << 20);
    await keptNothing(t.dl);
    await clickLink(t, `/gen/1M/get?cdstar=${encodeURIComponent(star)}`);
    await arrived(star, 1 << 20);
    await keptNothing(t.dl);
    // #447: raw UTF-8 in filename=, no filename* (Firefox gives extensions its bytes).
    const raw = `تقرير-e2e-${t.name}.zip`;
    await clickLink(t, `/gen/1M/raw.php?cd=${encodeURIComponent(raw)}`);
    await arrived(raw, 1 << 20);
    await keptNothing(t.dl);
    const wrong = fs.readdirSync(path.join(downloads, "Compressed")).filter((f) => /^(download\.php|get|fallback-name\.zip)/.test(f));
    if (wrong.length) throw new Error(`saved under the address's or the fallback name too: ${wrong.join(", ")}`);
    return `${plain}, ${star}, ${raw}`;
  },

  // A redirect: DDM keeps the address clicked (it asks it again to renew the link).
  async redirect(t) {
    const file = `e2e-r-${t.name}.zip`;
    const link = `/redirect?to=${encodeURIComponent(`/gen/2M/${file}`)}`;
    await clickLink(t, link);
    const item = await arrived(file, 2 << 20);
    if (item.url !== LAB + link) throw new Error(`DDM's address is ${item.url}, not the one clicked (${LAB + link})`);
    await mdmRequests(`/gen/2M/${file}`);
    await keptNothing(t.dl);
    return "the address clicked kept, the file from its target";
  },

  // Refresh download address: a link that expires after 1 MB of its 4 MB (403 from then on) fails
  // DDM's download; Refresh download address (the automation API's action, as the right-click
  // menu's) finds nothing on the page it came from and waits; on the host's download page, whose
  // script makes a fresh link, the user clicks it: the extension hands it over, and DDM takes it
  // for the waiting download (its name, its size), no second download, and goes on from where it
  // was with the browser's cookie and the page as referrer. The browser keeps nothing.
  async refresh(t) {
    await t.session.navigate(`${LAB}/cookie?set=sid=1`);
    const file = `e2e-refresh-${t.name}.zip`;
    const path_ = `/gen/4M/${file}`;
    const guarded = `${path_}?require_cookie=sid%3D1`;
    await clickLink(t, `${guarded}&budget=1M&link=old&rate=1M`);
    const failed = await until(`${file} failing on its expired link`, 45000, async () => {
      const item = (await mdmList().catch(() => [])).find((d) => d.file === file);
      return item && item.status === "Error" && item;
    });
    await keptNothing(t.dl);
    const asked = JSON.parse(await ipc({ action: "refresh", ids: [failed.id] }));
    if (!(asked.done || []).includes(failed.id)) throw new Error(`refresh: ${JSON.stringify(asked)}`);
    // Nothing to find by itself on the page the link was clicked on (its only link is the old one).
    await sleep(3000);
    const page = `${LAB}/fresh?file=${encodeURIComponent(guarded)}&budget=16M&script=1`;
    await t.session.navigate(page);
    await t.session.evaluate("document.getElementById('download').click()");
    // It shows Error until the new address is taken: the same row, complete, the file whole.
    const item = await until(`${file} going on from its new address`, 45000, async () => {
      const row = (await mdmList().catch(() => [])).find((d) => d.id === failed.id);
      return row && row.status === "Complete" && fs.existsSync(row.path) && fs.statSync(row.path).size === 4 << 20 && row;
    });
    const mine = (await mdmList()).filter((d) => d.file === file || d.file.startsWith(`e2e-refresh-${t.name} (`));
    if (mine.length !== 1) throw new Error(`DDM has ${mine.length} downloads of it: ${JSON.stringify(mine)}`);
    if (item.id !== failed.id || !item.url.includes("budget=16M")) throw new Error(`not the waiting download's new address: ${JSON.stringify(item)}`);
    const fresh = (await requests(path_)).filter((e) => (e.query || "").includes("budget=16M"));
    // The browser's own request first (cancelled once the extension took it), then DDM's.
    const ddm = fresh.slice(1).filter((e) => e.range !== "bytes=0-0");
    if (!ddm.length) throw new Error(`no request of DDM's for the new link: ${fresh.map(brief).join("; ")}`);
    for (const e of ddm) {
      if (!/(^|;\s*)sid=1(;|$)/.test(e.cookie || "")) throw new Error(`without the cookie: ${brief(e)}`);
      if (!(e.referer || "").startsWith(`${LAB}/fresh?`)) throw new Error(`the referrer ${e.referer}, not the download page`);
    }
    const rest = ddm.reduce((n, e) => n + e.bytes_sent, 0);
    if (rest > (3 << 20) + (256 << 10)) throw new Error(`the new link served ${rest} bytes: downloaded again, not resumed`);
    await keptNothing(t.dl);
    return `waited, took the clicked link (${ddm.length} request(s), ${rest} bytes: resumed), one download`;
  },

  // A page that goes to the file by script (#374): DDM gets the file's address, not the page's.
  async leadon(t) {
    const file = `e2e-leadon-${t.name}.zip`;
    const page = `/leadon?to=${encodeURIComponent(`/gen/2M/${file}`)}`;
    await t.session.navigate(`${LAB}${page}`);
    const item = await arrived(file, 2 << 20);
    if (item.url !== `${LAB}/gen/2M/${file}`) throw new Error(`DDM's address is ${item.url}, not the file's`);
    const asked = await requests(page.split("?")[0]);
    if (asked.length !== 1) throw new Error(`the page was asked ${asked.length} times (only the browser's expected)`);
    await keptNothing(t.dl);
    return "the file's address, the page asked by the browser only";
  },

  // A form's download: DDM posts it again with the form's body; one answered 303 too.
  async form(t) {
    const were = await panelSettings({ duplicate_action: 1 });
    try {
      return await formCase(t);
    } finally {
      await panelSettings(were);
    }
  },

  // Options → File types → Leave downloads from these sites to the browser: a site listed there
  // keeps its downloads in the browser also when its files come from another server (the page at
  // localhost, the file at 127.0.0.1); the same file from another site's page goes to DDM.
  async excluded(t) {
    const s = t.session;
    const click = async (host, file) => {
      await s.navigate(`http://${host}:${PORT}/page?link=${encodeURIComponent(`${LAB}/gen/1M/${file}`)}`);
      await s.evaluate("document.getElementById('link').click()");
    };
    const [left, taken] = [`e2e-left-${t.name}.zip`, `e2e-not-left-${t.name}.zip`];
    const were = await panelSettings({ excluded_sites: "localhost" });
    try {
      await optionsReach(t, null, (st) => st.rules.excludedSites === "localhost");
      await click("localhost", left);
      await until(`${left} in the browser's folder`, 20000, () => fs.existsSync(path.join(t.dl, left)) && fs.statSync(path.join(t.dl, left)).size === 1 << 20);
      await sleep(1500);
      const item = (await mdmList()).find((d) => d.file === left);
      if (item) throw new Error(`DDM got it too: ${item.status} ${item.path}`);
      fs.rmSync(path.join(t.dl, left));
      await click("127.0.0.1", taken);
      await arrived(taken, 1 << 20);
      await keptNothing(t.dl);
    } finally {
      await panelSettings(were);
      await optionsReach(t, null, (st) => st.rules.excludedSites === were.excluded_sites);
    }
    return "the listed site's file from another server left to the browser; another page's taken";
  },

  // Alt+click: the browser keeps the download, DDM gets nothing.
  async alt(t) {
    const file = `e2e-alt-${t.name}.zip`;
    const p = `/gen/1M/${file}`;
    await t.session.navigate(`${LAB}/page?link=${encodeURIComponent(p)}`);
    const a = await rect(t.session, "#link");
    await t.session.mouse((a.l + a.r) / 2, (a.t + a.b) / 2, "click", { alt: true });
    const kept = path.join(t.dl, file);
    try {
      await until(`${file} in the browser's folder`, 20000, () => {
        const names = fs.readdirSync(t.dl);
        return names.length === 1 && names[0] === file && fs.statSync(kept).size === 1 << 20;
      });
    } catch (e) {
      const item = (await mdmList()).find((d) => d.file === file);
      const tab = await t.session.evaluate("location.href").catch((x) => x.message);
      e.message += ` (DDM: ${item ? `${item.status} ${item.path}` : "nothing"}; the tab: ${tab}; requests: ${(await requests(p)).map(brief).join("; ") || "none"}; the browser's folder: ${fs.readdirSync(t.dl).join(", ") || "empty"})`;
      throw e;
    }
    await sleep(1500);
    const item = (await mdmList()).find((d) => d.file === file);
    if (item) throw new Error(`DDM got it too: ${item.status} ${item.path}`);
    const all = await requests(p);
    if (all.length !== 1) throw new Error(`${all.length} requests for it (only the browser's expected): ${all.map(brief).join("; ")}`);
    fs.rmSync(kept);
    return "the browser's own download, DDM untouched";
  },

  // Options → General → Keys...: Ctrl+Alt (as installed) has DDM take a link whatever its type (a
  // page, which Options' file types leave to the browser), and the browser opens nothing for the
  // click. Keys changed in Options reach the extension when it asks again, and the next click goes
  // by them: Shift leaves a .zip to the browser, Alt (no longer Options' key) lets DDM take one,
  // Ctrl+Alt (None now) forces nothing. Put back as installed after.
  async keys(t) {
    const s = t.session;
    const done = [];
    const page = (p) => `${LAB}/page?link=${encodeURIComponent(p)}`;
    const click = async (p, keys) => {
      await s.navigate(page(p));
      const a = await rect(s, "#link");
      await s.mouse((a.l + a.r) / 2, (a.t + a.b) / 2, "click", keys);
    };
    const pages = async () => (s.pages ? (await s.pages()).length : 0);
    await optionsReach(t, null, (st) => st.rules.keys && st.rules.keys.prevent === "alt" && st.rules.keys.force === "ctrl+alt");
    const html = `e2e-keys-${t.name}.html`;
    const open = await pages();
    await click(`/gen/64K/${html}`, { ctrl: true, alt: true });
    await arrived(html, 64 << 10, "");
    await sleep(800);
    if ((await pages()) !== open) throw new Error(`Ctrl+Alt: the browser opened a tab or window too: ${s.pages ? (await s.pages()).join(", ") : ""}`);
    const at = await s.evaluate("location.href");
    if (at !== page(`/gen/64K/${html}`)) throw new Error(`Ctrl+Alt: the tab went to ${at}`);
    await keptNothing(t.dl);
    done.push(`Ctrl+Alt (installed): ${html}, a type Options leave to the browser, to DDM; no tab opened`);
    try {
      await optionsReach(t, { key_prevent: "shift", key_force: "" }, (st) => st.rules.keys && st.rules.keys.prevent === "shift" && st.rules.keys.force === "");
      // Shift: the browser's own (Chromium opens a new window that downloads it).
      const shifted = `e2e-keys-shift-${t.name}.zip`;
      await click(`/gen/1M/${shifted}`, { shift: true });
      const kept = path.join(t.dl, shifted);
      await until(`${shifted} in the browser's folder`, 20000, () => fs.existsSync(kept) && fs.statSync(kept).size === 1 << 20);
      await sleep(1500);
      if ((await mdmList()).some((d) => d.file === shifted)) throw new Error("Shift: DDM got it too");
      fs.rmSync(kept);
      done.push("then Shift: the browser's own download, DDM untouched");
      // Alt, no longer Options' key: DDM takes the .zip (Chromium downloads an Alt-clicked link).
      const alt = `e2e-keys-alt-${t.name}.zip`;
      await click(`/gen/1M/${alt}`, { alt: true });
      await arrived(alt, 1 << 20);
      await keptNothing(t.dl);
      done.push("Alt: DDM's now");
      // Ctrl+Alt, None now: the click is the browser's own (Ctrl: a tab, which the lab's file
      // downloads in; its type isn't Options', so the browser keeps it), DDM gets nothing.
      const none = `e2e-keys-none-${t.name}.html`;
      await click(`/gen/64K/${none}`, { ctrl: true, alt: true });
      await sleep(3000);
      if ((await mdmList()).some((d) => d.file === none)) throw new Error("Ctrl+Alt with None: DDM got the page");
      const left = fs.readdirSync(t.dl);
      if (left.some((f) => f !== none)) throw new Error(`Ctrl+Alt with None: the browser's folder has ${left.join(", ")}`);
      for (const f of left) fs.rmSync(path.join(t.dl, f), { force: true });
      done.push(`Ctrl+Alt (None now): the browser's own click (${left.length ? "its tab downloaded the file" : "a tab"}), nothing to DDM`);
    } finally {
      await optionsReach(t, { key_prevent: "alt", key_force: "ctrl+alt" }, (st) => st.rules.keys && st.rules.keys.force === "ctrl+alt").catch(() => {});
    }
    return done.join("; ");
  },

  // Customize DDM menu items: the items unticked in Options leave the browser's right-click menu
  // once the extension asks again (it makes its menu anew), the others stay; ticked again, they
  // come back. The browser's own menu is asked (an item it doesn't have can't be updated).
  async menus(t) {
    const all = ["mdm-link", "mdm-selected", "mdm-all", "mdm-images", "mdm-media", "mdm-tabs"];
    // The toolbar button's own right-click menu, which Options don't change.
    const toolbar = ["mdm-toolbar-video", "mdm-toolbar-all", "mdm-toolbar-tabs", "mdm-toolbar-exclude", "mdm-toolbar-help"];
    const has = (popup) => Promise.all(all.map((id) => popup.evaluate(MENU_HAS(id)))).then((r) => all.filter((_, i) => r[i]));
    // The page's items, as the extension last made them (its toolbar button's follow "|").
    const page = (st) => String(st.menus || "").split(" | ")[0];
    const before = await optionsReach(t, null, (st) => page(st) === "link selected all images media tabs", async (popup) => {
      const items = await has(popup);
      const own = await Promise.all(toolbar.map((id) => popup.evaluate(MENU_HAS(id))));
      if (own.some((x) => !x)) throw new Error(`the toolbar button's menu lacks ${toolbar.filter((_, i) => !own[i]).join(", ")}`);
      return items;
    });
    if (before.length !== 6) throw new Error(`as installed, the browser's menu has ${before.join(", ")}`);
    try {
      const fewer = await optionsReach(t, { browser_menu_hidden: ["images", "media", "tabs"] }, (st) => page(st) === "link selected all", has);
      if (fewer.join(" ") !== "mdm-link mdm-selected mdm-all") throw new Error(`images, media and tabs unticked: the browser's menu has ${fewer.join(", ")}`);
    } finally {
      const back = await optionsReach(t, { browser_menu_hidden: [] }, (st) => page(st) === "link selected all images media tabs", has);
      if (back.length !== 6) throw new Error(`ticked again: the browser's menu has ${back.join(", ")}`);
    }
    return "6 items as installed, and the toolbar button's 5 (this page's video, its links, all tabs' links, don't take this site's downloads, help); images, media and tabs unticked: the browser's menu has link, selected, all; ticked again: all 6";
  },

  // Files the browser would show or play, made downloads, DDM's (Chromium 128+, Firefox): typed
  // into the address bar, the tab stays on its page. A PDF sent with "Content-Disposition:
  // inline; filename=..." (as many servers do), one sent without it, an MP3 sent inline.
  async opened(t) {
    if (t.kind === "chromium" && t.session.major < 128) throw new Skip(`${t.name} ${t.session.major}: needs 128 (header conditions)`);
    const failed = [];
    const done = [];
    const left = [];
    for (const [file, query, sub, size] of [
      [`e2e-doc-${t.name}.pdf`, "inline=1", "Documents", "1M"],
      [`e2e-bare-${t.name}.pdf`, "inline=bare", "Documents", "1M"],
      [`e2e-song-${t.name}.mp3`, "inline=1", "Music", "512K"],
    ]) {
      if (idmRunning && file.endsWith(".pdf") && query === "inline=1") {
        left.push(`pdf ${query} (left out: IDM runs and takes it)`);
        continue;
      }
      const p = `/gen/${size}/${file}`;
      await t.session.navigate(`${LAB}/page?link=none`);
      await t.session.navigate(`${LAB}${p}?${query}`, { download: true });
      try {
        await arrived(file, await sizeOf(LAB + p), sub, 20000);
        const [at, type] = await t.session.evaluate("[location.pathname, document.contentType]");
        if (at !== "/page" || type !== "text/html") throw new Error(`the tab shows ${at} (${type}), not the page it was on`);
        await keptNothing(t.dl);
        done.push(`${file.split(".").pop()} ${query}`);
      } catch (e) {
        const tab = await t.session.evaluate("[location.href, document.contentType]").catch((x) => x.message);
        const log = (await requests(p)).map(brief).join("; ");
        failed.push(`${file} (${query}): ${e.message} [the tab: ${JSON.stringify(tab)}; requests: ${log}; the browser's folder: ${fs.readdirSync(t.dl).join(", ") || "empty"}]`);
        for (const f of fs.readdirSync(t.dl)) fs.rmSync(path.join(t.dl, f), { force: true, recursive: true });
      }
    }
    if (failed.length) throw new Error(`${failed.join(" | ")}${done.length ? ` (taken: ${done.join(", ")})` : ""}`);
    return `taken, the tab stayed: ${[...done, ...left].join(", ")}`;
  },
};
