// Icon Builder UI. Geometry, files and the node graph live in the Rust core;
// this file draws them and turns input into core commands (one `call`).
//
// Canvas first: the user creates canvases, draws shapes on them with the
// toolbar, and every shape shows up as its own node below. Wiring nodes into
// Subtract / Union combines them; whatever isn't wired into another node is
// drawn on its canvas.
const { invoke } = window.__TAURI__.core;
const NS = "http://www.w3.org/2000/svg";
const $ = (id) => document.getElementById(id);
const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));
const el = (tag, attrs = {}, parent) => {
  const n = document.createElementNS(NS, tag);
  for (const [k, v] of Object.entries(attrs)) n.setAttribute(k, v);
  if (parent) parent.appendChild(n);
  return n;
};
const html = (s) => { const t = document.createElement("template"); t.innerHTML = s.trim(); return t.content.firstElementChild; };
const fmt = (v) => String(Math.round(v * 100) / 100);
const ZOOM_MIN = 0.25, ZOOM_MAX = 256;
const svgIcon = (body) => `<svg viewBox="0 0 24 24">${body}</svg>`;
const ICON = {
  move: svgIcon(`<path d="M5 3l14 7-6 2-2 6z"/>`),
  frame: svgIcon(`<path d="M8 3v18M16 3v18M3 8h18M3 16h18"/>`),
  rect: svgIcon(`<rect x="4" y="4" width="16" height="16" rx="2"/>`),
  line: svgIcon(`<path d="M5 19L19 5"/>`),
  ellipse: svgIcon(`<circle cx="12" cy="12" r="8"/>`),
  polygon: svgIcon(`<path d="M12 4l8.5 15h-17z"/>`),
  pen: svgIcon(`<path d="M12 19l7-7 3 3-7 7z"/><path d="M18 13l-1.5-7.5L2 2l3.5 14.5L13 18z"/><path d="M2 2l7.6 7.6"/><circle cx="11" cy="11" r="2"/>`),
  path: svgIcon(`<path d="M4 18C4 9 20 15 20 6"/><circle cx="4" cy="18" r="1.5"/><circle cx="20" cy="6" r="1.5"/>`),
  instance: svgIcon(`<path d="M12 3l4 4-4 4-4-4zM12 13l4 4-4 4-4-4zM7 8l4 4-4 4-4-4zM17 8l4 4-4 4-4-4z"/>`),
  subtract: svgIcon(`<circle cx="9" cy="12" r="6"/><path d="M15 7.5A6 6 0 1 1 15 16.5"/>`),
  union: svgIcon(`<circle cx="9" cy="12" r="6"/><circle cx="15" cy="12" r="6"/>`),
  eye: svgIcon(`<path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/>`),
  eyeOff: svgIcon(`<path d="M3 3l18 18"/><path d="M10.6 5.1A10 10 0 0 1 12 5c6.5 0 10 7 10 7a17 17 0 0 1-2.6 3.4M6.6 6.6A17 17 0 0 0 2 12s3.5 7 10 7a9.7 9.7 0 0 0 5.4-1.6"/>`),
  canvas: svgIcon(`<rect x="4" y="4" width="16" height="16" rx="1"/>`),
  cloner: svgIcon(`<rect x="3" y="3" width="11" height="11" rx="2"/><path d="M17 7h2a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H9a2 2 0 0 1-2-2v-2"/>`),
  isometric: svgIcon(`<path d="M12 3l9 5-9 5-9-5z"/><path d="M3 8v8l9 5 9-5V8"/><path d="M12 13v8"/>`),
  symmetry: svgIcon(`<path d="M12 3v18" stroke-dasharray="2 2"/><path d="M9 6L4 12l5 6z"/><path d="M15 6l5 6-5 6z"/>`),
  group: svgIcon(`<rect x="3" y="3" width="18" height="18" rx="2" stroke-dasharray="3 3"/><rect x="7" y="7" width="5" height="5" rx="1"/><rect x="12" y="12" width="5" height="5" rx="1"/>`),
};
const KIND_ICON = { rect: ICON.rect, ellipse: ICON.ellipse, line: ICON.line, polygon: ICON.polygon, path: ICON.path, instance: ICON.instance, subtract: ICON.subtract, union: ICON.union, cloner: ICON.cloner, isometric: ICON.isometric, group: ICON.group, symmetry: ICON.symmetry };
const KIND_COLOR = { shape: "var(--c-input)", instance: "var(--c-out)", boolean: "var(--c-op)", cloner: "#f5a623", isometric: "#f5a623", group: "#8e8e93", symmetry: "#f5a623" };
const opInputs = (n) => (n.type === "group" ? [...childrenOf(n.id).map((id) => node(id)?.name ?? "?"), "Add"] : n.type === "boolean" ? (n.op === "subtract" ? ["Base", "Cutter"] : ["A", "B"]) : ["Input"]);
// The three node types; each picks its mode inside the node.
const NODE_TYPES = [
  { kind: "boolean", name: "Boolean", icon: () => ICON.subtract, extra: { op: "subtract" } },
  { kind: "cloner", name: "Cloner", icon: () => ICON.cloner, extra: { mode: "linear" } },
  { kind: "isometric", name: "Isometric", icon: () => ICON.isometric, extra: { face: "top" } },
  { kind: "symmetry", name: "Symmetry", icon: () => ICON.symmetry, extra: { mode: "left-right" } },
  { kind: "group", name: "Group", icon: () => ICON.group, extra: {} },
];
const TOOLS = [
  { id: "move", name: "Move", key: "V", icon: ICON.move },
  { sep: true },
  { id: "rect", name: "Rectangle", key: "R", icon: ICON.rect },
  { id: "line", name: "Line", key: "L", icon: ICON.line },
  { id: "ellipse", name: "Ellipse", key: "O", icon: ICON.ellipse },
  { id: "polygon", name: "Polygon", key: "Y", icon: ICON.polygon },
  { sep: true },
  { id: "pen", name: "Pen", key: "P", icon: ICON.pen },
];

// ---------- state ----------

let P = null;               // project view from the core (+ P.file)
let native = false;         // in the app (native dialogs) vs the browser harness
let view = { x: 0, y: 0, z: 1 };    // board: screen = world * z + (x, y); world unit = canvas px
let gview = { x: 20, y: 20, z: 1 }; // node editor
let tool = "move";
let active = null;          // active canvas id
let canvasSel = false;      // the active canvas itself is selected
let sel = [];               // selected node ids (board, layers and graph share it)
let selEdge = null;
let area = "board";         // where keyboard input goes: "board" | "nodes"
let leftTab = localStorage.getItem("icon-builder.leftTab") || "canvases";
let space = false;
let wheelZoom = localStorage.getItem("icon-builder.wheelZoom") === "1";
let drag = null;
let pen = null;             // { canvas, points, cursor } while drawing with the pen
let editPath = null;        // node id of the path whose points are being edited
let selAnchor = null;
let clip = null;            // copied node ids
let graphFor = null;        // canvas the node editor was last fitted to
let scope = null;           // group entered with a double-click: clicks pick its members
let trail = [];             // what's open, outermost first: { icon } or { asset }, with back = the view to return to. Empty = the grid of icons.
let gridCols = Math.min(12, Math.max(3, +localStorage.getItem("icon-builder.cols") || 6));

let onion = localStorage.getItem("icon-builder.onion") === "1"; // show an icon that uses the asset, faintly, behind it
let onionHost = null;       // which icon the onion shows

const S = () => P.settings.size;
const canvas = (id = active) => P.canvases.find((c) => c.id === id);
const node = (id) => P.nodes.find((n) => n.id === id);
const isLeaf = (n) => n && (n.type === "shape" || n.type === "instance");
const kindOf = (n) => (n.type === "shape" ? n.geom.shape : n.type);
const thumb = (id) => P.thumbs[id] || "";

// With nothing open, the icons show as a grid. Opening one (or an asset)
// puts it alone on the board, at 0, 0.
const levelOf = (t) => t.icon ?? t.asset;
const inGrid = () => !trail.length;
const curAsset = () => { const t = trail[trail.length - 1]; return t && t.asset != null ? t.asset : null; };
function levelCanvases() {
  const ok = (t) => P.all.some((c) => c.id === levelOf(t) && c.asset === (t.asset != null));
  while (trail.length && !ok(trail[trail.length - 1])) trail.pop();
  P.icons = P.all.filter((c) => !c.asset).map((c) => ({ ...c, x: 0, y: 0 }));
  const t = trail[trail.length - 1];
  P.canvases = t ? P.all.filter((c) => c.id === levelOf(t)).map((c) => ({ ...c, x: 0, y: 0 })) : P.icons;
}
const anyCanvas = (id) => P.all.find((c) => c.id === id);
const assetOf = (id) => P.assets.find((a) => a.id === id);

async function api(cmd, args = {}) {
  try {
    const r = await invoke("call", { cmd, args });
    if (r && r.view) { P = r.view; P.all = P.canvases; levelCanvases(); return r.ret; }
    return r;
  } catch (e) {
    toast(String(e.message ?? e));
    throw e;
  }
}
async function run(cmd, args) {
  const ret = await api(cmd, args);
  renderAll();
  return ret;
}

// ---------- graph helpers ----------

function childrenOf(id) { return P.edges.filter((e) => e.to === id).sort((a, b) => a.port - b.port).map((e) => e.from); }
function leavesUnder(ids, out = new Set()) {
  for (const id of ids) {
    const n = node(id);
    if (!n) continue;
    if (isLeaf(n)) out.add(id); else leavesUnder(childrenOf(id), out);
  }
  return out;
}
function rootOf(id) { const e = P.edges.find((x) => x.from === id); return e ? rootOf(e.to) : id; }
function rootsOf(ids) { return [...new Set(ids.map(rootOf))]; }
const parentOf = (id) => P.edges.find((x) => x.from === id)?.to;
function chainOf(id) { const out = [id]; let p; while ((p = parentOf(out[out.length - 1])) !== undefined) out.push(p); return out; }
// What a click on a shape picks: the outermost group around it (inside the
// entered group, if the shape is in it), else the shape itself.
// A click picks the whole composition (the top node over the shape); once
// you've stepped into a node, it picks the part right under that node.
function pickTarget(leaf, sc = scope) {
  const chain = chainOf(leaf);
  const i = sc == null ? -1 : chain.indexOf(sc);
  if (i > 0) return chain[i - 1];
  if (i === 0) return leaf;
  return chain[chain.length - 1];
}
// ⌘-click: one level further down toward the shape under the pointer.
function deeperTarget(leaf) {
  const chain = chainOf(leaf);
  for (const s of sel) {
    const i = chain.indexOf(s);
    if (i > 0) return chain[i - 1];
    if (i === 0) return leaf;
  }
  return pickTarget(leaf);
}
// Members of closed groups are folded away in the node editor.
function foldedNodes() {
  const out = new Set();
  const walk = (id) => childrenOf(id).forEach((k) => { if (!out.has(k)) { out.add(k); walk(k); } });
  P.nodes.filter((n) => n.type === "group" && !n.open).forEach((n) => walk(n.id));
  return out;
}
async function groupSel() {
  if (!sel.length) return;
  try {
    const g = await api("group", { ids: sel });
    sel = [g];
    if (scope != null && !chainOf(g).includes(scope)) scope = null;
    renderAll();
    toast("Grouped · ⇧⌘G ungroups");
  } catch (err) { toast(String(err)); }
}
async function ungroupSel() {
  const groups = sel.filter((id) => node(id)?.type === "group");
  if (!groups.length) return;
  const out = [];
  try {
    for (const g of groups) out.push(...(await api("ungroup", { id: g })));
  } catch (err) { toast(String(err)); }
  if (groups.includes(scope)) scope = null;
  sel = out.length ? out : sel.filter((id) => node(id));
  renderAll();
}
function boxOf(c, ids) {
  let b = null;
  for (const id of ids) {
    const lb = c.boxes.find((x) => x.node === id);
    if (!lb) continue;
    const r = lb.bbox;
    if (!b) b = { ...r };
    else {
      const x1 = Math.max(b.x + b.w, r.x + r.w), y1 = Math.max(b.y + b.h, r.y + r.h);
      b.x = Math.min(b.x, r.x); b.y = Math.min(b.y, r.y); b.w = x1 - b.x; b.h = y1 - b.y;
    }
  }
  return b;
}
// Box of the selection: operations use what they draw, shapes their own box.
function selBox(c, ids = sel) {
  const parts = ids.flatMap((id) => (c.boxes.some((b) => b.node === id) ? [id] : [...leavesUnder([id])]));
  return boxOf(c, parts);
}
function findLayer(list, id) {
  for (const l of list) { if (l.node === id) return l; const f = findLayer(l.children, id); if (f) return f; }
  return null;
}

// ---------- render all ----------

function renderAll() {
  if (scope != null && (!node(scope) || isLeaf(node(scope)))) scope = null;
  if (active && !canvas(active)) { active = null; canvasSel = false; }
  if (!active && P.canvases.length) active = P.canvases[0].id;
  sel = sel.filter((id) => node(id) && node(id).canvas === active);
  if (editPath && (!node(editPath) || kindOf(node(editPath)) !== "path")) { editPath = null; selAnchor = null; }
  if (selEdge && !P.edges.some((e) => e.id === selEdge)) selEdge = null;
  $("undo").disabled = !P.can_undo;
  $("redo").disabled = !P.can_redo;
  if (P.file && !$("file-name").closest(".filebox").querySelector("input")) $("file-name").textContent = P.file.name;
  document.title = `${P.file?.name ?? "Icon Builder"} · Icon Builder`;
  const n = P.icons.length;
  $("doc-title").textContent = `${n} icon${n === 1 ? "" : "s"} · ${S()}px · stroke ${P.settings.stroke} · radius ${P.settings.radius}`;
  $("center").classList.toggle("grid-mode", inGrid());
  // On the grid, the board floats over the focused cell, so its icon is edited in place.
  if (inGrid() && board.parentElement !== $("glyphs")) $("glyphs").appendChild(board);
  if (!inGrid() && board.parentElement !== $("center")) $("center").insertBefore(board, $("split"));
  $("zoom-btn").style.visibility = inGrid() ? "hidden" : "";
  if (inGrid() && area === "board") area = "grid";
  renderBoard();
  renderCrumbs();
  renderLeft();
  renderGraph();
  renderInspector();
  renderToolbar();
}

// ---------- editing assets ----------

const backState = () => ({ view: { ...view }, gview: { ...gview }, active, sel: [...sel], scope, canvasSel, graphFor, scroll: $("gscroll").scrollTop });

// Opens one icon alone for editing; Esc or the breadcrumb goes back to the grid.
function enterIcon(id, select = []) {
  if (!P.icons.some((c) => c.id === id)) return;
  trail = [{ icon: id, back: backState() }];
  levelCanvases();
  active = id; sel = select.filter((n) => node(n)?.canvas === id); scope = null; canvasSel = !sel.length; selEdge = null; area = "board"; graphFor = undefined;
  renderAll();
  zoomToRect(0, 0, S(), S());
}

function enterAsset(id) {
  if (!assetOf(id)) return;
  if (pen) finishPen();
  if (editPath) exitPathEdit();
  trail.push({ asset: id, back: backState() });
  levelCanvases();
  active = id; sel = []; scope = null; canvasSel = true; selEdge = null; area = "board";
  const icons = assetOf(id).icons;
  if (!icons.includes(onionHost)) onionHost = icons[0] ?? null;
  renderAll();
  zoomToRect(0, 0, S(), S());
}

// Back to `depth` levels in (0 = the icons), where you left off.
function leaveAsset(depth = trail.length - 1) {
  if (depth < 0 || depth >= trail.length) return;
  const back = trail[depth].back;
  const opened = depth === 0 ? trail[0].icon : null;
  trail = trail.slice(0, depth);
  levelCanvases();
  ({ active, scope, canvasSel, graphFor } = back);
  sel = back.sel.filter((id) => node(id));
  // Back on the grid, the icon you were in is the focused one.
  if (opened != null) { active = opened; sel = []; canvasSel = true; scope = null; }
  view = { ...back.view }; gview = { ...back.gview };
  selEdge = null; pen = null; editPath = null;
  renderAll();
  if (inGrid()) { $("gscroll").scrollTop = back.scroll; renderGrid(true); if (active) revealIcon(active); $("gscroll").focus({ preventScroll: true }); }
  else { applyView(); applyGraphView(); drawWires(); }
}

// From inside an asset, straight to one of the icons that use it.
function goToIcon(cid) {
  leaveAsset(0);
  enterIcon(cid);
}

// The map from the asset's canvas onto an icon that draws it (through
// other assets too), so the onion lines up.
function mapInto(host, asset, seen = new Set()) {
  if (seen.has(host)) return null;
  seen.add(host);
  for (const n of P.nodes) {
    if (n.canvas !== host || n.type !== "instance") continue;
    const m = { a: n.m[0], b: n.m[1], c: n.m[2], d: n.m[3], e: n.m[4], f: n.m[5] };
    if (n.asset === asset) return m;
    const inner = mapInto(n.asset, asset, seen);
    if (inner) return mul(m, inner);
  }
  return null;
}

function renderCrumbs() {
  const bar = $("crumbs"), strip = $("usedin");
  bar.replaceChildren(); strip.replaceChildren();
  bar.hidden = !trail.length;
  strip.hidden = curAsset() == null;
  board.classList.toggle("in-asset", curAsset() != null);
  if (!trail.length) return;
  const root = html(`<button class="crumb">${ICON.frame.replace("<svg", '<svg class="gi"')}Icons</button>`);
  root.onclick = () => leaveAsset(0);
  bar.appendChild(root);
  trail.forEach((t, i) => {
    bar.appendChild(html(`<span class="crumb-sep">›</span>`));
    const last = i === trail.length - 1;
    const name = t.icon != null ? anyCanvas(t.icon)?.name : assetOf(t.asset)?.name;
    const b = html(`<button class="crumb ${last ? "here" : ""}">${t.icon != null ? "" : `<span class="ico">${ICON.instance}</span>`}${esc(name ?? "?")}</button>`);
    if (!last) b.onclick = () => leaveAsset(i + 1);
    bar.appendChild(b);
  });
  const done = html(`<button class="crumb-done" title="Back (Esc)">Done</button>`);
  done.onclick = () => leaveAsset();
  bar.appendChild(done);

  const a = assetOf(curAsset());
  if (!a) return;
  const head = html(`<div class="ui-head"><span>Used in ${a.icons.length} icon${a.icons.length === 1 ? "" : "s"}</span>
    <label class="onion-t" title="Show an icon that uses this asset, faintly, behind it"><input type="checkbox" ${onion ? "checked" : ""}/> Onion</label></div>`);
  head.querySelector("input").onchange = (e) => { onion = e.target.checked; localStorage.setItem("icon-builder.onion", onion ? "1" : "0"); renderBoard(); };
  strip.appendChild(head);
  const row = html(`<div class="ui-row"></div>`);
  if (!a.icons.length) row.appendChild(html(`<div class="ui-none">Not placed on any icon yet.</div>`));
  for (const cid of a.icons) {
    const c = anyCanvas(cid);
    if (!c) continue;
    const t = html(`<div class="ui-tile ${onion && cid === onionHost ? "on" : ""}" title="${esc(c.name)} · click to use as onion · double-click to go there"><div class="th">${c.svg}</div><div class="nm">${esc(c.name)}</div></div>`);
    t.onclick = () => { onionHost = cid; onion = true; localStorage.setItem("icon-builder.onion", "1"); renderBoard(); renderCrumbs(); };
    t.ondblclick = () => goToIcon(cid);
    row.appendChild(t);
  }
  strip.appendChild(row);
}

// ---------- board ----------

function drawElements(g, elements) {
  for (const e of elements) {
    if (e.type === "rect") el("rect", { x: e.x, y: e.y, width: e.w, height: e.h, rx: e.rx }, g);
    else if (e.type === "circle") el("circle", { cx: e.cx, cy: e.cy, r: e.r }, g);
    else el("path", { d: e.d }, g);
  }
}

