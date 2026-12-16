// Icon Builder UI. Geometry and the recipe live in the Rust core; this file
// draws them and turns input into core commands (all through one `call`).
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
const STORE = "icon-builder.project.v1";
const ZOOM_MIN = 0.25, ZOOM_MAX = 256;
const ICON = {
  eye: `<svg viewBox="0 0 24 24"><path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/></svg>`,
  eyeOff: `<svg viewBox="0 0 24 24"><path d="M3 3l18 18"/><path d="M10.6 5.1A10 10 0 0 1 12 5c6.5 0 10 7 10 7a17 17 0 0 1-2.6 3.4M6.6 6.6A17 17 0 0 0 2 12s3.5 7 10 7a9.7 9.7 0 0 0 5.4-1.6"/></svg>`,
  subtract: `<svg viewBox="0 0 24 24"><circle cx="9" cy="12" r="6"/><path d="M15 7.5A6 6 0 1 1 15 16.5"/></svg>`,
  union: `<svg viewBox="0 0 24 24"><circle cx="9" cy="12" r="6"/><circle cx="15" cy="12" r="6"/></svg>`,
  output: `<svg viewBox="0 0 24 24"><rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/></svg>`,
};
const KIND_COLOR = { input: "var(--c-input)", subtract: "var(--c-op)", union: "var(--c-op)", output: "var(--c-out)" };

// ---------- state ----------

let P = null;               // project view from the core
let LIB = null;             // { categories, primitives }
let view = { x: 0, y: 0, z: 1 };   // board: screen = world * z + (x, y); world unit = canvas px
let gview = { x: 20, y: 20, z: 1 }; // node editor
let active = null;          // active canvas id
let selLayers = [];         // node ids selected on the active canvas
let selNodes = [];          // node ids selected in the node editor
let selEdge = null;
let area = "board";         // where keyboard input goes: "board" | "nodes"
let space = false;
let wheelZoom = localStorage.getItem("icon-builder.wheelZoom") === "1";
let layout = [];            // [{ id, x, y }] canvas positions in world px
let native = false;         // running in the app (files on disk) vs the browser harness
let doc = null;             // { name, path } of the open family file

const S = () => P.settings.size;
const canvas = (id = active) => P.canvases.find((c) => c.id === id);
const node = (id) => P.nodes.find((n) => n.id === id);
const prim = (id) => LIB.primitives.find((p) => p.id === id);
const iconSvg = (src) => `<svg viewBox="0 0 24 24">${prim(src)?.svg ?? ""}</svg>`;
const nodeIcon = (n) => (n.type === "input" ? iconSvg(n.source) : ICON[n.type]);
const layerKind = (l) => (l.kind === "input" ? "input" : l.kind);

async function api(cmd, args = {}) {
  try {
    const r = await invoke("call", { cmd, args });
    if (r && r.view) {
      P = r.view;
      scheduleSave();
      return r.ret;
    }
    return r;
  } catch (e) {
    toast(String(e.message ?? e));
    throw e;
  }
}

// Run a command and redraw everything.
async function run(cmd, args) {
  const ret = await api(cmd, args);
  renderAll();
  return ret;
}

let saveTimer = null;
function scheduleSave() {
  if (native) return; // the app saves to disk itself after every change
  clearTimeout(saveTimer);
  saveTimer = setTimeout(async () => {
    const proj = await invoke("call", { cmd: "save", args: {} });
    localStorage.setItem(STORE, JSON.stringify(proj));
  }, 400);
}

// ---------- tree helpers ----------

function findLayer(l, id) {
  if (!l) return null;
  if (l.node === id) return l;
  for (const c of l.children) { const f = findLayer(c, id); if (f) return f; }
  return null;
}
function leavesOf(l, out = new Set()) {
  if (!l) return out;
  if (l.kind === "input") out.add(l.node);
  l.children.forEach((c) => leavesOf(c, out));
  return out;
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

// ---------- render all ----------

function renderAll() {
  if (active && !canvas(active)) active = null;
  if (!active && P.canvases.length) active = P.canvases[0].id;
  const c = canvas();
  selLayers = c ? selLayers.filter((id) => findLayer(c.layers, id)) : [];
  selNodes = selNodes.filter((id) => node(id));
  if (selEdge && !P.edges.some((e) => e.id === selEdge)) selEdge = null;
  $("undo").disabled = !P.can_undo;
  $("redo").disabled = !P.can_redo;
  $("doc-title").textContent = `${doc ? doc.name + " · " : ""}${P.canvases.length} icon${P.canvases.length === 1 ? "" : "s"} · ${S()}px · stroke ${P.settings.stroke}`;
  renderBoard();
  renderLeft();
  renderGraph();
  renderInspector();
}

// ---------- board ----------

function computeLayout() {
  const n = P.canvases.length, s = S();
  const cols = Math.max(1, Math.min(8, Math.ceil(Math.sqrt(n * 2))));
  const gx = s * 0.75, gy = s * 1.1;
  layout = P.canvases.map((c, i) => ({ id: c.id, x: (i % cols) * (s + gx), y: Math.floor(i / cols) * (s + gy) }));
}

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
  computeLayout();
  const world = $("world");
  world.replaceChildren();
  const s = S();
  const litLayers = new Set();
  const c0 = canvas();
  if (c0) selLayers.forEach((id) => leavesOf(findLayer(c0.layers, id), litLayers));
  // Nodes selected in the graph light up on every canvas that uses them.
  const litNodes = new Set(selNodes);

  for (const c of P.canvases) {
    const wrap = document.createElement("div");
    wrap.className = "cv" + (c.id === active ? " active" : "");
    wrap.dataset.id = c.id;
    const label = html(`<div class="label"><span class="mini">${c.svg}</span><span class="nm">${esc(c.name)}</span></div>`);
    label.addEventListener("pointerdown", (e) => { e.stopPropagation(); selectCanvas(c.id); });
    label.addEventListener("dblclick", () => renameCanvasInline(c.id, label.querySelector(".nm")));
    wrap.appendChild(label);
    const svg = el("svg", { class: "canvas", viewBox: `0 0 ${s} ${s}` }, wrap);
    el("g", { class: "grid" }, svg);
    el("g", { class: "keylines" }, svg);
    const shapes = el("g", { class: "shapes", ...strokeAttrs() }, svg);
    for (const item of c.render) {
      const g = el("g", {}, shapes);
      g.dataset.id = item.shape;
      const hit = el("g", { class: "hit" }, g);
      drawElements(hit, item.elements);
      drawElements(g, item.elements);
      if (c.id === active && litLayers.has(item.shape)) g.classList.add("lit");
      else if (litNodes.has(item.shape)) g.classList.add("lit-soft");
      if (P.settings.color !== "currentColor" && (g.classList.contains("lit") || g.classList.contains("lit-soft"))) g.setAttribute("stroke", "currentColor");
    }
    world.appendChild(wrap);
  }
  if (!P.canvases.length) {
    world.appendChild(html(`<div class="empty" style="position:absolute;left:24px;top:24px">No canvases yet. Connect something into an Output node below.</div>`));
  }
  applyView();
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
  el("rect", { x: 3 * u, y: 3 * u, width: 18 * u, height: 18 * u, rx: 2 * u }, keys);
}

