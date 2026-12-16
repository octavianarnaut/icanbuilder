// Icon Builder UI. Geometry comes from the Rust core; this file only draws it
// and turns pointer/keyboard input into core commands.
const { invoke } = window.__TAURI__.core;
const NS = "http://www.w3.org/2000/svg";

const SIZE = 500;            // artboard size on screen at 100% zoom, in px
const UNITS = 24;            // icon space
const PX = SIZE / UNITS;     // px per icon unit at 100% zoom
const GAP = 120;             // space between artboards
const MIN_ZOOM = 0.1, MAX_ZOOM = 8;
const ARROWS = ["↑", "↗", "→", "↘", "↓", "↙", "←", "↖"];
const ICON = {
  eye: `<svg viewBox="0 0 24 24"><path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/></svg>`,
  eyeOff: `<svg viewBox="0 0 24 24"><path d="M3 3l18 18"/><path d="M10.6 5.1A10 10 0 0 1 12 5c6.5 0 10 7 10 7a17 17 0 0 1-2.6 3.4M6.6 6.6A17 17 0 0 0 2 12s3.5 7 10 7a9.7 9.7 0 0 0 5.4-1.6"/></svg>`,
  boolean: `<svg viewBox="0 0 24 24"><circle cx="9" cy="12" r="6"/><path d="M15 7.5A6 6 0 1 1 15 16.5"/></svg>`,
};

const board = document.getElementById("board");
const world = document.getElementById("world");

let ws = null;               // workspace view from core
let library = null;
let view = { x: 0, y: 0, z: 1 };
let active = null;           // active artboard id
let selection = [];          // selected layer ids, in the active artboard
let renaming = null;         // layer id being renamed
let space = false;

const el = (tag, attrs = {}, parent) => {
  const n = document.createElementNS(NS, tag);
  for (const [k, v] of Object.entries(attrs)) n.setAttribute(k, v);
  if (parent) parent.appendChild(n);
  return n;
};
const snap = (v) => Math.round(v); // live preview; the core snaps authoritatively
const boardX = (i) => i * (SIZE + GAP);
const esc = (s) => s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));

// ---------- layer tree helpers ----------

const art = () => ws.artboards.find((a) => a.id === active);
const kids = (l) => (l.type === "boolean" ? l.children : []);
function findLayer(layers, id) {
  for (const l of layers) {
    if (l.id === id) return l;
    const f = findLayer(kids(l), id);
    if (f) return f;
  }
  return null;
}
function leaves(l, out = new Set()) {
  if (l.type === "shape") out.add(l.id);
  kids(l).forEach((c) => leaves(c, out));
  return out;
}
function topLevelOf(id) {
  return art().layers.find((l) => l.id === id || findLayer(kids(l), id));
}
const selectedLayers = () => selection.map((id) => findLayer(art().layers, id)).filter(Boolean);
const canBoolean = () => selection.length === 2 && selection.every((id) => art().layers.some((l) => l.id === id));

// ---------- view ----------

function applyView() {
  world.style.transform = `translate(${view.x}px, ${view.y}px) scale(${view.z})`;
  world.style.setProperty("--inv", 1 / view.z);
  document.getElementById("zoom").textContent = Math.round(view.z * 100) + "%";
}

function zoomAt(factor, cx, cy) {
  const z = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, view.z * factor));
  const r = board.getBoundingClientRect();
  const px = cx - r.left, py = cy - r.top;
  view.x = px - ((px - view.x) / view.z) * z;
  view.y = py - ((py - view.y) / view.z) * z;
  view.z = z;
  applyView();
}

function fitAll() {
  const r = board.getBoundingClientRect();
  const w = boardX(ws.artboards.length - 1) + SIZE + GAP; // include the + button
  const h = SIZE + 60;                                     // include labels
  view.z = Math.min(1, (r.width - 80) / w, (r.height - 80) / h);
  view.x = (r.width - w * view.z) / 2 + (GAP / 2) * view.z;
  view.y = (r.height - SIZE * view.z) / 2 + 12;
  applyView();
}