function strokeAttrs() {
  const st = P.settings;
  return { stroke: st.color === "currentColor" ? "currentColor" : st.color, "stroke-width": st.stroke, "stroke-linecap": st.linecap, "stroke-linejoin": st.linejoin };
}

function renderBoard() {
  const world = $("world");
  world.replaceChildren();
  if (inGrid()) renderGrid(true);
  const s = S();
  const lit = leavesUnder(sel);
  for (const c of inGrid() ? [canvas()].filter(Boolean) : P.canvases) {
    const wrap = document.createElement("div");
    wrap.className = "cv" + (c.id === active ? " active" : "") + (c.id === active && canvasSel ? " sel" : "");
    wrap.dataset.id = c.id;
    const label = html(`<div class="label"><span class="nm">${esc(c.name)}</span></div>`);
    label.addEventListener("pointerdown", (e) => e.stopPropagation());
    label.addEventListener("dblclick", () => renameInline(label.querySelector(".nm"), c.name, (v) => run("rename_canvas", { canvas: c.id, name: v })));
    label.addEventListener("contextmenu", (e) => { e.preventDefault(); e.stopPropagation(); selectCanvas(c.id, true); canvasMenu(e, c); });
    wrap.appendChild(label);
    const svg = el("svg", { class: "canvas", viewBox: `0 0 ${s} ${s}` }, wrap);
    el("g", { class: "grid" }, svg);
    el("g", { class: "keylines" }, svg);
    if (c.asset && onion && c.id === curAsset()) {
      const host = anyCanvas(onionHost), m = host && mapInto(host.id, c.id);
      const im = m && inv(m);
      if (im) {
        const g = el("g", { class: "onion", transform: `matrix(${im.a} ${im.b} ${im.c} ${im.d} ${im.e} ${im.f})`, ...strokeAttrs() }, svg);
        for (const item of host.render) drawElements(g, item.elements);
      }
    }
    const shapes = el("g", { class: "shapes", ...strokeAttrs() }, svg);
    for (const item of c.render) {
      const g = el("g", {}, shapes);
      g.dataset.id = item.shape;
      const hit = el("g", { class: "hit" }, g);
      drawElements(hit, item.elements);
      drawElements(g, item.elements);
      if (c.id === active && lit.has(item.shape)) {
        g.classList.add("lit");
        if (P.settings.color !== "currentColor") g.setAttribute("stroke", "currentColor");
      }
    }
    world.appendChild(wrap);
  }
  board.classList.toggle("drawing", tool !== "move");
  if (inGrid()) syncGridBoard(); else applyView();
}

function decorate(wrap, cell) {
  // Pixel grid and keylines only when there's room to see them.
  const svg = wrap.querySelector("svg.canvas");
  const s = S();
  const grid = svg.querySelector(".grid"), keys = svg.querySelector(".keylines");
  const want = cell >= 6 ? "on" : "off";
  if (grid.dataset.state === want + s) return;
  grid.dataset.state = want + s;
  grid.replaceChildren();
  keys.replaceChildren();
  if (want === "off") return;
  for (let k = 1; k < s; k++) {
    el("line", { x1: k, y1: 0, x2: k, y2: s }, grid);
    el("line", { x1: 0, y1: k, x2: s, y2: k }, grid);
  }
  const u = s / 24;
  el("rect", { x: 2 * u, y: 2 * u, width: 20 * u, height: 20 * u }, keys);
  el("circle", { cx: 12 * u, cy: 12 * u, r: 10 * u }, keys);
}

function applyView() {
  const s = S();
  for (const wrap of $("world").querySelectorAll(".cv")) {
    const c = canvas(+wrap.dataset.id);
    wrap.style.left = view.x + c.x * view.z + "px";
    wrap.style.top = view.y + c.y * view.z + "px";
    wrap.style.width = wrap.style.height = s * view.z + "px";
    decorate(wrap, view.z);
  }
  $("world").style.setProperty("--hitw", String(Math.max(P.settings.stroke, 12 / view.z)));
  $("zoom-btn").firstChild.textContent = Math.round(view.z * 100) + "%";
  drawOverlay();
}

const toScreen = (c, x, y) => ({ x: view.x + (c.x + x) * view.z, y: view.y + (c.y + y) * view.z });
function toWorld(cx, cy) { const r = board.getBoundingClientRect(); return { x: (cx - r.left - view.x) / view.z, y: (cy - r.top - view.y) / view.z }; }
function canvasAt(w) {
  const s = S();
  if (inGrid()) { const c = canvas(); return c && w.x >= 0 && w.x <= s && w.y >= 0 && w.y <= s ? c : null; }
  for (let i = P.canvases.length - 1; i >= 0; i--) {
    const c = P.canvases[i];
    if (w.x >= c.x && w.x <= c.x + s && w.y >= c.y && w.y <= c.y + s) return c;
  }
  return null;
}
const snapStep = (e) => (e && (e.metaKey || e.ctrlKey) ? 0.25 : 1);
const snap = (v, e) => { const k = snapStep(e); return Math.round(v / k) * k; };

// A group with the canvas's coordinate system, for previews in the overlay.
function canvasGroup(ov, c) {
  const o = toScreen(c, 0, 0);
  return el("g", { transform: `translate(${o.x} ${o.y}) scale(${view.z})` }, ov);
}

function drawOverlay() {
  const ov = $("overlay");
  ov.replaceChildren();
  const c = canvas();
  // Drawing preview.
  if (drag?.kind === "draw" && drag.geom) {
    const dc = canvas(drag.canvas);
    const g = canvasGroup(ov, dc);
    g.setAttribute("class", "preview");
    Object.entries(strokeAttrs()).forEach(([k, v]) => g.setAttribute(k, v));
    g.setAttribute("stroke", "var(--accent)");
    drawElements(g, previewElements(drag.geom));
  }
  if (drag?.kind === "marquee" && drag.rect) {
    const r = drag.rect;
    el("rect", { class: "marquee", x: Math.min(r.x0, r.x1), y: Math.min(r.y0, r.y1), width: Math.abs(r.x1 - r.x0), height: Math.abs(r.y1 - r.y0) }, ov);
  }
  if (pen) return drawPenOverlay(ov);
  if (editPath) return drawPathEditor(ov);
  if (c && scope != null && node(scope)?.canvas === c.id) {
    const sb = selBox(c, [scope]);
    if (sb) {
      const pad = P.settings.stroke / 2 + 1;
      const o = toScreen(c, sb.x - pad, sb.y - pad);
      el("rect", { class: "scope", x: o.x + 0.5, y: o.y + 0.5, width: (sb.w + 2 * pad) * view.z, height: (sb.h + 2 * pad) * view.z }, ov);
    }
  }
  if (c && sel.length === 1 && !drag?.kind?.startsWith("draw")) { drawClonerHandles(ov, c); drawSymmetryHandles(ov, c); }
  if (!c || !sel.length) return;
  const b = selBox(c);
  if (!b) return;
  const pad = P.settings.stroke / 2;
  const o = toScreen(c, b.x - pad, b.y - pad);
  const r = { x: o.x, y: o.y, w: (b.w + 2 * pad) * view.z, h: (b.h + 2 * pad) * view.z };
  const single = sel.length === 1 && isLeaf(node(sel[0])) ? node(sel[0]) : null;
  if (single && kindOf(single) === "line") {
    // Lines get their two ends as handles.
    const g = single.geom;
    el("line", { class: "box", x1: toScreen(c, g.x1, g.y1).x, y1: toScreen(c, g.x1, g.y1).y, x2: toScreen(c, g.x2, g.y2).x, y2: toScreen(c, g.x2, g.y2).y, stroke: "var(--accent)" }, ov);
    for (const end of [1, 2]) {
      const p = toScreen(c, g["x" + end], g["y" + end]);
      const h = el("rect", { class: "handle", x: p.x - 3.5, y: p.y - 3.5, width: 7, height: 7 }, ov);
      h.style.cursor = "move";
      h.addEventListener("pointerdown", (e) => startLineEnd(e, single, end));
    }
    return;
  }
  el("rect", { class: "box", x: r.x + 0.5, y: r.y + 0.5, width: r.w, height: r.h }, ov);
  const hs = 7;
  const pts = { nw: [0, 0], n: [0.5, 0], ne: [1, 0], e: [1, 0.5], se: [1, 1], s: [0.5, 1], sw: [0, 1], w: [0, 0.5] };
  const lock = false;
  // Just outside each corner the pointer turns: drag there to rotate.
  if (!lock) {
    for (const [k, [fx, fy]] of Object.entries(pts)) {
      if (k.length === 1) continue;
      const cx = r.x + fx * r.w + (fx ? 7 : -7), cy = r.y + fy * r.h + (fy ? 7 : -7);
      const z = el("circle", { class: "rotzone", cx, cy, r: 11 }, ov);
      z.style.cursor = ROTATE_CURSOR;
      z.addEventListener("pointerdown", (e) => startXf(e, "rotate", b));
    }
  }
  for (const [k, [fx, fy]] of Object.entries(pts)) {
    if (k.length === 1 && (lock || r.w < 40 || r.h < 40)) continue;
    const h = el("rect", { class: "handle", x: r.x + fx * r.w - hs / 2 + 0.5, y: r.y + fy * r.h - hs / 2 + 0.5, width: hs, height: hs }, ov);
    h.style.cursor = { n: "ns-resize", s: "ns-resize", e: "ew-resize", w: "ew-resize", nw: "nwse-resize", se: "nwse-resize", ne: "nesw-resize", sw: "nesw-resize" }[k];
    h.addEventListener("pointerdown", (e) => startXf(e, k, b, lock));
  }
  const t = drag?.kind === "xf" && drag.handle === "rotate" ? `${fmt(drag.deg ?? 0)}°` : `${fmt(b.w)} × ${fmt(b.h)}`;
  const tw = t.length * 5.6 + 10;
  el("rect", { class: "size", x: r.x + r.w / 2 - tw / 2, y: r.y + r.h + 6, width: tw, height: 16, rx: 3 }, ov);
  el("text", { class: "size-t", x: r.x + r.w / 2, y: r.y + r.h + 14 }, ov).textContent = t;
}

// ---------- cloner handles ----------

// The Cloner that the selection is (or sits inside), and its input's center.
function clonerFor(id) {
  const cl = chainOf(id).map(node).find((n) => n?.type === "cloner");
  if (!cl) return null;
  const input = childrenOf(cl.id)[0];
  const c = canvas();
  if (input === undefined || !c) return null;
  const b = selBox(c, [input]);
  if (!b) return null;
  return { cl, o: { x: b.x + b.w / 2, y: b.y + b.h / 2 } };
}

function drawClonerHandles(ov, c) {
  const f = clonerFor(sel[0]);
  if (!f) return;
  const { cl, o } = f;
  const S0 = toScreen(c, o.x, o.y);
  const knob = (wx, wy, which, title) => {
    const p = toScreen(c, wx, wy);
    el("line", { class: "clguide", x1: S0.x, y1: S0.y, x2: p.x, y2: p.y }, ov);
    const h = el("rect", { class: "clhandle", x: p.x - 5, y: p.y - 5, width: 10, height: 10, rx: 2, transform: `rotate(45 ${p.x} ${p.y})` }, ov);
    el("title", {}, h).textContent = title;
    h.addEventListener("pointerdown", (e) => startClonerDrag(e, cl, which, o));
  };
  if (cl.mode === "grid") {
    knob(o.x + cl.dx, o.y, "x", "Drag: X spacing");
    knob(o.x, o.y + cl.dy, "y", "Drag: Y spacing");
  } else if (cl.mode === "radial") {
    const a = ((cl.start ?? 0) * Math.PI) / 180;
    const vx = o.x - cl.cx, vy = o.y - cl.cy;
    knob(cl.cx + vx * Math.cos(a) - vy * Math.sin(a), cl.cy + vx * Math.sin(a) + vy * Math.cos(a), "start", "Drag: start angle");
    const p = toScreen(c, cl.cx, cl.cy);
    const h = el("circle", { class: "clhandle", cx: p.x, cy: p.y, r: 5 }, ov);
    el("title", {}, h).textContent = "Drag: center";
    h.addEventListener("pointerdown", (e) => startClonerDrag(e, cl, "center", o));
  } else knob(o.x + cl.dx, o.y + cl.dy, "xy", "Drag: offset to the next copy");
}

// Where a Symmetry's mirror lines run.
function symmetryLines(n) {
  if (n.around === "point") return { x0: n.cx, y0: n.cy };
  if (n.around === "shape") {
    const input = childrenOf(n.id)[0], c = canvas();
    const b = input !== undefined && c ? selBox(c, [input]) : null;
    if (b) return { x0: b.x + b.w / 2, y0: b.y + b.h / 2 };
  }
  return { x0: S() / 2, y0: S() / 2 };
}

function drawSymmetryHandles(ov, c) {
  const n = chainOf(sel[0]).map(node).find((x) => x?.type === "symmetry");
  if (!n) return;
  const { x0, y0 } = symmetryLines(n);
  const s = S();
  if (n.mode !== "top-bottom") { const a = toScreen(c, x0, 0), b = toScreen(c, x0, s); el("line", { class: "clguide", x1: a.x, y1: a.y, x2: b.x, y2: b.y }, ov); }
  if (n.mode !== "left-right") { const a = toScreen(c, 0, y0), b = toScreen(c, s, y0); el("line", { class: "clguide", x1: a.x, y1: a.y, x2: b.x, y2: b.y }, ov); }
  // The handle sits on the line, at the canvas edge so it doesn't hide the drawing.
  const hp = n.mode === "top-bottom" ? toScreen(c, 0, y0) : n.mode === "left-right" ? toScreen(c, x0, 0) : toScreen(c, x0, y0);
  const h = el("rect", { class: "clhandle", x: hp.x - 5, y: hp.y - 5, width: 10, height: 10, rx: 2, transform: `rotate(45 ${hp.x} ${hp.y})` }, ov);
  el("title", {}, h).textContent = "Drag: move the mirror line";
  h.addEventListener("pointerdown", (e) => {
    e.stopPropagation(); e.preventDefault();
    drag = { kind: "symmetry", node: n.id, x0, y0, first: true };
    board.setPointerCapture(e.pointerId);
  });
}

function startClonerDrag(e, cl, which, o) {
  e.stopPropagation();
  e.preventDefault();
  drag = { kind: "cloner", node: cl.id, which, o, first: true };
  board.setPointerCapture(e.pointerId);
}

function clonerDrag(e, w) {
  const c = canvas();
  const cl = node(drag.node);
  if (!c || !cl) return;
  const p = { x: snap(w.x - c.x, e), y: snap(w.y - c.y, e) };
  const o = drag.o;
  let params;
  if (drag.which === "xy") {
    let dx = p.x - o.x, dy = p.y - o.y;
    if (e.shiftKey) { if (Math.abs(dx) > Math.abs(dy)) dy = 0; else dx = 0; }
    params = { dx, dy };
  } else if (drag.which === "x") params = { dx: p.x - o.x };
  else if (drag.which === "y") params = { dy: p.y - o.y };
  else if (drag.which === "center") params = { cx: p.x, cy: p.y };
  else {
    const a0 = Math.atan2(o.y - cl.cy, o.x - cl.cx), a1 = Math.atan2(w.y - c.y - cl.cy, w.x - c.x - cl.cx);
    let deg = ((a1 - a0) * 180) / Math.PI;
    deg = ((deg % 360) + 360) % 360;
    deg = e.shiftKey ? Math.round(deg / 15) * 15 : Math.round(deg);
    params = { start: deg };
  }
  const k = JSON.stringify(params);
  if (k !== drag.last) { drag.last = k; push(drag, "set_params", { id: cl.id, params }); }
}

// Elements for a geometry preview (the core renders the real thing).
function previewElements(g) {
  const r = P.settings.radius;
  if (g.shape === "rect") return [{ type: "rect", x: g.x, y: g.y, w: g.w, h: g.h, rx: Math.max(0, Math.min(r, g.w / 2, g.h / 2)) }];
  if (g.shape === "ellipse") return [{ type: "path", d: `M${g.x + g.w / 2} ${g.y}a${g.w / 2} ${g.h / 2} 0 1 1 0 ${g.h}a${g.w / 2} ${g.h / 2} 0 1 1 0 ${-g.h}` }];
  if (g.shape === "line") return [{ type: "path", d: `M${g.x1} ${g.y1}L${g.x2} ${g.y2}` }];
  if (g.shape === "polygon") {
    const raw = [...Array(g.sides)].map((_, i) => { const a = -Math.PI / 2 + (2 * Math.PI * i) / g.sides; return [Math.cos(a), Math.sin(a)]; });
    const xs = raw.map((p) => p[0]), ys = raw.map((p) => p[1]);
    const [mx, Mx, my, My] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
    const pts = raw.map(([x, y]) => `${g.x + ((x - mx) / (Mx - mx)) * g.w} ${g.y + ((y - my) / (My - my)) * g.h}`);
    return [{ type: "path", d: `M${pts.join("L")}Z` }];
  }
  if (g.shape === "path") return [{ type: "path", d: pathD(g.points, g.closed) }];
  return [];
}

function pathD(pts, closed) {
  if (!pts.length) return "";
  let d = `M${pts[0].x} ${pts[0].y}`;
  const seg = (a, b) => (a.ox || a.oy || b.ix || b.iy)
    ? `C${a.x + a.ox} ${a.y + a.oy} ${b.x + b.ix} ${b.y + b.iy} ${b.x} ${b.y}`
    : `L${b.x} ${b.y}`;
  for (let i = 1; i < pts.length; i++) d += seg(pts[i - 1], pts[i]);
  if (closed && pts.length > 2) d += seg(pts[pts.length - 1], pts[0]) + "Z";
  return d;
}

function zoomAt(z, cx, cy) {
  z = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, z));
  const r = board.getBoundingClientRect();
  const px = cx - r.left, py = cy - r.top;
  view.x = px - ((px - view.x) / view.z) * z;
  view.y = py - ((py - view.y) / view.z) * z;
  view.z = z;
  applyView();
}
const boardCenter = () => { const r = board.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; };
const zoomBy = (f) => zoomAt(view.z * f, ...boardCenter());

function zoomToRect(x, y, w, h, maxZ = ZOOM_MAX) {
  const r = board.getBoundingClientRect();
  const pad = 64;
  const z = Math.min(maxZ, Math.max(ZOOM_MIN, Math.min((r.width - pad * 2) / Math.max(w, 1), (r.height - pad * 2 - 50) / Math.max(h, 1))));
  view.z = z;
  view.x = (r.width - w * z) / 2 - x * z;
  view.y = (r.height - 50 - h * z) / 2 - y * z + 8;
  applyView();
}

function zoomFit() {
  if (inGrid()) return;
  if (!P.canvases.length) { view = { x: board.clientWidth / 2, y: board.clientHeight / 2, z: 8 }; return applyView(); }
  const s = S();
  const x0 = Math.min(...P.canvases.map((c) => c.x)), y0 = Math.min(...P.canvases.map((c) => c.y));
  const x1 = Math.max(...P.canvases.map((c) => c.x)) + s, y1 = Math.max(...P.canvases.map((c) => c.y)) + s;
  zoomToRect(x0, y0, x1 - x0, y1 - y0, 24);
}

function zoomSelection() {
  const c = canvas();
  if (!c) return zoomFit();
  const b = sel.length ? selBox(c) : null;
  if (b) zoomToRect(c.x + b.x - 1, c.y + b.y - 1, b.w + 2, b.h + 2);
  else zoomToRect(c.x, c.y, S(), S());
}

// ---------- toolbar ----------

function renderToolbar() {
  const bar = $("toolbar");
  bar.replaceChildren();
  for (const t of TOOLS) {
    if (t.sep) { bar.appendChild(html(`<span class="sep"></span>`)); continue; }
    const b = html(`<button class="${tool === t.id ? "on" : ""}" title="${t.name} (${t.key})">${t.icon}</button>`);
    b.onclick = () => setTool(t.id);
    bar.appendChild(b);
  }
}

