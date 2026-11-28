// The remote control's phone page in a headless Chrome, nothing on the screen: Chrome's own
// installability check of the page (its manifest, icons, service worker), its share target
// taking links (Android's share sheet: /share?title&text&url; an iPhone shortcut's /share#<link>),
// a video page's quality asked and sent, a file DDM sent offered and saved in parts. With
// --shots=<folder>, screenshots at a phone's width, light and dark, in English, German and Arabic.
//
//   cargo build -p mdm-remote --example phone_page
//   node tools/remote/phone-check.mjs [--shots=<folder>]
//
// The page is served by crates/remote/examples/phone_page.rs (127.0.0.1, a stand-in app); Chrome
// runs with a new profile of its own (CHROME: its program), --ignore-certificate-errors for the
// page's own certificate. Every process started here is stopped at the end.
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const target = process.env.CARGO_TARGET_DIR || path.join(root, "target");
const WIN = process.platform === "win32";
const server = path.join(target, "debug", "examples", WIN ? "phone_page.exe" : "phone_page");
const chrome = process.env.CHROME || (WIN
  ? "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe"
  : process.platform === "darwin" ? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" : "google-chrome");
const shots = (process.argv.find((a) => a.startsWith("--shots=")) || "").slice(8);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const UA = {
  android: "Mozilla/5.0 (Linux; Android 15; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Mobile Safari/537.36",
  ios: "Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Mobile/15E148 Safari/604.1",
};

let failures = 0;
function check(ok, what) {
  console.log(`${ok ? "ok  " : "FAIL"} ${what}`);
  if (!ok) failures++;
}

async function until(what, ms, test) {
  const end = Date.now() + ms;
  for (;;) {
    const v = await test();
    if (v) return v;
    if (Date.now() > end) throw new Error(`timed out: ${what}`);
    await sleep(100);
  }
}

// The stand-in server: its address, and what it saw.
function startServer() {
  const proc = spawn(server, [], { stdio: ["ignore", "pipe", "inherit"], windowsHide: true });
  const lines = [];
  let buf = "";
  proc.stdout.on("data", (d) => {
    buf += d.toString();
    let i;
    while ((i = buf.indexOf("\n")) >= 0) {
      lines.push(buf.slice(0, i).trim());
      buf = buf.slice(i + 1);
    }
  });
  return { proc, lines };
}

// Chrome's DevTools protocol over its pipe (fds 3 and 4).
class Cdp {
  constructor(proc) {
    this.id = 0;
    this.pending = new Map();
    let buf = "";
    proc.stdio[4].on("data", (d) => {
      buf += d.toString();
      let i;
      while ((i = buf.indexOf("\0")) >= 0) {
        const msg = JSON.parse(buf.slice(0, i));
        buf = buf.slice(i + 1);
        const p = msg.id && this.pending.get(msg.id);
        if (p) {
          this.pending.delete(msg.id);
          if (msg.error) p.rej(new Error(JSON.stringify(msg.error)));
          else p.res(msg.result);
        }
      }
    });
    this.out = proc.stdio[3];
  }
  send(method, params = {}, sessionId) {
    const id = ++this.id;
    this.out.write(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }) + "\0");
    return new Promise((res, rej) => this.pending.set(id, { res, rej }));
  }
}

