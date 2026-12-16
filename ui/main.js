const { invoke } = window.__TAURI__.core;
const NS = "http://www.w3.org/2000/svg";

// 1-unit grid in icon space.
const grid = document.getElementById("grid");
for (let i = 1; i < 24; i++) {
  for (const [x1, y1, x2, y2] of [[i, 0, i, 24], [0, i, 24, i]]) {
    const l = document.createElementNS(NS, "line");
    Object.entries({ x1, y1, x2, y2 }).forEach(([k, v]) => l.setAttribute(k, v));
    grid.appendChild(l);
  }
}

function render(doc) {
  const g = document.getElementById("shapes");
  g.replaceChildren();
  for (const s of doc.shapes) {
    const el = document.createElementNS(NS, s.type === "square" ? "rect" : "circle");
    const attrs = s.type === "square"
      ? { x: s.x, y: s.y, width: s.size, height: s.size, rx: s.radius }
      : { cx: s.cx, cy: s.cy, r: s.r };
    Object.entries(attrs).forEach(([k, v]) => el.setAttribute(k, v));
    g.appendChild(el);
  }
  g.style.strokeWidth = doc.style.stroke_width;
  invoke("export_svg").then((svg) => {
    document.getElementById("p1").innerHTML = svg;
    document.getElementById("p2").innerHTML = svg;
  });
}

document.querySelectorAll("[data-kind]").forEach((b) =>
  b.addEventListener("click", async () => render(await invoke("add_shape", { kind: b.dataset.kind })))
);

invoke("get_document").then(render);