function setTool(t) {
  if (pen && t !== "pen") finishPen();
  if (editPath && t !== "move") exitPathEdit();
  tool = t;
  renderToolbar();
  board.classList.toggle("drawing", tool !== "move");
  drawOverlay();
}

// ---------- board input ----------

const board = $("board");

function selectCanvas(id, itself = false) {
  if (active !== id) { sel = []; selEdge = null; scope = null; }
  active = id;
  canvasSel = itself;
  area = "board";
  renderAll();
}

board.addEventListener("pointerdown", async (e) => {
  area = "board";
  closeMenu();
  if (space || e.button === 1) {
    drag = { kind: "pan", sx: e.clientX, sy: e.clientY, vx: view.x, vy: view.y };
    board.classList.add("panning");
    board.setPointerCapture(e.pointerId);
    e.preventDefault();
    return;
  }
  if (e.button !== 0) return;
  if (e.target.closest("#toolbar, #toast, #crumbs, #usedin")) return;
  if (zoomKey) {
    // Z: click zooms in there; Z+⌥ zooms out.
    e.preventDefault();
    zoomAt(view.z * (e.altKey ? 0.5 : 2), e.clientX, e.clientY);
    return;
  }
  const w = toWorld(e.clientX, e.clientY);
  const cv = canvasAt(w);

  if (tool === "pen") return penDown(e, w, cv);
  if (["rect", "line", "ellipse", "polygon"].includes(tool)) {
    if (!cv) { toast("Draw inside a canvas. Press F and click to add one."); return; }
    if (cv.id !== active) { active = cv.id; sel = []; }
    const p = { x: snap(w.x - cv.x, e), y: snap(w.y - cv.y, e) };
    drag = { kind: "draw", tool, canvas: cv.id, start: p, cur: p, geom: null, sx: e.clientX, sy: e.clientY };
    board.setPointerCapture(e.pointerId);
    return;
  }

  // Move tool.
  if (editPath) {
    const g = e.target.closest(".shapes > g");
    if (g && +g.dataset.id === editPath) return;
    exitPathEdit();
  }
  const g = e.target.closest(".shapes > g");
  if (!cv) {
    sel = []; canvasSel = false; selEdge = null; scope = null;
    renderAll();
    return;
  }
  if (cv.id !== active) { sel = []; active = cv.id; }
  canvasSel = false;
  if (!g) {
    if (inGrid()) {
      const now = performance.now(), prev = lastDown;
      lastDown = { t: now, id: "canvas", x: e.clientX, y: e.clientY };
      if (prev && prev.id === "canvas" && now - prev.t < 450 && Math.hypot(e.clientX - prev.x, e.clientY - prev.y) < 6) { lastDown = null; return enterIcon(cv.id); }
    }
    if (!e.shiftKey) sel = [];
    renderAll();
    drag = { kind: "marquee", canvas: cv.id, base: [...sel], rect: { x0: e.clientX - board.getBoundingClientRect().left, y0: e.clientY - board.getBoundingClientRect().top } };
    drag.rect.x1 = drag.rect.x0; drag.rect.y1 = drag.rect.y0;
    board.setPointerCapture(e.pointerId);
    return;
  }
  // pointerdown carries no click count, and the board redraws between the
  // two clicks (so no dblclick event fires): time it here.
  const now = performance.now(), prev = lastDown;
  lastDown = { t: now, id: g.dataset.id, x: e.clientX, y: e.clientY };
  if (!e.shiftKey && prev && prev.id === g.dataset.id && now - prev.t < 450 && Math.hypot(e.clientX - prev.x, e.clientY - prev.y) < 6) {
    lastDown = null;
    boardDoubleClick(g);
    return;
  }
  const leaf = +g.dataset.id;
  if (scope != null && !chainOf(leaf).includes(scope)) scope = null;
  const deep = (e.metaKey || e.ctrlKey) && !e.shiftKey;
  const target = deep ? deeperTarget(leaf) : pickTarget(leaf);
  const covered = [...leavesUnder(sel)].includes(leaf);
  if (e.shiftKey) sel = sel.includes(target) ? sel.filter((x) => x !== target) : [...sel, target];
  else if (deep || !covered) sel = [target];
  selEdge = null;
  renderAll();
  if (!sel.length) return;
  drag = { kind: "move", sx: e.clientX, sy: e.clientY, tx: 0, ty: 0, ax: 0, ay: 0, first: true };
  board.setPointerCapture(e.pointerId);
});

board.addEventListener("pointermove", (e) => {
  if (!drag) {
    if (pen) { pen.cursor = toWorld(e.clientX, e.clientY); pen.alt = e.altKey; drawOverlay(); }
    return;
  }
  const w = toWorld(e.clientX, e.clientY);
  if (drag.kind === "pan") {
    view.x = drag.vx + e.clientX - drag.sx;
    view.y = drag.vy + e.clientY - drag.sy;
    applyView();
  } else if (drag.kind === "move") {
    drag.tx = snap((e.clientX - drag.sx) / view.z, e);
    drag.ty = snap((e.clientY - drag.sy) / view.z, e);
    if (drag.tx !== drag.ax || drag.ty !== drag.ay) {
      const dx = drag.tx - drag.ax, dy = drag.ty - drag.ay;
      drag.ax = drag.tx; drag.ay = drag.ty;
      push(drag, "move_shapes", { ids: sel, dx, dy }, true);
    }
  } else if (drag.kind === "xf") {
    xfMove(drag, e);
  } else if (drag.kind === "resize") {
    const box = resizeBox(drag, e);
    const k = `${box.x},${box.y},${box.w},${box.h}`;
    if (k !== drag.last) { drag.last = k; push(drag, "set_box", { id: drag.node, ...box }); }
  } else if (drag.kind === "line-end") {
    const c = canvas(drag.canvas);
    let p = { x: snap(w.x - c.x, e), y: snap(w.y - c.y, e) };
    const g = { ...drag.geom };
    const other = drag.end === 1 ? { x: g.x2, y: g.y2 } : { x: g.x1, y: g.y1 };
    if (e.shiftKey) p = snap45(other, p);
    g["x" + drag.end] = p.x; g["y" + drag.end] = p.y;
    push(drag, "set_geom", { id: drag.node, geom: g });
  } else if (drag.kind === "draw") {
    const c = canvas(drag.canvas);
    drag.cur = { x: snap(w.x - c.x, e), y: snap(w.y - c.y, e) };
    if (Math.abs(e.clientX - drag.sx) + Math.abs(e.clientY - drag.sy) > 3) drag.moved = true;
    drag.geom = drag.moved ? geomFromDrag(drag.tool, drag.start, drag.cur, e) : null;
    drawOverlay();
  } else if (drag.kind === "marquee") {
    const r = board.getBoundingClientRect();
    drag.rect.x1 = e.clientX - r.left; drag.rect.y1 = e.clientY - r.top;
    const c = canvas(drag.canvas);
    const a = toWorld(Math.min(drag.rect.x0, drag.rect.x1) + r.left, Math.min(drag.rect.y0, drag.rect.y1) + r.top);
    const b = toWorld(Math.max(drag.rect.x0, drag.rect.x1) + r.left, Math.max(drag.rect.y0, drag.rect.y1) + r.top);
    const hits = c.boxes.filter((lb) => {
      const x0 = c.x + lb.bbox.x, y0 = c.y + lb.bbox.y;
      return isLeaf(node(lb.node)) && x0 <= b.x && x0 + lb.bbox.w >= a.x && y0 <= b.y && y0 + lb.bbox.h >= a.y;
    }).map((lb) => pickTarget(lb.node));
    sel = [...new Set([...drag.base, ...hits])];
    renderBoard();
  } else if (drag.kind === "pen") {
    penDrag(e, w);
  } else if (drag.kind === "anchor" || drag.kind === "handle") {
    pathDrag(e, w);
  } else if (drag.kind === "cloner") {
    clonerDrag(e, w);
  } else if (drag.kind === "symmetry") {
    const c = canvas(), n = node(drag.node);
    if (c && n) {
      const p = { x: snap(w.x - c.x, e), y: snap(w.y - c.y, e) };
      const params = { around: "point", cx: n.mode === "top-bottom" ? drag.x0 : p.x, cy: n.mode === "left-right" ? drag.y0 : p.y };
      const k = JSON.stringify(params);
      if (k !== drag.last) { drag.last = k; push(drag, "set_params", { id: n.id, params }); }
    }
  }
});

const snap45 = (o, p) => {
  const dx = p.x - o.x, dy = p.y - o.y;
  const a = Math.round(Math.atan2(dy, dx) / (Math.PI / 4)) * (Math.PI / 4);
  const len = Math.hypot(dx, dy);
  return { x: Math.round((o.x + Math.cos(a) * len) * 4) / 4, y: Math.round((o.y + Math.sin(a) * len) * 4) / 4 };
};

function geomFromDrag(t, a, b, e) {
  if (t === "line") {
    const p = e.shiftKey ? snap45(a, b) : b;
    return { shape: "line", x1: a.x, y1: a.y, x2: p.x, y2: p.y };
  }
  let w = b.x - a.x, h = b.y - a.y;
  if (e.shiftKey) { const m = Math.max(Math.abs(w), Math.abs(h)); w = Math.sign(w || 1) * m; h = Math.sign(h || 1) * m; }
  let x0 = a.x, y0 = a.y;
  if (e.altKey) { x0 = a.x - w; y0 = a.y - h; w *= 2; h *= 2; }
  const box = { x: Math.min(x0, x0 + w), y: Math.min(y0, y0 + h), w: Math.abs(w), h: Math.abs(h) };
  if (t === "polygon") return { shape: "polygon", ...box, sides: 3 };
  return { shape: t, ...box };
}

// Sends the latest step of a drag to the core; the first step opens one
// undo entry, the rest merge into it.
async function push(d, cmd, args) {
  d.next = { cmd, args };
  if (d.busy) return;
  while (d.next) {
    const n = d.next; d.next = null; d.busy = true;
    try { await api(n.cmd, { ...n.args, merge: !d.first }); d.first = false; } catch {}
    d.busy = false;
    renderBoard(); renderInspector();
  }
}

// Resize and rotate whatever is selected (shapes or whole compositions):
// the map goes down to the shapes underneath, so everything stays editable.
const ROTATE_CURSOR = `url("data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><g fill="none" stroke-linecap="round" stroke-linejoin="round"><path d="M6 15a7 7 0 0 1 9-9" stroke="#fff" stroke-width="4"/><path d="M13 3l3 3-3 3M3 13l3 3 3-3" stroke="#fff" stroke-width="4"/><path d="M6 15a7 7 0 0 1 9-9" stroke="#000" stroke-width="1.6"/><path d="M13 3l3 3-3 3M3 13l3 3 3-3" stroke="#000" stroke-width="1.6"/></g></svg>')}") 12 12, crosshair`;
const IDENT = { a: 1, b: 0, c: 0, d: 1, e: 0, f: 0 };
const mul = (m, n) => ({ a: m.a * n.a + m.c * n.b, b: m.b * n.a + m.d * n.b, c: m.a * n.c + m.c * n.d, d: m.b * n.c + m.d * n.d, e: m.a * n.e + m.c * n.f + m.e, f: m.b * n.e + m.d * n.f + m.f });
function inv(m) {
  const det = m.a * m.d - m.b * m.c;
  const a = m.d / det, b = -m.b / det, c = -m.c / det, d = m.a / det;
  return { a, b, c, d, e: -(a * m.e + c * m.f), f: -(b * m.e + d * m.f) };
}
const sameM = (m, n) => ["a", "b", "c", "d", "e", "f"].every((k) => Math.abs(m[k] - n[k]) < 1e-9);

function startXf(e, handle, b0, lock = false) {
  e.stopPropagation(); e.preventDefault();
  area = "board";
  const c = canvas();
  const w = toWorld(e.clientX, e.clientY);
  drag = { kind: "xf", handle, ids: [...sel], b0: { ...b0 }, lock, sx: e.clientX, sy: e.clientY, first: true, want: IDENT, applied: IDENT,
    center: { x: b0.x + b0.w / 2, y: b0.y + b0.h / 2 }, a0: Math.atan2(w.y - c.y - (b0.y + b0.h / 2), w.x - c.x - (b0.x + b0.w / 2)) };
  board.setPointerCapture(e.pointerId);
}

function xfMove(d, e) {
  const c = canvas();
  if (!c) return;
  if (d.handle === "rotate") {
    const w = toWorld(e.clientX, e.clientY);
    let deg = ((Math.atan2(w.y - c.y - d.center.y, w.x - c.x - d.center.x) - d.a0) * 180) / Math.PI;
    deg = ((deg + 540) % 360) - 180;
    deg = e.shiftKey ? Math.round(deg / 15) * 15 : Math.round(deg);
    d.deg = deg;
    const r = (deg * Math.PI) / 180, cs = Math.cos(r), sn = Math.sin(r), p = d.center;
    d.want = { a: cs, b: sn, c: -sn, d: cs, e: p.x - cs * p.x + sn * p.y, f: p.y - sn * p.x - cs * p.y };
  } else {
    const box = resizeBox(d, e);
    const { b0 } = d;
    const sx = b0.w > 1e-9 ? box.w / b0.w : 1, sy = b0.h > 1e-9 ? box.h / b0.h : 1;
    d.want = { a: sx, b: 0, c: 0, d: sy, e: box.x - b0.x * sx, f: box.y - b0.y * sy };
  }
  pushXf(d);
}

async function pushXf(d) {
  if (d.busy) return;
  while (!sameM(d.want, d.applied)) {
    const T = d.want, m = mul(T, inv(d.applied));
    d.busy = true;
    try { await api("transform", { ids: d.ids, m: [m.a, m.b, m.c, m.d, m.e, m.f], merge: !d.first }); d.first = false; d.applied = T; } catch { d.busy = false; return; }
    d.busy = false;
    renderBoard(); renderInspector();
  }
}

function startResize(e, handle, n, lb) {
  e.stopPropagation(); e.preventDefault();
  area = "board";
  drag = { kind: "resize", handle, node: n.id, b0: { ...lb.bbox }, lock: false, sx: e.clientX, sy: e.clientY, first: true };
  board.setPointerCapture(e.pointerId);
}

function startLineEnd(e, n, end) {
  e.stopPropagation(); e.preventDefault();
  drag = { kind: "line-end", node: n.id, end, geom: { ...n.geom }, canvas: n.canvas, first: true };
  board.setPointerCapture(e.pointerId);
}

// New box for a handle drag, opposite side fixed.
function resizeBox(d, e) {
  const { b0, handle } = d;
  const dx = (e.clientX - d.sx) / view.z, dy = (e.clientY - d.sy) / view.z;
  let x0 = b0.x, y0 = b0.y, x1 = b0.x + b0.w, y1 = b0.y + b0.h;
  const cx = b0.x + b0.w / 2, cy = b0.y + b0.h / 2;
  // ⌥ scales from the center: the opposite side mirrors the dragged one.
  const alt = e.altKey;
  if (handle.includes("w")) { x0 = snap(x0 + dx, e); if (alt) x1 = 2 * cx - x0; }
  if (handle.includes("e")) { x1 = snap(x1 + dx, e); if (alt) x0 = 2 * cx - x1; }
  if (handle.includes("n")) { y0 = snap(y0 + dy, e); if (alt) y1 = 2 * cy - y0; }
  if (handle.includes("s")) { y1 = snap(y1 + dy, e); if (alt) y0 = 2 * cy - y1; }
  if (x1 < x0) [x0, x1] = [x1, x0];
  if (y1 < y0) [y0, y1] = [y1, y0];
  let w = x1 - x0, h = y1 - y0;
  const MIN = 0.25;
  if (b0.w > 0 && w < MIN) { w = MIN; if (alt) x0 = cx - w / 2; else if (handle.includes("w")) x0 = b0.x + b0.w - w; }
  if (b0.h > 0 && h < MIN) { h = MIN; if (alt) y0 = cy - h / 2; else if (handle.includes("n")) y0 = b0.y + b0.h - h; }
  x1 = x0 + w; y1 = y0 + h;
  if ((d.lock || e.shiftKey) && b0.w > 0 && b0.h > 0) {
    const ratio = b0.w / b0.h;
    const horiz = handle === "e" || handle === "w", vert = handle === "n" || handle === "s";
    if (horiz || (!vert && w / b0.w >= h / b0.h)) h = w / ratio; else w = h * ratio;
    if (alt) { x0 = cx - w / 2; y0 = cy - h / 2; }
    else {
      if (horiz) y0 = b0.y + b0.h / 2 - h / 2; else if (handle.includes("n")) y0 = y1 - h;
      if (vert) x0 = b0.x + b0.w / 2 - w / 2; else if (handle.includes("w")) x0 = x1 - w;
    }
  }
  return { x: x0, y: y0, w, h };
}

const endDrag = async (e) => {
  const d = drag;
  if (!d) return;
  board.classList.remove("panning");
  if (d.kind === "draw") {
    drag = null;
    let geom = d.geom;
    if (!geom) {
      // A click makes a small shape where it landed.
      const k = Math.max(4, Math.round(S() / 3));
      const p = d.start;
      geom = d.tool === "line" ? { shape: "line", x1: p.x - k / 2, y1: p.y, x2: p.x + k / 2, y2: p.y } : geomFromDrag(d.tool, { x: p.x - k / 2, y: p.y - k / 2 }, { x: p.x + k / 2, y: p.y + k / 2 }, {});
    }
    if (geom.shape !== "line" && (geom.w < 0.5 || geom.h < 0.5)) { drawOverlay(); return; }
    const id = await api("add_shape", { canvas: d.canvas, geom });
    sel = [id]; area = "board";
    // Back to Move after drawing, unless another tool was picked meanwhile.
    if (tool === d.tool) setTool("move");
    renderAll();
    return;
  }
  if (d.kind === "pen") { drag = null; drawOverlay(); return; }
  while (d.busy) await new Promise((r) => setTimeout(r, 8));
  if (drag === d) drag = null;
  renderAll();
};
board.addEventListener("pointerup", endDrag);
board.addEventListener("pointercancel", endDrag);

let lastDown = null;
let zoomKey = false;
function setZoomKey(on, out = false) {
  zoomKey = on;
  board.classList.toggle("zoom-in", on && !out);
  board.classList.toggle("zoom-out", on && out);
}
function boardDoubleClick(g) {
  const leaf = +g.dataset.id;
  const t = sel.length === 1 && chainOf(leaf).includes(sel[0]) ? sel[0] : pickTarget(leaf);
  if (t !== leaf && node(t) && !isLeaf(node(t))) {
    // Step in: clicks now pick what's inside it.
    scope = t;
    sel = [pickTarget(leaf)];
    renderAll();
    return;
  }
  const n = node(leaf);
  if (n && kindOf(n) === "path") enterPathEdit(n.id);
  else if (n && n.type === "instance") enterAsset(n.asset);
}

board.addEventListener("contextmenu", (e) => {
  e.preventDefault();
  if (pen) { finishPen(); return; }
  const w = toWorld(e.clientX, e.clientY);
  const cv = canvasAt(w);
  const g = e.target.closest(".shapes > g");
  if (g && cv) {
    if (cv.id !== active) { active = cv.id; sel = []; }
    const leaf = +g.dataset.id;
    if (scope != null && !chainOf(leaf).includes(scope)) scope = null;
    if (![...leavesUnder(sel)].includes(leaf)) sel = [pickTarget(leaf)];
    canvasSel = false;
    renderAll();
    return selectionMenu(e, leaf);
  }
  if (cv) { selectCanvas(cv.id, true); return canvasMenu(e, cv); }
  showMenu(e.clientX, e.clientY, [
    { label: "Paste", kb: "⌘V", disabled: !clip || !active, action: paste },
  ]);
});

// Puts a Cloner or Isometric node on top of the selection's group.
async function wrap(kind, extra) {
  const root = rootsOf(sel)[0];
  if (root === undefined) return;
  const r = node(root);
  const id = await api("add_op", { canvas: r.canvas, kind, ...extra, x: r.x + 230, y: r.y });
  await api("connect", { from: root, to: id, port: 0, merge: true });
  sel = [id];
  renderAll();
  fitGraph();
}

