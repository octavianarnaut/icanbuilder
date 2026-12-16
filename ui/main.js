// Icon Builder UI. Geometry comes from the Rust core; this file only draws it
// and turns pointer/keyboard input into core commands.
const { invoke } = window.__TAURI__.core;
const NS = "http://www.w3.org/2000/svg";

const SIZE = 500;            // artboard size on screen at 100% zoom, in px
const UNITS = 24;            // icon space
const PX = SIZE / UNITS;     // px per icon unit at 100% zoom
const GAP = 120;             // space between artboards
const MIN_ZOOM = 0.1, MAX_ZOOM = 8;

const board = document.getElementById("board");
const world = document.getElementById("world");

let ws = null;               // workspace from core
let library = null;
let view = { x: 0, y: 0, z: 1 };
let active = null;           // active artboard id
let selected = null;         // { artboard, shape }
let space = false;

const el = (tag, attrs = {}, parent) => {
  const n = document.createElementNS(NS, tag);
  for (const [k, v] of Object.entries(attrs)) n.setAttribute(k, v);
  if (parent) parent.appendChild(n);
  return n;
};
const snap = (v) => Math.round(v); // live preview; the core snaps authoritatively
const boardX = (i) => i * (SIZE + GAP);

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
  world.replaceChildren();
  ws.artboards.forEach((a, i) => {
    const wrap = document.createElement("div");
    wrap.className = "artboard" + (a.id === active ? " active" : "");
    wrap.style.left = boardX(i) + "px";
    wrap.dataset.id = a.id;

    const label = document.createElement("div");
    label.className = "label";
    label.innerHTML = `<span class="mini"></span><span>${a.name}</span>`;
    invoke("export_svg", { artboard: a.id }).then((s) => (label.firstChild.innerHTML = s));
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
    for (const s of a.shapes) {
      const g = el("g", {}, shapes);
      g.dataset.id = s.id;
      drawElements(g, s.elements);
      const b = g.getBBox();
      const box = { x: b.x - pad, y: b.y - pad, width: b.width + 2 * pad, height: b.height + 2 * pad };
      g.insertBefore(el("rect", { class: "hit", ...box }), g.firstChild);
      if (selected && selected.artboard === a.id && selected.shape === s.id) {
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
    selected = null;
    render();
  });
  world.appendChild(add);
  applyView();
  renderInspector();
}

const ARROWS = ["↑", "↗", "→", "↘", "↓", "↙", "←", "↖"];

function renderInspector() {
  const box = document.getElementById("inspector");
  const a = ws.artboards.find((x) => x.id === active);
  const s = selectedShape();
  const gap = `<div class="row"><span>Gap</span><span class="stepper"><button data-gap="-0.5">−</button><b>${ws.style.gap}</b><button data-gap="0.5">+</button></span></div>`;
  if (!s) {
    box.innerHTML = (a ? `<b>${a.name}</b><div class="note">${a.shapes.length} shape${a.shapes.length === 1 ? "" : "s"} · click a primitive to add it here</div>` : "") + gap;
  } else {
    const p = library.primitives.find((x) => x.id === s.primitive);
    const dirs = p.directions.length > 1
      ? `<div class="row"><span>Direction</span><span class="dirs">${p.directions.map((d) =>
          `<button data-dir="${d}" class="${d === s.direction ? "on" : ""}" title="R to rotate">${p.directions.length === 2 ? (d === 0 ? "↕" : "↔") : ARROWS[d]}</button>`).join("")}</span></div>`
      : "";
    const size = `<div class="row"><span>Size</span><span class="stepper"><button data-size="-1" ${s.size <= p.min_size ? "disabled" : ""}>−</button><b>${p.span + s.size}</b><button data-size="1" ${s.size >= p.max_size ? "disabled" : ""}>+</button></span></div>`;
    box.innerHTML = `<b>${p.name}</b><div class="note">x ${s.x}, y ${s.y} · drag or arrow keys · ⌫ delete</div>${dirs}${size}${gap}`;
  }
  box.querySelectorAll("[data-dir]").forEach((b) => b.onclick = () => setDirection(+b.dataset.dir));
  box.querySelectorAll("[data-size]").forEach((b) => b.onclick = () => stepSize(+b.dataset.size));
  box.querySelectorAll("[data-gap]").forEach((b) => b.onclick = async () => { ws = await invoke("set_gap", { gap: ws.style.gap + +b.dataset.gap }); render(); });
}

async function setDirection(d) {
  ws = await invoke("set_direction", { artboard: selected.artboard, shape: selected.shape, direction: d });
  render();
}

async function stepSize(dir) {
  const s = selectedShape();
  const p = library.primitives.find((x) => x.id === s.primitive);
  ws = await invoke("set_size", { artboard: selected.artboard, shape: selected.shape, size: s.size + dir * p.size_step });
  render();
}

function rotateSelected() {
  const s = selectedShape();
  const dirs = library.primitives.find((x) => x.id === s.primitive).directions;
  if (dirs.length > 1) setDirection(dirs[(dirs.indexOf(s.direction) + 1) % dirs.length]);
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

function selectedShape() {
  if (!selected) return null;
  return ws.artboards.find((a) => a.id === selected.artboard)?.shapes.find((s) => s.id === selected.shape) ?? null;
}

async function addPrimitive(id) {
  if (active == null) active = ws.artboards[0].id;
  const [shapeId, next] = await invoke("add_shape", { artboard: active, primitive: id });
  ws = next;
  selected = { artboard: active, shape: shapeId };
  render();
}

async function moveSelected(x, y) {
  ws = await invoke("move_shape", { artboard: selected.artboard, shape: selected.shape, x, y });
  render();
}

// ---------- pointer ----------

let drag = null; // { kind: "pan" | "shape", ... }

board.addEventListener("pointerdown", (e) => {
  if (space || e.button === 1) {
    drag = { kind: "pan", sx: e.clientX, sy: e.clientY, vx: view.x, vy: view.y };
    board.classList.add("panning");
    board.setPointerCapture(e.pointerId);
    e.preventDefault();
    return;
  }
  if (e.button !== 0) return;
  const art = e.target.closest(".artboard");
  const g = e.target.closest(".shapes > g");
  if (art) active = +art.dataset.id;
  selected = art && g ? { artboard: active, shape: +g.dataset.id } : null;
  render();
  const s = selectedShape();
  if (!s) return;
  drag = { kind: "shape", sx: e.clientX, sy: e.clientY, ox: s.x, oy: s.y, x: s.x, y: s.y, busy: false };
  board.setPointerCapture(e.pointerId);
});

board.addEventListener("pointermove", (e) => {
  if (!drag) return;
  if (drag.kind === "pan") {
    view.x = drag.vx + e.clientX - drag.sx;
    view.y = drag.vy + e.clientY - drag.sy;
    applyView();
  } else {
    const k = PX * view.z;
    drag.x = snap(drag.ox + (e.clientX - drag.sx) / k);
    drag.y = snap(drag.oy + (e.clientY - drag.sy) / k);
    liveMove();
  }
});

// Each snapped step goes through the core, so gaps update live while dragging.
async function liveMove() {
  const d = drag;
  const s = selectedShape();
  if (!d || d.busy || !s || (s.x === d.x && s.y === d.y)) return;
  d.busy = true;
  await moveSelected(d.x, d.y);
  d.busy = false;
  if (drag === d) liveMove(); // catch up if the pointer moved meanwhile
}

const endDrag = async () => {
  if (!drag) return;
  const d = drag;
  board.classList.remove("panning");
  if (d.kind === "shape") { d.busy = false; await liveMove(); }
  drag = null;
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
  if (e.shiftKey && e.code === "Digit1") { e.preventDefault(); fitAll(); return; }

  const s = selectedShape();
  if (!s) return;
  const step = e.shiftKey ? 2 : 1;
  const nudge = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[e.key];
  if (nudge) { e.preventDefault(); await moveSelected(s.x + nudge[0], s.y + nudge[1]); return; }
  if (e.key === "r" || e.key === "R") { rotateSelected(); return; }
  if (e.key === "[") { stepSize(-1); return; }
  if (e.key === "]") { stepSize(1); return; }
  if (e.key === "Backspace" || e.key === "Delete") {
    e.preventDefault();
    ws = await invoke("delete_shape", { artboard: selected.artboard, shape: selected.shape });
    selected = null;
    render();
  } else if (e.key === "Escape") {
    selected = null;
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