// ---------- rendering ----------

function drawElements(g, elements) {
  for (const e of elements) {
    if (e.type === "rect") el("rect", { x: e.x, y: e.y, width: e.w, height: e.h, rx: e.rx }, g);
    else if (e.type === "circle") el("circle", { cx: e.cx, cy: e.cy, r: e.r }, g);
    else el("path", { d: e.d }, g);
  }
}

function render() {
  if (!art()) active = ws.artboards[0].id;
  const a0 = art();
  selection = selection.filter((id) => findLayer(a0.layers, id));
  const lit = new Set();
  selectedLayers().forEach((l) => leaves(l, lit));

  world.replaceChildren();
  ws.artboards.forEach((a, i) => {
    const wrap = document.createElement("div");
    wrap.className = "artboard" + (a.id === active ? " active" : "");
    wrap.style.left = boardX(i) + "px";
    wrap.dataset.id = a.id;

    const label = document.createElement("div");
    label.className = "label";
    label.innerHTML = `<span class="mini"></span><span class="title" title="Double-click to rename">${esc(a.name)}</span>`;
    invoke("export_svg", { artboard: a.id }).then((s) => (label.firstChild.innerHTML = s));
    label.addEventListener("pointerdown", (e) => e.stopPropagation());
    label.addEventListener("click", () => { if (active !== a.id) { active = a.id; selection = []; render(); } });
    label.addEventListener("dblclick", () => renameArtboard(a.id, label.querySelector(".title")));
    wrap.appendChild(label);

    const svg = el("svg", { class: "canvas", viewBox: `0 0 ${UNITS} ${UNITS}` }, wrap);
    const grid = el("g", { class: "grid" }, svg);
    for (let k = 1; k < UNITS; k++) {
      el("line", { x1: k, y1: 0, x2: k, y2: UNITS }, grid);
      el("line", { x1: 0, y1: k, x2: UNITS, y2: k }, grid);
    }
    const keys = el("g", { class: "keylines" }, svg);
    el("rect", { x: 2, y: 2, width: 20, height: 20 }, keys);
    el("rect", { x: 3, y: 3, width: 18, height: 18, rx: 2 }, keys);
    el("circle", { cx: 12, cy: 12, r: 10 }, keys);
    el("line", { x1: 12, y1: 0, x2: 12, y2: 24 }, keys);
    el("line", { x1: 0, y1: 12, x2: 24, y2: 12 }, keys);

    const shapes = el("g", { class: "shapes", "stroke-width": ws.style.stroke_width }, svg);
    world.appendChild(wrap); // must be in the DOM for getBBox
    const pad = ws.style.stroke_width / 2;
    for (const item of a.render) {
      const g = el("g", {}, shapes);
      g.dataset.id = item.shape;
      drawElements(g, item.elements);
      const b = g.getBBox();
      const box = { x: b.x - pad, y: b.y - pad, width: b.width + 2 * pad, height: b.height + 2 * pad };
      // Hit area follows the stroke (slightly wider), so shapes inside a big one stay clickable.
      const hit = el("g", { class: "hit" });
      drawElements(hit, item.elements);
      g.insertBefore(hit, g.firstChild);
      if (a.id === active && lit.has(item.shape)) {
        g.classList.add("selected");
        el("rect", { class: "sel-box", ...box }, g);
      }
    }
  });

  const add = document.createElement("button");
  add.className = "add-board";
  add.title = "New icon canvas";
  add.innerHTML = `<svg viewBox="0 0 24 24"><path d="M12 5v14M5 12h14"/></svg>`;
  add.style.left = boardX(ws.artboards.length) - GAP / 2 + "px";
  add.style.top = SIZE / 2 + "px";
  add.addEventListener("pointerdown", (e) => e.stopPropagation());
  add.addEventListener("click", async () => {
    ws = await invoke("add_artboard");
    active = ws.artboards[ws.artboards.length - 1].id;
    selection = [];
    render();
  });
  world.appendChild(add);
  applyView();
  renderLayers();
  renderInspector();
}