async function page(cdp, s) {
  const eval_ = async (expr) => {
    const r = await cdp.send("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true }, s);
    if (r.exceptionDetails) throw new Error(`${expr}: ${JSON.stringify(r.exceptionDetails)}`);
    return r.result.value;
  };
  return {
    eval: eval_,
    go: async (url) => {
      await cdp.send("Page.navigate", { url }, s);
      await sleep(300);
      await until("the page loads", 15000, () => eval_("document.readyState === 'complete' && !!document.getElementById('main')"));
    },
    shot: async (name) => {
      if (!shots) return;
      const { data } = await cdp.send("Page.captureScreenshot", { format: "png" }, s);
      fs.writeFileSync(path.join(shots, `${name}.png`), Buffer.from(data, "base64"));
    },
  };
}

async function main() {
  if (!fs.existsSync(server)) throw new Error(`build it first: cargo build -p mdm-remote --example phone_page (${server})`);
  if (shots) fs.mkdirSync(shots, { recursive: true });
  const srv = startServer();
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), "ddm-phone-"));
  let browser;
  try {
    const first = await until("the server's address", 30000, () => srv.lines.find((l) => l.startsWith("URL ")));
    const pairUrl = first.slice(4);
    const origin = new URL(pairUrl).origin;
    browser = spawn(chrome, [
      "--headless", "--remote-debugging-pipe", `--user-data-dir=${profile}`, "--no-first-run",
      "--no-default-browser-check", "--ignore-certificate-errors", "--window-size=390,844",
      ...(WIN ? [] : ["--password-store=basic"]), "about:blank",
    ], { stdio: ["ignore", "ignore", "ignore", "pipe", "pipe"], windowsHide: true });
    const cdp = new Cdp(browser);
    const { targetId } = await cdp.send("Target.createTarget", { url: "about:blank" });
    const { sessionId: s } = await cdp.send("Target.attachToTarget", { targetId, flatten: true });
    await cdp.send("Page.enable", {}, s);
    await cdp.send("Runtime.enable", {}, s);
    const phone = async (ua, lang, dark) => {
      await cdp.send("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 2, mobile: true }, s);
      await cdp.send("Emulation.setUserAgentOverride", { userAgent: ua, acceptLanguage: lang }, s);
      await cdp.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: dark ? "dark" : "light" }] }, s);
    };
    const p = await page(cdp, s);
    await phone(UA.android, "en", false);

    // Pairing from the QR code's address.
    await p.go(pairUrl);
    await until("the pairing screen", 10000, () => p.eval("!document.getElementById('pair').hidden"));
    check(await p.eval("document.getElementById('code').value.replace(' ', '').length === 8"), "the code from the QR code is filled in");
    await p.eval("document.getElementById('pair-form').requestSubmit()");
    await until("paired", 10000, () => p.eval("!document.getElementById('main').hidden"));
    check(true, "paired");

    // Installable: Chrome's own check, the manifest it read, the worker.
    await until("the worker", 10000, () => p.eval("navigator.serviceWorker.getRegistration().then((r) => !!(r && r.active))"));
    check(true, "the service worker runs");
    const inst = await cdp.send("Page.getInstallabilityErrors", {}, s);
    check(inst.installabilityErrors.length === 0, `installable (${JSON.stringify(inst.installabilityErrors)})`);
    const man = await cdp.send("Page.getAppManifest", {}, s);
    const m = JSON.parse(man.data);
    check(man.errors.length === 0, `the manifest reads without errors (${JSON.stringify(man.errors)})`);
    check(m.share_target && m.share_target.action === "share" && m.share_target.params.url === "url", "its share target");
    check(m.icons.some((i) => i.purpose === "maskable"), "a maskable icon");

    const seen = (test) => until("the app sees it", 10000, () => srv.lines.filter((l) => l.startsWith("SEEN ")).map((l) => JSON.parse(l.slice(5))).find(test));

    // Android's share sheet: a link in the text.
    await p.go(`${origin}/share?title=${encodeURIComponent("A file")}&text=${encodeURIComponent("Look at this https://x.test/file.zip, nice")}&url=`);
    const got = await seen((c) => c.url === "https://x.test/file.zip");
    check(got.remote && got.quality === "", "a shared link reaches DDM");
    await until("sent", 10000, () => p.eval("document.getElementById('shared').dataset.state === 'sent'"));
    check(await p.eval("location.pathname === '/'"), "the address is the page's again (a reload sends nothing twice)");

    // An iPhone shortcut's link after '#', its own '?' and '&' kept.
    await p.go(`${origin}/share#https://x.test/a.zip?b=1&c=2`);
    await seen((c) => c.url === "https://x.test/a.zip?b=1&c=2");
    check(true, "a shortcut's link, whole");

    // A video's page: its quality asked, then sent with it.
    await p.go(`${origin}/share?title=${encodeURIComponent("My song - YouTube")}&text=${encodeURIComponent("https://youtu.be/abc?si=1")}`);
    await until("the quality asked", 10000, () => p.eval("document.getElementById('quality').open"));
    check(true, "a video page asks for its quality");
    await p.eval("[...document.querySelectorAll('#quality-list button')].find((b) => b.textContent === '720p').click()");
    const v = await seen((c) => c.quality === "720");
    check(v.url === "https://youtu.be/abc?si=1" && v.title === "My song - YouTube", "sent in 720p, with its title");

    // A file DDM sent: offered, saved in parts.
    await until("offered", 10000, () => srv.lines.find((l) => l.startsWith("OFFERED ")));
    await until("shown", 10000, () => p.eval("!document.getElementById('sent').hidden"));
    const parts = await p.eval(`(async () => {
      const href = document.querySelector('#sent-list a').href;
      const r = await fetch(href, { headers: { Range: 'bytes=1000-1999' } });
      return [r.status, (await r.arrayBuffer()).byteLength, r.headers.get('content-range')];
    })()`);
    check(parts[0] === 206 && parts[1] === 1000 && parts[2] === "bytes 1000-1999/3400000", `a part of the file sent (${parts})`);

    if (shots) {
      for (const lang of ["en", "de", "ar"]) {
        for (const dark of [false, true]) {
          const tag = `${lang}-${dark ? "dark" : "light"}`;
          await phone(UA.android, lang, dark);
          await p.go(`${origin}/`);
          await until("the list", 10000, () => p.eval("document.querySelectorAll('#list li').length > 0 && !document.getElementById('sent').hidden"));
          await p.shot(`phone-${tag}-main`);
          await p.go(`${origin}/share?text=${encodeURIComponent("https://x.test/Holiday%20photos.zip")}`);
          await until("sent", 10000, () => p.eval("document.getElementById('shared').dataset.state === 'sent'"));
          await p.shot(`phone-${tag}-shared`);
          await p.go(`${origin}/share?title=${encodeURIComponent("My song - YouTube")}&text=${encodeURIComponent("https://youtu.be/abc")}`);
          await until("the quality asked", 10000, () => p.eval("document.getElementById('quality').open"));
          await p.shot(`phone-${tag}-quality`);
          await p.eval("document.getElementById('quality').close()");
          await p.eval("document.getElementById('apps-open').click()");
          await p.shot(`phone-${tag}-share-android`);
          // A phone that doesn't trust DDM's certificate yet: its steps.
          await p.eval("trusted = false; installPrompt = null; showApps(false)");
          await p.shot(`phone-${tag}-share-android-trust`);
          await phone(UA.ios, lang, dark);
          await p.go(`${origin}/`);
          await p.eval("document.getElementById('apps-open').click()");
          await p.shot(`phone-${tag}-share-iphone`);
        }
      }
      check(true, `screenshots in ${shots}`);
    }
  } finally {
    const gone = (p) => new Promise((r) => (p.exitCode !== null ? r() : (p.once("exit", r), setTimeout(r, 5000))));
    if (browser) {
      browser.kill();
      await gone(browser);
    }
    srv.proc.kill();
    await gone(srv.proc);
    try {
      fs.rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
    } catch (e) {
      console.log(`(the browser's profile stays: ${profile})`);
    }
  }
  console.log(failures ? `${failures} failed` : "all passed");
  process.exit(failures ? 1 : 0);
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
