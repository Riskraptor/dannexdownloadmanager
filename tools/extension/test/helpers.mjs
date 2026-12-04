// What more than one area's checks use: the toolbar button as drawn, the copies' IDs, Download
// panels as installed, a made MP4, a webRequest answer. Plain definitions: nothing here checks.

// The toolbar button's right-click menu: only what a person needs beside its click (which turns
// taking downloads off and on: no panel), on the button only (the browser adds its own Options
// item: none of ours).
export const TOOLBAR_ITEMS = ["mdm-toolbar-video", "mdm-toolbar-all", "mdm-toolbar-exclude", "mdm-toolbar-help"];
export const toolbarItems = (calls) => {
  const at = calls.map((c) => c[0]).lastIndexOf("menu-clear");
  return calls.slice(at + 1).filter((c) => c[0] === "menu-item" && c[1].contexts.includes("action")).map((c) => c[1].id);
};
// The button as it was last drawn: {badge, color, title, icon}.
const lastOf = (calls, kind) => (calls.filter((c) => c[0] === kind).at(-1) || [])[1];
export const button = (calls) => ({ badge: lastOf(calls, "badge"), color: lastOf(calls, "badge-color"), title: lastOf(calls, "title"), icon: lastOf(calls, "icon") });
// The copies' IDs (crates/ipc/src/extension.rs; a test below keeps background.js's the same).
export const STORE = "plmckdlgphkcfkifahbkonbibfedckih";
export const UNPACKED = "nphkobgebehllokfnmfdchmcbolllkif";
export const ownAsk = (listeners, m, page = "install.html", id = "ours") =>
  new Promise((r) => listeners.message(m, { id, url: `chrome-extension://${id}/${page}` }, (v) => r(JSON.parse(JSON.stringify(v)))));

// What the background answers "may it show here" with when the app says yes and Download panels
// is as installed (over videos and sound players, any length, top right first).
export const ON = { on: true, video: true, audio: true, minSeconds: 0, corner: "top-right", size: "normal", look: "auto" };

// An MP4's start as files for the web are made (ftyp, then moov: mvhd's length, a picture track's
// tkhd with its size), then data. `v1`: 64-bit times (mvhd and tkhd version 1); `mvex`: a
// fragmented one (a stream's piece, a DASH representation); `pssh`: an encrypted one (CENC, #drm).
export function mp4({ seconds, width = 576, height = 1024, v1 = false, mvex = false, scale = 1000, pssh = false }) {
  const box = (type, ...parts) => {
    const body = Buffer.concat(parts);
    const head = Buffer.alloc(8);
    head.writeUInt32BE(8 + body.length);
    head.write(type, 4, "latin1");
    return Buffer.concat([head, body]);
  };
  const mvhd = Buffer.alloc(v1 ? 112 : 100);
  mvhd[0] = v1 ? 1 : 0;
  if (v1) {
    mvhd.writeUInt32BE(scale, 20);
    mvhd.writeUInt32BE(Math.round(seconds * scale), 28);
  } else {
    mvhd.writeUInt32BE(scale, 12);
    mvhd.writeUInt32BE(Math.round(seconds * scale), 16);
  }
  const tkhd = Buffer.alloc(v1 ? 96 : 84);
  tkhd[0] = v1 ? 1 : 0;
  tkhd.writeUInt32BE(width * 65536, v1 ? 88 : 76);
  tkhd.writeUInt32BE(height * 65536, v1 ? 92 : 80);
  const sound = Buffer.alloc(84);
  const moov = box("moov", box("mvhd", mvhd), box("trak", box("tkhd", tkhd)), box("trak", box("tkhd", sound)), ...(mvex ? [box("mvex", Buffer.alloc(8))] : []), ...(pssh ? [box("pssh", Buffer.alloc(32))] : []));
  return new Uint8Array(Buffer.concat([box("ftyp", Buffer.from("isom\0\0\0\0isomavc1")), moov, box("mdat", Buffer.alloc(256))]));
}

// A response's headers (H), and the browser's answer to a request in tab 9's top frame (res).
export const H = (type, more = {}) => [{ name: "Content-Type", value: type }, ...Object.entries(more).map(([name, value]) => ({ name, value }))];
export const res = (url, type, headers = [], more = {}) => ({ tabId: 9, frameId: 0, url, type, statusCode: 200, responseHeaders: headers, ...more });
