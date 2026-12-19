// The links of a page for another DDM (#157; links.html, opened by background/links.js): ticked
// here, in the browser the person sits at, and added there. One row a link: its words on the page
// and its address. pages.js has what the extension's pages share.

localize();

// {url, text, on, state: "" | "sent" | "failed", row, box}, in the page's order.
let links = [];
let hidden = false; // the links of a private window
let sending = false;

const shown = () => links.filter((l) => !l.row.hidden && l.state !== "sent");
const ticked = () => links.filter((l) => l.on && l.state !== "sent");

function count() {
  const n = ticked().length;
  $("add").disabled = sending || !n;
  const rows = shown();
  const on = rows.filter((l) => l.on).length;
  $("all").checked = on > 0 && on === rows.length;
  $("all").indeterminate = on > 0 && on < rows.length;
  if (sending) return;
  const sent = links.filter((l) => l.state === "sent").length;
  const failed = links.filter((l) => l.state === "failed").length;
  const said = [t("links_count", String(n), String(links.length - sent))];
  if (sent) said.push(t("links_sent", String(sent)));
  if (failed) said.push(t("links_failed", String(failed)));
  $("count").textContent = said.join(" ");
}

function rowOf(l) {
  const row = document.createElement("li");
  const label = document.createElement("label");
  const box = document.createElement("input");
  box.type = "checkbox";
  box.checked = l.on;
  box.addEventListener("change", () => {
    l.on = box.checked;
    count();
  });
  const words = document.createElement("span");
  words.className = "link-text";
  words.dir = "auto";
  words.textContent = l.text || l.url;
  const address = document.createElement("span");
  address.className = "link-url";
  address.dir = "ltr";
  address.textContent = l.url;
  label.append(box, words, address);
  row.append(label);
  return Object.assign(l, { row, box, state: "" });
}

// Those with every word typed, in the text or the address.
function search() {
  const words = $("search").value.toLowerCase().split(/\s+/).filter(Boolean);
  for (const l of links) {
    const text = `${l.text} ${l.url}`.toLowerCase();
    l.row.hidden = !words.every((w) => text.includes(w));
  }
  count();
}

function mark(l, state) {
  l.state = state;
  l.row.className = state;
  if (state !== "sent") return;
  l.on = false;
  l.box.checked = false;
  l.box.disabled = true;
}

// The ticked ones added there, a few at a time, then its main queue started.
const AT_ONCE = 4;
async function add() {
  if (sending) return;
  const todo = ticked();
  if (!todo.length) return;
  sending = true;
  let done = 0;
  count();
  const next = todo.values();
  const one = async () => {
    for (const l of next) {
      const r = await ask({ type: "links-add", url: l.url, private: hidden });
      mark(l, r && r.ok ? "sent" : "failed");
      done += 1;
      $("count").textContent = t("links_sending", String(done), String(todo.length));
    }
  };
  await Promise.all(Array.from({ length: AT_ONCE }, one));
  if (todo.some((l) => l.state === "sent")) await ask({ type: "links-start" });
  sending = false;
  count();
}

$("search").addEventListener("input", search);
$("all").addEventListener("change", () => {
  const on = $("all").checked;
  for (const l of shown()) {
    l.on = on;
    l.box.checked = on;
  }
  count();
});
$("add").addEventListener("click", add);

async function open() {
  const r = await ask({ type: "links-list", id: location.hash.slice(1) });
  const ok = Boolean(r && r.ok && r.to);
  $("title").textContent = ok ? t("links_title", r.to) : t("name");
  document.title = $("title").textContent;
  $("gone").hidden = ok;
  $("pick").hidden = !ok;
  if (ok) {
    hidden = Boolean(r.private);
    links = r.links.map(rowOf);
    $("list").append(...links.map((l) => l.row));
    count();
  }
  ready();
}
open();