function applyView() {
  const s = S();
  for (const wrap of $("world").children) {
    const pos = layout.find((l) => l.id === +wrap.dataset.id);
    if (!pos) continue;
    wrap.style.left = view.x + pos.x * view.z + "px";
    wrap.style.top = view.y + pos.y * view.z + "px";
    wrap.style.width = wrap.style.height = s * view.z + "px";
    decorate(wrap, view.z);
  }
  $("zoom-btn").firstChild.textContent = Math.round(view.z * 100) + "%";
  drawOverlay();
}

const canvasOrigin = (id) => {
  const pos = layout.find((l) => l.id === id);
  return pos ? { x: view.x + pos.x * view.z, y: view.y + pos.y * view.z } : null;
};

// Selection box and resize handles, in screen px.
function drawOverlay() {
  const ov = $("overlay");
  ov.replaceChildren();
  const c = canvas();
  if (!c || !selLayers.length) return;
  const leaves = new Set();
  selLayers.forEach((id) => leavesOf(findLayer(c.layers, id), leaves));
  const b = boxOf(c, leaves);
  if (!b) return;
  const o = canvasOrigin(c.id);
  const pad = P.settings.stroke / 2;
  const r = { x: o.x + (b.x - pad) * view.z, y: o.y + (b.y - pad) * view.z, w: (b.w + 2 * pad) * view.z, h: (b.h + 2 * pad) * view.z };
  el("rect", { class: "box", x: r.x + 0.5, y: r.y + 0.5, width: r.w, height: r.h }, ov);
  const single = selLayers.length === 1 && leaves.size === 1 && findLayer(c.layers, selLayers[0])?.kind === "input";
  if (!single) return;
  const lb = c.boxes.find((x) => x.node === [...leaves][0]);
  const hs = 7;
  const pts = { nw: [0, 0], n: [0.5, 0], ne: [1, 0], e: [1, 0.5], se: [1, 1], s: [0.5, 1], sw: [0, 1], w: [0, 0.5] };
  for (const [k, [fx, fy]] of Object.entries(pts)) {
    if (!lb.stretchable && k.length === 1 && (r.w < 40 || r.h < 40)) continue;
    const h = el("rect", { class: "handle", x: r.x + fx * r.w - hs / 2 + 0.5, y: r.y + fy * r.h - hs / 2 + 0.5, width: hs, height: hs }, ov);
    h.style.cursor = { n: "ns-resize", s: "ns-resize", e: "ew-resize", w: "ew-resize", nw: "nwse-resize", se: "nwse-resize", ne: "nesw-resize", sw: "nesw-resize" }[k];
    h.addEventListener("pointerdown", (e) => startResize(e, k, lb));
  }
  // Size badge under the box, like Figma.
  const t = `${fmt(b.w)} × ${fmt(b.h)}`;
  const tw = t.length * 5.6 + 10;
  el("rect", { class: "size", x: r.x + r.w / 2 - tw / 2, y: r.y + r.h + 6, width: tw, height: 16, rx: 3 }, ov);
  el("text", { class: "size-t", x: r.x + r.w / 2, y: r.y + r.h + 14 }, ov).textContent = t;
}

const fmt = (v) => String(Math.round(v * 100) / 100);

function zoomAt(z, cx, cy) {
  z = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, z));
  const r = $("board").getBoundingClientRect();
  const px = cx - r.left, py = cy - r.top;
  view.x = px - ((px - view.x) / view.z) * z;
  view.y = py - ((py - view.y) / view.z) * z;
  view.z = z;
  applyView();
}
const boardCenter = () => { const r = $("board").getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; };
const zoomBy = (f) => zoomAt(view.z * f, ...boardCenter());

function zoomToRect(x, y, w, h, maxZ = ZOOM_MAX) {
  const r = $("board").getBoundingClientRect();
  const pad = 56;
  const z = Math.min(maxZ, Math.max(ZOOM_MIN, Math.min((r.width - pad * 2) / Math.max(w, 1), (r.height - pad * 2) / Math.max(h, 1))));
  view.z = z;
  view.x = (r.width - w * z) / 2 - x * z;
  view.y = (r.height - h * z) / 2 - y * z + 8;
  applyView();
}

function zoomFit() {
  if (!layout.length) return;
  const s = S();
  const x1 = Math.max(...layout.map((l) => l.x)) + s, y1 = Math.max(...layout.map((l) => l.y)) + s;
  zoomToRect(0, 0, x1, y1);
}

function zoomSelection() {
  const c = canvas();
  if (!c) return zoomFit();
  const pos = layout.find((l) => l.id === c.id);
  const leaves = new Set();
  selLayers.forEach((id) => leavesOf(findLayer(c.layers, id), leaves));
  const b = selLayers.length ? boxOf(c, leaves) : null;
  if (b) zoomToRect(pos.x + b.x - 1, pos.y + b.y - 1, b.w + 2, b.h + 2);
  else zoomToRect(pos.x, pos.y, S(), S());
}

// ---------- board input ----------

const board = $("board");
let drag = null;

function selectCanvas(id) {
  if (active !== id) selLayers = [];
  active = id;
  area = "board";
  renderAll();
}