// ---------- layers panel ----------

function layerIcon(l) {
  if (l.type === "boolean") return ICON.boolean;
  const p = library.primitives.find((x) => x.id === l.primitive);
  return `<svg viewBox="0 0 24 24">${p ? p.svg : ""}</svg>`;
}

function renderLayers() {
  const a = art();
  const title = document.getElementById("layers-title");
  title.innerHTML = `<span class="title" title="Double-click to rename">${esc(a.name)}</span>`;
  title.ondblclick = () => renameArtboard(a.id, title.querySelector(".title"));
  document.getElementById("bool-btn").disabled = !canBoolean();
  const root = document.getElementById("layers");
  root.replaceChildren();
  if (!a.layers.length) {
    root.innerHTML = `<div class="empty">No layers yet. Click a primitive on the right to add one.</div>`;
    return;
  }
  // Top of the stack first, like Figma and C4D.
  const walk = (layers, depth, parent) => {
    [...layers].reverse().forEach((l, i) => {
      const row = document.createElement("div");
      row.className = "layer" + (selection.includes(l.id) ? " sel" : "") + (l.visible ? "" : " hidden");
      row.style.paddingLeft = 4 + depth * 16 + "px";
      const tag = parent ? `<span class="tag" title="${i === 0 ? "Cuts the layer below it" : "Gets cut by the layer above it"}">${i === 0 ? "cutter" : "cut"}</span>` : "";
      row.innerHTML = `<button class="eye" title="${l.visible ? "Hide" : "Show"}">${l.visible ? ICON.eye : ICON.eyeOff}</button>
        <span class="ico">${layerIcon(l)}</span>
        ${renaming === l.id ? `<input value="${esc(l.name)}" />` : `<span class="name">${esc(l.name)}</span>`}${tag}`;
      row.querySelector(".eye").onclick = async (e) => {
        e.stopPropagation();
        ws = await invoke("set_visible", { artboard: a.id, id: l.id, visible: !l.visible });
        render();
      };
      row.onclick = (e) => {
        if (renaming === l.id) return;
        if (e.shiftKey || e.metaKey || e.ctrlKey) {
          selection = selection.includes(l.id) ? selection.filter((x) => x !== l.id) : [...selection, l.id];
        } else {
          selection = [l.id];
        }
        render();
      };
      row.ondblclick = () => { renaming = l.id; renderLayers(); };
      const input = row.querySelector("input");
      if (input) {
        const done = async (save) => {
          if (renaming !== l.id) return;
          renaming = null;
          if (save) ws = await invoke("rename", { artboard: a.id, id: l.id, name: input.value });
          render();
        };
        input.onkeydown = (e) => {
          e.stopPropagation();
          if (e.key === "Enter") done(true);
          if (e.key === "Escape") done(false);
        };
        input.onblur = () => done(true);
        setTimeout(() => { input.focus(); input.select(); });
      }
      root.appendChild(row);
      if (l.type === "boolean") walk(l.children, depth + 1, l);
    });
  };
  walk(a.layers, 0, null);
}

// Inline rename for an artboard: swaps the given name element for an input.
function renameArtboard(id, nameEl) {
  if (!nameEl) return;
  const a = ws.artboards.find((x) => x.id === id);
  const input = document.createElement("input");
  input.className = "rename";
  input.value = a.name;
  nameEl.replaceWith(input);
  renaming = `artboard-${id}`;
  let finished = false;
  const done = async (save) => {
    if (finished) return;
    finished = true;
    renaming = null;
    if (save) ws = await invoke("rename_artboard", { artboard: id, name: input.value });
    render();
  };
  input.onkeydown = (e) => {
    e.stopPropagation();
    if (e.key === "Enter") done(true);
    if (e.key === "Escape") done(false);
  };
  input.onblur = () => done(true);
  input.onpointerdown = (e) => e.stopPropagation();
  input.focus();
  input.select();
}