function modifierItems() {
  if (rootsOf(sel).length !== 1) return [];
  return [
    { label: "Cloner", action: () => wrap("cloner", { mode: "linear" }) },
    { label: "Isometric", action: () => wrap("isometric", { face: "top" }) },
    { label: "Symmetry", action: () => wrap("symmetry", { mode: "left-right" }) },
    { sep: true },
  ];
}

// Swap a source shape for another primitive or an asset; its wiring stays.
function swapItems(leaf) {
  const n = node(leaf);
  if (!n || !isLeaf(n)) return [];
  return [{ label: `Swap shape…`, action: () => swapMenu(n) }];
}
function swapMenu(n) {
  const at = lastMenuAt;
  const prims = [["rect", "Rectangle"], ["ellipse", "Ellipse"], ["polygon", "Triangle"], ["line", "Line"]];
  const items = [{ head: `Swap “${esc(n.name)}” for` }, ...prims.map(([k, l]) => ({ label: l, action: () => run("swap_shape", { id: n.id, shape: k }) }))];
  if (P.assets.length) {
    items.push({ sep: true }, { head: "Assets" });
    for (const a of P.assets) if (a.id !== curAsset()) items.push({ label: esc(a.name), action: () => run("swap_shape", { id: n.id, asset: a.id }) });
  }
  showMenu(at.x, at.y, items);
}

function selectionMenu(e, leaf) {
  const roots = rootsOf(sel);
  const one = sel.length === 1 ? node(sel[0]) : null;
  const items = [];
  const inst = leaf != null && node(leaf)?.type === "instance" ? node(leaf) : one?.type === "instance" ? one : null;
  if (inst) {
    items.push({ label: `Edit asset “${esc(assetOf(inst.asset)?.name ?? "?")}”`, kb: "dbl-click", action: () => enterAsset(inst.asset) });
    items.push({ label: "Detach instance", action: () => detach(inst.id) });
    items.push({ sep: true });
  }
  if (leaf != null) { const sw = swapItems(leaf); if (sw.length) items.push(...sw, { sep: true }); }
  if (roots.length >= 2) {
    items.push({ label: "Boolean", kb: "⌥⌘B", action: () => combine("subtract") });
    items.push({ sep: true });
  }
  items.push(...modifierItems());
  items.push({ label: "Group selection", kb: "⌘G", action: groupSel });
  if (sel.some((id) => node(id)?.type === "group")) items.push({ label: "Ungroup", kb: "⇧⌘G", action: ungroupSel });
  items.push({ sep: true });
  if (one) {
    items.push({ label: "Save as asset", kb: "⌥⌘K", action: () => saveAsset(one.id) });
    const root = rootOf(one.id);
    if (root !== one.id) items.push({ label: `Save “${esc(node(root).name)}” as asset`, action: () => saveAsset(root) });
    if (kindOf(one) === "path") items.push({ label: "Edit points", kb: "↵", action: () => enterPathEdit(one.id) });
    items.push({ sep: true });
  }
  items.push({ label: "Copy", kb: "⌘C", action: copySel });
  items.push({ label: "Duplicate", kb: "⌘D", action: duplicateSel });
  if (one) {
    items.push({ label: "Bring to front", kb: "]", action: () => run("reorder", { id: rootOf(one.id), top: true }) });
    items.push({ label: "Send to back", kb: "[", action: () => run("reorder", { id: rootOf(one.id), top: false }) });
  }
  items.push({ label: one && P.canvases.find((c) => c.id === active) && findLayer(canvas().layers, one.id)?.hidden ? "Show" : "Hide", kb: "⇧⌘H", action: toggleHidden });
  items.push({ sep: true });
  items.push({ label: "Delete", kb: "⌫", action: deleteSel });
  showMenu(e.clientX, e.clientY, items);
}

function canvasMenu(e, c) {
  if (c.asset) {
    const a = assetOf(c.id);
    return showMenu(e.clientX, e.clientY, [
      { label: "Paste", kb: "⌘V", disabled: !clip, action: paste },
      { sep: true },
      { label: "Rename asset", action: () => { const nm = $("world").querySelector(`.cv[data-id="${c.id}"] .nm`); renameInline(nm, c.name, (v) => run("rename_asset", { asset: c.id, name: v })); } },
      { label: native ? "Export SVG…" : "Download SVG", action: () => exportCanvas(c) },
      { label: "Back", kb: "Esc", action: () => leaveAsset() },
      { sep: true },
      { label: a?.uses ? `Delete asset (and its ${a.uses} use${a.uses === 1 ? "" : "s"})` : "Delete asset", action: () => deleteAsset(a) },
    ]);
  }
  showMenu(e.clientX, e.clientY, [
    { label: "Paste", kb: "⌘V", disabled: !clip, action: paste },
    { sep: true },
    { label: "Rename", action: () => { const nm = $("world").querySelector(`.cv[data-id="${c.id}"] .nm`); renameInline(nm, c.name, (v) => run("rename_canvas", { canvas: c.id, name: v })); } },
    { label: "Duplicate canvas", action: async () => { active = await api("duplicate_canvas", { canvas: c.id }); renderAll(); } },
    { label: native ? "Export SVG…" : "Download SVG", action: () => exportCanvas(c) },
    { sep: true },
    { label: "Delete canvas", kb: "⌫", action: () => deleteCanvas(c) },
  ]);
}

async function deleteCanvas(c) {
  await run("delete_canvas", { canvas: c.id });
  toast(`Deleted “${c.name}”`, "Undo", undo);
}

async function combine(kind) {
  try {
    const id = await api("combine", { ids: sel, kind });
    sel = [id];
    renderAll();
    fitGraph();
  } catch {}
}

async function saveAsset(id) {
  const c = node(id)?.canvas;
  const a = await api("save_asset", { id });
  const inst = P.nodes.find((n) => n.type === "instance" && n.asset === a && n.canvas === c);
  sel = inst ? [inst.id] : []; scope = null;
  setLeftTab("assets");
  renderAll();
  toast(`Saved “${assetOf(a)?.name}” as an asset. Double-click it to edit.`);
}

async function detach(id) {
  const out = await api("detach", { id });
  sel = [out]; scope = null;
  renderAll();
  toast("Detached: plain shapes now, no longer linked", "Undo", undo);
}

async function deleteAsset(a) {
  if (!a) return;
  if (curAsset() === a.id || trail.some((t) => t.asset === a.id)) leaveAsset(Math.max(0, trail.findIndex((t) => t.asset === a.id)));
  await run("delete_asset", { asset: a.id });
  toast(`Deleted “${a.name}”`, "Undo", undo);
}

async function deleteSel() {
  if (!sel.length) return;
  const ids = [...sel];
  sel = [];
  await run("delete_nodes", { ids });
}

async function toggleHidden() {
  const c = canvas();
  if (!c || !sel.length) return;
  const l = findLayer(c.layers, sel[0]);
  await run("set_hidden", { id: sel[0], hidden: !(l?.hidden) });
}

function copySel() { if (sel.length) { clip = rootsOf(sel); toast(`Copied ${clip.length} layer${clip.length === 1 ? "" : "s"}`); } }
async function paste() {
  if (!clip || !active) return;
  const ids = clip.filter((id) => node(id));
  if (!ids.length) return;
  sel = await api("copy_nodes", { ids, canvas: active, gy: node(ids[0]).canvas === active ? 120 : 0 });
  renderAll();
}
async function duplicateSel() {
  if (!sel.length) return;
  sel = await api("copy_nodes", { ids: rootsOf(sel), canvas: active, dx: 1, dy: 1, gy: 120 });
  renderAll();
}

// Figma: scroll pans, ⌘/Ctrl + scroll or pinch zooms at the cursor.
board.addEventListener("wheel", (e) => {
  e.preventDefault();
  if (inGrid()) { if (!(e.ctrlKey || e.metaKey)) gscroll.scrollTop += e.deltaY; return; }
  const zoom = e.ctrlKey || e.metaKey || (wheelZoom && !e.shiftKey);
  if (zoom) zoomAt(view.z * Math.exp(-e.deltaY * (e.ctrlKey ? 0.01 : 0.0025)), e.clientX, e.clientY);
  else {
    view.x -= e.shiftKey && !e.deltaX ? e.deltaY : e.deltaX;
    view.y -= e.shiftKey && !e.deltaX ? 0 : e.deltaY;
    applyView();
  }
}, { passive: false });
let gestureBase = 1;
board.addEventListener("gesturestart", (e) => { e.preventDefault(); gestureBase = e.scale; });
board.addEventListener("gesturechange", (e) => { e.preventDefault(); zoomAt(view.z * (e.scale / gestureBase), e.clientX, e.clientY); gestureBase = e.scale; });
new ResizeObserver(() => P && (inGrid() ? syncGridBoard() : applyView())).observe(board);

function renameInline(nameEl, value, save, cls = "txt") {
  if (!nameEl) return;
  const input = html(`<input class="${cls}" style="height:20px;min-width:80px" />`);
  input.value = value;
  nameEl.replaceWith(input);
  let done = false;
  const finish = async (ok) => {
    if (done) return; done = true;
    if (ok && input.value.trim() && input.value !== value) { try { await save(input.value.trim()); } catch {} }
    if (input.isConnected) input.replaceWith(nameEl);
    renderAll();
  };
  input.onkeydown = (e) => { e.stopPropagation(); if (e.key === "Enter") finish(true); if (e.key === "Escape") finish(false); };
  input.onblur = () => finish(true);
  input.onpointerdown = (e) => e.stopPropagation();
  input.focus(); input.select();
}

// ---------- pen ----------

function penDown(e, w, cv) {
  if (!pen) {
    if (!cv) { toast("Start the path inside a canvas."); return; }
    active = cv.id; sel = [];
    pen = { canvas: cv.id, points: [] };
  }
  const c = canvas(pen.canvas);
  const p = { x: snap(w.x - c.x, e), y: snap(w.y - c.y, e) };
  const pts = pen.points;
  if (pts.length >= 2 && Math.hypot(p.x - pts[0].x, p.y - pts[0].y) * view.z < 8) {
    pen.closed = true;
    return finishPen();
  }
  if (pts.length && Math.hypot(p.x - pts[pts.length - 1].x, p.y - pts[pts.length - 1].y) * view.z < 4) return finishPen();
  pts.push({ x: p.x, y: p.y, ix: 0, iy: 0, ox: 0, oy: 0 });
  drag = { kind: "pen", sx: e.clientX, sy: e.clientY };
  board.setPointerCapture(e.pointerId);
  drawOverlay();
}

// Dragging while placing an anchor pulls out its handles (mirrored; ⌥ moves one).
function penDrag(e, w) {
  const c = canvas(pen.canvas);
  const a = pen.points[pen.points.length - 1];
  if (Math.abs(e.clientX - drag.sx) + Math.abs(e.clientY - drag.sy) < 3) return;
  const p = { x: snap(w.x - c.x, e), y: snap(w.y - c.y, e) };
  a.ox = p.x - a.x; a.oy = p.y - a.y;
  if (!e.altKey) { a.ix = -a.ox; a.iy = -a.oy; }
  drawOverlay();
}

async function finishPen() {
  const p = pen;
  pen = null;
  drag = drag?.kind === "pen" ? null : drag;
  if (!p || p.points.length < 2) { drawOverlay(); return; }
  const id = await api("add_shape", { canvas: p.canvas, geom: { shape: "path", points: p.points, closed: !!p.closed } });
  sel = [id];
  if (tool === "pen") tool = "move";
  renderAll();
}

function drawPenOverlay(ov) {
  const c = canvas(pen.canvas);
  if (!c) return;
  const g = canvasGroup(ov, c);
  Object.entries(strokeAttrs()).forEach(([k, v]) => g.setAttribute(k, v));
  g.setAttribute("stroke", "var(--accent)");
  g.setAttribute("fill", "none");
  const pts = pen.points;
  el("path", { d: pathD(pts, false) }, g);
  // Rubber band to the cursor.
  if (pts.length && pen.cursor && !drag) {
    const a = pts[pts.length - 1];
    const cur = { x: snap(pen.cursor.x - c.x), y: snap(pen.cursor.y - c.y) };
    const d = (a.ox || a.oy) ? `M${a.x} ${a.y}C${a.x + a.ox} ${a.y + a.oy} ${cur.x} ${cur.y} ${cur.x} ${cur.y}` : `M${a.x} ${a.y}L${cur.x} ${cur.y}`;
    el("path", { d, opacity: 0.45 }, g);
  }
  drawAnchors(ov, c, pts, pts.length - 1, true);
}

function drawAnchors(ov, c, pts, activeIdx, drawing) {
  pts.forEach((a, i) => {
    const p = toScreen(c, a.x, a.y);
    const showHandles = drawing ? i === activeIdx : (i === activeIdx || i === activeIdx - 1 || i === activeIdx + 1 || activeIdx === null);
    if (showHandles) {
      for (const side of ["i", "o"]) {
        const hx = a[side + "x"], hy = a[side + "y"];
        if (!hx && !hy) continue;
        const h = toScreen(c, a.x + hx, a.y + hy);
        el("line", { class: "hline", x1: p.x, y1: p.y, x2: h.x, y2: h.y }, ov);
        const dot = el("circle", { class: "hnd", cx: h.x, cy: h.y, r: 3.5 }, ov);
        if (!drawing) dot.addEventListener("pointerdown", (e) => startHandleDrag(e, i, side));
      }
    }
    const sq = el("rect", { class: "anchor" + (i === activeIdx && !drawing ? " on" : "") + (drawing && i === 0 ? " pen-first" : ""), x: p.x - 4, y: p.y - 4, width: 8, height: 8 }, ov);
    if (!drawing) sq.addEventListener("pointerdown", (e) => startAnchorDrag(e, i));
    if (drawing) sq.style.pointerEvents = "none";
  });
}

// ---------- editing path points ----------

function enterPathEdit(id) {
  if (pen) finishPen();
  editPath = id; selAnchor = null; sel = [id]; tool = "move";
  renderAll();
  toast("Drag points and handles. ⌥-click a point to toggle curve/corner. ⌫ deletes a point. ↵ when done.");
}
function exitPathEdit() { editPath = null; selAnchor = null; renderAll(); }

function drawPathEditor(ov) {
  const n = node(editPath);
  const c = canvas(n.canvas);
  const g = canvasGroup(ov, c);
  el("path", { class: "pathline", d: pathD(n.geom.points, n.geom.closed), "stroke-width": 1 / view.z }, g);
  drawAnchors(ov, c, n.geom.points, selAnchor, false);
}

function startAnchorDrag(e, i) {
  e.stopPropagation(); e.preventDefault();
  const n = node(editPath);
  selAnchor = i;
  const geom = JSON.parse(JSON.stringify(n.geom));
  if (e.altKey) {
    // Toggle: a curve point loses its handles; a corner gets smooth ones.
    const a = geom.points[i];
    if (a.ix || a.iy || a.ox || a.oy) { a.ix = a.iy = a.ox = a.oy = 0; }
    else {
      const pts = geom.points, len = pts.length;
      const prev = pts[(i - 1 + len) % len], next = pts[(i + 1) % len];
      const dx = (next.x - prev.x) / 4, dy = (next.y - prev.y) / 4;
      a.ox = dx; a.oy = dy; a.ix = -dx; a.iy = -dy;
    }
    run("set_geom", { id: n.id, geom });
    return;
  }
  drag = { kind: "anchor", i, geom, x0: geom.points[i].x, y0: geom.points[i].y, sx: e.clientX, sy: e.clientY, first: true };
  board.setPointerCapture(e.pointerId);
  drawOverlay();
}

function startHandleDrag(e, i, side) {
  e.stopPropagation(); e.preventDefault();
  selAnchor = i;
  const geom = JSON.parse(JSON.stringify(node(editPath).geom));
  drag = { kind: "handle", i, side, geom, first: true };
  board.setPointerCapture(e.pointerId);
}

function pathDrag(e, w) {
  const n = node(editPath);
  const c = canvas(n.canvas);
  const geom = drag.geom;
  const a = geom.points[drag.i];
  if (drag.kind === "anchor") {
    a.x = snap(drag.x0 + (e.clientX - drag.sx) / view.z, e);
    a.y = snap(drag.y0 + (e.clientY - drag.sy) / view.z, e);
  } else {
    const p = { x: snap(w.x - c.x, e), y: snap(w.y - c.y, e) };
    const s = drag.side, o = s === "i" ? "o" : "i";
    a[s + "x"] = p.x - a.x; a[s + "y"] = p.y - a.y;
    // Keep a smooth point smooth: the other handle turns with it (⌥ breaks it).
    const olen = Math.hypot(a[o + "x"], a[o + "y"]);
    const len = Math.hypot(a[s + "x"], a[s + "y"]);
    if (!e.altKey && olen > 0 && len > 0) { a[o + "x"] = (-a[s + "x"] / len) * olen; a[o + "y"] = (-a[s + "y"] / len) * olen; }
  }
  // Show it right away; the core catches up.
  n.geom = JSON.parse(JSON.stringify(geom));
  drawOverlay();
  push(drag, "set_geom", { id: n.id, geom: JSON.parse(JSON.stringify(geom)) });
}

async function deleteAnchor() {
  const n = node(editPath);
  if (selAnchor === null || !n) return;
  if (n.geom.points.length <= 2) { toast("A path needs at least two points. Delete the shape instead."); return; }
  const geom = JSON.parse(JSON.stringify(n.geom));
  geom.points.splice(selAnchor, 1);
  selAnchor = null;
  await run("set_geom", { id: n.id, geom });
}

// ---------- left panel ----------

function setLeftTab(t) {
  leftTab = t;
  localStorage.setItem("icon-builder.leftTab", t);
  for (const b of $("left-tabs").children) b.classList.toggle("on", b.dataset.tab === t);
  $("canvases-tab").hidden = t !== "canvases";
  $("assets-tab").hidden = t !== "assets";
}
for (const b of $("left-tabs").children) b.onclick = () => setLeftTab(b.dataset.tab);

function renderLeft() {
  setLeftTab(leftTab);
  const ll = $("layer-list");
  ll.replaceChildren();
  const c = canvas();
  const layerRows = (c, depth0) => {
    const walk = (l, depth) => {
      const isSel = sel.includes(l.node);
      const row = html(`<div class="row ${isSel ? "sel" : ""} ${l.hidden ? "hidden" : ""}">
        <span class="ico">${KIND_ICON[l.kind] ?? ""}</span>
        <span class="name">${esc(l.name)}</span>
        ${l.role ? `<span class="tag">${l.role}</span>` : ""}
        <button class="eye" title="${l.hidden ? "Show" : "Hide"}">${l.hidden ? ICON.eyeOff : ICON.eye}</button></div>`);
      row.style.paddingLeft = 12 + depth * 14 + "px";
      row.querySelector(".eye").onclick = (e) => { e.stopPropagation(); run("set_hidden", { id: l.node, hidden: !l.hidden }); };
      row.onclick = (e) => {
        if (e.shiftKey || e.metaKey) sel = sel.includes(l.node) ? sel.filter((x) => x !== l.node) : [...sel, l.node];
        else sel = [l.node];
        canvasSel = false; area = "board";
        renderAll();
      };
      row.ondblclick = () => renameInline(row.querySelector(".name"), l.name, (v) => run("rename_node", { id: l.node, name: v }));
      row.oncontextmenu = (e) => { e.preventDefault(); if (!sel.includes(l.node)) { sel = [l.node]; canvasSel = false; renderAll(); } selectionMenu(e); };
      ll.appendChild(row);
      l.children.forEach((ch) => walk(ch, depth + 1));
    };
    c.layers.forEach((l) => walk(l, depth0));
  };
  if (inGrid()) {
    // Every icon by name; the clicked one opens into its layers.
    $("layers-sub").textContent = P.icons.length ? `${P.icons.length} icon${P.icons.length === 1 ? "" : "s"}` : "";
    if (!P.icons.length) ll.appendChild(html(`<div class="empty">No icons yet. Click + in the grid to add one.</div>`));
    for (const ic of P.icons) {
      const open = ic.id === active;
      const row = html(`<div class="row icon-row ${open && !sel.length ? "sel" : ""} ${open ? "open" : ""}"><span class="caret">${open ? "▾" : "▸"}</span><span class="ico">${ICON.frame}</span><span class="name">${esc(ic.name)}</span></div>`);
      row.onclick = () => { if (!open || sel.length) focusIcon(ic.id); };
      row.ondblclick = () => renameInline(row.querySelector(".name"), ic.name, (v) => run("rename_canvas", { canvas: ic.id, name: v }));
      row.oncontextmenu = (e) => { e.preventDefault(); focusIcon(ic.id); iconMenu(e, canvas(ic.id)); };
      ll.appendChild(row);
      if (open) {
        if (!ic.layers.length) ll.appendChild(html(`<div class="empty" style="padding-left:40px">Nothing drawn yet. Pick a tool below and draw on it.</div>`));
        layerRows(ic, 1);
        requestAnimationFrame(() => row.scrollIntoView({ block: "nearest" }));
      }
    }
  } else {
    $("layers-sub").textContent = c ? c.name : "";
    if (!c) ll.appendChild(html(`<div class="empty">Select a canvas.</div>`));
    else if (!c.layers.length) ll.appendChild(html(`<div class="empty">Nothing drawn yet. Pick a tool below the board and draw on the canvas.</div>`));
    else layerRows(c, 0);
  }
  renderAssets();
}

