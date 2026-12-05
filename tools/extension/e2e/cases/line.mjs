// The case: the open line, timed. The same messages each by itself (a host started for each, as
// before the open port, `runtime.sendNativeMessage`) and on the extension's open port (its own
// `native()`, background/port.js), taking turns: the video button's "may it show here"
// question, a hand-off (a small .zip DDM downloads), and a look-up's progress question. Their
// middle time and slowest tenth go in the run's table; the port must be the faster for the
// questions, and every hand-off must arrive.
import { LAB } from "../base.mjs";
import { HOST } from "../host.mjs";
import { arrived } from "../app.mjs";

// Rounds of each message, each way.
const ROUNDS = 12;
const SIZE = 64 * 1024;

// The timings, run where the background's functions are (`bg`; `ext`: the extension's API there).
const TIMED = (name, rounds, tag) => `(async (bg, ext) => {
  if (!bg.rulesLive()) return { error: "the extension keeps no open port to the host" };
  const lab = ${JSON.stringify(LAB)};
  const kinds = {
    panel: (i) => ({ panel: true, url: lab + "/page?link=none&line=" + i }),
    handoff: (i, how) => ({ url: lab + "/gen/${SIZE / 1024}K/e2e-line-${tag}-" + how + "-" + i + ".zip" }),
    poll: () => ({ videoPoll: { token: "e2e-line" } }),
  };
  const sent = (m) => ({ ...m, userAgent: navigator.userAgent, brands: [], v: ext.runtime.getManifest().version });
  const times = {};
  for (const [kind, make] of Object.entries(kinds)) {
    times[kind] = { alone: [], port: [] };
    for (let i = 0; i < ${rounds}; i++) {
      for (const how of ["alone", "port"]) {
        const m = make(i, how);
        const t0 = performance.now();
        const r = how === "alone" ? await ext.runtime.sendNativeMessage(${JSON.stringify(name)}, sent(m)) : await bg.native(m);
        times[kind][how].push(performance.now() - t0);
        if (!r || typeof r !== "object" || (kind === "handoff" && r.ok !== true)) return { error: kind + " " + how + ": " + JSON.stringify(r) };
      }
    }
  }
  return { times };
})`;

const middle = (a) => [...a].sort((x, y) => x - y)[Math.floor(a.length / 2)];
const slowTenth = (a) => [...a].sort((x, y) => x - y)[Math.ceil(a.length * 0.9) - 1];
const ms = (v) => (v < 10 ? v.toFixed(1) : v.toFixed(0));

export const LINE_CASES = {
  async line(t) {
    const s = t.session;
    const name = process.env.E2E_HOST_NAME || HOST;
    let page = null;
    let got;
    try {
      if (s.inExtension) {
        // Chromium: in the service worker itself.
        got = await s.inExtension(`${TIMED(name, ROUNDS, t.name)}(globalThis, chrome)`);
      } else {
        // Firefox's family: its background page, from the extension's own page.
        page = await s.tab(`${s.base}options.html`);
        got = await page.evaluate(`browser.runtime.getBackgroundPage().then((bg) => ${TIMED(name, ROUNDS, t.name)}(bg, browser))`);
      }
    } finally {
      if (page) await page.close();
    }
    if (!got || got.error) throw new Error((got && got.error) || "no timings");
    const names = { panel: "may it show", handoff: "hand-off", poll: "progress question" };
    const said = [];
    for (const [kind, { alone, port }] of Object.entries(got.times)) {
      said.push(`${names[kind]} ${ms(middle(alone))} (${ms(slowTenth(alone))}) -> ${ms(middle(port))} (${ms(slowTenth(port))})`);
      if (kind !== "handoff" && middle(port) >= middle(alone)) throw new Error(`${names[kind]}: the open port isn't faster: ${said.at(-1)} ms`);
    }
    for (const how of ["alone", "port"]) for (let i = 0; i < ROUNDS; i++) await arrived(`e2e-line-${t.name}-${how}-${i}.zip`, SIZE, "Compressed", 60000);
    return `ms, by itself -> on the open port, middle (slowest tenth) of ${ROUNDS}: ${said.join("; ")}; ${2 * ROUNDS} hand-offs arrived`;
  },
};