document.getElementById("bool-btn").onclick = () => makeBoolean();

async function makeBoolean() {
  if (!canBoolean()) return;
  const [id, next] = await invoke("make_boolean", { artboard: active, a: selection[0], b: selection[1] });
  ws = next;
  selection = [id];
  render();
}

// ---------- inspector ----------

function stepper(attr, value, canDown = true, canUp = true) {
  return `<span class="stepper"><button data-${attr}="-1" ${canDown ? "" : "disabled"}>−</button><b>${value}</b><button data-${attr}="1" ${canUp ? "" : "disabled"}>+</button></span>`;
}

function renderInspector() {
  const box = document.getElementById("inspector");
  const a = art();
  const sel = selectedLayers();
  if (sel.length === 0) {
    box.innerHTML = `<b>${esc(a.name)}</b><div class="note">${a.layers.length} layer${a.layers.length === 1 ? "" : "s"} · click a primitive to add it here</div>`;
  } else if (sel.length > 1) {
    box.innerHTML = `<b>${sel.length} layers selected</b><div class="note">${canBoolean() ? "Wrap them in a Boolean to cut one with the other." : "Pick exactly 2 top-level layers to make a Boolean."}</div>
      <div class="actions"><button class="text" data-act="bool" ${canBoolean() ? "" : "disabled"}>Boolean (⌘B)</button></div>`;
  } else if (sel[0].type === "shape") {
    const s = sel[0];
    const p = library.primitives.find((x) => x.id === s.primitive);
    const dirs = p.directions.length > 1
      ? `<div class="row"><span>Direction</span><span class="dirs">${p.directions.map((d) =>
          `<button data-dir="${d}" class="${d === s.direction ? "on" : ""}" title="R to rotate">${p.directions.length === 2 ? (d === 0 ? "↕" : "↔") : ARROWS[d]}</button>`).join("")}</span></div>`
      : "";
    box.innerHTML = `<b>${esc(s.name)}</b><div class="note">${p.name} · x ${s.x}, y ${s.y}</div>${dirs}
      <div class="row"><span>Size</span>${stepper("size", p.span + s.size, s.size > p.min_size, s.size < p.max_size)}</div>`;
  } else {
    const b = sel[0];
    const [lower, upper] = b.children;
    box.innerHTML = `<b>${esc(b.name)}</b><div class="note">Boolean · <b>${esc(upper.name)}</b> cuts <b>${esc(lower.name)}</b></div>
      <div class="row"><span>Operation</span><select data-act="op"><option value="subtract" selected>Subtract</option></select></div>
      <div class="row"><span>Gap</span>${stepper("gap", b.gap, b.gap > 0, b.gap < 4)}</div>
      <div class="actions"><button class="text" data-act="swap">Swap cutter</button><button class="text" data-act="release">Release</button></div>`;
  }

  const one = sel.length === 1 ? sel[0] : null;
  box.querySelectorAll("[data-dir]").forEach((b) => (b.onclick = () => setDirection(+b.dataset.dir)));
  box.querySelectorAll("[data-size]").forEach((b) => (b.onclick = () => stepSize(+b.dataset.size)));
  box.querySelectorAll("[data-gap]").forEach((b) => (b.onclick = async () => {
    ws = await invoke("set_boolean", { artboard: active, id: one.id, op: one.op, gap: one.gap + 0.5 * +b.dataset.gap });
    render();
  }));
  const act = (name, fn) => box.querySelector(`[data-act="${name}"]`)?.addEventListener("click", fn);
  act("bool", makeBoolean);
  act("swap", async () => { ws = await invoke("swap_boolean", { artboard: active, id: one.id }); render(); });
  act("release", async () => {
    ws = await invoke("release_boolean", { artboard: active, id: one.id });
    selection = one.children.map((c) => c.id);
    render();
  });
}