function renderAssets() {
  const grid = $("asset-list");
  grid.replaceChildren();
  $("asset-count").textContent = P.assets.length || "";
  if (!P.assets.length) {
    grid.appendChild(html(`<div class="empty" style="grid-column:1/-1;padding:4px 2px">No assets yet. Right-click a shape (or a whole boolean) and choose “Save as asset”. Every placement stays linked: edit the asset once and they all update.</div>`));
    return;
  }
  for (const a of P.assets) {
    const tile = html(`<div class="asset ${a.id === curAsset() ? "here" : ""}" title="${esc(a.name)} · ${fmt(a.w)} × ${fmt(a.h)} · used ${a.uses}× · drag onto a canvas · double-click to edit"><div class="thumb">${a.svg}</div><div class="nm">${esc(a.name)}</div></div>`);
    tile.addEventListener("pointerdown", (e) => { if (e.button === 0) startAssetDrag(e, a); });
    tile.ondblclick = () => { if (a.id !== curAsset()) enterAsset(a.id); };
    tile.oncontextmenu = (e) => {
      e.preventDefault();
      showMenu(e.clientX, e.clientY, [
        { label: "Edit asset", disabled: a.id === curAsset(), action: () => enterAsset(a.id) },
        { label: "Place on canvas", disabled: !active, action: () => placeAsset(a, null) },
        { label: "Rename", action: () => renameInline(tile.querySelector(".nm"), a.name, (v) => run("rename_asset", { asset: a.id, name: v })) },
        { sep: true },
        { label: a.uses ? `Delete (and its ${a.uses} use${a.uses === 1 ? "" : "s"})` : "Delete", action: () => deleteAsset(a) },
      ]);
    };
    grid.appendChild(tile);
  }
}

async function placeAsset(a, at) {
  const c = at?.canvas ?? canvas();
  if (!c) { toast("Add a canvas first."); return; }
  const x = at ? at.x : S() / 2, y = at ? at.y : S() / 2;
  const id = await api("place_asset", { asset: a.id, canvas: c.id, x, y });
  active = c.id; sel = [id]; canvasSel = false;
  renderAll();
}

function startAssetDrag(e, a) {
  e.preventDefault();
  const sx = e.clientX, sy = e.clientY;
  let ghost = null;
  const move = (ev) => {
    if (!ghost && Math.abs(ev.clientX - sx) + Math.abs(ev.clientY - sy) > 4) {
      ghost = html(`<div class="drag-ghost">${a.svg}</div>`);
      document.body.appendChild(ghost);
    }
    if (ghost) { ghost.style.left = ev.clientX - 20 + "px"; ghost.style.top = ev.clientY - 20 + "px"; }
  };
  const up = (ev) => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    if (!ghost) return placeAsset(a, null);
    ghost.remove();
    if (inGrid()) {
      const cell = document.elementFromPoint(ev.clientX, ev.clientY)?.closest(".glyph[data-id]");
      const cv = cell && canvas(+cell.dataset.id);
      if (cv) placeAsset(a, { canvas: cv, x: S() / 2, y: S() / 2 });
      else toast("Drop it on an icon");
      return;
    }
    const w = toWorld(ev.clientX, ev.clientY);
    const cv = canvasAt(w);
    if (cv) placeAsset(a, { canvas: cv, x: snap(w.x - cv.x), y: snap(w.y - cv.y) });
    else toast("Drop it on a canvas");
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
}

// ---------- node editor ----------

const graph = $("graph");
const gworld = $("gworld");

function applyGraphView() {
  gworld.style.transform = `translate(${gview.x}px, ${gview.y}px) scale(${gview.z})`;
  graph.style.backgroundSize = `${20 * gview.z}px ${20 * gview.z}px`;
  graph.style.backgroundPosition = `${gview.x}px ${gview.y}px`;
}

const graphNodes = () => { const f = foldedNodes(); return P.nodes.filter((n) => n.canvas === active && !f.has(n.id)); };

function nodeMeta(n) {
  if (n.type === "shape") {
    const g = n.geom;
    if (g.shape === "line") return `${fmt(Math.hypot(g.x2 - g.x1, g.y2 - g.y1))} px long`;
    if (g.shape === "path") return `${g.points.length} points${g.closed ? ", closed" : ""}`;
    return `${fmt(g.w)} × ${fmt(g.h)}${g.shape === "polygon" ? ` · ${g.sides} sides` : ""}`;
  }
  if (n.type === "instance") return `Asset · ${assetOf(n.asset)?.name ?? "missing"}`;
  if (n.type === "cloner") {
    const what = n.mode === "grid" ? `${n.cols} × ${n.rows} grid` : n.mode === "radial" ? `${n.count} around a point` : `${n.count} in a row`;
    return what + (n.occlude ? " · front hides back" : "");
  }
  if (n.type === "boolean") return n.op === "subtract" ? "Cutter leaves a gap" : n.outline ? "Merged into one outline" : "Both drawn together";
  if (n.type === "isometric") return `${n.face[0].toUpperCase() + n.face.slice(1)} face · ${fmt(n.angle)}°`;
  if (n.type === "symmetry") return `Mirrored ${n.mode === "both" ? "both ways" : n.mode === "top-bottom" ? "top to bottom" : "left to right"} · ${{ canvas: "canvas center", shape: "shape center", point: "custom line" }[n.around]}`;
  if (n.type === "group") { const k = childrenOf(n.id).length; return `${k} layer${k === 1 ? "" : "s"}`; }
  return "";
}

const SYM_MODES = [["left-right", "Left ↔ Right"], ["top-bottom", "Top ↕ Bottom"], ["both", "Both"]];
const SYM_AROUND = [["canvas", "Canvas center"], ["shape", "Shape center"], ["point", "Custom"]];

// "sides.1" reads one entry of an array setting.
function paramOf(n, key) {
  const [k, i] = key.split(".");
  if (k === "linked") return n.linked !== false;
  if (k === "stubs") return n.stubs !== false;
  return i === undefined ? n[k] ?? false : (n[k] ?? [n.gap, n.gap, n.gap, n.gap])[+i];
}
function paramPatch(n, key, v) {
  const [k, i] = key.split(".");
  if (i !== undefined) { const a = [...(n[k] ?? [n.gap, n.gap, n.gap, n.gap])]; a[+i] = v; return { [k]: a }; }
  // Going per side starts every side at the shared gap.
  if (k === "linked" && v === false) return { linked: false, sides: [n.gap, n.gap, n.gap, n.gap] };
  return { [k]: v };
}

// The settings each operation shows for its mode: [key, label, step].
function opParams(n) {
  if (n.type === "boolean") {
    if (n.op !== "subtract") return [["outline", "Merge as outline", 0]];
    const gaps = n.linked === false ? [["sides.0", "Gap left", 0.25], ["sides.1", "Gap right", 0.25], ["sides.2", "Gap top", 0.25], ["sides.3", "Gap bottom", 0.25]] : [["gap", "Gap", 0.25]];
    return [["linked", "Same gap all round", 0], ...gaps, ["stubs", "Keep stubs", 0], ["hollow", "Hollow closed shapes", 0]];
  }
  if (n.type === "isometric") return [["angle", "Angle °", 0.5]];
  if (n.type === "symmetry") return n.around === "point" ? [["cx", "Line X", 0.25], ["cy", "Line Y", 0.25]] : [];
  if (n.type !== "cloner") return [];
  const p = n.mode === "grid" ? [["cols", "Columns", 1], ["rows", "Rows", 1], ["dx", "X spacing", 0.25], ["dy", "Y spacing", 0.25]]
    : n.mode === "radial" ? [["count", "Copies", 1], ["start", "Start °", 1], ["cx", "Center X", 0.25], ["cy", "Center Y", 0.25]]
    : [["count", "Copies", 1], ["dx", "X offset", 0.25], ["dy", "Y offset", 0.25]];
  p.push(["reverse", "First on top", 0]);
  p.push(["occlude", "Hide behind", 0]);
  if (n.occlude) p.push(["gap", "Gap", 0.25]);
  return p;
}

function renderGraph() {
  const host = $("gnodes");
  host.replaceChildren();
  $("ghint").textContent = !active ? "Create a canvas to start." : graphNodes().length
    ? "Wire a shape's right dot into a Boolean, Cloner or Isometric node · right-click for more · ⌫ deletes"
    : "Shapes you draw on this canvas show up here as nodes.";
  for (const n of graphNodes()) {
    const leaf = isLeaf(n);
    const color = KIND_COLOR[n.type];
    const kindName = n.type === "shape" ? n.geom.shape === "polygon" && n.geom.sides === 3 ? "Triangle" : n.geom.shape[0].toUpperCase() + n.geom.shape.slice(1) : n.type === "instance" ? "Asset" : n.type === "boolean" ? (n.op === "subtract" ? "Subtract" : "Union") : n.type === "cloner" ? { linear: "Row", grid: "Grid", radial: "Radial" }[n.mode] : n.type === "group" ? "Group" : n.type === "symmetry" ? { "left-right": "Left ↔ Right", "top-bottom": "Top ↕ Bottom", both: "Both" }[n.mode] : n.face[0].toUpperCase() + n.face.slice(1) + " face";
    let body = `<div class="thumbrow"><span class="big">${thumb(n.id)}</span><span class="meta">${esc(nodeMeta(n))}</span></div>`;
    body += `<div class="prow out"><span class="lbl" style="text-align:right">${leaf ? "Shape" : "Result"}</span><span class="port out" data-node="${n.id}"></span></div>`;
    if (n.type === "group") {
      body += `<div class="field"><span>Members</span><button class="gtoggle" data-act="open">${n.open ? "Hide" : "Show"}</button></div>`;
      if (n.open) body += opInputs(n).map((nm, i, all) => {
        const last = i === all.length - 1;
        return `<div class="prow ${last ? "add" : ""}"><span class="port in ${last ? "" : "on"}" data-node="${n.id}" data-port="${i}"></span><span class="lbl">${esc(nm)}</span></div>`;
      }).join("");
    } else if (!leaf) {
      const modes = n.type === "boolean" ? [["subtract", "Subtract"], ["union", "Union"]] : n.type === "cloner" ? [["linear", "Linear"], ["grid", "Grid"], ["radial", "Radial"]] : n.type === "symmetry" ? SYM_MODES : [["top", "Top"], ["left", "Left"], ["right", "Right"]];
      const key = n.type === "boolean" ? "op" : n.type === "isometric" ? "face" : "mode";
      const select = (label, key, modes) => `<div class="field"><span>${label}</span><select data-act="mode" data-key="${key}">${modes.map(([v, l]) => `<option value="${v}" ${n[key] === v ? "selected" : ""}>${l}</option>`).join("")}</select></div>`;
      body += select(n.type === "isometric" ? "Face" : n.type === "symmetry" ? "Mirror" : "Mode", key, modes);
      if (n.type === "symmetry") body += select("Line at", "around", SYM_AROUND);
      const names = opInputs(n);
      body += names.map((nm, i) => {
        const on = P.edges.some((e) => e.to === n.id && e.port === i);
        return `<div class="prow"><span class="port in ${on ? "on" : ""}" data-node="${n.id}" data-port="${i}"></span><span class="lbl">${nm}</span></div>`;
      }).join("");
      for (const [key, label, step] of opParams(n)) {
        const v = paramOf(n, key);
        body += typeof v === "boolean"
          ? `<div class="field"><span>${label}</span><input data-param="${key}" type="checkbox" ${v ? "checked" : ""} /></div>`
          : `<div class="field"><span>${label}</span><input data-param="${key}" type="number" step="${step}" min="0" value="${fmt(v)}" /></div>`;
      }
    }
    const div = html(`<div class="gn ${sel.includes(n.id) ? "sel" : ""}" data-id="${n.id}" style="left:${n.x}px;top:${n.y}px">
      <div class="hd"><span class="chip" style="background:${color}"></span><span>${esc(n.name)}</span><span class="k">${kindName}</span></div>
      <div class="bd">${body}</div></div>`);
    host.appendChild(div);
    for (const mode of div.querySelectorAll('[data-act="mode"]')) {
      mode.addEventListener("pointerdown", (e) => e.stopPropagation());
      mode.addEventListener("keydown", (e) => e.stopPropagation());
      mode.addEventListener("change", () => run("set_params", { id: n.id, params: { [mode.dataset.key]: mode.value } }));
    }
    const tog = div.querySelector('[data-act="open"]');
    if (tog) {
      tog.addEventListener("pointerdown", (e) => e.stopPropagation());
      tog.addEventListener("click", () => run("set_params", { id: n.id, params: { open: !n.open }, merge: true }));
    }
    for (const inp of div.querySelectorAll("[data-param]")) {
      inp.addEventListener("pointerdown", (e) => e.stopPropagation());
      inp.addEventListener("keydown", (e) => { e.stopPropagation(); if (e.key === "Enter") inp.blur(); });
      inp.addEventListener("change", () => {
        const v = inp.type === "checkbox" ? inp.checked : +inp.value;
        if (inp.type !== "checkbox" && !Number.isFinite(v)) return;
        run("set_params", { id: n.id, params: paramPatch(n, inp.dataset.param, v) });
      });
    }
  }
  applyGraphView();
  drawWires();
  if (active !== graphFor) { graphFor = active; requestAnimationFrame(fitGraph); }
}

function fitGraph() {
  const ns = graphNodes();
  const g = graph.getBoundingClientRect();
  if (!ns.length || !g.width) { gview = { x: 20, y: 20, z: 1 }; applyGraphView(); drawWires(); return; }
  const minX = Math.min(...ns.map((n) => n.x)), minY = Math.min(...ns.map((n) => n.y));
  const maxX = Math.max(...ns.map((n) => n.x + 180)), maxY = Math.max(...ns.map((n) => n.y + 130));
  gview.z = Math.max(0.3, Math.min(1, (g.width - 40) / (maxX - minX), (g.height - 40) / (maxY - minY)));
  gview.x = 20 - minX * gview.z;
  gview.y = 20 - minY * gview.z;
  applyGraphView();
  drawWires();
}

function portPos(nodeId, port) {
  const q = port === undefined ? `.port.out[data-node="${nodeId}"]` : `.port.in[data-node="${nodeId}"][data-port="${port}"]`;
  const p = $("gnodes").querySelector(q);
  if (!p) return null;
  const r = p.getBoundingClientRect(), g = graph.getBoundingClientRect();
  return { x: (r.left + r.width / 2 - g.left - gview.x) / gview.z, y: (r.top + r.height / 2 - g.top - gview.y) / gview.z };
}

const wirePath = (a, b) => {
  const dx = Math.max(40, Math.abs(b.x - a.x) * 0.5);
  return `M${a.x} ${a.y}C${a.x + dx} ${a.y} ${b.x - dx} ${b.y} ${b.x} ${b.y}`;
};

function drawWires(temp) {
  const svg = $("wires");
  svg.replaceChildren();
  for (const e of P.edges) {
    const a = portPos(e.from), b = portPos(e.to, e.port);
    if (!a || !b) continue;
    if (drag?.kind === "wire" && drag.detached === e.id) continue;
    const d = wirePath(a, b);
    el("path", { d, class: selEdge === e.id ? "sel" : "" }, svg);
    const hit = el("path", { d, class: "hitw" }, svg);
    hit.addEventListener("pointerdown", (ev) => {
      ev.stopPropagation();
      area = "nodes";
      selEdge = e.id; sel = [];
      renderAll();
    });
    hit.addEventListener("contextmenu", (ev) => {
      ev.preventDefault();
      selEdge = e.id; drawWires();
      showMenu(ev.clientX, ev.clientY, [{ label: "Disconnect", kb: "⌫", action: () => run("disconnect", { edge: e.id }) }]);
    });
  }
  if (temp) el("path", { d: wirePath(temp.a, temp.b), class: "drag" }, svg);
}

const toWorldG = (cx, cy) => { const g = graph.getBoundingClientRect(); return { x: (cx - g.left - gview.x) / gview.z, y: (cy - g.top - gview.y) / gview.z }; };

graph.addEventListener("pointerdown", (e) => {
  area = "nodes";
  closeMenu();
  if (e.target.closest("input")) return;
  const port = e.target.closest(".port");
  const gn = e.target.closest(".gn");
  if (space || e.button === 1 || (!port && !gn && e.button === 0)) {
    if (!space && e.button === 0) { sel = []; selEdge = null; renderAll(); }
    drag = { kind: "gpan", sx: e.clientX, sy: e.clientY, vx: gview.x, vy: gview.y };
    graph.classList.add("panning");
    graph.setPointerCapture(e.pointerId);
    return;
  }
  if (e.button !== 0) return;
  if (port) {
    e.stopPropagation();
    if (port.classList.contains("out")) drag = { kind: "wire", from: +port.dataset.node };
    else {
      // Grabbing a connected input picks its wire up.
      const to = +port.dataset.node, p = +port.dataset.port;
      const edge = P.edges.find((x) => x.to === to && x.port === p);
      if (!edge) return;
      drag = { kind: "wire", from: edge.from, detached: edge.id };
    }
    drag.a = portPos(drag.from);
    graph.setPointerCapture(e.pointerId);
    drawWires({ a: drag.a, b: toWorldG(e.clientX, e.clientY) });
    return;
  }
  const id = +gn.dataset.id;
  if (e.shiftKey) sel = sel.includes(id) ? sel.filter((x) => x !== id) : [...sel, id];
  else if (!sel.includes(id)) sel = [id];
  selEdge = null; canvasSel = false;
  renderBoard(); renderLeft(); renderInspector();
  for (const n of $("gnodes").children) n.classList.toggle("sel", sel.includes(+n.dataset.id));
  // A closed group carries its folded members along.
  const carry = new Set(sel);
  const fold = (id) => childrenOf(id).forEach((k) => { if (!carry.has(k)) { carry.add(k); fold(k); } });
  sel.filter((id) => node(id)?.type === "group" && !node(id).open).forEach(fold);
  drag = { kind: "gmove", sx: e.clientX, sy: e.clientY, start: [...carry].map((n) => ({ id: n, x: node(n).x, y: node(n).y })), moved: false };
  graph.setPointerCapture(e.pointerId);
});