board.addEventListener("pointerdown", (e) => {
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
  const cv = e.target.closest(".cv");
  const g = e.target.closest(".shapes > g");
  if (!cv) {
    selLayers = [];
    selNodes = [];
    renderAll();
    return;
  }
  const cid = +cv.dataset.id;
  if (cid !== active) { selLayers = []; active = cid; }
  if (!g) {
    selLayers = [];
    selNodes = [];
    renderAll();
    return;
  }
  const leaf = +g.dataset.id;
  const c = canvas();
  const covered = selLayers.some((id) => leavesOf(findLayer(c.layers, id)).has(leaf));
  if (e.shiftKey) selLayers = selLayers.includes(leaf) ? selLayers.filter((x) => x !== leaf) : [...selLayers, leaf];
  else if (!covered) selLayers = [leaf];
  selNodes = [...selLayers];
  renderAll();
  if (!selLayers.length) return;
  drag = { kind: "move", sx: e.clientX, sy: e.clientY, tx: 0, ty: 0, ax: 0, ay: 0, busy: false, first: true };
  board.setPointerCapture(e.pointerId);
});

board.addEventListener("pointermove", (e) => {
  if (!drag) return;
  if (drag.kind === "pan") {
    view.x = drag.vx + e.clientX - drag.sx;
    view.y = drag.vy + e.clientY - drag.sy;
    applyView();
  } else if (drag.kind === "move") {
    drag.tx = Math.round((e.clientX - drag.sx) / view.z);
    drag.ty = Math.round((e.clientY - drag.sy) / view.z);
    pump();
  } else if (drag.kind === "resize") {
    drag.px = e.clientX; drag.py = e.clientY; drag.shift = e.shiftKey;
    pump();
  }
});

// Sends the latest drag step to the core; the first step opens one undo entry.
async function pump() {
  const d = drag;
  if (!d || d.busy) return;
  let cmd = null, args = null;
  if (d.kind === "move" && (d.tx !== d.ax || d.ty !== d.ay)) {
    args = { canvas: active, nodes: selLayers, dx: d.tx - d.ax, dy: d.ty - d.ay };
    d.ax = d.tx; d.ay = d.ty;
    cmd = "move_layers";
  } else if (d.kind === "resize" && d.px !== undefined) {
    const box = resizeBox(d);
    const k = `${box.x},${box.y},${box.w},${box.h}`;
    if (k !== d.last) { d.last = k; cmd = "set_box"; args = { canvas: active, node: d.node, ...box }; }
  }
  if (!cmd) return;
  d.busy = true;
  await api(cmd, { ...args, merge: !d.first });
  d.first = false;
  renderBoard();
  renderInspector();
  d.busy = false;
  if (drag === d) pump();
}

function startResize(e, handle, lb) {
  e.stopPropagation();
  e.preventDefault();
  area = "board";
  drag = { kind: "resize", handle, node: lb.node, b0: { ...lb.bbox }, stretch: lb.stretchable, sx: e.clientX, sy: e.clientY, first: true };
  board.setPointerCapture(e.pointerId);
}

// New centerline box for a handle drag, opposite side fixed, whole px.
function resizeBox(d) {
  const { b0, handle } = d;
  const dx = (d.px - d.sx) / view.z, dy = (d.py - d.sy) / view.z;
  let x0 = b0.x, y0 = b0.y, x1 = b0.x + b0.w, y1 = b0.y + b0.h;
  if (handle.includes("w")) x0 = Math.round(x0 + dx);
  if (handle.includes("e")) x1 = Math.round(x1 + dx);
  if (handle.includes("n")) y0 = Math.round(y0 + dy);
  if (handle.includes("s")) y1 = Math.round(y1 + dy);
  if (x1 < x0) [x0, x1] = [x1, x0];
  if (y1 < y0) [y0, y1] = [y1, y0];
  let w = x1 - x0, h = y1 - y0;
  const lockAspect = !d.stretch || d.shift;
  if (lockAspect && b0.w > 0 && b0.h > 0) {
    const ratio = b0.w / b0.h;
    const horiz = handle === "e" || handle === "w";
    const vert = handle === "n" || handle === "s";
    if (horiz || (!vert && w / b0.w >= h / b0.h)) h = w / ratio; else w = h * ratio;
    // Keep the fixed side (or the center for edge handles) in place.
    if (horiz) y0 = b0.y + b0.h / 2 - h / 2; else if (handle.includes("n")) y0 = y1 - h;
    if (vert) x0 = b0.x + b0.w / 2 - w / 2; else if (handle.includes("w")) x0 = x1 - w;
  }
  return { x: x0, y: y0, w, h };
}

const endDrag = async (e) => {
  const d = drag;
  if (!d) return;
  board.classList.remove("panning");
  if (d.kind !== "pan") {
    while (d.busy) await new Promise((r) => setTimeout(r, 8));
    drag = d; await pump();
  }
  if (drag === d) drag = null;
  renderAll();
};
board.addEventListener("pointerup", endDrag);
board.addEventListener("pointercancel", endDrag);