function renderLibrary() {
  const root = document.getElementById("library");
  for (const c of library.categories) {
    const sec = document.createElement("section");
    sec.className = "cat";
    sec.innerHTML = `<h3>${c.name}</h3><div class="prims"></div>`;
    const grid = sec.querySelector(".prims");
    for (const p of library.primitives.filter((x) => x.category === c.id)) {
      const b = document.createElement("button");
      b.title = p.name;
      b.innerHTML = `<svg viewBox="0 0 24 24">${p.svg}</svg>`;
      b.addEventListener("click", () => addPrimitive(p.id));
      grid.appendChild(b);
    }
    root.appendChild(sec);
  }
}

// ---------- commands ----------

const singleShape = () => {
  const s = selectedLayers();
  return s.length === 1 && s[0].type === "shape" ? s[0] : null;
};

async function addPrimitive(id) {
  const [layer, next] = await invoke("add_shape", { artboard: active, primitive: id });
  ws = next;
  selection = [layer];
  render();
}

async function moveSelection(dx, dy) {
  if (!selection.length || (!dx && !dy)) return;
  ws = await invoke("move_layers", { artboard: active, ids: selection, dx, dy });
  render();
}

async function setDirection(d) {
  const s = singleShape();
  if (!s) return;
  ws = await invoke("set_direction", { artboard: active, id: s.id, direction: d });
  render();
}

async function stepSize(dir) {
  const s = singleShape();
  if (!s) return;
  const p = library.primitives.find((x) => x.id === s.primitive);
  ws = await invoke("set_size", { artboard: active, id: s.id, size: s.size + dir * p.size_step });
  render();
}

function rotateSelected() {
  const s = singleShape();
  if (!s) return;
  const dirs = library.primitives.find((x) => x.id === s.primitive).directions;
  if (dirs.length > 1) setDirection(dirs[(dirs.indexOf(s.direction) + 1) % dirs.length]);
}

// ---------- pointer ----------

let drag = null; // { kind: "pan" | "move", ... }

board.addEventListener("pointerdown", (e) => {
  if (space || e.button === 1) {
    drag = { kind: "pan", sx: e.clientX, sy: e.clientY, vx: view.x, vy: view.y };
    board.classList.add("panning");
    board.setPointerCapture(e.pointerId);
    e.preventDefault();
    return;
  }
  if (e.button !== 0) return;
  const artEl = e.target.closest(".artboard");
  const g = e.target.closest(".shapes > g");
  if (!artEl) {
    selection = [];
    render();
    return;
  }
  if (+artEl.dataset.id !== active) selection = [];
  active = +artEl.dataset.id;
  if (!g) {
    selection = [];
    render();
    return;
  }
  const leaf = +g.dataset.id;
  const covered = selectedLayers().some((l) => leaves(l).has(leaf));
  if (e.shiftKey) {
    selection = selection.includes(leaf) ? selection.filter((x) => x !== leaf) : [...selection, leaf];
  } else if (!covered) {
    selection = [leaf]; // click goes straight to the shape, even inside a Boolean
  }
  render();
  if (!selection.length) return;
  drag = { kind: "move", sx: e.clientX, sy: e.clientY, tx: 0, ty: 0, ax: 0, ay: 0, busy: false };
  board.setPointerCapture(e.pointerId);
});

board.addEventListener("pointermove", (e) => {
  if (!drag || drag.done) return;
  if (drag.kind === "pan") {
    view.x = drag.vx + e.clientX - drag.sx;
    view.y = drag.vy + e.clientY - drag.sy;
    applyView();
  } else {
    const k = PX * view.z;
    drag.tx = snap((e.clientX - drag.sx) / k);
    drag.ty = snap((e.clientY - drag.sy) / k);
    liveMove();
  }
});