graph.addEventListener("pointermove", (e) => {
  if (!drag) return;
  if (drag.kind === "gpan") {
    gview.x = drag.vx + e.clientX - drag.sx;
    gview.y = drag.vy + e.clientY - drag.sy;
    applyGraphView();
  } else if (drag.kind === "gmove") {
    const dx = (e.clientX - drag.sx) / gview.z, dy = (e.clientY - drag.sy) / gview.z;
    if (Math.abs(dx) + Math.abs(dy) > 2) drag.moved = true;
    for (const s of drag.start) {
      const n = node(s.id);
      n.x = Math.round(s.x + dx); n.y = Math.round(s.y + dy);
      const div = $("gnodes").querySelector(`.gn[data-id="${s.id}"]`);
      div.style.left = n.x + "px"; div.style.top = n.y + "px";
    }
    drawWires();
  } else if (drag.kind === "wire") {
    for (const p of graph.querySelectorAll(".port.hot")) p.classList.remove("hot");
    const t = document.elementFromPoint(e.clientX, e.clientY)?.closest(".port.in");
    if (t) t.classList.add("hot");
    drawWires({ a: drag.a, b: t ? portPos(+t.dataset.node, +t.dataset.port) : toWorldG(e.clientX, e.clientY) });
  }
});

graph.addEventListener("pointerup", async (e) => {
  const d = drag;
  drag = null;
  graph.classList.remove("panning");
  if (!d) return;
  if (d.kind === "gmove" && d.moved) {
    let first = true;
    for (const s of d.start) {
      const n = node(s.id);
      await api("move_node", { id: n.id, x: n.x, y: n.y, merge: !first });
      first = false;
    }
    renderAll();
  } else if (d.kind === "wire") {
    const t = document.elementFromPoint(e.clientX, e.clientY)?.closest(".port.in");
    const target = t ? { to: +t.dataset.node, port: +t.dataset.port } : null;
    const old = d.detached ? P.edges.find((x) => x.id === d.detached) : null;
    if (old && target && old.to === target.to && old.port === target.port) { drawWires(); return; }
    if (!target && !t && !document.elementFromPoint(e.clientX, e.clientY)?.closest(".gn")) {
      // Dropped on empty space: pick a node to create there, already wired.
      if (old) await api("disconnect", { edge: old.id });
      const at = toWorldG(e.clientX, e.clientY);
      const from = d.from;
      const add = async (t) => {
        const id = await api("add_op", { canvas: node(from)?.canvas ?? active, kind: t.kind, ...t.extra, x: Math.round(at.x), y: Math.round(at.y - 30), merge: !!old });
        await api("connect", { from, to: id, port: 0, merge: true });
        sel = [id]; selEdge = null; area = "nodes";
        renderAll();
      };
      showMenu(e.clientX, e.clientY, [{ head: "Add node" }, ...NODE_TYPES.map((t) => ({ label: t.name, action: () => add(t) }))]);
      renderAll();
      return;
    }
    if (old && !target) { await run("disconnect", { edge: old.id }); return; }
    if (target) {
      try {
        if (old) await api("disconnect", { edge: old.id });
        await api("connect", { from: d.from, to: target.to, port: target.port, merge: !!old });
      } catch {}
      renderAll();
    } else drawWires();
  }
});

graph.addEventListener("wheel", (e) => {
  e.preventDefault();
  if (e.ctrlKey || e.metaKey) {
    const z = Math.min(2, Math.max(0.3, gview.z * Math.exp(-e.deltaY * 0.01)));
    const g = graph.getBoundingClientRect();
    const px = e.clientX - g.left, py = e.clientY - g.top;
    gview.x = px - ((px - gview.x) / gview.z) * z;
    gview.y = py - ((py - gview.y) / gview.z) * z;
    gview.z = z;
  } else {
    gview.x -= e.deltaX;
    gview.y -= e.deltaY;
  }
  applyGraphView();
}, { passive: false });
graph.addEventListener("gesturestart", (e) => e.preventDefault());
graph.addEventListener("gesturechange", (e) => e.preventDefault());

graph.addEventListener("contextmenu", (e) => {
  e.preventDefault();
  if (!active) return;
  const gn = e.target.closest(".gn");
  if (!gn) {
    const at = toWorldG(e.clientX, e.clientY);
    showMenu(e.clientX, e.clientY, [
      { head: "Add node" },
      ...NODE_TYPES.map((t) => ({ label: t.name, action: () => addOp(t.kind, at, t.extra) })),
    ]);
    return;
  }
  const n = node(+gn.dataset.id);
  if (!sel.includes(n.id)) { sel = [n.id]; renderAll(); }
  const items = [];
  if (sel.length >= 2 && rootsOf(sel).length >= 2) {
    items.push({ label: "Boolean", action: () => combine("subtract") });
    items.push({ sep: true });
  }
  if (isLeaf(n) && sel.length === 1) items.push(...swapItems(n.id), { sep: true });
  items.push(...modifierItems());
  items.push({ label: "Save as asset", action: () => saveAsset(n.id) });
  items.push({ label: "Rename", action: () => renameNode(n) });
  items.push({ label: "Duplicate", kb: "⌘D", action: duplicateSel });
  items.push({ sep: true });
  items.push({ label: "Delete", kb: "⌫", action: deleteSel });
  showMenu(e.clientX, e.clientY, items);
});

graph.addEventListener("dblclick", (e) => {
  const gn = e.target.closest(".gn");
  if (gn && e.target.closest(".hd")) renameNode(node(+gn.dataset.id));
});

function renameNode(n) {
  const span = $("gnodes").querySelector(`.gn[data-id="${n.id}"] .hd span:nth-child(2)`);
  renameInline(span, n.name, (v) => run("rename_node", { id: n.id, name: v }));
}

async function addOp(kind, at, extra = {}) {
  if (!active) { toast("Add a canvas first."); return; }
  const id = await api("add_op", { canvas: active, kind, ...extra, x: Math.round(at.x), y: Math.round(at.y) });
  sel = [id]; selEdge = null; area = "nodes";
  renderAll();
}

function renderNodeList() {
  const host = $("node-groups");
  host.replaceChildren();
  const sec = html(`<div class="ngroup"><h3>Nodes</h3></div>`);
  const item = (host, kind, name, extra = {}) => {
    const row = html(`<div class="nitem" title="Click to add, or drag into the graph"><span class="sw">${NODE_TYPES.find((t) => t.kind === kind).icon()}</span><span>${name}</span></div>`);
    row.addEventListener("pointerdown", (e) => startPaletteDrag(e, kind, name, extra));
    host.appendChild(row);
  };
  for (const t of NODE_TYPES) item(sec, t.kind, t.name, t.extra);
  host.appendChild(sec);
  host.appendChild(html(`<div class="ngroup"><h3>Tip</h3><div style="padding:0 10px;color:var(--gmuted);line-height:1.5">Each node picks its mode inside: Boolean (subtract, union), Cloner (linear, grid, radial), Isometric (top, left, right), Symmetry (left-right, top-bottom, both). Group (⌘G) bundles shapes so other nodes treat them as one. Select shapes on the canvas and right-click to wire them for you.</div></div>`));
}

function startPaletteDrag(e, kind, name, extra = {}) {
  e.preventDefault();
  const sx = e.clientX, sy = e.clientY;
  let ghost = null;
  const move = (ev) => {
    if (!ghost && Math.abs(ev.clientX - sx) + Math.abs(ev.clientY - sy) > 4) {
      ghost = html(`<div class="gn" style="position:fixed;pointer-events:none;opacity:.8;width:140px"><div class="hd">${name}</div></div>`);
      document.body.appendChild(ghost);
    }
    if (ghost) { ghost.style.left = ev.clientX + 6 + "px"; ghost.style.top = ev.clientY + 6 + "px"; }
  };
  const up = (ev) => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    ghost?.remove();
    const g = graph.getBoundingClientRect();
    if (!ghost) {
      const at = toWorldG(g.left + g.width * 0.55, g.top + g.height * 0.3);
      addOp(kind, at, extra);
    } else if (ev.clientX > g.left && ev.clientX < g.right && ev.clientY > g.top && ev.clientY < g.bottom) {
      addOp(kind, toWorldG(ev.clientX - 20, ev.clientY - 12), extra);
    }
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
}

// Split between board and node editor.
$("split").addEventListener("pointerdown", (e) => {
  const center = $("center").getBoundingClientRect();
  const sp = $("split");
  sp.classList.add("on");
  sp.setPointerCapture(e.pointerId);
  const move = (ev) => {
    const frac = Math.min(0.85, Math.max(0.15, (ev.clientY - center.top) / center.height));
    $("board").style.flex = $("glyphs").style.flex = `1 1 ${frac * 100}%`;
    $("nodes").style.flex = `0 0 ${(1 - frac) * 100}%`;
    localStorage.setItem("icon-builder.split", frac);
  };
  const up = () => { sp.classList.remove("on"); sp.removeEventListener("pointermove", move); sp.removeEventListener("pointerup", up); };
  sp.addEventListener("pointermove", move);
  sp.addEventListener("pointerup", up);
});
{
  const frac = +localStorage.getItem("icon-builder.split");
  if (frac) { $("board").style.flex = $("glyphs").style.flex = `1 1 ${frac * 100}%`; $("nodes").style.flex = `0 0 ${(1 - frac) * 100}%`; }
}

// ---------- inspector ----------

function numField(label, value, onChange, opts = {}) {
  const f = html(`<div class="num" title="${label}"><span class="u">${label}</span><input value="${fmt(value)}" /></div>`);
  const input = f.querySelector("input");
  const commit = () => { const v = parseFloat(input.value); if (!Number.isNaN(v)) onChange(v); };
  input.addEventListener("change", commit);
  input.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Enter") input.blur();
    if (e.key === "ArrowUp" || e.key === "ArrowDown") {
      e.preventDefault();
      const step = (opts.step ?? 1) * (e.shiftKey ? 10 : 1) * (e.key === "ArrowUp" ? 1 : -1);
      input.value = fmt((parseFloat(input.value) || 0) + step);
      commit();
    }
  });
  // Drag the label to scrub, like Figma.
  f.querySelector(".u").addEventListener("pointerdown", (e) => {
    const sx = e.clientX, v0 = parseFloat(input.value) || 0;
    const step = opts.step ?? 1;
    const lbl = e.target;
    lbl.setPointerCapture(e.pointerId);
    let last = v0;
    const mv = (ev) => {
      const v = Math.round((v0 + ((ev.clientX - sx) / 4) * step) / step) * step;
      if (v !== last) { last = v; input.value = fmt(v); onChange(v, true); }
    };
    const up = () => { lbl.removeEventListener("pointermove", mv); lbl.removeEventListener("pointerup", up); };
    lbl.addEventListener("pointermove", mv);
    lbl.addEventListener("pointerup", up);
  });
  return f;
}

function seg(options, value, onPick) {
  const s = html(`<div class="seg"></div>`);
  for (const [v, label] of options) {
    const b = html(`<button class="${v === value ? "on" : ""}">${label}</button>`);
    b.onclick = () => onPick(v);
    s.appendChild(b);
  }
  return s;
}

function field(label, control) {
  const f = html(`<div class="f"><label>${label}</label></div>`);
  f.appendChild(control);
  return f;
}
const pair = (a, b) => { const p = html(`<div class="pair"></div>`); p.appendChild(a); p.appendChild(b); return p; };

// Scrubbing merges into one undo entry.
let scrubFirst = true;
function scrubbed(cmd, args, scrubbing) {
  const merge = scrubbing && !scrubFirst;
  scrubFirst = !scrubbing;
  return run(cmd, { ...args, merge });
}
const setSettings = (patch, scrubbing = false) => scrubbed("set_settings", { settings: { ...P.settings, ...patch } }, scrubbing);

function renderInspector() {
  const box = $("inspector");
  if (box.contains(document.activeElement) && document.activeElement.tagName === "INPUT") return;
  box.replaceChildren();
  const c = canvas();
  if (pen) box.appendChild(html(`<div class="sec"><h3>Pen</h3><div class="note">Click to add corner points, drag to pull out curve handles (⌥ moves one handle). Click the first point to close. ↵ or Esc finishes, ⌫ removes the last point.</div></div>`));
  else if (editPath) {
    const sec = html(`<div class="sec"><h3>Editing points</h3><div class="note">Drag points and handles. ⌥-click a point to switch between curve and corner. ⌥-drag a handle to break the curve. ⌫ deletes the selected point.</div><div class="btns"><button class="btn primary">Done</button></div></div>`);
    sec.querySelector("button").onclick = exitPathEdit;
    box.appendChild(sec);
  }
  if (c && sel.length) { box.appendChild(selectionSection(c)); ancestorSections().forEach((x) => box.appendChild(x)); }
  else if (selEdge) {
    const e = P.edges.find((x) => x.id === selEdge);
    const sec = html(`<div class="sec"><h3>Connection</h3><div class="note">${esc(node(e.from).name)} → ${esc(node(e.to).name)}</div><div class="btns"><button class="btn">Disconnect</button></div></div>`);
    sec.querySelector("button").onclick = () => run("disconnect", { edge: e.id });
    box.appendChild(sec);
  }
  if (c && !sel.length) box.appendChild(canvasSection(c));
  box.appendChild(familySection());
}

// The settings of an operation node, for the inspector.
function opSettings(n, sec) {
  if (n.type === "boolean") {
    sec.appendChild(field("Mode", seg([["subtract", "Subtract"], ["union", "Union"]], n.op, (v) => run("set_params", { id: n.id, params: { op: v } }))));
    if (n.op === "subtract") {
      const set = (patch, s) => scrubbed("set_params", { id: n.id, params: patch }, s);
      const linked = n.linked !== false;
      sec.appendChild(html(`<div class="note" style="margin-top:10px">The cutter (second input) leaves a gap in the base (first input). A side with gap 0 joins instead.</div>`));
      sec.appendChild(field("Gap", seg([[true, "All round"], [false, "Per side"]], linked, (v) => set(paramPatch(n, "linked", v)))));
      if (linked) sec.appendChild(field("", numField("px", n.gap, (v, s) => set({ gap: v }, s), { step: 0.25 })));
      else {
        const side = (i, label) => numField(label, paramOf(n, `sides.${i}`), (v, s) => set(paramPatch(n, `sides.${i}`, v), s), { step: 0.25 });
        sec.appendChild(pair(side(0, "←"), side(1, "→")));
        sec.appendChild(pair(side(2, "↑"), side(3, "↓")));
      }
      sec.appendChild(field("Stubs", seg([[true, "Keep"], [false, "Remove"]], n.stubs !== false, (v) => set({ stubs: v }))));
      if (n.stubs !== false) {
        sec.appendChild(field("Min length", numField("px", n.stub ?? 2, (v, s) => set({ stub: v }, s), { step: 0.25 })));
        sec.appendChild(html(`<div class="lock">An end the cut would shorten below this is kept, a little closer to the cutter (a dot if there's no room).</div>`));
      }
      sec.appendChild(field("Inside loops", seg([[false, "Show"], [true, "Empty"]], !!n.hollow, (v) => set({ hollow: v }))));
    } else {
      sec.appendChild(field("Merge", seg([[false, "Ink"], [true, "Outline"]], !!n.outline, (v) => run("set_params", { id: n.id, params: { outline: v } }))));
      sec.appendChild(html(`<div class="note" style="margin-top:10px">${n.outline
        ? "Merges the areas of the closed shapes and draws only their outline, rounded with the family radius. Lines inside disappear; open lines stay as they are."
        : "Draws both inputs together, as they are. Feed it into a Subtract to cut with both."}</div>`));
    }
  } else if (n.type === "cloner") {
    const set = (patch, s) => scrubbed("set_params", { id: n.id, params: patch }, s);
    sec.appendChild(html(`<div class="note" style="margin-top:10px">Repeats its input. Drag the handles on the canvas to set the spacing.</div>`));
    sec.appendChild(field("Mode", seg([["linear", "Row"], ["grid", "Grid"], ["radial", "Radial"]], n.mode, (v) => set({ mode: v }))));
    if (n.mode === "grid") {
      sec.appendChild(pair(numField("Col", n.cols, (v, s) => set({ cols: Math.round(v) }, s)), numField("Row", n.rows, (v, s) => set({ rows: Math.round(v) }, s))));
      sec.appendChild(pair(numField("↔", n.dx, (v, s) => set({ dx: v }, s), { step: 0.25 }), numField("↕", n.dy, (v, s) => set({ dy: v }, s), { step: 0.25 })));
    } else if (n.mode === "radial") {
      sec.appendChild(pair(numField("#", n.count, (v, s) => set({ count: Math.round(v) }, s)), numField("°", n.start ?? 0, (v, s) => set({ start: v }, s))));
      sec.appendChild(pair(numField("CX", n.cx, (v, s) => set({ cx: v }, s), { step: 0.25 }), numField("CY", n.cy, (v, s) => set({ cy: v }, s), { step: 0.25 })));
    } else {
      sec.appendChild(field("Copies", numField("#", n.count, (v, s) => set({ count: Math.round(v) }, s))));
      sec.appendChild(pair(numField("DX", n.dx, (v, s) => set({ dx: v }, s), { step: 0.25 }), numField("DY", n.dy, (v, s) => set({ dy: v }, s), { step: 0.25 })));
    }
    sec.appendChild(field("On top", seg([[false, "Last"], [true, "First"]], !!n.reverse, (v) => set({ reverse: v }))));
    sec.appendChild(field("Overlap", seg([[false, "Show all"], [true, "Hide behind"]], n.occlude, (v) => set({ occlude: v }))));
    if (n.occlude) sec.appendChild(field("Gap", numField("px", n.gap, (v, s) => set({ gap: v }, s), { step: 0.25 })));
  } else if (n.type === "group") {
    sec.appendChild(html(`<div class="note" style="margin-top:10px">${esc(nodeMeta(n))}, kept as they are. Nodes it feeds treat them as one shape. Double-click on the canvas to edit inside; Esc steps back out.</div>`));
  } else if (n.type === "symmetry") {
    const set = (patch, s) => scrubbed("set_params", { id: n.id, params: patch }, s);
    sec.appendChild(html(`<div class="note" style="margin-top:10px">Draws its input plus a mirrored copy that follows every edit. Drag the orange handle on the canvas to move the mirror line.</div>`));
    sec.appendChild(field("Mirror", seg([["left-right", "↔"], ["top-bottom", "↕"], ["both", "Both"]], n.mode, (v) => set({ mode: v }))));
    sec.appendChild(field("Line at", seg([["canvas", "Canvas"], ["shape", "Shape"], ["point", "Point"]], n.around, (v) => {
      const { x0, y0 } = symmetryLines(n);
      set(v === "point" ? { around: v, cx: x0, cy: y0 } : { around: v });
    })));
    if (n.around === "point") sec.appendChild(pair(numField("X", n.cx, (v, s) => set({ cx: v }, s), { step: 0.25 }), numField("Y", n.cy, (v, s) => set({ cy: v }, s), { step: 0.25 })));
  } else if (n.type === "isometric") {
    const set = (patch, s) => scrubbed("set_params", { id: n.id, params: patch }, s);
    sec.appendChild(html(`<div class="note" style="margin-top:10px">Lays its input onto a face of an isometric cube. Every cube edge comes out the same length, so three equal squares in the same spot, set to Top, Left and Right, close into a cube. The shapes underneath stay editable.</div>`));
    sec.appendChild(field("Face", seg([["top", "Top"], ["left", "Left"], ["right", "Right"]], n.face, (v) => set({ face: v }))));
    sec.appendChild(field("Angle", numField("°", n.angle, (v, s) => set({ angle: v }, s), { step: 0.5 })));
    sec.appendChild(html(`<div class="lock">30° is true isometric; 26.57° gives the 2:1 pixel look.</div>`));
  }
}

// Operations above a selected shape (a Cloner around it, say), so their
// settings are at hand without finding the node.
function ancestorSections() {
  if (sel.length !== 1) return [];
  return chainOf(sel[0]).slice(1).map(node).filter((a) => a && ["boolean", "cloner", "isometric", "symmetry"].includes(a.type)).map((a) => {
    const sec = html(`<div class="sec"><h3><span class="ico" style="width:14px;height:14px;display:inline-grid">${KIND_ICON[a.type === "boolean" ? a.op : a.type] ?? ""}</span>${esc(a.name)}<span class="k">applied to this</span></h3></div>`);
    sec.querySelectorAll(".ico svg").forEach((s) => { s.style.width = "14px"; s.style.height = "14px"; s.style.fill = "none"; s.style.stroke = "currentColor"; s.style.strokeWidth = 2; });
    opSettings(a, sec);
    return sec;
  });
}