// Figma: scroll pans, ⌘/Ctrl + scroll or pinch zooms at the cursor.
board.addEventListener("wheel", (e) => {
  e.preventDefault();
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
new ResizeObserver(() => P && applyView()).observe(board);

function renameCanvasInline(id, nameEl) {
  const c = canvas(id);
  const input = html(`<input class="txt" style="height:20px;width:140px" />`);
  input.value = c.name;
  nameEl.replaceWith(input);
  let done = false;
  const finish = async (save) => {
    if (done) return; done = true;
    if (save) await api("rename_canvas", { canvas: id, name: input.value });
    renderAll();
  };
  input.onkeydown = (e) => { e.stopPropagation(); if (e.key === "Enter") finish(true); if (e.key === "Escape") finish(false); };
  input.onblur = () => finish(true);
  input.onpointerdown = (e) => e.stopPropagation();
  input.focus(); input.select();
}

// ---------- left panel ----------

function renderLeft() {
  const list = $("canvas-list");
  list.replaceChildren();
  $("canvas-count").textContent = P.canvases.length || "";
  if (!P.canvases.length) list.appendChild(html(`<div class="empty">Connect a node into an Output to make a canvas.</div>`));
  for (const c of P.canvases) {
    const row = html(`<div class="row ${c.id === active ? "sel" : ""}"><span class="mini">${c.svg}</span><span class="name">${esc(c.name)}</span></div>`);
    row.onclick = () => selectCanvas(c.id);
    row.ondblclick = () => { selectCanvas(c.id); zoomSelection(); };
    list.appendChild(row);
  }

  const ll = $("layer-list");
  ll.replaceChildren();
  const c = canvas();
  $("layers-sub").textContent = c ? c.name : "";
  if (!c || !c.layers) { ll.appendChild(html(`<div class="empty">Select a canvas.</div>`)); return; }
  const walk = (l, depth) => {
    const isSel = selLayers.includes(l.node);
    const lit = selNodes.includes(l.node) && !isSel;
    const row = html(`<div class="row ${isSel ? "sel" : ""} ${lit ? "lit" : ""} ${l.hidden ? "hidden" : ""}">
      <span class="ico">${l.kind === "input" ? iconSvg(l.source) : ICON[l.kind]}</span>
      <span class="name">${esc(l.name)}</span>
      ${l.tweaked ? `<span class="dot" title="Placed or resized on this canvas"></span>` : ""}
      ${l.role ? `<span class="tag">${l.role}</span>` : ""}
      <button class="eye" title="${l.hidden ? "Show" : "Hide"} on this canvas">${l.hidden ? ICON.eyeOff : ICON.eye}</button></div>`);
    row.style.paddingLeft = 12 + depth * 14 + "px";
    row.querySelector(".eye").onclick = (e) => { e.stopPropagation(); run("set_hidden", { canvas: c.id, node: l.node, hidden: !l.hidden }); };
    row.onclick = (e) => {
      if (e.shiftKey || e.metaKey) selLayers = selLayers.includes(l.node) ? selLayers.filter((x) => x !== l.node) : [...selLayers, l.node];
      else selLayers = [l.node];
      selNodes = [...selLayers];
      area = "board";
      renderAll();
    };
    ll.appendChild(row);
    l.children.forEach((ch) => walk(ch, depth + 1));
  };
  walk(c.layers, 0);
}

// ---------- node editor ----------

const graph = $("graph");
const gworld = $("gworld");

function applyGraphView() {
  gworld.style.transform = `translate(${gview.x}px, ${gview.y}px) scale(${gview.z})`;
  graph.style.backgroundSize = `${20 * gview.z}px ${20 * gview.z}px`;
  graph.style.backgroundPosition = `${gview.x}px ${gview.y}px`;
}

function outputRows(n) {
  const ins = P.edges.filter((e) => e.to === n.id).sort((a, b) => a.port - b.port);
  const rows = ins.map((e) => ({ port: e.port, edge: e, canvas: P.canvases.find((c) => c.id === e.id) }));
  rows.push({ port: ins.length ? ins[ins.length - 1].port + 1 : 0, edge: null });
  return rows;
}

function renderGraph() {
  const host = $("gnodes");
  host.replaceChildren();
  for (const n of P.nodes) {
    const color = KIND_COLOR[n.type];
    const kindName = { input: "Input", subtract: "Operation", union: "Operation", output: "Output" }[n.type];
    let body = "";
    if (n.type === "input") {
      body = `<div class="preview"><span class="big">${iconSvg(n.source)}</span><button class="swap" data-act="swap">Swap SVG</button></div>
        <div class="prow out"><span class="lbl" style="text-align:right">Shape</span><span class="port out" data-node="${n.id}"></span></div>`;
    } else if (n.type === "subtract" || n.type === "union") {
      const names = n.type === "subtract" ? ["Base", "Cutter"] : ["A", "B"];
      body = `<div class="prow out"><span class="lbl" style="text-align:right">Shape</span><span class="port out" data-node="${n.id}"></span></div>` +
        names.map((nm, i) => {
          const on = P.edges.some((e) => e.to === n.id && e.port === i);
          return `<div class="prow"><span class="port in ${on ? "on" : ""}" data-node="${n.id}" data-port="${i}"></span><span class="lbl">${nm}</span></div>`;
        }).join("") +
        (n.type === "subtract" ? `<div class="field"><span>Gap</span><input data-act="gap" type="number" step="0.25" min="0" max="8" value="${n.gap}" /></div>` : "");
    } else {
      body = outputRows(n).map((r) => r.edge
        ? `<div class="prow"><span class="port in on" data-node="${n.id}" data-port="${r.port}"></span><span class="mini">${r.canvas?.svg ?? ""}</span><span class="lbl">${esc(r.canvas?.name ?? "")}</span></div>`
        : `<div class="prow new"><span class="port in" data-node="${n.id}" data-port="${r.port}"></span><span class="lbl">New canvas</span></div>`).join("");
    }
    const div = html(`<div class="gn ${selNodes.includes(n.id) ? "sel" : ""}" data-id="${n.id}" style="left:${n.x}px;top:${n.y}px">
      <div class="hd"><span class="chip" style="background:${color}"></span><span>${esc(n.name)}</span><span class="k">${kindName}</span></div>
      <div class="bd">${body}</div></div>`);
    host.appendChild(div);
    div.querySelector('[data-act="swap"]')?.addEventListener("click", (e) => {
      const r = e.target.getBoundingClientRect();
      openSwap(n, r.left, r.bottom + 4);
    });
    div.querySelector('[data-act="swap"]')?.addEventListener("pointerdown", (e) => e.stopPropagation());
    const gap = div.querySelector('[data-act="gap"]');
    if (gap) {
      gap.addEventListener("pointerdown", (e) => e.stopPropagation());
      gap.addEventListener("change", () => run("set_gap", { id: n.id, gap: +gap.value }));
      gap.addEventListener("keydown", (e) => e.stopPropagation());
    }
  }
  applyGraphView();
  drawWires();
}

function portPos(nodeId, port) {
  const sel = port === undefined ? `.port.out[data-node="${nodeId}"]` : `.port.in[data-node="${nodeId}"][data-port="${port}"]`;
  const p = $("gnodes").querySelector(sel);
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
      selEdge = e.id; selNodes = [];
      renderAll();
    });
    hit.addEventListener("contextmenu", (ev) => {
      ev.preventDefault();
      selEdge = e.id; drawWires();
      showMenu(ev.clientX, ev.clientY, [{ label: "Disconnect", kb: "⌫", action: () => disconnect(e.id) }]);
    });
  }
  if (temp) el("path", { d: wirePath(temp.a, temp.b), class: "drag" }, svg);
}

async function disconnect(edgeId) {
  const e = P.edges.find((x) => x.id === edgeId);
  const c = P.canvases.find((x) => x.id === edgeId);
  await run("disconnect", { edge: edgeId });
  if (c) toast(`Removed “${c.name}” from the output`, "Undo", undo);
  else if (e) toast(`Disconnected ${node(e.from)?.name ?? ""} → ${node(e.to)?.name ?? ""}`, "Undo", undo);
}

const toWorldG = (cx, cy) => { const g = graph.getBoundingClientRect(); return { x: (cx - g.left - gview.x) / gview.z, y: (cy - g.top - gview.y) / gview.z }; };

