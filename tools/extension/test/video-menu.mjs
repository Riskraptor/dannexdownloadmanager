// The qualities' menu (video.js): its pace, rows and keys, the qualities a page names, the page's
// files first; nothing of IDM's in the extension; translations complete.
import { readFileSync, readdirSync } from "node:fs";
import assert from "node:assert/strict";
import { videoSource, extensionText, fakeApi, load, ok } from "./harness.mjs";

// The qualities' menu (video.js; its plain functions run here): the questions' pace and their
// minute, a row's text, and what a page can never make it do.
{
  const source = videoSource();
  // A function's own source (async with its keyword), by its braces.
  const fn = (name) => {
    let start = source.indexOf(`function ${name}(`);
    assert.ok(start > 0, `video.js has ${name}`);
    if (source.slice(start - 6, start) === "async ") start -= 6;
    let depth = 0;
    // The body's brace: after the parameters (which may destructure).
    for (let i = source.indexOf(") {", start) + 2; i < source.length; i += 1) {
      if (source[i] === "{") depth += 1;
      if (source[i] === "}" && --depth === 0) return source.slice(start, i + 1);
    }
    throw new Error(`${name}: no end`);
  };
  const make = (names, value) => new Function(`${names.map(fn).join("\n")}\nreturn ${value};`)();
  // 100 ms before the first question, then the old backoff's target (1 s x 1.25^n, 2 s at most)
  // less what the last answer took (50 ms at least): an older app (60 ms) is asked as seldom as
  // before, a newer one (holding the answer ~1.5 s) is asked again almost at once early on.
  const pollDelay = make(["pollDelay"], "pollDelay");
  assert.equal(pollDelay(0, 0), 20);
  assert.equal(pollDelay(0, 5000), 20);
  assert.equal(pollDelay(1, 60), 1190);
  assert.equal(pollDelay(1, 1500), 10);
  assert.equal(pollDelay(2, 1500), 10);
  assert.equal(pollDelay(2, 999), 564);
  assert.equal(pollDelay(9, 0), 2000);
  assert.equal(pollDelay(9, 1500), 10);
  assert.equal(pollDelay(9, 99999), 10);
  assert.equal(pollDelay(3, undefined), 1953);
  assert.equal(pollDelay(3, NaN), 1953);
  assert.equal(pollDelay(3, -20), 1953);
  // The qualities in tabs: sound-only ones apart when the video has both kinds; else one list. Every
  // number is the place in the app's list.
  const groupChoices = make(["groupChoices"], "groupChoices");
  const grp = (list, max) => JSON.parse(JSON.stringify(groupChoices(list, max)));
  const mixed = [{ audio: false }, { audio: false }, { audio: true }, { audio: false }, { audio: true }];
  assert.deepEqual(grp(mixed), { tabbed: true, video: [0, 1, 3], audio: [2, 4], all: [0, 1, 2, 3, 4], start: "video" });
  assert.deepEqual(grp([{ audio: true }, { audio: false }]), { tabbed: true, video: [1], audio: [0], all: [0, 1], start: "video" });
  assert.deepEqual(grp([{ label: "720p" }, { label: "360p" }]), { tabbed: false, video: [0, 1], audio: [], all: [0, 1], start: "video" }, "an older app: no audio flag, one list");
  assert.equal(grp([{ audio: "yes" }, { audio: 1 }, null, "x"]).tabbed, false, "only true counts as audio");
  assert.deepEqual(grp([{ audio: true }, { audio: true }]), { tabbed: false, video: [], audio: [0, 1], all: [0, 1], start: "audio" }, "only audio: one list");
  assert.deepEqual(grp([{ audio: false }, { audio: false }]), { tabbed: false, video: [0, 1], audio: [], all: [0, 1], start: "video" }, "only video: one list");
  assert.deepEqual(grp([]), { tabbed: false, video: [], audio: [], all: [], start: "video" });
  assert.deepEqual(grp(undefined), { tabbed: false, video: [], audio: [], all: [], start: "video" });
  assert.deepEqual(grp(mixed, 3), { tabbed: true, video: [0, 1], audio: [2], all: [0, 1, 2], start: "video" }, "the cap keeps the app's order");
  // A row: the app's name for the quality as it is (set as text), its size in the browser's language.
  const { sizeText, rowText } = make(["sizeText", "rowText"], "{ sizeText, rowText }");
  assert.equal(sizeText(187500000, "en"), "178.8 MB");
assert.equal(sizeText(187500000, "en", true), "~178.8 MB", "an estimate as one (#2)");
assert.equal(sizeText(null, "en", true), "", "no size: nothing, estimate or not");
assert.equal(rowText({ label: "720p", size: 187500000, approx: true }, "en").size, "~178.8 MB");
assert.equal(rowText({ label: "720p", size: 187500000, approx: "yes" }, "en").size, "178.8 MB", "only a real true");
  assert.equal(sizeText(3 * 2 ** 30, "en"), "3 GB");
  assert.equal(sizeText(null, "en"), "");
  assert.equal(sizeText(undefined, "en"), "");
  assert.deepEqual({ ...rowText({ label: "<img src=x onerror=alert(1)> 720p", ext: "mp4", size: null }, "en") }, { name: "<img src=x onerror=alert(1)> 720p", size: "" });
  assert.deepEqual({ ...rowText(null, "en") }, { name: "", size: "" });
  // Under the Audio tab, a sound row says what it is without "Audio only" again on every row.
  const audioName = make(["audioName"], "audioName");
  const original = (type) => `Original ${type}`;
  const bare = (s) => s && s.replace(/[\u2066\u2069]/g, "");
  assert.equal(bare(audioName({ key: "audio", ext: "m4a" }, original)), "Original M4A");
  assert.equal(bare(audioName({ key: "audio", ext: "<b>webm" }, original)), "Original BWEBM");
  assert.equal(audioName({ key: "audio" }, original), null, "no type: the app's own words");
  assert.equal(bare(audioName({ key: "mp3-0" }, original)), "MP3 VBR");
  assert.equal(bare(audioName({ key: "mp3-320" }, original)), "MP3 320 kbps");
  assert.equal(bare(audioName({ key: "opus" }, original)), "OPUS");
  assert.equal(bare(audioName({ key: "flac" }, original)), "FLAC");
  assert.equal(audioName({ key: "v1080" }, original), null);
  assert.equal(audioName({ key: "mp3-x" }, original), null);
  assert.equal(audioName(null, original), null);
  const names = ["audio", "mp3-0", "mp3-320", "mp3-128", "opus", "flac"].map((key) => audioName({ key, ext: "m4a" }, original));
  assert.equal(new Set(names).size, names.length, "every row its own name");
  // Following a lookup: the next question only after the last answer, on a clock of its own here.
  const followLookup = make(["pollDelay", "followLookup"], "followLookup");
  const follow = async (first, answers, { alive = () => true, took = 0 } = {}) => {
    let clock = 0;
    let open = 0;
    const asked = [];
    const result = await followLookup(first, {
      ask: async (token, ms) => {
        assert.equal(open++, 0, "one question at a time");
        asked.push({ token, at: clock, ms });
        await Promise.resolve();
        clock += took;
        open -= 1;
        return answers.length ? answers.shift() : { lookup: { state: "pending" } };
      },
      alive: () => alive(asked),
      sleep: async (ms) => {
        clock += ms;
      },
      now: () => clock,
      end: 60000,
    });
    return { result: result && { ...result }, asked, clock };
  };
  const pending = { state: "pending", token: "t1" };
  const ready = { state: "ready", token: "t1", choices: [{ label: "720p MP4", ext: "mp4", size: 1 }] };
  let f = await follow(pending, [{ lookup: pending }, { lookup: ready }]);
  assert.deepEqual(f.result, ready);
  assert.deepEqual(f.asked.map((a) => [a.token, a.at]), [["t1", 20], ["t1", 1270]], "20 ms, then the old backoff (an app that answers at once)");
  // Still looking after a minute: given up then, never asked after it.
  f = await follow(pending, []);
  assert.deepEqual(f.result, { state: "late" });
  assert.equal(f.clock, 60000);
  assert.ok(f.asked.every((a) => a.at < 60000 && a.ms > 0 && a.token === "t1"), "the token from the first answer");
  // An older app (answers in ~60 ms): no more questions than the old schedule (1 s x 1.25^n, 2 s at
  // most: asks at 1 s, 2.25 s, ...) made in a minute.
  let old = 0;
  for (let at = 0, n = 0; (at += Math.min(2000, 1000 * 1.25 ** n)) < 60000; n += 1) old += 1;
  f = await follow(pending, [], { took: 60 });
  assert.deepEqual(f.result, { state: "late" });
  assert.equal(f.asked[0].at, 20);
  assert.ok(f.asked.length <= old, `old host: ${f.asked.length} questions in a minute, the old schedule's ${old}`);
  // A newer app (holds the answer ~1.5 s while it looks): one at a time, asked again almost at once
  // early on, and the answer reaches the page soon after it is ready. A host that is ready at `r`
  // answers its question in flight 100 ms later (else after 1.5 s).
  const latency = async (r) => {
    let clock = 0;
    let done = null;
    let ready = { state: "ready", token: "t1", choices: [] };
    const res = await followLookup(pending, {
      ask: async () => {
        const start = clock;
        const end = Math.min(start + 1500, Math.max(start, r) + 100);
        clock = end;
        return { lookup: end >= r ? ((done = end), ready) : pending };
      },
      alive: () => true,
      sleep: async (ms) => {
        clock += ms;
      },
      now: () => clock,
      end: 60000,
    });
    assert.equal(res.state, "ready");
    return done - r;
  };
  for (const r of [0, 300, 1000, 1700, 2500, 3000]) assert.ok((await latency(r)) <= (r ? 150 : 250), `new host, ready at ${r} ms: answered ${await latency(r)} ms later`);
  for (const r of [5000, 12000, 30000]) assert.ok((await latency(r)) <= 150, `new host, ready at ${r} ms: answered ${await latency(r)} ms later`);
  f = await follow(pending, [], { took: 1500 });
  assert.deepEqual(f.result, { state: "late" });
  assert.ok(f.asked.length > 20 && f.asked.length <= 40, `new host: ${f.asked.length} questions in a minute`);
  // In between (an answer after 600 ms): the rest of the second.
  f = await follow(pending, [{ lookup: pending }, { lookup: pending }, { lookup: ready }], { took: 600 });
  assert.deepEqual(f.asked.map((a) => a.at), [20, 1270, 2833]);
  assert.deepEqual(f.result, ready);
  // Dropped (the menu closed, the video or the page changed): nothing more, no answer shown.
  f = await follow(pending, [{ lookup: pending }, { lookup: ready }], { alive: (asked) => asked.length < 1 });
  assert.deepEqual([f.result, f.asked.length], [null, 1]);
  // The background's other answers.
  assert.deepEqual((await follow(pending, [{ late: true }])).result, { state: "late" });
  assert.deepEqual((await follow(pending, [{ fallback: true }])).result, { state: "use-window", token: "t1" }, "another DDM chosen meanwhile");
  assert.deepEqual((await follow(pending, [{ ok: false }])).result, { state: "gone" });
  assert.equal((await follow(pending, [{ ok: false, gone: true }])).result, null, "the extension gone");
  f = await follow({ state: "pending" }, []);
  assert.deepEqual([f.result, f.asked.length], [{ state: "gone" }, 0], "no token, no questions");
  assert.deepEqual((await follow({ state: "use-window" }, [])).result, { state: "use-window", token: "" });
  // What each answer comes to (replyState, then lookupAction): the background's answer to the
  // click, the lookup's end, and the answer to a choice.
  const { replyState, lookupAction, firstWindow, pointerTarget } = make(
    ["replyState", "lookupAction", "firstWindow", "pointerTarget"],
    "{ replyState, lookupAction, firstWindow, pointerTarget }",
  );
  const key = (k) => k;
  const act = (r, picked) => {
    const s = replyState(r);
    return s && { ...lookupAction(s, key, picked) };
  };
  const look = (lookup) => act({ lookup });
  assert.deepEqual(look(pending), { act: "follow" });
  assert.deepEqual(look(ready), { act: "offer" });
  assert.deepEqual(look({ state: "ready", token: "t1", choices: [] }), { act: "say", text: "video_no_choices" });
  assert.deepEqual(look({ state: "failed", reason: "no-choices" }), { act: "say", text: "video_no_choices" });
  assert.deepEqual(look({ state: "failed", reason: "no-ytdlp" }), { act: "say", text: "video_no_ytdlp" });
  assert.deepEqual(look({ state: "failed", reason: "error", message: "HTTP 403" }), { act: "say", text: "video_failed_lookup", detail: "HTTP 403" });
  assert.deepEqual(look({ state: "failed", reason: "error", message: { html: "<b>" } }), { act: "say", text: "video_failed_lookup", detail: "" });
  assert.deepEqual(look({ state: "list" }), { act: "say", text: "video_playlist" });
  assert.deepEqual(look({ state: "busy" }), { act: "say", text: "video_busy" });
  assert.deepEqual(look({ state: "late" }), { act: "say", text: "video_too_long" });
  assert.deepEqual(act({ late: true }), { act: "say", text: "video_too_long" }, "no answer within the minute");
  assert.deepEqual(look({ state: "off" }), { act: "flash", kind: "err", text: "video_off" });
  assert.deepEqual(act({ ok: false, why: "unnamed" }), { act: "flash", kind: "err", text: "video_unnamed" });
  // The click as it always was (the Download video window): no lookups here, the app forgot the
  // lookup, an older or a newer answer, a host that failed.
  const windows = [{ fallback: true }, { ok: false }, { ok: false, why: "not_running" }, { lookup: null }, { lookup: "ready" }, {}, null];
  for (const s of ["use-window", "gone", "a-newer-state", "", 7]) windows.push({ lookup: { state: s } });
  for (const r of windows) assert.deepEqual(act(r), { act: "window" }, JSON.stringify(r));
  assert.equal(act({ ok: false, gone: true }), null, "the extension gone: nothing");
  // A choice: downloading, or handed to the app ("sent", which didn't say in time what became of
  // it: it will download it, so no window), or queued; anything else, the window.
  assert.deepEqual(act({ lookup: { state: "started" } }, true), { act: "flash", kind: "ok", text: "video_sent" });
  assert.deepEqual(act({ lookup: { state: "sent" } }, true), { act: "flash", kind: "ok", text: "video_sent" });
  assert.deepEqual(act({ lookup: { state: "queued" } }, true), { act: "flash", kind: "ok", text: "video_queued" });
  for (const s of ["use-window", "gone", "pending", "ready", "busy", "off", "failed", "list", "late"]) {
    assert.deepEqual(act({ lookup: { state: s, token: "t1", choices: ready.choices } }, true), { act: "window" }, `a choice answered ${s}`);
  }
  assert.deepEqual(act({ fallback: true }, true), { act: "window" });
  assert.equal(act({ ok: false, gone: true }, true), null);
  // One window per click, whichever way it comes to it: a lookup's end, then the choice's answer,
  // then "Open in…" (and a second click gets its own).
  const click = {};
  assert.deepEqual([firstWindow(click), firstWindow(click), firstWindow(click)], [true, false, false]);
  assert.equal(firstWindow({}), true, "the next click");
  assert.equal(firstWindow(null), false);
  // …and every way there goes through it: the window's message is sent from useWindow alone,
  // after firstWindow, and each answer is read by lookupAction.
  assert.equal(source.split('send({ type: "video",').length, 3, "one place sends the window's message for a video, one for a whole list");
  assert.ok(/send\(\{ type: "video", url, list: true \}\)/.test(fn("sendList")), "a whole list: its address alone");
  assert.ok(/if \(!firstWindow\(j\)\) return;[^]*send\(\{ type: "video",/.test(fn("useWindow")), "useWindow: once per click");
  for (const name of ["firstAnswer", "settle", "sendPick"]) assert.ok(fn(name).includes("lookupAction(s, t"), `${name} reads answers with lookupAction`);
  assert.ok(fn("sendPick").includes("lookupAction(s, t, true)"), "sendPick: a choice's answer");
  assert.ok(fn("download").includes("firstAnswer(j, r);"), "the click's first answer, through firstAnswer");
  // While the qualities' menu is open, the pointer over another video (a feed's next one, under
  // the menu) leaves the button on its own; over its own, or with no menu, it follows.
  const mine = { id: "mine" };
  const next = { id: "next" };
  assert.equal(pointerTarget(next, mine, true), null);
  assert.equal(pointerTarget(mine, mine, true), mine);
  assert.equal(pointerTarget(next, mine, false), next);
  assert.equal(pointerTarget(next, null, false), next);
  assert.equal(pointerTarget(null, mine, false), null);
  assert.ok(fn("look").includes("pointerTarget(videoAt(pointer.x, pointer.y), video, menuOpen && panel === picks)"), "look: kept on its video while picking");
  // What a page can never make it do: the menu's rows and keys take only the user's own clicks
  // and keys; rows are text (markup only for the fixed parts); a pick sends the token and a place
  // in the app's own list alone, or a row of the page's own list the token and the app's key for
  // it (only to an app that said it takes one; else it waits for the app's list); nothing is
  // asked on a timer of its own, and before a click only as askAhead allows.
  assert.ok(/shadow\.addEventListener\("keydown", \(e\) => \{\s*if \(!e\.isTrusted\) return;/.test(source), "keys: the user's own");
  assert.ok(/picks\.addEventListener\("click", \(e\) => \{\s*if \(!e\.isTrusted\) return;/.test(source), "rows: the user's own clicks");
  // The page's own controls: a key the open menu used doesn't reach the page, and the button (and
  // so its menu) stays where it is while the menu is open.
  const keysAt = source.indexOf('shadow.addEventListener("keydown"');
  const keys = source.slice(keysAt, source.indexOf("\n    });", keysAt));
  assert.equal(keys.match(/e\.stopPropagation\(\)/g).length, 5, "Escape, Enter and Space, the tabs' arrows, between tabs and rows, the rows' arrows: not the page's too");
  assert.ok(fn("spot").includes("if (ctx.menuOpen && ctx.auto.v === ctx.video && ctx.auto.at) return ctx.auto.at;"), "spot: still while its menu is open");
  assert.equal(source.match(/innerHTML/g).length, 1, "markup only for the fixed parts");
  assert.ok(!/insertAdjacentHTML|outerHTML|setInterval/.test(source));
  assert.ok(/send\(\{ type: "video-pick", token: j\.token, choice: i \}\)/.test(fn("sendPick")), "a pick: the token and the app's place");
  assert.ok(/if \(row\.choice < 0\) return j\.early && j\.token \? sendWant\(j, row\.key\) : wantRow\(j, row\.key\);/.test(fn("pick")), "a row of the page's own list: by its key to an app that takes one, else it waits for the app's");
  assert.ok(/send\(\{ type: "video-pick", token: j\.token, want: key \}\)/.test(fn("sendWant")), "a pick by its key: the token and the key alone");
  assert.ok(/!\/\^\[\\w-\]\{1,24\}\$\/\.test\(key\)/.test(fn("sendWant")), "…a key of the app's kind only");
  assert.ok(/if \(j\.wanted && j\.early && j\.token\) sendWant\(j, j\.wanted\);/.test(fn("sendWanted")), "a row picked before the app's first answer: sent when it says it takes one");
  assert.ok(fn("firstAnswer").includes("j.early = s.early === true;") && fn("firstAnswer").includes("sendWanted(j);"), "…which firstAnswer reads");
  assert.ok(/if \(row\) return void sendPick\(j, row\.choice\);/.test(fn("offer")), "…and goes as the app's place for that quality");
  assert.equal(source.split('"video-lookup"').length, 2, "one lookup message");
  // The page's own rows: asked once, by the click, beside the lookup (never waiting for it).
  assert.equal(source.split('"video-page"').length, 2, "one message for the page's rows");
  assert.ok(fn("askPage").includes('send({ type: "video-page", ...j.asked })'));
  assert.ok(fn("download").indexOf("j.pageAsked = askPage(j);") < fn("download").indexOf("await takeAhead(j)"), "asked before the lookup's answer is awaited");
  assert.ok(/if \(!ctx\.current\(j\) \|\| j\.picked \|\| j\.count \|\| j\.ended\) return;/.test(fn("askPage")), "never over the app's list or its last word");
  assert.equal(source.split("askLookup(").length - 1, 3, "asked by the click, again when the app forgot what was asked ahead, and ahead");
  assert.ok(fn("download").includes("askLookup(j.asked)") && fn("relook").includes("askLookup(j.asked)"));
  assert.ok(fn("askAhead").includes('askLookup(asked, why === "stream" ? "stream" : true)'), "ahead: said so");
  // A stream the player plays (which the app reads itself, no yt-dlp): asked as the button shows
  // and as it plays, anywhere; one that plays none is not asked so again for a while.
  assert.ok(fn("show").includes('askAhead(v, "stream")'), "a stream: asked as the button shows");
  assert.ok(fn("askAhead").includes('if (why === "stream" && streamless.key === key && Date.now() - streamless.at < STREAMLESS_MS) return;'), "a video with no stream: not asked again at once");
  assert.ok(/if \(ctx\.aheadOff \|\| privateWindow \|\| ctx\.never \|\| ctx\.allowed !== true/.test(fn("askAhead")), "never from a private window, nor where the button is off");
  assert.ok(fn("askAhead").includes('why === "rest" && !asksAhead('), "resting over a video: on its own page only");
  assert.ok(/if \(ctx\.aheadJob && !ctx\.aheadJob\.reply\) return;/.test(fn("askAhead")), "one at a time");
  assert.equal(source.split('askAhead(video, "rest")').length, 2, "resting: from the button's frame loop alone");
  assert.equal(source.split('askAhead(video, "hover")').length, 3, "the pointer or the keyboard reaching the button");
  assert.ok(/send\(\{ type: "video-cancel", token: a\.token \}\)/.test(fn("dropAhead")), "called off");
  // The keyboard's focus moves into the menu, and back to the button as it closes, only for
  // someone using the keyboard: after a mouse click the button would look keyboard-focused and
  // stay once the pointer left.
  assert.ok(/const focusHere = \(\) => \{\s*const a = shadow\.activeElement;\s*return ctx\.lastInput === "key" &&/.test(source), "focusHere: the keyboard only");
  assert.ok(/if \(back && lastInput === "key"\) go\.focus\(\);\s*else if \(back\) shadow\.activeElement\.blur\(\);/.test(fn("closeMenu")), "closeMenu: back to the button for the keyboard only");
  assert.ok(/if \(e\.isTrusted\) lastInput = "pointer";/.test(source) && /if \(!e\.isTrusted\) return;\s*lastInput = "key";/.test(source), "what was used last: the person's own input");
  // Its texts: English's, kept as the fallback too.
  const english = JSON.parse(readFileSync(new URL("../../../extension/_locales/en/messages.json", import.meta.url), "utf8"));
  for (const key of ["video_looking", "video_open_mdm", "video_no_choices", "video_playlist", "video_no_ytdlp", "video_too_long", "video_busy", "video_queued", "video_failed_lookup", "video_pick_waiting", "video_pick_gone"]) {
    assert.ok(english[key], key);
    assert.ok(source.includes(`${key}: ${JSON.stringify(english[key].message)}`), `video.js FALLBACK: ${key}`);
    assert.ok(source.includes(`t("${key}")`), `video.js uses ${key}`);
  }
  // The sound's rows of the page's own list: named as the app names them, their type put in.
  for (const key of ["video_audio_original", "video_audio_only"]) {
    assert.equal(english[key].placeholders.type.content, "$1", key);
    assert.ok(source.includes(`${key}: ${JSON.stringify(english[key].message.replace("$type$", "$1"))}`), `video.js FALLBACK: ${key}`);
    assert.ok(source.includes(`"${key}"`), `video.js uses ${key}`);
  }
  ok("video.js: the qualities' menu follows a lookup one question at a time for a minute; rows as text, the user's own clicks and keys");
}

// The qualities the page itself names, at once while the app looks: read by the background
// (YouTube's player response; an HLS or DASH manifest the tab loaded) into yt-dlp's terms, listed
// by video.js as the app lists them (mdm_tools::resolve::choices), then the app's list in their
// place, row for row (its `key`s). Anything unusual: nothing, the menu waits for the app.
{
  const source = videoSource();
  const fn = (name) => {
    const start = source.indexOf(`function ${name}(`);
    assert.ok(start > 0, `video.js has ${name}`);
    let depth = 0;
    for (let i = source.indexOf(") {", start) + 2; i < source.length; i += 1) {
      if (source[i] === "{") depth += 1;
      if (source[i] === "}" && --depth === 0) return source.slice(start, i + 1);
    }
    throw new Error(`${name}: no end`);
  };
  const { pageChoices, appRows, asksAhead, groupChoices, listPage } = new Function(
    `${["pageChoices", "appRows", "asksAhead", "groupChoices", "listPage"].map(fn).join("\n")}\nreturn { pageChoices, appRows, asksAhead, groupChoices, listPage };`,
  )();
  const audioLabel = (kind, type) => (kind === "original" ? `Audio only, original ${type}` : `Audio only ${type}`);
  // The names without their left-to-right isolates (checked once below).
  const bare = (s) => String(s).replace(/[\u2066\u2069]/g, "");
  const rowsOf = (page, merge) => JSON.parse(JSON.stringify(pageChoices(page, merge, audioLabel))).map((r) => ({ ...r, label: bare(r.label) }));
  {
    const raw = pageChoices({ duration: 10, formats: [{ ext: "mp4", height: 720, video: true, audio: true, size: 1 }] }, true, audioLabel);
    assert.equal(raw[0].label, "\u2066720p MP4\u2069", "a resolution's name reads left to right, as the app writes it");
    assert.equal(raw[1].label, "Audio only \u2066MP3 VBR\u2069", "a sound's type too");
  }
  // resolve.rs's SAMPLE (choices_with_and_without_merging), in yt-dlp's terms: the same rows,
  // names, keys and sizes as the app's.
  const SAMPLE = {
    duration: 61.5,
    formats: [
      { ext: "m4a", video: false, audio: true, size: 1000000 },
      { ext: "mp4", height: 360, video: true, audio: true, size: 5000000 },
      { ext: "mp4", height: 720, fps: 30, video: true, audio: false, size: 20000000 },
      { ext: "mp4", height: 1080, fps: 60, video: true, audio: false, size: 60000000 },
    ],
  };
  const merged = rowsOf(SAMPLE, true);
  assert.deepEqual(merged.map((r) => r.label), [
    "1080p 60fps MP4", "720p MP4", "360p MP4", "Audio only, original M4A", "Audio only MP3 VBR", "Audio only MP3 320 kbps",
    "Audio only MP3 256 kbps", "Audio only MP3 192 kbps", "Audio only MP3 128 kbps", "Audio only OPUS", "Audio only FLAC",
  ]);
  assert.deepEqual(merged.map((r) => r.key), ["v1080", "v720", "v360", "audio", "mp3-0", "mp3-320", "mp3-256", "mp3-192", "mp3-128", "opus", "flac"]);
  assert.deepEqual([merged[0].size, merged[5].size, merged.at(-2).size, merged.at(-1).size], [61000000, 2460000, 1230000, 6918750], "video + best sound; MP3, Opus, FLAC from the length");
  assert.ok(merged.every((r) => r.choice === -1), "none is a place in the app's list");
  assert.deepEqual(merged.map((r) => r.audio), [false, false, false, true, true, true, true, true, true, true, true]);
  assert.equal(groupChoices(merged, merged.length).tabbed, true, "tabs, as the app's list will have");
  const plain = rowsOf(SAMPLE, false);
  assert.deepEqual(plain.map((r) => [r.label, r.key, r.size]), [["360p MP4", "v360", 5000000], ["Audio only, original M4A", "audio", 1000000]], "without ffmpeg: what carries its sound");
  // Nothing usable, or a list the app makes otherwise: nothing (the menu waits for the app).
  assert.deepEqual(rowsOf(SAMPLE, undefined), [], "an app that doesn't say whether it merges");
  assert.deepEqual(rowsOf({ formats: [{ ext: "m4a", video: false, audio: true, size: 9 }] }, true), [], "no video");
  assert.deepEqual(rowsOf({ formats: [{ ext: "mp4", video: true, audio: true, size: 9 }] }, true), [], "a video the app lists by its format alone");
  assert.deepEqual(rowsOf(null, true), []);
  assert.deepEqual(rowsOf({ formats: "x" }, true), []);
  // The page's numbers are only shown: junk is dropped, never passed on.
  const odd = rowsOf({ duration: "60", formats: [{ ext: "mp4<b>", height: 720.4, video: true, audio: true, size: -1, fps: "60" }] }, false);
  assert.deepEqual(odd.map((r) => [r.label, r.size, r.ext]), [["720p MP4B", null, "mp4b"]]);

  // The app's list as rows: each its place in the list, and its key (an older app's, or one that
  // isn't one: its place, matching nothing of the page's).
  const app = JSON.parse(JSON.stringify(appRows([{ label: "720p MP4", key: "v720", size: 1 }, { label: "Audio", audio: true }, { label: "x", key: "<img>" }, null], 100)));
  assert.deepEqual(app.map((r) => [r.key, r.choice, r.audio]), [["v720", 0, false], ["#1", 1, true], ["#2", 2, false], ["#3", 3, false]]);
  assert.deepEqual(appRows([{ key: "v720", size: 1, approx: true }, { key: "v480", size: 1 }], 100).map((r) => r.approx), [true, false], "the app's word on an estimate");

  // yt-dlp's best of a height and of the sounds, as its format sorter ranks them (#2): a later
  // codec before a larger file, the plain sound before its DRC copy, stereo before a surround
  // copy its look-up doesn't list, the sound's quality before its size.
  {
    const yt = {
      duration: 100,
      formats: [
        { ext: "mp4", height: 1080, fps: 30, video: true, audio: false, size: 9000, vcodec: "avc1.64002a" },
        { ext: "webm", height: 1080, fps: 30, video: true, audio: false, size: 5000, vcodec: "vp9" },
        { ext: "mp4", height: 1080, fps: 30, video: true, audio: false, size: 3000, vcodec: "av01.0.09m.08" },
        { ext: "mp4", height: 1080, fps: 25, video: true, audio: false, size: 1000, vcodec: "av01.0.09m.08" },
        { ext: "m4a", video: false, audio: true, size: 400, acodec: "mp4a.40.2", quality: 3, channels: 2 },
        { ext: "webm", video: false, audio: true, size: 450, acodec: "opus", quality: 2.5, channels: 2 },
        { ext: "webm", video: false, audio: true, size: 300, acodec: "opus", quality: 3, channels: 2 },
        { ext: "webm", video: false, audio: true, size: 100, acodec: "opus", quality: 2, channels: 2 },
        { ext: "m4a", video: false, audio: true, size: 2000, acodec: "mp4a.40.2", quality: 4, channels: 6 },
      ],
    };
    const r = rowsOf(yt, true);
    assert.equal(r[0].size, 3000 + 300, "1080p: the AV1 at the higher frame rate, and the medium Opus");
    assert.equal(r[1].size, 300, "the sound as yt-dlp takes it");
    assert.ok(r.every((x) => x.approx === true));
    // Only surround copies: one of them stands for the sound.
    const surround = rowsOf({ duration: 100, formats: [yt.formats[0], yt.formats[8]] }, true);
    assert.equal(surround[0].size, 9000 + 2000);
    // Without ffmpeg, a sound that comes as a file before a larger HLS one, as the selector asks.
    const files = rowsOf({ duration: 100, formats: [{ ext: "mp4", height: 360, video: true, audio: true, size: 50 }, { ext: "mp4", video: false, audio: true, size: 900, hls: true, acodec: "opus" }, { ext: "m4a", video: false, audio: true, size: 90, acodec: "mp4a.40.2" }] }, false);
    assert.deepEqual(files.map((x) => [x.key, x.size]), [["v360", 50], ["audio", 90]]);
  }
  assert.equal(appRows([{}, {}, {}], 2).length, 2, "the cap");

  // Asked ahead, resting over the video, only on that video's own page.
  const own = { many: false, main: true, feed: false };
  assert.equal(asksAhead("https://www.youtube.com/watch?v=aqz-KE-bpKQ", "https://www.youtube.com/watch?v=aqz-KE-bpKQ", own), true);
  assert.equal(asksAhead("https://www.youtube.com/watch?v=x&list=y", "https://www.youtube.com/watch?v=x", own), true, "a watch page in a list: its video");
  assert.equal(asksAhead("https://www.youtube.com/embed/x", "https://www.youtube.com/watch?v=x", own), true);
  assert.equal(asksAhead("https://www.youtube.com/watch?v=x", "https://www.youtube.com/watch?v=y", { ...own, main: false }), false, "not the main player (a preview)");
  assert.equal(asksAhead("https://www.youtube.com/shorts/x", "https://www.youtube.com/watch?v=x", own), false, "Shorts: an endless feed, one swiped past isn't asked");
  assert.equal(asksAhead("https://www.youtube.com/shorts/x", "https://www.youtube.com/watch?v=x", { ...own, settled: true }), true, "…one played a moment is");
  assert.equal(asksAhead("https://www.youtube.com/shorts/x", "https://www.youtube.com/watch?v=x", { ...own, main: false, settled: true }), false, "…by its own player");
  assert.equal(asksAhead("https://m.youtube.com/watch?v=x", "https://www.youtube.com/watch?v=x", own), true, "the mobile site");
  assert.equal(asksAhead("https://music.youtube.com/watch?v=x", "https://www.youtube.com/watch?v=x", own), true, "YouTube Music");
  assert.equal(asksAhead("https://www.youtube.com/live/x", "https://www.youtube.com/watch?v=x", own), true, "a live stream's own page");
  assert.equal(asksAhead("https://www.youtube.com/@NASA", "https://www.youtube.com/watch?v=x", own), false, "a channel's page");
  assert.equal(asksAhead("https://www.youtube.com/", "https://www.youtube.com/watch?v=x", own), false, "the home page's previews");
  assert.equal(asksAhead("https://vimeo.com/123", "https://vimeo.com/123", own), true, "another site's video page");
  assert.equal(asksAhead("https://vimeo.com/123", "https://vimeo.com/123", { ...own, many: true }), false, "a page of several videos");
  assert.equal(asksAhead("https://x.com/home", "https://x.com/a/status/1", own), false, "a post in a feed");
  assert.equal(asksAhead("https://news.test/", "https://news.test/", { ...own, feed: true }), false, "a feed");
  assert.equal(asksAhead("https://news.test/a", null, own), false, "nothing named");
  assert.equal(asksAhead("not an address", "x", own), false);
  // "Whole playlist…": a watch page played from a list that has a page of its own.
  assert.equal(listPage("https://www.youtube.com/watch?v=x&list=PLa1F2ddGya_-I9y1nXALrBqrZNdlUE012&index=2"), "https://www.youtube.com/playlist?list=PLa1F2ddGya_-I9y1nXALrBqrZNdlUE012");
  assert.equal(listPage("https://m.youtube.com/watch?v=x&list=OLAK5uy_kXnL3Ef4R7yd8pYvP7f6wWwEgbBrS2Nw4"), "https://www.youtube.com/playlist?list=OLAK5uy_kXnL3Ef4R7yd8pYvP7f6wWwEgbBrS2Nw4");
  for (const none of ["https://www.youtube.com/watch?v=x&list=RDx", "https://www.youtube.com/watch?v=x&list=RDMMaqz-KE-bpKQ", "https://www.youtube.com/watch?v=x&list=TLPQMjgxMTIwMjZ", "https://www.youtube.com/watch?v=x", "https://www.youtube.com/playlist?list=PLa1F2ddGya_-I9y1nXALrBqrZNdlUE012", "https://vimeo.com/watch?list=PLa1F2ddGya_-I9y1nXALrBqrZNdlUE012", "not an address"]) {
    assert.equal(listPage(none), null, none);
  }
  // A whole playlist at one click (video/whole.js): "This video | Whole playlist (6)" on a video
  // played from one, "Download this playlist (6 videos)" on its own page.
  {
    const world = {};
    new Function("globalThis", extensionText("video/whole.js"))(world);
    const { ownListPage, listSize, wholeText } = world.__ddmVideoParts.lists;
    const id = "PLa1F2ddGya_-I9y1nXALrBqrZNdlUE012";
    assert.equal(ownListPage(`https://www.youtube.com/playlist?list=${id}&si=x`), `https://www.youtube.com/playlist?list=${id}`);
    assert.equal(ownListPage(`https://m.youtube.com/playlist?list=${id}`), `https://www.youtube.com/playlist?list=${id}`);
    for (const none of [`https://www.youtube.com/watch?v=x&list=${id}`, "https://www.youtube.com/playlist?list=WL", "https://www.youtube.com/playlist?list=RDaqz-KE-bpKQ", "https://www.youtube.com/playlist", `https://youtube.com.evil.test/playlist?list=${id}`, "not an address"]) {
      assert.equal(ownListPage(none), null, none);
    }
    // How many: the panel's own word, else the page's links to its videos while they are all there.
    const links = (n) => Array.from({ length: n }, (_, i) => `/watch?v=video${i}&list=${id}&index=${i + 1}`);
    assert.equal(listSize(id, [], " 2 / 6 "), 6);
    assert.equal(listSize(id, [], "12 / 1,204"), 1204);
    assert.equal(listSize(id, [...links(6), ...links(6), "/watch?v=other&list=PLanother00000", "/about", "http://["], ""), 6, "each video once, this list's only");
    assert.equal(listSize(id, links(100), ""), 0, "a page's first hundred: there may be more");
    assert.equal(listSize(id, [], "Mix - 2 of many"), 0);
    const said = (key, n) => (n ? `${key} ${n}` : key);
    assert.equal(wholeText(6, false, said, "en"), "video_whole_count 6");
    assert.equal(wholeText(0, false, said, "en"), "video_whole");
    assert.equal(wholeText(1204, true, said, "en"), "video_list_page_count 1,204");
    assert.equal(wholeText(1, true, said, "en"), "video_list_page", "one video: no \"(1 videos)\"");
    // Its words: English's, kept as the fallback too.
    const english = JSON.parse(readFileSync(new URL("../../../extension/_locales/en/messages.json", import.meta.url), "utf8"));
    for (const key of ["video_this", "video_whole", "video_whole_count", "video_list_page", "video_list_page_count"]) {
      assert.ok(source.includes(`${key}: ${JSON.stringify(english[key].message.replace("$count$", "$1"))}`), `FALLBACK: ${key}`);
    }
    // The person's own clicks only; beside a narrow video or a preview, the menu alone has it.
    assert.equal(source.split("if (!e.isTrusted || ctx.busy || !ctx.video) return;").length, 2);
    assert.ok(/closest\("#movie_player"\) && boxOf\(v\)\.width >= BOTH_W/.test(fn("offerWhole")));
  }

  // The background's reading of YouTube's player response (a real one, Big Buck Bunny's, as
  // playingAt takes it from the page: tools/extension/fixtures/youtube-player.json), listed: the
  // rows the app's look-up of the same video lists (`video-info`, yt-dlp 2026.10.26: the same
  // heights, frame rates and kinds; yt-dlp's sizes may differ, its own refine them).
  const { api } = fakeApi({ firefox: true });
  const g = load(api, true);
  const player = JSON.parse(readFileSync(new URL("../fixtures/youtube-player.json", import.meta.url), "utf8"));
  const yt = g.ytFormats(player, "aqz-KE-bpKQ");
  assert.equal(yt.duration, 635);
  assert.equal(yt.formats.length, 41);
  const ytRows = rowsOf(JSON.parse(JSON.stringify(yt)), true);
  assert.deepEqual(ytRows.map((r) => r.label), [
    "2160p 60fps MP4", "1440p 60fps MP4", "1080p 60fps MP4", "720p 60fps MP4", "480p MP4", "360p MP4", "240p MP4", "144p MP4",
    "Audio only, original WEBM", "Audio only MP3 VBR", "Audio only MP3 320 kbps", "Audio only MP3 256 kbps", "Audio only MP3 192 kbps",
    "Audio only MP3 128 kbps", "Audio only OPUS", "Audio only FLAC",
  ], "as DDM lists this video (the sound yt-dlp takes, `ba`, is its Opus in WebM)");
  // Sized as yt-dlp downloads it (#2): its best 2160p is the AV1 one (not the larger VP9) and its
  // best sound the stereo Opus (not the surround AAC 258 nor the AC-3 copies, which its look-up
  // doesn't list): the old "largest" picks came to twice and three times the size that came.
  assert.equal(ytRows[0].size, 712445280 + 10258925, "2160p: AV1 and the best Opus");
  assert.equal(ytRows[5].size, 15298808 + 10258925, "360p: AV1 too, before the formats carrying their sound");
  assert.equal(ytRows[8].size, 10258925);
  assert.ok(ytRows.every((r) => r.approx === true), "the page's sizes are a preview of the app's: estimates");
  assert.equal(ytRows.at(-2).size, 10258925, "Opus from the Opus in WebM: only moved, its size");
  const ytPlain = rowsOf(JSON.parse(JSON.stringify(yt)), false);
  assert.deepEqual(ytPlain.map((r) => r.label), ["360p MP4", "Audio only, original WEBM"], "without ffmpeg");
  // Another video's, one that doesn't play, one not started yet, no picture at all: none.
  assert.equal(g.ytFormats(player, "other"), null);
  assert.equal(g.ytFormats({ ...player, status: "LOGIN_REQUIRED" }, "aqz-KE-bpKQ"), null);
  assert.equal(g.ytFormats({ ...player, upcoming: true }, "aqz-KE-bpKQ"), null);
  assert.equal(g.ytFormats({ ...player, formats: player.formats.filter((f) => f.mimeType.startsWith("audio")) }, "aqz-KE-bpKQ"), null);
  // One bad format never hides the rest (it was all or nothing): a protected one, a picture
  // without its height, left out, the others listed.
  assert.equal(g.ytFormats({ ...player, formats: [...player.formats, { ...player.formats[1], drm: true }] }, "aqz-KE-bpKQ").formats.length, 41);
  assert.equal(g.ytFormats({ ...player, formats: [...player.formats, { mimeType: 'video/mp4; codecs="avc1"' }] }, "aqz-KE-bpKQ").formats.length, 41);
  assert.equal(g.ytFormats({ ...player, formats: player.formats.map((f, i) => (i % 2 ? { ...f, drm: true } : f)) }, "aqz-KE-bpKQ").formats.length, 21);
  // Live (or just ended, still a live stream): its qualities, without a length or sizes.
  for (const flag of ["live", "postLive"]) {
    const live = JSON.parse(JSON.stringify(g.ytFormats({ ...player, [flag]: true }, "aqz-KE-bpKQ")));
    assert.equal(live.live, true, flag);
    assert.equal(live.duration, null, flag);
    assert.equal(live.formats.length, 41, flag);
    assert.ok(live.formats.every((f) => f.size === null), flag);
  }
  assert.equal(yt.live, undefined, "not live: not said");
  assert.equal(g.ytFormats(null, "aqz-KE-bpKQ"), null);
  assert.equal(g.ytFormats("junk", "aqz-KE-bpKQ"), null);
  // A type yt-dlp doesn't list is left out, the rest kept.
  assert.equal(g.ytFormats({ ...player, formats: [...player.formats, { mimeType: "text/plain" }] }, "aqz-KE-bpKQ").formats.length, 41);

  // An HLS master playlist (resolve.rs's hls_variants_are_sized_from_their_bitrate): its variants'
  // heights and bitrates, sized from the player's length as the app sizes them.
  const hls = (text, duration) => JSON.parse(JSON.stringify(g.hlsFormats(text, duration)));
  const MASTER_HLS = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=640x360\n360/i.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=2500000,RESOLUTION=1280x720,FRAME-RATE=30.000\n720/i.m3u8\n";
  const fromHls = rowsOf(hls(MASTER_HLS, 600), true).filter((r) => r.audio === false);
  assert.deepEqual(fromHls.map((r) => [r.label, r.size]), [["720p MP4", 187500000], ["360p MP4", 60000000]], "as resolve.rs's test");
  assert.equal(hls(MASTER_HLS).formats[0].size, null, "no length: no size");
  // Upright pictures: called by their shorter side, as the app calls them, under the app's keys.
  const upright = rowsOf(hls(MASTER_HLS.replace("640x360", "720x1280").replace("RESOLUTION=1280x720", "RESOLUTION=1080x1920"), 600), true).filter((r) => r.audio === false);
  assert.deepEqual(upright.map((r) => [r.key, r.label]), [["v1920", "1080p MP4"], ["v1280", "720p MP4"]], "as resolve/shape.rs's test");
  // The sound as a rendition of its own, the variants naming their codecs: picture alone.
  const SPLIT = '#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="a",NAME="en",URI="a.m3u8"\n#EXT-X-STREAM-INF:BANDWIDTH=1280000,AVERAGE-BANDWIDTH=1000000,RESOLUTION=1280x720,CODECS="avc1.4d401f,mp4a.40.2",AUDIO="a"\nv.m3u8\n';
  const split = hls(SPLIT, 10).formats;
  assert.deepEqual(split.map((f) => [f.video, f.audio, f.height, f.tbr]), [[false, true, null, null], [true, false, 720, 1000]]);
  assert.deepEqual(rowsOf({ duration: 10, formats: split }, false).map((r) => r.label), ["Audio only, original MP4"], "without ffmpeg: the sound alone, as the app lists it");
  // A rendition group without codecs on the variant: a whole format (as yt-dlp reads it).
  assert.equal(hls(SPLIT.replace(',CODECS="avc1.4d401f,mp4a.40.2"', ""), 10).formats[1].audio, true);
  assert.equal(g.hlsFormats("#EXTM3U\n#EXTINF:4,\na.ts\n#EXT-X-ENDLIST\n", 4), null, "a media playlist");
  assert.equal(g.hlsFormats("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\nv.m3u8\n", 4), null, "a variant without its height");
  assert.equal(g.hlsFormats('#EXTM3U\n#EXT-X-SESSION-KEY:METHOD=SAMPLE-AES,URI="skd://k"\n' + MASTER_HLS.slice(8), 4), null, "protected");
  assert.equal(g.hlsFormats("<html>", 4), null);

  // A DASH manifest: each representation, its adaptation set's type where it says none.
  const MPD = `<?xml version="1.0"?><MPD type="static" mediaPresentationDuration="PT1M0S"><Period>
    <AdaptationSet mimeType="video/mp4" frameRate="60"><Representation id="1" height="1080" bandwidth="4000000"/><Representation id="2" width="720" height="1280" bandwidth="2000000" frameRate="30000/1001"/></AdaptationSet>
    <AdaptationSet contentType="audio" mimeType="audio/mp4"><Representation id="3" bandwidth="128000"/></AdaptationSet>
    <AdaptationSet mimeType="text/vtt"><Representation id="4" bandwidth="1"/></AdaptationSet></Period></MPD>`;
  const dash = JSON.parse(JSON.stringify(g.dashFormats(MPD)));
  assert.equal(dash.duration, 60);
  assert.deepEqual(dash.formats.map((f) => [f.video, f.audio, f.height, Math.round(f.fps || 0), f.ext, f.size]), [
    [true, false, 1080, 60, "mp4", 30000000],
    [true, false, 1280, 30, "mp4", 15000000],
    [false, true, null, 0, "m4a", 960000],
  ]);
  assert.deepEqual(rowsOf(dash, true).slice(0, 3).map((r) => [r.label, r.size]), [["720p MP4", 15960000], ["1080p 60fps MP4", 30960000], ["Audio only, original M4A", 960000]]);
  assert.equal(g.dashFormats(MPD.replace('type="static"', 'type="dynamic"')), null, "live");
  assert.equal(g.dashFormats(MPD.replace("<Period>", '<Period><ContentProtection schemeIdUri="urn:mpeg:dash:mp4protection:2011"/>')), null, "protected");
  assert.equal(g.dashFormats(MPD.replace(' height="1080"', "")), null, "a video without its height");
  ok("the qualities the page names: read as yt-dlp would, listed as DDM lists them, else nothing");
}

// No other download manager's name in what ships (the clean-room rule).
{
  for (const file of readdirSync(new URL("../../../extension/", import.meta.url))) {
    if (!/\.(js|html|css|json)$/.test(file)) continue;
    const text = readFileSync(new URL(`../../../extension/${file}`, import.meta.url), "utf8");
    assert.ok(!/\bIDM\b|Internet Download Manager|notes\//.test(text), `${file} names IDM or the private notes`);
  }
  ok("nothing of IDM's in the extension");
}

// video.js: the files the page's player played, first in the menu at once (fileRows: worded as any
// other quality, its height, type and size; nothing says where it came from), asked as the pointer
// reaches the button and as the menu opens; kept under a lookup's failure; the player's own file
// giving way to the app's row for it; a pick
// sends only the offer's token, the file's number and the app's title. A video starting to play in
// view gets the button, faded (autoShow), the pointer's own video keeping it.
{
  const source = videoSource();
  const fn = (name) => {
    const start = source.indexOf(`function ${name}(`);
    assert.ok(start > 0, `video.js has ${name}`);
    let depth = 0;
    for (let i = source.indexOf(") {", start) + 2; i < source.length; i += 1) {
      if (source[i] === "{") depth += 1;
      if (source[i] === "}" && --depth === 0) return source.slice(start, i + 1);
    }
    throw new Error(`${name}: no end`);
  };
  const fileRows = new Function(`${fn("fileRows")}\nreturn fileRows;`)();
  const bare = (s) => String(s).replace(/[⁦⁩]/g, "");
  const rows = fileRows(
    [
      { n: 0, ext: "mp4", size: 1202896, height: 1024, audio: false, own: false },
      { n: 1, ext: "<b>", size: -1, audio: true, own: true },
      { n: 9, ext: "mp4" },
      "nonsense",
    ],
    (type) => `Audio only, original ${type}`,
  ).map((r) => ({ ...r, label: bare(r.label) }));
  assert.deepEqual(rows, [
    { key: "file-0", label: "1024p MP4", ext: "mp4", size: 1202896, height: 1024, audio: false, choice: -1, file: 0, own: false },
    { key: "file-1", label: "Audio only, original B", ext: "b", size: null, height: null, audio: true, choice: -1, file: 1, own: true },
  ]);
  assert.deepEqual(fileRows(null, String), []);
  // TikTok: its player's file and the app's row for it said the same line twice; the file's stays.
  const withoutTwins = new Function(`${fn("sizeText")}\n${fn("rowKind")}\n${fn("withoutTwins")}\nreturn withoutTwins;`)();
  const played = fileRows([{ n: 0, ext: "mp4", size: 1202896, height: 576, audio: false }], String);
  const looked = [
    { key: "v1280", label: "720p MP4", ext: "mp4", size: 1600000, audio: false, choice: 0 },
    { key: "v1024", label: "576p MP4", ext: "mp4", size: 1202896, audio: false, choice: 1 },
    { key: "audio", label: "Original MP3", ext: "mp3", size: 1202896, audio: true, choice: 2 },
  ];
  const kept = (list, wanted) => withoutTwins(list, played, wanted, "en").map((r) => r.key);
  assert.deepEqual(kept(looked), ["v1280", "audio"]);
  assert.deepEqual(kept(looked, "v1024"), ["v1280", "v1024", "audio"], "the one picked already stays");
  assert.deepEqual(kept([{ ...looked[1], size: null }, { ...looked[1], size: 900000 }, { ...looked[1], ext: "webm" }]).length, 3, "another size, type, or none known: another file");
  assert.equal(fileRows([{ n: 0 }], String)[0].label, "⁦MP4⁩", "a video's usual type, read left to right");
  // The wiring.
  assert.ok(/j\.filesAsked = askFiles\(j\);/.test(fn("download")), "asked as the menu opens");
  assert.ok(/askAhead\(video, "hover"\);\s*askFilesAhead\(video, entered\.d\);/.test(source), "and as the pointer reaches the button");
  assert.ok(/const files = j\.direct\.filter\(\(r\) => !\(r\.own && base\.some\(\(b\) => b\.choice >= 0 && \(r\.audio \? b\.key === "audio" : !b\.audio\)\)\)\);\s*return applyRows\(j, \[\.\.\.files, \.\.\.withoutTwins\(base, files, j\.wanted, lang\)\]\);/.test(fn("listRows")), "first; the player's own file gives way to the app's row for it (a picture's, the original sound)");
  for (const name of ["offerPage", "offer"]) assert.ok(/listRows\(j, /.test(fn(name)), `${name}: through listRows`);
  assert.ok(/if \(j\.direct\.length\) listRows\(j, \[\]\);/.test(fn("say")), "kept under a failure's message");
  assert.ok(/if \(Number\.isInteger\(row\.file\)\) return sendFile\(j, row\.file\);/.test(fn("pick")), "a file's row is sent as a file");
  assert.ok(/send\(\{ type: "video-file", token: j\.fileToken, file: n, \.\.\.\(j\.title \? \{ title: j\.title \} : \{\}\) \}\)/.test(fn("sendFile")), "only the token, its number and the app's title");
  assert.ok(/j\.title = typeof s\.title === "string"/.test(fn("offer")), "the app's title kept for it");
  assert.ok(/if \(s\.state !== "off"\) await j\.filesAsked;/.test(fn("firstAnswer")), "in a feed nothing names: the files alone");
  // A video starting to play.
  assert.ok(/addEventListener\("playing", \(e\) => e\.isTrusted && started\(e\.target\)/.test(source), "the button over a video that starts playing");
  assert.ok(/if \(video && video !== v && pill\.classList\.contains\("shown"\) && autoplayed !== video\) return;/.test(fn("autoShow")), "the pointer's own video keeps it");
  assert.ok(/!eligible\(v\) \|\| !inView\(v\)/.test(fn("autoShow")), "by Options' rules, in view");
  assert.ok(/const auto = autoplayed === video && !video\.paused && !document\.fullscreenElement && inView\(video\);/.test(fn("tick")) && /\.pill\.shown\.resting \{ opacity: \.5; \}/.test(source), "faded while it plays in view");
  // Nothing in its words says where a row came from or how it was found (the owner's rule).
  const english = JSON.parse(readFileSync(new URL("../../../extension/_locales/en/messages.json", import.meta.url), "utf8"));
  const BEHIND = /as played|from the page|\bstreams?\b|manifest|variant|\bdirect(ly)?\b|sniff|candidate/i;
  for (const [key, m] of Object.entries(english)) assert.ok(!BEHIND.test(m.message), `${key}: "${m.message}" says how it works, not what it is`);
  assert.ok(!/video_page_file|as played here/.test(source), "no such words in video.js either");
  // A sound's file row under the Audio tab reads as the app's original: "Original MP3".
  const audioName = new Function(`${fn("audioName")}\nreturn audioName;`)();
  assert.equal(bare(audioName({ key: "file-0", ext: "mp3", audio: true }, (t) => `Original ${t}`)), "Original MP3");
  assert.equal(audioName({ key: "file-0", ext: "mp4", audio: false }, String), null);
  ok("video.js: the page's files first in the menu at once, kept through the lookup, sent by number; the button over a video that starts playing");
}

// The right-click command in the browser's language, and every locale English's: no key English
// lacks, each with English's placeholders (the browser shows English's text for a key a locale
// doesn't have yet, until tools/extension/locales.py brings its translation), and the manifests'
// __MSG_…__ names in English.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  await listeners.installed({ reason: "update" });
  const item = calls.find((c) => c[0] === "menu-item")[1];
  assert.equal(item.title, "Mit Dannex Download Manager herunterladen");
  const dir = new URL("../../../extension/_locales/", import.meta.url);
  const english = JSON.parse(readFileSync(new URL("en/messages.json", dir), "utf8"));
  for (const locale of readdirSync(dir)) {
    const m = JSON.parse(readFileSync(new URL(`${locale}/messages.json`, dir), "utf8"));
    for (const key of Object.keys(m)) {
      assert.ok(english[key], `${locale}: ${key} is no longer English's`);
      assert.deepEqual(m[key].placeholders, english[key].placeholders, `${locale}: ${key}'s placeholders`);
    }
    // The texts every locale has had since the first: still all there (English unchanged).
    for (const key of ["name", "description", "menu", "menu_all", "popup_help"]) {
      assert.ok(m[key], `${locale} has ${key}`);
    }
  }
  for (const name of ["manifest.json", "manifest.firefox.json"]) {
    const text = readFileSync(new URL(`../../../extension/${name}`, import.meta.url), "utf8");
    for (const [, key] of text.matchAll(/__MSG_(\w+)__/g)) assert.ok(english[key], `${name}: ${key}`);
  }
  // Every key the scripts and pages use exists in English (a key in a list or built from a
  // reason, too: each prefix's names).
  const PREFIXED = /["'`]((?:menu|status|popup|video|page|toolbar|click|options|badge|declined|tip)_\w+)["'`]/g;
  for (const file of ["background.js", "pages.js", "options.js", "options.html", "install.js", "install.html", "video.js"]) {
    const text = readFileSync(new URL(`../../../extension/${file}`, import.meta.url), "utf8");
    for (const [, key] of text.matchAll(PREFIXED)) assert.ok(english[key], `${file}: ${key}`);
  }
  for (const why of ["not_installed", "forbidden", "not_running", "host_failed", "too_large", "update_app"]) {
    assert.ok(english[`status_${why}`], `status_${why}`);
  }
  // The status page's words for each state, its steps for each system and the files offered.
  for (const state of ["not_installed", "not_running", "host_failed", "forbidden", "too_large"]) assert.ok(english[`page_lead_${state}`], `page_lead_${state}`);
  for (const system of ["windows", "macos", "linux", "other"]) assert.ok(english[`page_step_${system}`] && english[`page_files_${system}`], system);
  // The badge OFF fits a toolbar button (4 characters).
  assert.ok(english.badge_off.message.length <= 4);
  ok("translations complete");
}