function selectionSection(c) {
  const b = selBox(c);
  const n = sel.length === 1 ? node(sel[0]) : null;
  const title = n ? esc(n.name) : `${sel.length} layers`;
  const kind = n ? (n.type === "shape" ? n.geom.shape : n.type === "boolean" ? n.op : n.type) : "";
  const sec = html(`<div class="sec"><h3>${n ? `<span class="ico" style="width:14px;height:14px;display:inline-grid">${KIND_ICON[kind] ?? ""}</span>` : ""}${title}<span class="k">${kind}</span></h3></div>`);
  sec.querySelectorAll(".ico svg").forEach((s) => { s.style.width = "14px"; s.style.height = "14px"; s.style.fill = "none"; s.style.stroke = "currentColor"; s.style.strokeWidth = 2; });
  const setGeom = (patch, scrubbing) => scrubbed("set_geom", { id: n.id, geom: { ...n.geom, ...patch } }, scrubbing);
  if (n?.type === "shape" && n.geom.shape === "line") {
    const g = n.geom;
    sec.appendChild(pair(numField("X1", g.x1, (v, s) => setGeom({ x1: v }, s)), numField("Y1", g.y1, (v, s) => setGeom({ y1: v }, s))));
    sec.appendChild(pair(numField("X2", g.x2, (v, s) => setGeom({ x2: v }, s)), numField("Y2", g.y2, (v, s) => setGeom({ y2: v }, s))));
  } else if (n && isLeaf(n) && b) {
    const setBox = (patch, s) => {
      const nb = { x: b.x, y: b.y, w: b.w, h: b.h, ...patch };
      return scrubbed("set_box", { id: n.id, ...nb }, s);
    };
    sec.appendChild(pair(numField("X", b.x, (v, s) => setBox({ x: v }, s)), numField("Y", b.y, (v, s) => setBox({ y: v }, s))));
    sec.appendChild(pair(numField("W", b.w, (v, s) => setBox({ w: v }, s)), numField("H", b.h, (v, s) => setBox({ h: v }, s))));
    if (n.type === "shape" && n.geom.shape === "polygon") sec.appendChild(field("Sides", numField("#", n.geom.sides, (v, s) => setGeom({ sides: Math.round(Math.min(12, Math.max(3, v))) }, s))));
    if (n.type === "shape" && n.geom.shape === "path") {
      sec.appendChild(field("Path", seg([[false, "Open"], [true, "Closed"]], n.geom.closed, (v) => setGeom({ closed: v }))));
    }
    if (n.type === "instance") sec.appendChild(html(`<div class="lock">Instance of “${esc(assetOf(n.asset)?.name ?? "?")}”. Edits to the asset show in every placement. Stretched, its shapes re-fit; pen paths just scale.</div>`));
  } else if (b) {
    const move = (dx, dy) => run("move_shapes", { ids: sel, dx, dy });
    sec.appendChild(pair(numField("X", b.x, (v) => move(v - b.x, 0)), numField("Y", b.y, (v) => move(0, v - b.y))));
  }
  if (n) opSettings(n, sec);
  const btns = html(`<div class="btns"></div>`);
  const add = (label, fn, cls = "btn") => { const bt = html(`<button class="${cls}">${label}</button>`); bt.onclick = fn; btns.appendChild(bt); };
  if (rootsOf(sel).length >= 2) add("Boolean", () => combine("subtract"));
  if (rootsOf(sel).length === 1) { add("Cloner", () => wrap("cloner", { mode: "linear" })); add("Isometric", () => wrap("isometric", { face: "top" })); add("Symmetry", () => wrap("symmetry", { mode: "left-right" })); }
  add("Group", groupSel);
  if (n?.type === "group") add("Ungroup", ungroupSel);
  if (n?.type === "instance") { add("Edit asset", () => enterAsset(n.asset), "btn primary"); add("Detach", () => detach(n.id)); }
  else if (n) add("Save as asset", () => saveAsset(n.id));
  if (n?.type === "shape" && n.geom.shape === "path" && !editPath) add("Edit points", () => enterPathEdit(n.id));
  add("Delete", deleteSel);
  sec.appendChild(btns);
  return sec;
}

function assetSection(c) {
  const a = assetOf(c.id);
  const sec = html(`<div class="sec"><h3>Asset<span class="k">${fmt(a?.w ?? 0)} × ${fmt(a?.h ?? 0)}</span></h3></div>`);
  const name = html(`<input class="txt" />`);
  name.value = c.name;
  name.addEventListener("keydown", (e) => { e.stopPropagation(); if (e.key === "Enter") name.blur(); });
  name.addEventListener("change", () => run("rename_asset", { asset: c.id, name: name.value }));
  sec.appendChild(field("Name", name));
  const n = a?.uses ?? 0;
  sec.appendChild(html(`<div class="lock">Placed ${n} time${n === 1 ? "" : "s"}. Every change here shows in all of them right away; there's nothing to save.</div>`));
  const btns = html(`<div class="btns"><button class="btn primary" data-a="done">Done</button><button class="btn" data-a="dl">${native ? "Export SVG…" : "Download SVG"}</button><button class="btn" data-a="dup">Duplicate asset</button><button class="btn" data-a="del">Delete asset</button></div>`);
  btns.querySelector('[data-a="done"]').onclick = () => leaveAsset();
  btns.querySelector('[data-a="dl"]').onclick = () => exportCanvas(c);
  btns.querySelector('[data-a="dup"]').onclick = async () => { const id = await api("duplicate_canvas", { canvas: c.id }); renderAll(); toast(`Made “${assetOf(id)?.name}”. Find it in the Assets panel.`); };
  btns.querySelector('[data-a="del"]').onclick = () => deleteAsset(a);
  sec.appendChild(btns);
  return sec;
}

function canvasSection(c) {
  if (c.asset) return assetSection(c);
  const sec = html(`<div class="sec"><h3>Icon<span class="k">${S()} × ${S()}</span></h3></div>`);
  const name = html(`<input class="txt" />`);
  name.value = c.name;
  name.addEventListener("keydown", (e) => { e.stopPropagation(); if (e.key === "Enter") name.blur(); });
  name.addEventListener("change", () => run("rename_canvas", { canvas: c.id, name: name.value }));
  sec.appendChild(field("Name", name));
  const btns = html(`<div class="btns"><button class="btn" data-a="copy">Copy SVG</button><button class="btn" data-a="dl">${native ? "Export SVG…" : "Download SVG"}</button><button class="btn" data-a="dup">Duplicate</button><button class="btn" data-a="del">Delete</button></div>`);
  btns.querySelector('[data-a="copy"]').onclick = async () => {
    try { await navigator.clipboard.writeText(c.svg); toast("SVG copied"); } catch { toast("Couldn't reach the clipboard"); }
  };
  btns.querySelector('[data-a="dl"]').onclick = () => exportCanvas(c);
  btns.querySelector('[data-a="dup"]').onclick = async () => { active = await api("duplicate_canvas", { canvas: c.id }); renderAll(); };
  btns.querySelector('[data-a="del"]').onclick = () => deleteCanvas(c);
  if (inGrid()) {
    const ed = html(`<button class="btn">Open on its own</button>`);
    ed.onclick = () => enterIcon(c.id);
    btns.prepend(ed);
  }
  sec.appendChild(btns);
  return sec;
}

function exportCanvas(c) {
  if (native) nativeCmd("export_one", { canvas: c.id });
  else download(`${c.name}.svg`, c.svg);
}

function familySection() {
  const st = P.settings;
  const sec = html(`<div class="sec"><h3>Family<span class="k">every shape</span></h3><div class="note">Stroke and corner radius apply to everything you draw.</div></div>`);
  const sizes = [12, 16, 20, 24, 32, 48, 64];
  const size = html(`<select class="sel-in"></select>`);
  for (const v of sizes) size.appendChild(html(`<option value="${v}" ${v === st.size ? "selected" : ""}>${v} × ${v}</option>`));
  if (!sizes.includes(st.size)) size.appendChild(html(`<option selected value="${st.size}">${st.size} × ${st.size}</option>`));
  size.onchange = async () => { await setSettings({ size: +size.value }); if (!inGrid()) zoomToRect(0, 0, S(), S()); };
  sec.appendChild(field("Canvas", size));
  sec.appendChild(field("Stroke", numField("px", st.stroke, (v, s) => setSettings({ stroke: v }, s), { step: 0.25 })));
  sec.appendChild(field("Corner radius", numField("px", st.radius, (v, s) => setSettings({ radius: v }, s), { step: 0.25 })));
  sec.appendChild(field("Caps", seg([["round", "Round"], ["butt", "Butt"], ["square", "Square"]], st.linecap, (v) => setSettings({ linecap: v }))));
  sec.appendChild(field("Joins", seg([["round", "Round"], ["miter", "Miter"], ["bevel", "Bevel"]], st.linejoin, (v) => setSettings({ linejoin: v }))));
  const colors = html(`<div class="colors"></div>`);
  const cur = html(`<button class="sw ${st.color === "currentColor" ? "on" : ""}" title="currentColor (inherits text color)" style="background:linear-gradient(135deg,#1e1e1e 50%,#fff 50%)"></button>`);
  cur.onclick = () => setSettings({ color: "currentColor" });
  colors.appendChild(cur);
  for (const c of ["#1e1e1e", "#0d99ff", "#f24822", "#14ae5c"]) {
    const b = html(`<button class="sw ${st.color === c ? "on" : ""}" style="background:${c}" title="${c}"></button>`);
    b.onclick = () => setSettings({ color: c });
    colors.appendChild(b);
  }
  const pick = html(`<input type="color" value="${st.color.startsWith("#") ? st.color : "#1e1e1e"}" />`);
  pick.onchange = () => setSettings({ color: pick.value });
  colors.appendChild(pick);
  sec.appendChild(field("Color", colors));
  return sec;
}

function download(name, text) {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([text], { type: "image/svg+xml" }));
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
}

// ---------- menus, toast ----------

const menu = $("menu");
function closeMenu() { menu.hidden = true; menu.replaceChildren(); }
let lastMenuAt = { x: 0, y: 0 };
function showMenu(x, y, items) {
  lastMenuAt = { x, y };
  menu.replaceChildren();
  for (const it of items) {
    if (it.sep) { menu.appendChild(document.createElement("hr")); continue; }
    if (it.head) { menu.appendChild(html(`<div class="mh">${it.head}</div>`)); continue; }
    if (it.node) { menu.appendChild(it.node); continue; }
    const row = html(`<div class="mi ${it.disabled ? "dis" : ""} ${it.checked ? "check" : ""}"><span>${it.label}</span><span class="kb">${it.kb ?? ""}</span></div>`);
    row.onclick = () => { if (it.disabled) return; closeMenu(); it.action(); };
    menu.appendChild(row);
  }
  menu.style.left = "-9999px";
  menu.hidden = false;
  const r = menu.getBoundingClientRect();
  menu.style.left = Math.min(x, innerWidth - r.width - 8) + "px";
  menu.style.top = Math.min(y, innerHeight - r.height - 8) + "px";
}
window.addEventListener("pointerdown", (e) => { if (!menu.hidden && !menu.contains(e.target) && !e.target.closest("#zoom-btn,#file-menu")) closeMenu(); }, true);

let toastTimer = null;
function toast(msg, actionLabel, action) {
  const t = $("toast");
  const host = P && inGrid() ? $("glyphs") : board;
  if (t.parentElement !== host) host.appendChild(t);
  t.replaceChildren(html(`<span>${esc(msg)}</span>`));
  if (actionLabel) {
    const b = html(`<button>${actionLabel}</button>`);
    b.onclick = () => { t.hidden = true; action(); };
    t.appendChild(b);
  }
  t.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (t.hidden = true), actionLabel ? 6000 : 3500);
}

// ---------- files ----------

async function afterFileSwitch() {
  trail = []; levelCanvases();
  $("gscroll").scrollTop = 0;
  active = null; sel = []; selEdge = null; canvasSel = false; pen = null; editPath = null; graphFor = undefined;
  renderAll();
  zoomFit();
}

async function fileCmd(cmd, args = {}) {
  await api(cmd, args);
  await afterFileSwitch();
}

async function nativeCmd(cmd, args = {}) {
  try {
    const r = await invoke(cmd, args);
    if (typeof r === "string") toast(r);
    return r;
  } catch (e) { toast(String(e.message ?? e)); }
}

function renameFile() {
  renameInline($("file-name"), P.file.name, async (v) => { await api("rename_file", { to: v }); }, "txt");
}

$("file-menu").onclick = (e) => {
  if (!menu.hidden) return closeMenu();
  const r = e.currentTarget.getBoundingClientRect();
  showMenu(r.left, r.bottom + 4, [
    { label: "Browse files…", kb: "⌘O", action: openFiles },
    { label: "New file", action: () => fileCmd("new_file") },
    { label: "Rename…", action: renameFile },
    { label: "Duplicate", action: () => fileCmd("duplicate_file") },
    { sep: true },
    { label: native ? "Export all SVGs to folder…" : "Download all SVGs", disabled: !P.icons.length, action: () => native ? nativeCmd("export_all") : P.icons.forEach((c, i) => setTimeout(() => download(`${c.name}.svg`, c.svg), i * 150)) },
    { label: native ? "Export this icon…" : "Download this icon", disabled: !active, action: () => exportCanvas(canvas()) },
    ...(native ? [{ sep: true }, { label: "Show files in Finder", action: () => nativeCmd("reveal_files") }] : []),
    { sep: true },
    { head: "Every change is saved" },
  ]);
};
$("file-name").parentElement.addEventListener("dblclick", renameFile);
$("files-btn").onclick = openFiles;
$("files-close").onclick = closeFiles;
$("files-new").onclick = async () => { closeFiles(); await fileCmd("new_file"); };

async function openFiles() {
  closeMenu();
  $("files").hidden = false;
  await renderFiles();
}
function closeFiles() { $("files").hidden = true; }

function ago(secs) {
  const d = Date.now() / 1000 - secs;
  if (d < 60) return "just now";
  if (d < 3600) return `${Math.round(d / 60)} min ago`;
  if (d < 86400) return `${Math.round(d / 3600)} h ago`;
  return new Date(secs * 1000).toLocaleDateString();
}

async function renderFiles() {
  const r = await invoke("call", { cmd: "list_files", args: {} });
  $("files-folder").textContent = r.folder;
  const grid = $("files-grid");
  grid.replaceChildren();
  for (const f of r.files) {
    const pv = f.ok
      ? (f.previews.length ? f.previews.map((s) => `<span class="ic">${s}</span>`).join("") : `<span class="none">Empty artboard</span>`)
      : `<span class="none">${esc(f.error)}</span>`;
    const card = html(`<div class="fcard ${f.name === r.current ? "cur" : ""}"><div class="pv">${pv}</div>
      <div class="meta"><div class="nm">${esc(f.name)}</div><div class="sub">${f.ok ? `${f.canvases} canvas${f.canvases === 1 ? "" : "es"} · ${f.assets} asset${f.assets === 1 ? "" : "s"} · ` : ""}${ago(f.modified)}</div></div></div>`);
    const open = async () => { if (!f.ok) return; closeFiles(); if (f.name !== P.file.name) await fileCmd("open_file", { name: f.name }); };
    card.onclick = (e) => { if (!e.target.closest("input")) open(); };
    const rename = () => renameInline(card.querySelector(".nm"), f.name, async (v) => { await api("rename_file", { name: f.name, to: v }); await renderFiles(); });
    card.querySelector(".nm").addEventListener("click", (e) => { if (e.detail === 2) { e.stopPropagation(); rename(); } });
    card.querySelector(".nm").addEventListener("dblclick", (e) => { e.stopPropagation(); });
    card.oncontextmenu = (e) => {
      e.preventDefault();
      showMenu(e.clientX, e.clientY, [
        { label: "Open", disabled: !f.ok, action: open },
        { label: "Rename", action: rename },
        { label: "Duplicate", disabled: !f.ok, action: async () => { await api("duplicate_file", { name: f.name }); await afterFileSwitch(); await renderFiles(); } },
        { sep: true },
        { label: "Delete", action: async () => { await api("delete_file", { name: f.name }); await afterFileSwitch(); await renderFiles(); toast(`Moved “${f.name}” to the files folder's .trash`); } },
      ]);
    };
    grid.appendChild(card);
  }
}

// ---------- top bar ----------

async function undo() { if (P.can_undo) await run("undo"); }
async function redo() { if (P.can_redo) await run("redo"); }
$("undo").onclick = undo;
$("redo").onclick = redo;

$("zoom-btn").onclick = (e) => {
  if (!menu.hidden) return closeMenu();
  const r = e.currentTarget.getBoundingClientRect();
  const input = html(`<input class="zin" value="${Math.round(view.z * 100)}%" />`);
  input.onkeydown = (ev) => {
    ev.stopPropagation();
    if (ev.key === "Enter") { const v = parseFloat(input.value); if (v > 0) zoomAt(v / 100, ...boardCenter()); closeMenu(); }
    if (ev.key === "Escape") closeMenu();
  };
  showMenu(r.right - 220, r.bottom + 4, [
    { node: input },
    { label: "Zoom in", kb: "+", action: () => zoomBy(2) },
    { label: "Zoom out", kb: "−", action: () => zoomBy(0.5) },
    { label: "Zoom to fit", kb: "⇧1", action: zoomFit },
    { label: "Zoom to selection", kb: "⇧2", action: zoomSelection },
    { sep: true },
    { label: "Zoom to 100%", kb: "⇧0", action: () => zoomAt(1, ...boardCenter()) },
    { label: "Zoom to 800%", action: () => zoomAt(8, ...boardCenter()) },
    { label: "Zoom to 1600%", action: () => zoomAt(16, ...boardCenter()) },
    { sep: true },
    { label: "Scroll wheel zooms", checked: wheelZoom, action: () => { wheelZoom = !wheelZoom; localStorage.setItem("icon-builder.wheelZoom", wheelZoom ? "1" : "0"); toast(wheelZoom ? "Mouse wheel zooms; ⇧ + wheel pans" : "Wheel pans; ⌘ + wheel zooms"); } },
  ]);
  menu.style.width = "220px";
  setTimeout(() => { input.focus(); input.select(); });
};

// ---------- keyboard ----------