graph.addEventListener("pointerdown", (e) => {
  area = "nodes";
  closeMenu();
  if (e.target.closest("input")) return;
  const port = e.target.closest(".port");
  const gn = e.target.closest(".gn");
  if (space || e.button === 1 || (!port && !gn && e.button === 0)) {
    if (!space && e.button === 0) { selNodes = []; selEdge = null; renderAll(); }
    drag = { kind: "gpan", sx: e.clientX, sy: e.clientY, vx: gview.x, vy: gview.y };
    graph.classList.add("panning");
    graph.setPointerCapture(e.pointerId);
    return;
  }
  if (e.button !== 0) return;
  if (port) {
    e.stopPropagation();
    if (port.classList.contains("out")) {
      drag = { kind: "wire", from: +port.dataset.node };
    } else {
      // Grabbing a connected input picks its wire up (Blender-style).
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
  if (e.shiftKey) selNodes = selNodes.includes(id) ? selNodes.filter((x) => x !== id) : [...selNodes, id];
  else if (!selNodes.includes(id)) selNodes = [id];
  selEdge = null;
  // Selecting an input also selects its layer on the active canvas.
  const c = canvas();
  selLayers = c ? selNodes.filter((n) => findLayer(c.layers, n)) : [];
  renderBoard(); renderLeft(); renderInspector();
  for (const n of $("gnodes").children) n.classList.toggle("sel", selNodes.includes(+n.dataset.id));
  drag = { kind: "gmove", sx: e.clientX, sy: e.clientY, start: selNodes.map((n) => ({ id: n, x: node(n).x, y: node(n).y })), moved: false };
  graph.setPointerCapture(e.pointerId);
});

graph.addEventListener("pointermove", (e) => {
  if (!drag) {
    return;
  }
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
    if (old && !target) { await disconnect(old.id); return; }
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
  const gn = e.target.closest(".gn");
  if (!gn) {
    const at = toWorldG(e.clientX, e.clientY);
    showMenu(e.clientX, e.clientY, [
      { head: "Add node" },
      { label: "Subtract", action: () => addNode({ kind: "subtract" }, at) },
      { label: "Union", action: () => addNode({ kind: "union" }, at) },
      { label: "Output", action: () => addNode({ kind: "output" }, at) },
      { label: "Input…", action: () => openSwap(null, e.clientX, e.clientY, (src) => addNode({ kind: "input", source: src }, at)) },
    ]);
    return;
  }
  const n = node(+gn.dataset.id);
  if (!selNodes.includes(n.id)) { selNodes = [n.id]; renderAll(); }
  const items = [];
  if (n.type === "input") items.push({ label: "Swap SVG…", action: () => openSwap(n, e.clientX, e.clientY) });
  items.push({ label: "Rename", action: () => renameNode(n) });
  items.push({ label: "Duplicate", kb: "⌘D", action: () => duplicateNodes([n.id]) });
  items.push({ sep: true });
  items.push({ label: "Delete", kb: "⌫", action: () => deleteNodes([n.id]) });
  showMenu(e.clientX, e.clientY, items);
});

graph.addEventListener("dblclick", (e) => {
  const gn = e.target.closest(".gn");
  if (gn && e.target.closest(".hd")) renameNode(node(+gn.dataset.id));
});

async function renameNode(n) {
  const div = $("gnodes").querySelector(`.gn[data-id="${n.id}"] .hd span:nth-child(2)`);
  if (!div) return;
  const input = html(`<input class="txt" style="height:20px;background:var(--graph);color:var(--gfg)" />`);
  input.value = n.name;
  div.replaceWith(input);
  let done = false;
  const finish = async (save) => { if (done) return; done = true; if (save) await api("rename_node", { id: n.id, name: input.value }); renderAll(); };
  input.onkeydown = (e) => { e.stopPropagation(); if (e.key === "Enter") finish(true); if (e.key === "Escape") finish(false); };
  input.onblur = () => finish(true);
  input.onpointerdown = (e) => e.stopPropagation();
  input.focus(); input.select();
}

async function addNode(spec, at) {
  const id = await api("add_node", { ...spec, x: Math.round(at.x), y: Math.round(at.y) });
  selNodes = [id]; selEdge = null; area = "nodes";
  renderAll();
  return id;
}

async function deleteNodes(ids) {
  const lost = P.canvases.filter((c) => ids.includes(c.output) || P.edges.some((e) => e.id === c.id && ids.includes(e.from)));
  await run("delete_nodes", { ids });
  selNodes = [];
  renderAll();
  if (lost.length) toast(`Removed ${lost.length === 1 ? `“${lost[0].name}”` : `${lost.length} canvases`} from the output`, "Undo", undo);
}

async function duplicateNodes(ids) {
  const map = {};
  let first = true;
  for (const id of ids) {
    const n = node(id);
    const spec = { kind: n.type, source: n.source, x: n.x + 30, y: n.y + 30, merge: !first };
    map[id] = await api("add_node", spec);
    first = false;
    if (n.type === "subtract") await api("set_gap", { id: map[id], gap: n.gap, merge: true });
  }
  // Keep connections into the copies (inputs stay shared, like instancing).
  for (const e of P.edges.filter((e) => map[e.to] && P.nodes.find((n) => n.id === e.to)?.type !== "output")) {
    await api("connect", { from: map[e.from] ?? e.from, to: map[e.to], port: e.port, merge: true });
  }
  selNodes = Object.values(map);
  renderAll();
}

function renderNodeList() {
  const host = $("node-groups");
  const q = $("node-search").value.trim().toLowerCase();
  host.replaceChildren();
  const groups = [
    ...LIB.categories.map((c) => ({ name: `Inputs · ${c.name}`, items: LIB.primitives.filter((p) => p.category === c.id).map((p) => ({ name: p.name, icon: iconSvg(p.id), spec: { kind: "input", source: p.id } })) })),
    { name: "Operations", items: [{ name: "Subtract", icon: ICON.subtract, spec: { kind: "subtract" } }, { name: "Union", icon: ICON.union, spec: { kind: "union" } }] },
    { name: "Output", items: [{ name: "Output", icon: ICON.output, spec: { kind: "output" } }] },
  ];
  for (const g of groups) {
    const items = g.items.filter((i) => !q || i.name.toLowerCase().includes(q));
    if (!items.length) continue;
    const sec = html(`<div class="ngroup"><h3>${g.name}</h3></div>`);
    for (const it of items) {
      const row = html(`<div class="nitem" title="Click to add, or drag into the graph"><span class="sw">${it.icon}</span><span>${it.name}</span></div>`);
      row.addEventListener("pointerdown", (e) => startPaletteDrag(e, it.spec));
      sec.appendChild(row);
    }
    host.appendChild(sec);
  }
}
$("node-search").addEventListener("input", renderNodeList);
$("node-search").addEventListener("keydown", (e) => e.stopPropagation());

function startPaletteDrag(e, spec) {
  e.preventDefault();
  const sx = e.clientX, sy = e.clientY;
  let ghost = null;
  const move = (ev) => {
    if (!ghost && Math.abs(ev.clientX - sx) + Math.abs(ev.clientY - sy) > 4) {
      ghost = html(`<div class="gn" style="position:fixed;pointer-events:none;opacity:.8;width:140px"><div class="hd">${spec.source ? prim(spec.source).name : spec.kind}</div></div>`);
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
      // Click: drop it in view, a little offset from the last one.
      const at = toWorldG(g.left + g.width * 0.45, g.top + g.height * 0.35);
      addNode(spec, { x: at.x + (P.nodes.length % 5) * 16, y: at.y + (P.nodes.length % 5) * 16 });
    } else if (ev.clientX > g.left && ev.clientX < g.right && ev.clientY > g.top && ev.clientY < g.bottom) {
      addNode(spec, toWorldG(ev.clientX - 20, ev.clientY - 12));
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
    $("board").style.flex = `1 1 ${frac * 100}%`;
    $("nodes").style.flex = `0 0 ${(1 - frac) * 100}%`;
    localStorage.setItem("icon-builder.split", frac);
  };
  const up = () => { sp.classList.remove("on"); sp.removeEventListener("pointermove", move); sp.removeEventListener("pointerup", up); };
  sp.addEventListener("pointermove", move);
  sp.addEventListener("pointerup", up);
});
{
  const frac = +localStorage.getItem("icon-builder.split");
  if (frac) { $("board").style.flex = `1 1 ${frac * 100}%`; $("nodes").style.flex = `0 0 ${(1 - frac) * 100}%`; }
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

let scrubFirst = true;
function setSettings(patch, scrubbing = false) {
  const merge = scrubbing && !scrubFirst;
  scrubFirst = !scrubbing;
  return run("set_settings", { settings: { ...P.settings, ...patch }, merge });
}

function renderInspector() {
  const box = $("inspector");
  box.replaceChildren();
  const c = canvas();

  // Selection first, like Figma's design panel.
  if (c && selLayers.length) box.appendChild(layerSection(c));
  if (selNodes.length === 1) box.appendChild(nodeSection(node(selNodes[0])));
  else if (selEdge) {
    const e = P.edges.find((x) => x.id === selEdge);
    const sec = html(`<div class="sec"><h3>Connection</h3><div class="note">${esc(node(e.from).name)} → ${esc(node(e.to).name)}</div><div class="btns"><button class="btn">Disconnect</button></div></div>`);
    sec.querySelector("button").onclick = () => disconnect(e.id);
    box.appendChild(sec);
  }
  if (c && !selLayers.length) box.appendChild(canvasSection(c));
  box.appendChild(familySection());
}

function layerSection(c) {
  const leaves = new Set();
  selLayers.forEach((id) => leavesOf(findLayer(c.layers, id), leaves));
  const b = boxOf(c, leaves);
  const single = selLayers.length === 1 && leaves.size === 1 ? c.boxes.find((x) => x.node === [...leaves][0]) : null;
  const l = findLayer(c.layers, selLayers[0]);
  const sec = html(`<div class="sec"><h3>${selLayers.length > 1 ? `${selLayers.length} layers` : esc(l.name)}<span class="k">on ${esc(c.name)}</span></h3>
    <div class="note">Placement and size live on this canvas only. The recipe never moves things.</div></div>`);
  if (!b) return sec;
  const move = (dx, dy) => run("move_layers", { canvas: c.id, nodes: selLayers, dx, dy });
  let first = true;
  const setBox = (patch, scrubbing) => {
    const nb = { x: single.bbox.x, y: single.bbox.y, w: single.bbox.w, h: single.bbox.h, ...patch };
    if (!single.stretchable) {
      if (patch.w !== undefined) nb.h = nb.w * (single.bbox.h / single.bbox.w || 1);
      if (patch.h !== undefined) nb.w = nb.h * (single.bbox.w / single.bbox.h || 1);
    }
    const merge = scrubbing && !first;
    first = !scrubbing;
    return run("set_box", { canvas: c.id, node: single.node, ...nb, merge });
  };
  const pair1 = html(`<div class="pair"></div>`);
  pair1.appendChild(numField("X", b.x, (v) => move(v - b.x, 0)));
  pair1.appendChild(numField("Y", b.y, (v) => move(0, v - b.y)));
  sec.appendChild(pair1);
  if (single) {
    const pair2 = html(`<div class="pair"></div>`);
    pair2.appendChild(numField("W", b.w, (v, s) => setBox({ w: v }, s)));
    pair2.appendChild(numField("H", b.h, (v, s) => setBox({ h: v }, s)));
    sec.appendChild(pair2);
    sec.appendChild(html(`<div class="lock">${single.stretchable ? "Hold ⇧ while dragging a handle to keep proportions." : "Round shape: proportions stay locked."} Min size ${3}px.</div>`));
  }
  const btns = html(`<div class="btns"><button class="btn" data-a="reset">Reset placement</button><button class="btn" data-a="hide">${l.hidden ? "Show" : "Hide"} here</button></div>`);
  btns.querySelector('[data-a="reset"]').onclick = () => run("reset_placement", { canvas: c.id, nodes: selLayers });
  btns.querySelector('[data-a="hide"]').onclick = () => run("set_hidden", { canvas: c.id, node: l.node, hidden: !l.hidden });
  sec.appendChild(btns);
  return sec;
}

function nodeSection(n) {
  const kind = { input: "Input", subtract: "Subtract", union: "Union", output: "Output" }[n.type];
  const sec = html(`<div class="sec"><h3><span class="chip" style="width:8px;height:8px;border-radius:2px;background:${KIND_COLOR[n.type]}"></span>${esc(n.name)}<span class="k">${kind} node</span></h3></div>`);
  if (n.type === "input") {
    const uses = P.canvases.filter((c) => findLayer(c.layers, n.id)).length;
    sec.appendChild(html(`<div class="note">Used on ${uses} canvas${uses === 1 ? "" : "es"}. Swapping updates all of them and keeps their placement.</div>`));
    for (const cat of LIB.categories) {
      sec.appendChild(html(`<div class="f" style="margin-top:8px"><label>${cat.name}</label></div>`));
      const grid = html(`<div class="swap-grid"></div>`);
      for (const p of LIB.primitives.filter((p) => p.category === cat.id)) {
        const b = html(`<button title="${p.name}" class="${p.id === n.source ? "on" : ""}">${iconSvg(p.id)}</button>`);
        b.onclick = () => run("swap_source", { id: n.id, source: p.id });
        grid.appendChild(b);
      }
      sec.appendChild(grid);
    }
  } else if (n.type === "subtract") {
    sec.appendChild(html(`<div class="note">The cutter leaves a gap in the base, on every canvas this node feeds.</div>`));
    sec.appendChild(field("Gap", numField("px", n.gap, (v) => run("set_gap", { id: n.id, gap: v }), { step: 0.25 })));
  } else if (n.type === "union") {
    sec.appendChild(html(`<div class="note">Draws both inputs together, no gaps.</div>`));
  } else {
    sec.appendChild(html(`<div class="note">Each connection is one canvas on the board. Drag a wire into “New canvas” to add one.</div>`));
  }
  return sec;
}

function canvasSection(c) {
  const sec = html(`<div class="sec"><h3>Canvas<span class="k">${S()} × ${S()}</span></h3></div>`);
  const name = html(`<input class="txt" />`);
  name.value = c.name;
  name.addEventListener("keydown", (e) => { e.stopPropagation(); if (e.key === "Enter") name.blur(); });
  name.addEventListener("change", () => run("rename_canvas", { canvas: c.id, name: name.value }));
  sec.appendChild(field("Name", name));
  const btns = html(`<div class="btns"><button class="btn" data-a="copy">Copy SVG</button><button class="btn" data-a="dl">Download SVG</button></div>`);
  btns.querySelector('[data-a="copy"]').onclick = async () => {
    try { await navigator.clipboard.writeText(c.svg); toast("SVG copied"); } catch { toast("Couldn't reach the clipboard"); }
  };
  btns.querySelector('[data-a="dl"]').onclick = () => native ? nativeFile("export_one", { canvas: c.id }) : download(`${c.name}.svg`, c.svg);
  sec.appendChild(btns);
  return sec;
}

function familySection() {
  const st = P.settings;
  const sec = html(`<div class="sec"><h3>Family<span class="k">all canvases</span></h3></div>`);
  const size = html(`<select class="sel-in"></select>`);
  for (const v of [12, 16, 20, 24, 32, 48, 64]) size.appendChild(html(`<option value="${v}" ${v === st.size ? "selected" : ""}>${v} × ${v}</option>`));
  if (![12, 16, 20, 24, 32, 48, 64].includes(st.size)) size.appendChild(html(`<option selected value="${st.size}">${st.size} × ${st.size}</option>`));
  size.onchange = async () => { await setSettings({ size: +size.value }); zoomFit(); };
  sec.appendChild(field("Canvas", size));
  sec.appendChild(field("Stroke", numField("px", st.stroke, (v, s) => setSettings({ stroke: v }, s), { step: 0.25 })));
  sec.appendChild(field("Corner radius", numField("px", st.radius, (v, s) => setSettings({ radius: v }, s), { step: 0.5 })));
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

// ---------- menus, swap picker, toast ----------

const menu = $("menu");
function closeMenu() { menu.hidden = true; menu.replaceChildren(); }
function placeMenu(x, y) {
  menu.hidden = false;
  const r = menu.getBoundingClientRect();
  menu.style.left = Math.min(x, innerWidth - r.width - 8) + "px";
  menu.style.top = Math.min(y, innerHeight - r.height - 8) + "px";
}
function showMenu(x, y, items) {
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
  placeMenu(x, y);
}
window.addEventListener("pointerdown", (e) => { if (!menu.hidden && !menu.contains(e.target) && !e.target.closest("#zoom-btn,#file-menu")) closeMenu(); }, true);

// Swap picker: every source, grouped. `n` null means "pick for a new node".
function openSwap(n, x, y, onPick) {
  const items = [];
  for (const cat of LIB.categories) {
    items.push({ head: cat.name });
    const grid = html(`<div class="pick"></div>`);
    for (const p of LIB.primitives.filter((p) => p.category === cat.id)) {
      const b = html(`<button title="${p.name}" class="${n && p.id === n.source ? "on" : ""}">${iconSvg(p.id)}</button>`);
      b.onclick = () => { closeMenu(); if (onPick) onPick(p.id); else run("swap_source", { id: n.id, source: p.id }); };
      grid.appendChild(b);
    }
    items.push({ node: grid });
  }
  showMenu(x, y, items);
}

let toastTimer = null;
function toast(msg, actionLabel, action) {
  const t = $("toast");
  t.replaceChildren(html(`<span>${esc(msg)}</span>`));
  if (actionLabel) {
    const b = html(`<button>${actionLabel}</button>`);
    b.onclick = () => { t.hidden = true; action(); };
    t.appendChild(b);
  }
  t.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (t.hidden = true), actionLabel ? 6000 : 2200);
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
    { label: "Zoom to 400%", action: () => zoomAt(4, ...boardCenter()) },
    { label: "Zoom to 800%", action: () => zoomAt(8, ...boardCenter()) },
    { label: "Zoom to 1600%", action: () => zoomAt(16, ...boardCenter()) },
    { sep: true },
    { label: "Scroll wheel zooms", checked: wheelZoom, action: () => { wheelZoom = !wheelZoom; localStorage.setItem("icon-builder.wheelZoom", wheelZoom ? "1" : "0"); toast(wheelZoom ? "Mouse wheel zooms; ⇧ + wheel pans" : "Wheel pans; ⌘ + wheel zooms"); } },
  ]);
  menu.style.width = "220px";
  setTimeout(() => { input.focus(); input.select(); });
};

// Native file commands: they return a new view, a status message, or null if cancelled.
async function nativeFile(cmd, args = {}) {
  try {
    const r = await invoke(cmd, args);
    if (r && typeof r === "object") {
      if (r.doc) doc = r.doc;
      P = r.view ?? P;
      selLayers = []; selNodes = []; active = null;
      renderAll(); zoomFit();
    } else if (typeof r === "string") toast(r);
    return r;
  } catch (e) { toast(String(e)); }
}
const fileOpen = () => nativeFile("file_open");
const fileSaveAs = () => nativeFile("file_save_as").then((r) => r && toast(`Saving to ${doc.name}. Every change is saved automatically.`));

$("file-menu").onclick = (e) => {
  if (!menu.hidden) return closeMenu();
  const r = e.currentTarget.getBoundingClientRect();
  if (native) {
    return showMenu(r.left, r.bottom + 4, [
      { label: "New family", action: () => nativeFile("file_new", { sample: false }) },
      { label: "New from sample", action: () => nativeFile("file_new", { sample: true }) },
      { label: "Open…", kb: "⌘O", action: fileOpen },
      { label: doc?.path ? "Save as copy…" : "Save as…", kb: "⇧⌘S", action: fileSaveAs },
      { sep: true },
      { label: "Export all SVGs to folder…", action: () => nativeFile("export_all") },
      { label: "Export this canvas as SVG…", disabled: !active, action: () => nativeFile("export_one", { canvas: active }) },
      { sep: true },
      { head: doc?.path ? "Autosaves to this file" : "Autosaved in the app until you save it" },
    ]);
  }
  showMenu(r.left, r.bottom + 4, [
    { label: "Download all SVGs", action: () => P.canvases.forEach((c, i) => setTimeout(() => download(`${c.name}.svg`, c.svg), i * 150)) },
    { label: "Save family as JSON", action: async () => download("family.json", JSON.stringify(await invoke("call", { cmd: "save", args: {} }), null, 2)) },
    { label: "Open family JSON…", action: openJson },
    { sep: true },
    { label: "New empty family", action: async () => { await run("reset", { empty: true }); toast("Empty family. Undo brings the old one back.", "Undo", undo); } },
    { label: "Load sample family", action: async () => { await run("reset", {}); zoomFit(); } },
  ]);
};

function openJson() {
  const input = html(`<input type="file" accept=".json,application/json" />`);
  input.onchange = async () => {
    const f = input.files[0];
    if (!f) return;
    try { await run("load", { project: JSON.parse(await f.text()) }); zoomFit(); } catch { toast("That file isn't a family"); }
  };
  input.click();
}

// ---------- keyboard ----------

window.addEventListener("keydown", async (e) => {
  const tag = e.target.tagName;
  if (tag === "INPUT" || tag === "SELECT" || tag === "TEXTAREA") return;
  const mod = e.metaKey || e.ctrlKey;
  if (e.code === "Space") { e.preventDefault(); if (!space) { space = true; board.classList.add("space"); } return; }
  if (mod && e.key.toLowerCase() === "z") { e.preventDefault(); e.shiftKey ? redo() : undo(); return; }
  if (mod && e.key.toLowerCase() === "y") { e.preventDefault(); redo(); return; }
  if (native && mod && e.key.toLowerCase() === "o") { e.preventDefault(); fileOpen(); return; }
  if (native && mod && e.key.toLowerCase() === "s") { e.preventDefault(); if (e.shiftKey || !doc?.path) fileSaveAs(); else toast("Already saved: every change goes to disk"); return; }
  if ((mod && (e.key === "=" || e.key === "+")) || (!mod && (e.key === "=" || e.key === "+"))) { e.preventDefault(); zoomBy(2); return; }
  if ((mod && e.key === "-") || (!mod && (e.key === "-" || e.key === "_"))) { e.preventDefault(); zoomBy(0.5); return; }
  if (e.shiftKey && e.code === "Digit0") { e.preventDefault(); zoomAt(1, ...boardCenter()); return; }
  if (e.shiftKey && e.code === "Digit1") { e.preventDefault(); zoomFit(); return; }
  if (e.shiftKey && e.code === "Digit2") { e.preventDefault(); zoomSelection(); return; }
  if (e.key === "Escape") { closeMenu(); selLayers = []; selNodes = []; selEdge = null; renderAll(); return; }

  if (area === "nodes") {
    if (e.key === "Backspace" || e.key === "Delete") {
      e.preventDefault();
      if (selEdge) await disconnect(selEdge);
      else if (selNodes.length) await deleteNodes(selNodes);
    }
    if (mod && e.key.toLowerCase() === "d" && selNodes.length) { e.preventDefault(); duplicateNodes(selNodes); }
    return;
  }
  const c = canvas();
  if (!c || !selLayers.length) return;
  const step = e.shiftKey ? 2 : 1;
  const nudge = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[e.key];
  if (nudge) { e.preventDefault(); await run("move_layers", { canvas: c.id, nodes: selLayers, dx: nudge[0], dy: nudge[1] }); return; }
  if (e.key === "Backspace" || e.key === "Delete") {
    e.preventDefault();
    toast("Layers come from the recipe. Hide it here, or delete its node below.");
  }
  if (mod && e.key.toLowerCase() === "h") { e.preventDefault(); const l = findLayer(c.layers, selLayers[0]); run("set_hidden", { canvas: c.id, node: l.node, hidden: !l.hidden }); }
});
const releaseSpace = () => { space = false; board.classList.remove("space"); };
window.addEventListener("keyup", (e) => { if (e.code === "Space") releaseSpace(); });
window.addEventListener("blur", releaseSpace);

// ---------- start ----------

(async () => {
  LIB = await invoke("call", { cmd: "get_library", args: {} });
  try { doc = await invoke("doc_info"); native = true; } catch { native = false; }
  const saved = native ? null : localStorage.getItem(STORE);
  let loaded = false;
  if (saved) {
    try { await api("load", { project: JSON.parse(saved), fresh: true }); loaded = true; } catch { localStorage.removeItem(STORE); }
  }
  if (!loaded) await api("get_project");
  renderNodeList();
  renderAll();
  zoomFit();
  // Fit the graph's content into its panel.
  if (P.nodes.length) {
    const g = graph.getBoundingClientRect();
    const minX = Math.min(...P.nodes.map((n) => n.x)), minY = Math.min(...P.nodes.map((n) => n.y));
    const maxX = Math.max(...P.nodes.map((n) => n.x + 180)), maxY = Math.max(...P.nodes.map((n) => n.y + 160));
    gview.z = Math.min(1, (g.width - 40) / (maxX - minX), (g.height - 40) / (maxY - minY));
    gview.x = 20 - minX * gview.z + Math.max(0, (g.width - 40 - (maxX - minX) * gview.z) / 2);
    gview.y = 20 - minY * gview.z;
    applyGraphView();
    drawWires();
  }
})();