// Each snapped step goes through the core, so gaps update live while dragging.
async function liveMove() {
  const d = drag;
  if (!d || d.busy || (d.tx === d.ax && d.ty === d.ay)) return;
  d.busy = true;
  const dx = d.tx - d.ax, dy = d.ty - d.ay;
  d.ax = d.tx; d.ay = d.ty;
  await moveSelection(dx, dy);
  d.busy = false;
  liveMove(); // catch up if the pointer moved meanwhile
}

const endDrag = async () => {
  const d = drag;
  if (!d) return;
  board.classList.remove("panning");
  if (d.kind === "move") {
    d.done = true;
    while (d.busy) await new Promise((r) => setTimeout(r, 10));
    await liveMove(); // flush the last snapped step
  }
  if (drag === d) drag = null;
};
board.addEventListener("pointerup", endDrag);
board.addEventListener("pointercancel", endDrag);

// Scroll pans; ⌘/Ctrl + scroll (and trackpad pinch) zooms at the cursor.
board.addEventListener("wheel", (e) => {
  e.preventDefault();
  if (e.ctrlKey || e.metaKey) {
    zoomAt(Math.exp(-e.deltaY * 0.01), e.clientX, e.clientY);
  } else {
    view.x -= e.deltaX;
    view.y -= e.deltaY;
    applyView();
  }
}, { passive: false });

// WebKit (macOS) can report pinch as gesture events.
let gestureBase = 1;
board.addEventListener("gesturestart", (e) => { e.preventDefault(); gestureBase = e.scale; });
board.addEventListener("gesturechange", (e) => {
  e.preventDefault();
  zoomAt(e.scale / gestureBase, e.clientX, e.clientY);
  gestureBase = e.scale;
});

// ---------- keyboard ----------

window.addEventListener("keydown", async (e) => {
  if (renaming || e.target.tagName === "INPUT" || e.target.tagName === "SELECT") return;
  const mod = e.metaKey || e.ctrlKey;
  if (e.code === "Space") {
    e.preventDefault();
    if (!space) { space = true; board.classList.add("space"); }
    return;
  }
  const r = board.getBoundingClientRect();
  const cx = r.left + r.width / 2, cy = r.top + r.height / 2;
  if (mod && (e.key === "=" || e.key === "+")) { e.preventDefault(); zoomAt(1.25, cx, cy); return; }
  if (mod && e.key === "-") { e.preventDefault(); zoomAt(0.8, cx, cy); return; }
  if (mod && e.key === "0") { e.preventDefault(); zoomAt(1 / view.z, cx, cy); return; }
  if (mod && e.key.toLowerCase() === "b") { e.preventDefault(); makeBoolean(); return; }
  if (e.shiftKey && e.code === "Digit1") { e.preventDefault(); fitAll(); return; }

  if (!selection.length) return;
  const step = e.shiftKey ? 2 : 1;
  const nudge = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[e.key];
  if (nudge) { e.preventDefault(); await moveSelection(...nudge); return; }
  if (e.key === "r" || e.key === "R") { rotateSelected(); return; }
  if (e.key === "[") { stepSize(-1); return; }
  if (e.key === "]") { stepSize(1); return; }
  if (e.key === "Backspace" || e.key === "Delete") {
    e.preventDefault();
    ws = await invoke("delete_layers", { artboard: active, ids: selection });
    selection = [];
    render();
  } else if (e.key === "Escape") {
    selection = [];
    render();
  }
});

const releaseSpace = () => { space = false; board.classList.remove("space"); };
window.addEventListener("keyup", (e) => { if (e.code === "Space") releaseSpace(); });
window.addEventListener("blur", releaseSpace);

// ---------- start ----------

(async () => {
  [library, ws] = await Promise.all([invoke("get_library"), invoke("get_workspace")]);
  active = ws.artboards[0].id;
  renderLibrary();
  render();
  fitAll();
})();