window.addEventListener("keydown", async (e) => {
  const tag = e.target.tagName;
  if (tag === "INPUT" || tag === "SELECT" || tag === "TEXTAREA") { if (e.key === "Escape") e.target.blur(); return; }
  const mod = e.metaKey || e.ctrlKey;
  const k = e.key.toLowerCase();
  if (!$("files").hidden) { if (e.key === "Escape") closeFiles(); return; }
  // On the grid, keys go to the grid unless shapes are selected (or being drawn) on the focused icon.
  if (inGrid() && !pen && !editPath && !(area === "board" && sel.length)) {
    if (mod && k === "z") { e.preventDefault(); e.shiftKey ? redo() : undo(); return; }
    if (mod && k === "y") { e.preventDefault(); redo(); return; }
    if (mod && k === "o") { e.preventDefault(); openFiles(); return; }
    return gridKey(e, mod, k);
  }
  if (e.code === "Space") { e.preventDefault(); if (!space) { space = true; board.classList.add("space"); } return; }
  if (e.code === "KeyZ" && !mod) { e.preventDefault(); setZoomKey(true, e.altKey); return; }
  if (e.key === "Alt" && zoomKey) setZoomKey(true, true);
  if (mod && k === "z") { e.preventDefault(); e.shiftKey ? redo() : undo(); return; }
  if (mod && k === "y") { e.preventDefault(); redo(); return; }
  if (mod && k === "o") { e.preventDefault(); openFiles(); return; }
  if (mod && k === "s" && !e.altKey) { e.preventDefault(); toast("Already saved: every change goes to disk"); return; }
  if ((mod && (e.key === "=" || e.key === "+")) || (!mod && (e.key === "=" || e.key === "+"))) { e.preventDefault(); zoomBy(2); return; }
  if ((mod && e.key === "-") || (!mod && (e.key === "-" || e.key === "_"))) { e.preventDefault(); zoomBy(0.5); return; }
  if (e.shiftKey && e.code === "Digit0") { e.preventDefault(); zoomAt(1, ...boardCenter()); return; }
  if (e.shiftKey && e.code === "Digit1") { e.preventDefault(); zoomFit(); return; }
  if (e.shiftKey && e.code === "Digit2") { e.preventDefault(); zoomSelection(); return; }

  if (pen) {
    if (e.key === "Escape" || e.key === "Enter") { e.preventDefault(); finishPen(); return; }
    if (e.key === "Backspace" || e.key === "Delete") { e.preventDefault(); pen.points.pop(); if (!pen.points.length) pen = null; drawOverlay(); renderInspector(); return; }
  }
  if (editPath) {
    if (e.key === "Escape" || e.key === "Enter") { e.preventDefault(); exitPathEdit(); return; }
    if (e.key === "Backspace" || e.key === "Delete") { e.preventDefault(); deleteAnchor(); return; }
  }
  if (e.key === "Escape") {
    closeMenu();
    if (scope != null) { sel = [scope]; scope = chainOf(scope)[1] ?? null; }
    else if (trail.length && !sel.length && !selEdge && tool === "move") { leaveAsset(); return; }
    else { sel = []; selEdge = null; canvasSel = trail.length > 0; }
    setTool("move"); renderAll(); return;
  }
  if (!mod && !e.altKey) {
    const t = TOOLS.find((t) => t.key && t.key.toLowerCase() === k);
    if (t) { e.preventDefault(); setTool(t.id); renderInspector(); return; }
  }
  if (mod && k === "c") { e.preventDefault(); copySel(); return; }
  if (mod && k === "v") { e.preventDefault(); paste(); return; }
  if (mod && k === "d") { e.preventDefault(); duplicateSel(); return; }
  if (mod && e.altKey && e.code === "KeyK" && sel.length === 1) { e.preventDefault(); saveAsset(sel[0]); return; }
  if (mod && e.altKey && e.code === "KeyB") { e.preventDefault(); combine("subtract"); return; }
  if (mod && !e.altKey && e.code === "KeyG") { e.preventDefault(); e.shiftKey ? ungroupSel() : groupSel(); return; }

  if (area === "nodes") {
    if (e.key === "Backspace" || e.key === "Delete") {
      e.preventDefault();
      if (selEdge) await run("disconnect", { edge: selEdge });
      else if (sel.length) await deleteSel();
    }
    return;
  }
  const c = canvas();
  if (!c) return;
  if ((e.key === "Backspace" || e.key === "Delete")) {
    e.preventDefault();
    if (sel.length) deleteSel();
    else if (canvasSel && c.asset) toast("To delete this asset, use the menu on its name or in the Assets panel.");
    else if (canvasSel) deleteCanvas(c);
    return;
  }
  if (e.key === "Enter" && sel.length === 1 && kindOf(node(sel[0])) === "path") { e.preventDefault(); enterPathEdit(sel[0]); return; }
  if (!sel.length) return;
  const step = e.shiftKey ? 2 : 1;
  const nudge = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[e.key];
  if (nudge) { e.preventDefault(); await run("move_shapes", { ids: sel, dx: nudge[0], dy: nudge[1] }); return; }
  if (e.key === "]" && sel.length === 1) { e.preventDefault(); run("reorder", { id: rootOf(sel[0]), top: true }); return; }
  if (e.key === "[" && sel.length === 1) { e.preventDefault(); run("reorder", { id: rootOf(sel[0]), top: false }); return; }
  if (mod && e.shiftKey && k === "h") { e.preventDefault(); toggleHidden(); }
});
const releaseSpace = () => { space = false; board.classList.remove("space"); };
window.addEventListener("keyup", (e) => {
  if (e.code === "Space") releaseSpace();
  if (e.code === "KeyZ") setZoomKey(false);
  if (e.key === "Alt" && zoomKey) setZoomKey(true, false);
});
window.addEventListener("blur", () => { releaseSpace(); setZoomKey(false); });

// ---------- start ----------

// ---------- the grid of icons ----------

const gscroll = $("gscroll"), gspace = $("gspace");
const G_PAD = 0, G_GAP = 0, G_NAME = 0;
let gridKeyCache = "", gridDrag = null, gridLastDown = null;

function gridMetrics() {
  const w = gscroll.clientWidth - G_PAD * 2;
  const cell = Math.max(24, (w - G_GAP * (gridCols - 1)) / gridCols);
  const rowH = cell + G_NAME + G_GAP;
  const n = P.icons.length + 1; // the trailing "+"
  return { cell, rowH, n, rows: Math.ceil(n / gridCols) };
}
const cellPos = (i, m) => ({ x: G_PAD + (i % gridCols) * (m.cell + G_GAP), y: G_PAD + Math.floor(i / gridCols) * m.rowH });

const elemStr = (e) => e.type === "rect" ? `<rect x="${e.x}" y="${e.y}" width="${e.w}" height="${e.h}" rx="${e.rx}"/>`
  : e.type === "circle" ? `<circle cx="${e.cx}" cy="${e.cy}" r="${e.r}"/>` : `<path d="${e.d}"/>`;
// An icon on its whole canvas (c.svg is cropped to the drawing).
function iconSvg(c) {
  const st = P.settings, s = S();
  const body = c.render.map((it) => it.elements.map(elemStr).join("")).join("");
  return `<svg class="art" viewBox="0 0 ${s} ${s}" fill="none" stroke="${st.color === "currentColor" ? "currentColor" : st.color}" stroke-width="${st.stroke}" stroke-linecap="${st.linecap}" stroke-linejoin="${st.linejoin}">${body}</svg>`;
}
function pixelGrid(cellPx) {
  const s = S();
  if (cellPx / s < 3) return "";
  let d = "";
  for (let k = 1; k < s; k++) d += `M${k} 0V${s}M0 ${k}H${s}`;
  const u = s / 24;
  return `<svg class="pgrid" viewBox="0 0 ${s} ${s}"><path d="${d}"/><rect class="key" x="${2 * u}" y="${2 * u}" width="${20 * u}" height="${20 * u}"/><circle class="key" cx="${12 * u}" cy="${12 * u}" r="${10 * u}"/></svg>`;
}

// Draws only the rows in view (plus one either side), so thousands of icons stay quick.
function renderGrid(force = false) {
  if (!P || !inGrid()) return;
  const m = gridMetrics();
  $("gcols").value = gridCols; $("gcols-v").textContent = gridCols;
  $("gcount").textContent = `${P.icons.length} icon${P.icons.length === 1 ? "" : "s"}`;
  gspace.style.height = G_PAD * 2 + m.rows * m.rowH - G_GAP + "px";
  const top = gscroll.scrollTop, h = gscroll.clientHeight;
  const r0 = Math.max(0, Math.floor((top - G_PAD) / m.rowH) - 1);
  const r1 = Math.min(m.rows - 1, Math.floor((top + h - G_PAD) / m.rowH) + 1);
  const key = `${r0},${r1},${m.cell},${gridCols}`;
  if (!force && key === gridKeyCache) return;
  gridKeyCache = key;
  const frag = document.createDocumentFragment();
  for (let i = r0 * gridCols; i <= Math.min(m.n - 1, (r1 + 1) * gridCols - 1); i++) {
    const p = cellPos(i, m);
    const c = P.icons[i];
    const d = document.createElement("div");
    d.style.cssText = `left:${p.x}px;top:${p.y}px;width:${m.cell}px`;
    if (!c) {
      d.className = "glyph add";
      d.title = "New icon";
      d.innerHTML = `<div class="gbox" style="height:${m.cell}px"><svg viewBox="0 0 24 24"><path d="M12 6v12M6 12h12"/></svg></div>`;
    } else {
      const focus = c.id === active;
      d.className = "glyph" + (focus ? " focus" : "") + (gridDrag?.id === c.id && gridDrag.moving ? " lifted" : "");
      d.dataset.id = c.id;
      d.dataset.i = i;
      d.title = c.name;
      d.innerHTML = `<div class="gbox" style="height:${m.cell}px">${focus ? pixelGrid(m.cell * ART) : ""}${focus ? "" : iconSvg(c)}</div>`;
    }
    frag.appendChild(d);
  }
  gspace.replaceChildren(frag);
  if (gridDrag?.moving) drawDropMark();
  syncGridBoard();
}

// Lines the board's view up with the focused cell's canvas.
const ART = 0.56; // share of a cell the icon's canvas takes (keep in step with --inset in the CSS)
function syncGridBoard() {
  if (!inGrid()) return;
  const i = P.icons.findIndex((c) => c.id === active);
  const m = gridMetrics();
  if (i < 0) { view = { x: -1e5, y: -1e5, z: 1 }; return applyView(); }
  const p = cellPos(i, m), g = gscroll.getBoundingClientRect(), b = board.getBoundingClientRect();
  const side = m.cell * ART, off = (m.cell - side) / 2;
  view = { x: g.left - b.left + p.x + off, y: g.top - b.top + p.y - gscroll.scrollTop + off, z: side / S() };
  applyView();
}

function focusIcon(id, scrollTo = true) {
  if (active !== id) { sel = []; selEdge = null; scope = null; }
  active = id; canvasSel = true; area = "grid";
  renderBoard(); renderLeft(); renderGraph(); renderInspector();
  if (scrollTo) revealIcon(id);
}
function revealIcon(id) {
  const i = P.icons.findIndex((c) => c.id === id);
  if (i < 0) return;
  const m = gridMetrics(), p = cellPos(i, m);
  const top = gscroll.scrollTop, h = gscroll.clientHeight;
  if (p.y - 8 < top) gscroll.scrollTop = p.y - G_PAD;
  else if (p.y + m.rowH > top + h) gscroll.scrollTop = p.y + m.rowH - h + G_PAD - G_GAP;
}
function setCols(n) {
  gridCols = Math.min(12, Math.max(3, Math.round(n)));
  localStorage.setItem("icon-builder.cols", gridCols);
  // Keep the focused icon (or the top row) in view while the cells resize.
  renderGrid(true);
  if (active) revealIcon(active);
}

async function addIcon() {
  const id = await api("add_canvas", {});
  active = id; sel = []; canvasSel = true;
  renderAll();
  revealIcon(id);
  toast("New icon added. Pick a tool below and draw on it.");
}

function iconMenu(e, c) {
  showMenu(e.clientX, e.clientY, [
    { label: "Open on its own", kb: "↵", action: () => enterIcon(c.id) },
    { label: "Rename", action: renameFocused },
    { label: "Duplicate", kb: "⌘D", action: async () => { active = await api("duplicate_canvas", { canvas: c.id }); renderAll(); revealIcon(active); } },
    { label: "Copy SVG", action: async () => { try { await navigator.clipboard.writeText(c.svg); toast("SVG copied"); } catch { toast("Couldn't reach the clipboard"); } } },
    { label: native ? "Export SVG…" : "Download SVG", action: () => exportCanvas(c) },
    { sep: true },
    { label: "Delete icon", kb: "⌫", action: () => deleteCanvas(c) },
  ]);
}
// The name lives in the Layers panel, not on the grid.
function renameFocused() {
  const c = canvas();
  if (!c) return;
  setLeftTab("canvases");
  renameInline($("layer-list").querySelector(".icon-row.open .name"), c.name, (v) => run("rename_canvas", { canvas: c.id, name: v }));
}

gscroll.addEventListener("scroll", () => requestAnimationFrame(() => { renderGrid(); syncGridBoard(); }));
new ResizeObserver(() => P && renderGrid(true)).observe(gscroll);
$("gcols").addEventListener("input", (e) => setCols(+e.target.value));
for (const id of ["gcols"]) $(id).addEventListener("keydown", (e) => { if (e.key !== "Tab") { e.stopPropagation(); } if (e.key === "Escape") e.target.blur(); });
// ⌘ + scroll or a pinch changes how many icons fit in a row.
let gridWheel = 0;
gscroll.addEventListener("wheel", (e) => {
  if (!(e.ctrlKey || e.metaKey)) return;
  e.preventDefault();
  gridWheel += e.deltaY * (e.ctrlKey ? 1 : 0.25);
  if (Math.abs(gridWheel) > 25) { setCols(gridCols + Math.sign(gridWheel)); gridWheel = 0; }
}, { passive: false });
gscroll.addEventListener("gesturestart", (e) => e.preventDefault());

gscroll.addEventListener("contextmenu", (e) => {
  e.preventDefault();
  const g = e.target.closest(".glyph[data-id]");
  if (!g) return showMenu(e.clientX, e.clientY, [{ label: "New icon", action: addIcon }]);
  const c = canvas(+g.dataset.id);
  focusIcon(c.id, false);
  iconMenu(e, c);
});

gscroll.addEventListener("pointerdown", (e) => {
  closeMenu();
  area = "grid";
  if (e.button !== 0 || e.target.closest("input")) return;
  const g = e.target.closest(".glyph");
  if (!g) { gscroll.focus({ preventScroll: true }); return; }
  e.preventDefault();
  gscroll.focus({ preventScroll: true });
  if (g.classList.contains("add")) { addIcon(); return; }
  const id = +g.dataset.id;
  // Cells are redrawn between the two clicks, so time the double-click here.
  const now = performance.now(), prev = gridLastDown;
  gridLastDown = { t: now, id, x: e.clientX, y: e.clientY };
  if (prev && prev.id === id && now - prev.t < 450 && Math.hypot(e.clientX - prev.x, e.clientY - prev.y) < 6) {
    gridLastDown = null;
    return enterIcon(id);
  }
  focusIcon(id, false);
  gridDrag = { id, from: P.icons.findIndex((c) => c.id === id), sx: e.clientX, sy: e.clientY, x: e.clientX, y: e.clientY, moving: false };
  gscroll.setPointerCapture(e.pointerId);
});

// Where a dragged icon would land: before the cell under the pointer, or
// after it when the pointer is past the cell's middle.
function dropSpot() {
  const m = gridMetrics(), r = gscroll.getBoundingClientRect(), n = P.icons.length;
  const x = gridDrag.x - r.left, y = gridDrag.y - r.top + gscroll.scrollTop;
  const row = Math.min(Math.floor(n / gridCols), Math.max(0, Math.floor((y - G_PAD + G_GAP / 2) / m.rowH)));
  const col = Math.min(gridCols, Math.max(0, Math.floor((x - G_PAD - m.cell / 2) / (m.cell + G_GAP)) + 1));
  const index = Math.min(n, row * gridCols + col);
  // The mark goes left of the cell it lands before, or right of the one it follows.
  const after = index === n ? n - 1 : col === gridCols ? index - 1 : null;
  return { index, mark: after != null ? { i: after, right: true } : { i: index, right: false } };
}
function drawDropMark() {
  gspace.querySelector(".dropmark")?.remove();
  const ghost = document.querySelector(".gghost");
  if (ghost) { ghost.style.left = gridDrag.x + "px"; ghost.style.top = gridDrag.y + "px"; }
  const m = gridMetrics(), spot = dropSpot();
  gridDrag.to = spot.index;
  if (spot.mark.i < 0) return;
  const p = cellPos(spot.mark.i, m);
  const x = spot.mark.right ? p.x + m.cell + G_GAP / 2 : p.x - G_GAP / 2;
  const mark = document.createElement("div");
  mark.className = "dropmark";
  mark.style.cssText = `left:${x - 1}px;top:${p.y}px;height:${m.cell}px`;
  gspace.appendChild(mark);
}
function gridAutoScroll() {
  if (!gridDrag?.moving) return;
  const r = gscroll.getBoundingClientRect(), edge = 48;
  const dy = gridDrag.y < r.top + edge ? -(r.top + edge - gridDrag.y) : gridDrag.y > r.bottom - edge ? gridDrag.y - (r.bottom - edge) : 0;
  if (dy) { gscroll.scrollTop += dy * 0.4; renderGrid(); drawDropMark(); }
  requestAnimationFrame(gridAutoScroll);
}
gscroll.addEventListener("pointermove", (e) => {
  if (!gridDrag) return;
  gridDrag.x = e.clientX; gridDrag.y = e.clientY;
  if (!gridDrag.moving) {
    if (Math.hypot(e.clientX - gridDrag.sx, e.clientY - gridDrag.sy) < 5) return;
    gridDrag.moving = true;
    gridLastDown = null;
    const c = canvas(gridDrag.id);
    document.body.appendChild(html(`<div class="gghost">${iconSvg(c)}</div>`));
    renderGrid(true);
    requestAnimationFrame(gridAutoScroll);
  }
  drawDropMark();
});
const endGridDrag = async () => {
  const d = gridDrag;
  gridDrag = null;
  document.querySelector(".gghost")?.remove();
  gspace.querySelector(".dropmark")?.remove();
  if (!d?.moving) return;
  let to = d.to ?? d.from;
  if (to > d.from) to -= 1;
  if (to !== d.from) await run("move_canvas_to", { canvas: d.id, index: to });
  else renderGrid(true);
};
gscroll.addEventListener("pointerup", endGridDrag);
gscroll.addEventListener("pointercancel", endGridDrag);

function gridKey(e, mod, k) {
  // Drawing tools work right on the focused icon.
  if (!mod && !e.altKey && area !== "nodes") {
    const t = TOOLS.find((t) => t.key && t.key.toLowerCase() === k);
    if (t && active) { e.preventDefault(); setTool(t.id); renderInspector(); return; }
  }
  if (area === "nodes") {
    if (e.key === "Escape") { closeMenu(); sel = []; selEdge = null; renderAll(); return; }
    if (e.key === "Backspace" || e.key === "Delete") {
      e.preventDefault();
      if (selEdge) run("disconnect", { edge: selEdge });
      else if (sel.length) deleteSel();
      return;
    }
    if (mod && k === "d") { e.preventDefault(); duplicateSel(); return; }
    if (mod && k === "c") { e.preventDefault(); copySel(); return; }
    if (mod && k === "v") { e.preventDefault(); paste(); return; }
    if (mod && !e.altKey && e.code === "KeyG") { e.preventDefault(); e.shiftKey ? ungroupSel() : groupSel(); return; }
    return;
  }
  const i = P.icons.findIndex((c) => c.id === active);
  const c = canvas();
  if (e.key === "-" || e.key === "_") { e.preventDefault(); setCols(gridCols + 1); return; }
  if (e.key === "=" || e.key === "+") { e.preventDefault(); setCols(gridCols - 1); return; }
  if (e.key === "Escape") { closeMenu(); if (tool !== "move") setTool("move"); return; }
  const move = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -gridCols, ArrowDown: gridCols }[e.key];
  if (move) {
    e.preventDefault();
    if (!P.icons.length) return;
    const j = i < 0 ? 0 : Math.min(P.icons.length - 1, Math.max(0, i + move));
    focusIcon(P.icons[j].id);
    return;
  }
  if (!c) return;
  if (e.key === "Enter") { e.preventDefault(); enterIcon(c.id); return; }
  if (e.key === "Backspace" || e.key === "Delete") { e.preventDefault(); deleteCanvas(c); return; }
  if (mod && k === "d") { e.preventDefault(); api("duplicate_canvas", { canvas: c.id }).then((id) => { active = id; renderAll(); revealIcon(id); }); return; }
  if (mod && k === "c") { e.preventDefault(); navigator.clipboard.writeText(c.svg).then(() => toast("SVG copied"), () => toast("Couldn't reach the clipboard")); }
}

(async () => {
  try { native = (await invoke("call", { cmd: "file_info", args: {} })) && !!window.__TAURI_INTERNALS__; } catch { native = false; }
  await api("get_project");
  renderNodeList();
  renderAll();
  zoomFit();
})();
