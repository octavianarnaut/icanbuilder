//! Icon Builder core. All geometry lives here; the UI only draws it.
//!
//! A project is a recipe (a node graph) plus per-canvas tweaks:
//! - Input nodes name a source drawing (a primitive or symbol).
//! - Operation nodes (Subtract, Union) combine two inputs.
//! - Each connection into an Output node generates one canvas.
//!
//! Nodes never control position or size. Those are tweaks stored per canvas,
//! relative to the canvas, keyed by the input node. Because they're keyed by
//! node (not by source), swapping a node's source keeps every tweak, and
//! changing the recipe updates every canvas at once.

pub mod api;
pub mod geom;
pub mod library;

use geom::{fmt, knockout, pt, Bbox, Path, Pt, Seg};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Sources are drawn on this grid.
pub const REF: f64 = 24.0;
/// Default empty space a Subtract leaves between strokes, in canvas px.
pub const DEFAULT_GAP: f64 = 2.0;
/// Smallest long side a resized shape may have, in canvas px.
pub const MIN_SIDE: f64 = 3.0;

// ---------- family settings ----------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Canvas side in px (24 by default, 16 for a small set...).
    pub size: f64,
    pub stroke: f64,
    pub linecap: String,
    pub linejoin: String,
    /// Corner radius of large rects, in px. Small rects get half.
    pub radius: f64,
    pub color: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self { size: 24.0, stroke: 2.0, linecap: "round".into(), linejoin: "round".into(), radius: 2.0, color: "currentColor".into() }
    }
}

impl Settings {
    fn clamped(mut self) -> Self {
        self.size = self.size.round().clamp(8.0, 128.0);
        self.stroke = ((self.stroke * 4.0).round() / 4.0).clamp(0.25, 6.0);
        self.radius = ((self.radius * 2.0).round() / 2.0).clamp(0.0, 8.0);
        if !["round", "butt", "square"].contains(&self.linecap.as_str()) {
            self.linecap = "round".into();
        }
        if !["round", "miter", "bevel"].contains(&self.linejoin.as_str()) {
            self.linejoin = "round".into();
        }
        if self.color.trim().is_empty() {
            self.color = "currentColor".into();
        }
        self
    }
}

// ---------- geometry of one source ----------

#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Rect { x: f64, y: f64, w: f64, h: f64, rx: f64 },
    Circle { c: Pt, r: f64 },
    Path(Path),
}

impl Part {
    pub fn bbox(&self) -> Bbox {
        match self {
            Part::Rect { x, y, w, h, .. } => Bbox { x: *x, y: *y, w: *w, h: *h },
            Part::Circle { c, r } => Bbox { x: c.x - r, y: c.y - r, w: 2.0 * r, h: 2.0 * r },
            Part::Path(p) => p.bbox(),
        }
    }

    /// Maps the part with `f` and per-axis scale. Curves only ever get uniform
    /// scale (sx), because non-stretchable sources force sx == sy.
    fn map(&self, f: &dyn Fn(Pt) -> Pt, sx: f64, sy: f64, radius: f64) -> Part {
        match self {
            Part::Rect { x, y, w, h, rx } => {
                let o = f(pt(*x, *y));
                let (w, h) = (w * sx, h * sy);
                let rx = (radius * rx / 2.0).min(w / 2.0).min(h / 2.0).max(0.0);
                Part::Rect { x: o.x, y: o.y, w, h, rx }
            }
            Part::Circle { c, r } => Part::Circle { c: f(*c), r: r * sx },
            Part::Path(p) => Part::Path(Path { segs: p.segs.iter().map(|s| s.transform(f, sx, 0)).collect(), closed: p.closed }),
        }
    }

    fn pieces(&self, shape: u32) -> Vec<Piece> {
        match *self {
            Part::Rect { x, y, w, h, rx } => vec![Piece {
                shape,
                path: Path::rounded_rect(x, y, w, h, rx),
                clean: Some(Element::Rect { x, y, w, h, rx }),
            }],
            Part::Circle { c, r } => vec![Piece {
                shape,
                path: Path::circle(c, r),
                clean: Some(Element::Circle { cx: c.x, cy: c.y, r }),
            }],
            Part::Path(ref p) => vec![Piece { shape, path: p.clone(), clean: None }],
        }
    }
}

/// A run of stroke that came from one input node.
#[derive(Debug, Clone)]
struct Piece {
    shape: u32,
    path: Path,
    /// Untouched rect/circle, emitted as a plain element instead of a path.
    clean: Option<Element>,
}

impl Piece {
    fn element(&self) -> Element {
        self.clean.clone().unwrap_or_else(|| Element::Path { d: self.path.to_d() })
    }
}

/// One drawable SVG element, in canvas px.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Element {
    Rect { x: f64, y: f64, w: f64, h: f64, rx: f64 },
    Circle { cx: f64, cy: f64, r: f64 },
    Path { d: String },
}

impl Element {
    pub fn to_svg(&self) -> String {
        match self {
            Element::Rect { x, y, w, h, rx } => {
                let rx = if *rx > 0.0 { format!(r#" rx="{}""#, fmt(*rx)) } else { String::new() };
                format!(r#"<rect x="{}" y="{}" width="{}" height="{}"{}/>"#, fmt(*x), fmt(*y), fmt(*w), fmt(*h), rx)
            }
            Element::Circle { cx, cy, r } => format!(r#"<circle cx="{}" cy="{}" r="{}"/>"#, fmt(*cx), fmt(*cy), fmt(*r)),
            Element::Path { d } => format!(r#"<path d="{}"/>"#, d),
        }
    }
}

// ---------- recipe ----------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum NodeKind {
    Input { source: String },
    /// Input 0 is the base, input 1 the cutter: the cutter leaves a gap in the base.
    Subtract { gap: f64 },
    /// Draws both inputs as they are.
    Union,
    /// Every connection makes one canvas.
    Output,
}

impl NodeKind {
    /// Fixed input count; Output has as many as it has connections (+1 free).
    pub fn inputs(&self) -> Option<u32> {
        match self {
            NodeKind::Input { .. } => Some(0),
            NodeKind::Subtract { .. } | NodeKind::Union => Some(2),
            NodeKind::Output => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: u32,
    pub name: String,
    /// Position in the node editor (not on the canvas).
    pub x: f64,
    pub y: f64,
    #[serde(flatten)]
    pub kind: NodeKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    pub id: u32,
    pub from: u32,
    pub to: u32,
    pub port: u32,
}

/// A manual tweak of one input on one canvas, relative to the canvas:
/// center as a fraction of the canvas side, scale against the source's
/// natural size.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    pub cx: f64,
    pub cy: f64,
    pub sx: f64,
    pub sy: f64,
}

fn key(canvas: u32, node: u32) -> String {
    format!("{canvas}/{node}")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub settings: Settings,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    /// "canvas/node" -> tweak. Canvas ids are the ids of edges into an Output.
    pub placements: BTreeMap<String, Placement>,
    pub hidden: BTreeSet<String>,
    pub names: BTreeMap<u32, String>,
    next_id: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    NoNode(u32),
    NoEdge(u32),
    NoCanvas(u32),
    NoSource(String),
    BadPort,
    Cycle,
    NotAnInput(u32),
    NotASubtract(u32),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::NoNode(id) => write!(f, "no node {id}"),
            Error::NoEdge(id) => write!(f, "no connection {id}"),
            Error::NoCanvas(id) => write!(f, "no canvas {id}"),
            Error::NoSource(s) => write!(f, "no source {s}"),
            Error::BadPort => write!(f, "that node can't take this input"),
            Error::Cycle => write!(f, "that connection would make a loop"),
            Error::NotAnInput(id) => write!(f, "node {id} is not an input"),
            Error::NotASubtract(id) => write!(f, "node {id} is not a Subtract"),
        }
    }
}

/// The recipe evaluated for one canvas.
#[derive(Debug, Clone)]
enum Tree {
    Leaf { node: u32, source: &'static library::Primitive },
    Op { node: u32, kind: NodeKind, children: Vec<Option<Tree>> },
}

impl Tree {
    fn node(&self) -> u32 {
        match self {
            Tree::Leaf { node, .. } | Tree::Op { node, .. } => *node,
        }
    }
    fn leaves(&self, out: &mut Vec<u32>) {
        match self {
            Tree::Leaf { node, .. } => out.push(*node),
            Tree::Op { children, .. } => children.iter().flatten().for_each(|c| c.leaves(out)),
        }
    }
    fn find(&self, id: u32) -> Option<&Tree> {
        if self.node() == id {
            return Some(self);
        }
        match self {
            Tree::Op { children, .. } => children.iter().flatten().find_map(|c| c.find(id)),
            _ => None,
        }
    }
}

// ---------- views for the UI ----------

#[derive(Debug, Clone, Serialize)]
pub struct LayerView {
    pub node: u32,
    pub name: String,
    pub kind: &'static str,
    pub source: Option<String>,
    /// "base" or "cutter" inside a Subtract.
    pub role: Option<&'static str>,
    pub hidden: bool,
    pub tweaked: bool,
    pub children: Vec<LayerView>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RenderItem {
    pub shape: u32,
    pub elements: Vec<Element>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LeafBox {
    pub node: u32,
    pub bbox: Bbox,
    pub stretchable: bool,
    /// The source's natural size at scale 1, in px (for minimum-size math).
    pub natural: Bbox,
}

#[derive(Debug, Clone, Serialize)]
pub struct CanvasView {
    pub id: u32,
    pub output: u32,
    pub name: String,
    pub layers: Option<LayerView>,
    pub render: Vec<RenderItem>,
    pub boxes: Vec<LeafBox>,
    pub svg: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectView {
    pub settings: Settings,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub canvases: Vec<CanvasView>,
}

impl Default for Project {
    fn default() -> Self {
        Self::sample()
    }
}

impl Project {
    pub fn empty() -> Self {
        Self {
            settings: Settings::default(),
            nodes: vec![],
            edges: vec![],
            placements: BTreeMap::new(),
            hidden: BTreeSet::new(),
            names: BTreeMap::new(),
            next_id: 0,
        }
    }

    /// A small family to start from: a folder with three corner badges.
    pub fn sample() -> Self {
        let mut p = Self::empty();
        let folder = p.add_node(NodeKind::Input { source: "folder".into() }, 20.0, 170.0).unwrap();
        let out = p.add_node(NodeKind::Output, 690.0, 150.0).unwrap();
        let badges = [("plus", 0.8, 18.0, 18.0), ("check", 0.8, 18.0, 18.5), ("search", 0.64, 17.5, 17.5)];
        for (i, (src, s, cx, cy)) in badges.into_iter().enumerate() {
            let i_f = i as f64;
            let badge = p.add_node(NodeKind::Input { source: src.into() }, 235.0, 30.0 + i_f * 160.0).unwrap();
            let sub = p.add_node(NodeKind::Subtract { gap: DEFAULT_GAP }, 460.0, i_f * 160.0).unwrap();
            p.connect(folder, sub, 0).unwrap();
            p.connect(badge, sub, 1).unwrap();
            let canvas = p.connect(sub, out, i as u32).unwrap();
            p.placements.insert(key(canvas, badge), Placement { cx: cx / REF, cy: cy / REF, sx: s, sy: s });
        }
        p
    }

    fn next(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    pub fn node(&self, id: u32) -> Result<&Node, Error> {
        self.nodes.iter().find(|n| n.id == id).ok_or(Error::NoNode(id))
    }

    fn node_mut(&mut self, id: u32) -> Result<&mut Node, Error> {
        self.nodes.iter_mut().find(|n| n.id == id).ok_or(Error::NoNode(id))
    }

    pub fn set_settings(&mut self, s: Settings) {
        self.settings = s.clamped();
    }

    pub fn add_node(&mut self, kind: NodeKind, x: f64, y: f64) -> Result<u32, Error> {
        let base = match &kind {
            NodeKind::Input { source } => library::get(source).ok_or_else(|| Error::NoSource(source.clone()))?.name.to_string(),
            NodeKind::Subtract { .. } => "Subtract".into(),
            NodeKind::Union => "Union".into(),
            NodeKind::Output => "Output".into(),
        };
        let n = 1 + self.nodes.iter().filter(|n| n.name == base || n.name.starts_with(&format!("{base} "))).count();
        let name = if n == 1 { base } else { format!("{base} {n}") };
        let id = self.next();
        self.nodes.push(Node { id, name, x, y, kind });
        Ok(id)
    }

    pub fn move_node(&mut self, id: u32, x: f64, y: f64) -> Result<(), Error> {
        let n = self.node_mut(id)?;
        n.x = x.round();
        n.y = y.round();
        Ok(())
    }

    pub fn rename_node(&mut self, id: u32, name: &str) -> Result<(), Error> {
        let name = name.trim();
        let n = self.node_mut(id)?;
        if !name.is_empty() {
            n.name = name.to_string();
        }
        Ok(())
    }

    /// Swaps an input's drawing. Every canvas using the node follows, and
    /// keeps its tweaks.
    pub fn swap_source(&mut self, id: u32, source: &str) -> Result<(), Error> {
        let p = library::get(source).ok_or_else(|| Error::NoSource(source.into()))?;
        let auto_name = {
            let n = self.node(id)?;
            match &n.kind {
                NodeKind::Input { source } => library::get(source).is_some_and(|old| n.name.starts_with(old.name)),
                _ => return Err(Error::NotAnInput(id)),
            }
        };
        let n = self.node_mut(id)?;
        n.kind = NodeKind::Input { source: p.id.into() };
        if auto_name {
            n.name = p.name.into();
        }
        Ok(())
    }

    pub fn set_gap(&mut self, id: u32, gap: f64) -> Result<(), Error> {
        match &mut self.node_mut(id)?.kind {
            NodeKind::Subtract { gap: g } => {
                *g = ((gap * 4.0).round() / 4.0).clamp(0.0, 8.0);
                Ok(())
            }
            _ => Err(Error::NotASubtract(id)),
        }
    }

    pub fn delete_nodes(&mut self, ids: &[u32]) {
        self.nodes.retain(|n| !ids.contains(&n.id));
        self.edges.retain(|e| !ids.contains(&e.from) && !ids.contains(&e.to));
    }

    /// Does `node` depend on `target` (or is it `target`)?
    fn depends_on(&self, node: u32, target: u32) -> bool {
        node == target || self.edges.iter().any(|e| e.to == node && self.depends_on(e.from, target))
    }

    /// Connects `from`'s output to input `port` of `to`, replacing what was
    /// there. Returns the connection id (for an Output, the new canvas id).
    pub fn connect(&mut self, from: u32, to: u32, port: u32) -> Result<u32, Error> {
        let (src, dst) = (self.node(from)?.kind.clone(), self.node(to)?.kind.clone());
        if matches!(src, NodeKind::Output) || from == to {
            return Err(Error::BadPort);
        }
        match dst.inputs() {
            Some(n) if port >= n => return Err(Error::BadPort),
            _ => {}
        }
        if self.depends_on(from, to) {
            return Err(Error::Cycle);
        }
        if matches!(dst, NodeKind::Output) {
            if let Some(e) = self.edges.iter().find(|e| e.to == to && e.from == from) {
                return Ok(e.id);
            }
        }
        self.edges.retain(|e| !(e.to == to && e.port == port));
        let id = self.next();
        self.edges.push(Edge { id, from, to, port });
        Ok(id)
    }

    pub fn disconnect(&mut self, edge: u32) -> Result<Edge, Error> {
        let i = self.edges.iter().position(|e| e.id == edge).ok_or(Error::NoEdge(edge))?;
        Ok(self.edges.remove(i))
    }

    fn eval(&self, id: u32, depth: u32) -> Option<Tree> {
        if depth > 64 {
            return None;
        }
        let n = self.node(id).ok()?;
        match &n.kind {
            NodeKind::Input { source } => Some(Tree::Leaf { node: id, source: library::get(source)? }),
            NodeKind::Output => None,
            k => {
                let children = (0..k.inputs().unwrap_or(0))
                    .map(|port| {
                        let e = self.edges.iter().find(|e| e.to == id && e.port == port)?;
                        self.eval(e.from, depth + 1)
                    })
                    .collect();
                Some(Tree::Op { node: id, kind: k.clone(), children })
            }
        }
    }

    fn canvas_edges(&self) -> Vec<&Edge> {
        let mut out: Vec<&Edge> = self
            .edges
            .iter()
            .filter(|e| self.node(e.to).is_ok_and(|n| matches!(n.kind, NodeKind::Output)))
            .collect();
        out.sort_by_key(|e| (e.to, e.port, e.id));
        out
    }

    fn canvas_tree(&self, canvas: u32) -> Result<Tree, Error> {
        let e = self.canvas_edges().into_iter().find(|e| e.id == canvas).ok_or(Error::NoCanvas(canvas))?;
        self.eval(e.from, 0).ok_or(Error::NoCanvas(canvas))
    }

    // ----- placement -----

    fn px(&self) -> f64 {
        self.settings.size / REF
    }

    fn placement(&self, canvas: u32, node: u32, src: &library::Primitive) -> Placement {
        self.placements.get(&key(canvas, node)).copied().unwrap_or_else(|| {
            let c = src.bbox().center();
            Placement { cx: c.x / REF, cy: c.y / REF, sx: 1.0, sy: 1.0 }
        })
    }

    /// The source's parts placed on the canvas, in px.
    fn placed(&self, canvas: u32, node: u32, src: &library::Primitive) -> Vec<Part> {
        let pl = self.placement(canvas, node, src);
        let (sx, sy) = if src.stretchable() { (pl.sx, pl.sy) } else { (pl.sx.min(pl.sy), pl.sx.min(pl.sy)) };
        let bc = src.bbox().center();
        let k = self.px();
        let f = move |p: Pt| pt(((p.x - bc.x) * sx + pl.cx * REF) * k, ((p.y - bc.y) * sy + pl.cy * REF) * k);
        src.parts().iter().map(|part| part.map(&f, sx * k, sy * k, self.settings.radius)).collect()
    }

    fn leaves_of(&self, canvas: u32, nodes: &[u32]) -> Result<Vec<(u32, &'static library::Primitive)>, Error> {
        let tree = self.canvas_tree(canvas)?;
        let mut ids = vec![];
        for &n in nodes {
            if let Some(t) = tree.find(n) {
                t.leaves(&mut ids);
            }
        }
        let mut seen = BTreeSet::new();
        let mut out = vec![];
        for id in ids {
            if seen.insert(id) {
                if let Some(Tree::Leaf { source, .. }) = tree.find(id) {
                    out.push((id, *source));
                }
            }
        }
        Ok(out)
    }

    /// Moves layers on one canvas by whole px.
    pub fn move_layers(&mut self, canvas: u32, nodes: &[u32], dx: f64, dy: f64) -> Result<(), Error> {
        let s = self.settings.size;
        for (id, src) in self.leaves_of(canvas, nodes)? {
            let mut pl = self.placement(canvas, id, src);
            pl.cx += dx.round() / s;
            pl.cy += dy.round() / s;
            self.placements.insert(key(canvas, id), pl);
        }
        Ok(())
    }

    /// Fits a layer to a box (canvas px). Round sources keep their aspect.
    /// The long side never goes below `MIN_SIDE`.
    pub fn set_box(&mut self, canvas: u32, node: u32, x: f64, y: f64, w: f64, h: f64) -> Result<(), Error> {
        let (_, src) = *self.leaves_of(canvas, &[node])?.first().ok_or(Error::NoNode(node))?;
        let nb = src.bbox();
        let k = self.px();
        let (nw, nh) = (nb.w * k, nb.h * k);
        let scale = |want: f64, nat: f64| if nat > 0.5 { Some((want / nat).max(0.0)) } else { None };
        let (mut sx, mut sy) = (scale(w, nw), scale(h, nh));
        if !src.stretchable() {
            let s = match (sx, sy) {
                (Some(a), Some(b)) => a.max(b),
                (a, b) => a.or(b).unwrap_or(1.0),
            };
            sx = Some(s);
            sy = Some(s);
        }
        let floor = |s: Option<f64>, nat: f64| -> f64 {
            let s = s.unwrap_or(1.0);
            if nat > 0.5 { s.max(MIN_SIDE / nat) } else { s }
        };
        let longest = nw.max(nh);
        let (mut sx, mut sy) = (floor(sx, nw), floor(sy, nh));
        if !src.stretchable() {
            let s = sx.max(sy).max(MIN_SIDE / longest.max(0.5));
            sx = s;
            sy = s;
        }
        let s = self.settings.size;
        self.placements.insert(
            key(canvas, node),
            Placement { cx: (x + w / 2.0) / s, cy: (y + h / 2.0) / s, sx: sx.min(8.0), sy: sy.min(8.0) },
        );
        Ok(())
    }

    pub fn reset_placement(&mut self, canvas: u32, nodes: &[u32]) -> Result<(), Error> {
        for (id, _) in self.leaves_of(canvas, nodes)? {
            self.placements.remove(&key(canvas, id));
        }
        Ok(())
    }

    pub fn set_hidden(&mut self, canvas: u32, node: u32, hidden: bool) {
        if hidden {
            self.hidden.insert(key(canvas, node));
        } else {
            self.hidden.remove(&key(canvas, node));
        }
    }

    pub fn rename_canvas(&mut self, canvas: u32, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            self.names.remove(&canvas);
        } else {
            self.names.insert(canvas, name.to_string());
        }
    }

    // ----- output -----

    fn resolve(&self, canvas: u32, t: &Tree) -> Vec<Piece> {
        if self.hidden.contains(&key(canvas, t.node())) {
            return vec![];
        }
        match t {
            Tree::Leaf { node, source } => self.placed(canvas, *node, source).iter().flat_map(|p| p.pieces(*node)).collect(),
            Tree::Op { kind, children, .. } => {
                let mut parts = children.iter().map(|c| c.as_ref().map(|c| self.resolve(canvas, c)).unwrap_or_default());
                let lower = parts.next().unwrap_or_default();
                let upper = parts.next().unwrap_or_default();
                match kind {
                    NodeKind::Subtract { gap } => {
                        let cutters: Vec<Seg> = upper.iter().flat_map(|p| p.path.segs.iter().copied()).collect();
                        let clearance = self.settings.stroke + gap;
                        let mut out: Vec<Piece> = lower
                            .into_iter()
                            .flat_map(|p| match knockout(&p.path, &cutters, clearance) {
                                None => vec![p],
                                Some(parts) => parts.into_iter().map(|path| Piece { shape: p.shape, path, clean: None }).collect(),
                            })
                            .collect();
                        out.extend(upper);
                        out
                    }
                    _ => lower.into_iter().chain(upper).collect(),
                }
            }
        }
    }

    fn layer_view(&self, canvas: u32, t: &Tree, role: Option<&'static str>) -> LayerView {
        let n = self.node(t.node()).unwrap();
        let hidden = self.hidden.contains(&key(canvas, n.id));
        match t {
            Tree::Leaf { source, .. } => LayerView {
                node: n.id,
                name: n.name.clone(),
                kind: "input",
                source: Some(source.id.into()),
                role,
                hidden,
                tweaked: self.placements.contains_key(&key(canvas, n.id)),
                children: vec![],
            },
            Tree::Op { kind, children, .. } => {
                let roles: [Option<&'static str>; 2] = match kind {
                    NodeKind::Subtract { .. } => [Some("base"), Some("cutter")],
                    _ => [None, None],
                };
                LayerView {
                    node: n.id,
                    name: n.name.clone(),
                    kind: if matches!(kind, NodeKind::Subtract { .. }) { "subtract" } else { "union" },
                    source: None,
                    role,
                    hidden,
                    tweaked: false,
                    children: children
                        .iter()
                        .enumerate()
                        .filter_map(|(i, c)| c.as_ref().map(|c| self.layer_view(canvas, c, roles[i.min(1)])))
                        .collect(),
                }
            }
        }
    }

    fn auto_name(&self, t: &Tree) -> String {
        let mut ids = vec![];
        t.leaves(&mut ids);
        let mut names: Vec<String> = vec![];
        for id in ids {
            if let Some(Tree::Leaf { source, .. }) = t.find(id) {
                if !names.iter().any(|n| n == source.id) {
                    names.push(source.id.to_string());
                }
            }
        }
        if names.is_empty() { "empty".into() } else { names.join("-") }
    }

    fn svg_of(&self, render: &[RenderItem]) -> String {
        let s = &self.settings;
        let body: String = render.iter().flat_map(|i| &i.elements).map(Element::to_svg).collect();
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{0}" height="{0}" viewBox="0 0 {0} {0}" fill="none" stroke="{1}" stroke-width="{2}" stroke-linecap="{3}" stroke-linejoin="{4}">{5}</svg>"#,
            fmt(s.size), s.color, fmt(s.stroke), s.linecap, s.linejoin, body
        )
    }

    pub fn canvas_view(&self, e: &Edge) -> CanvasView {
        let tree = self.eval(e.from, 0);
        let mut render: Vec<RenderItem> = vec![];
        let mut boxes = vec![];
        if let Some(t) = &tree {
            for piece in self.resolve(e.id, t) {
                match render.last_mut() {
                    Some(item) if item.shape == piece.shape => item.elements.push(piece.element()),
                    _ => render.push(RenderItem { shape: piece.shape, elements: vec![piece.element()] }),
                }
            }
            let mut leaves = vec![];
            t.leaves(&mut leaves);
            let k = self.px();
            for id in leaves {
                if boxes.iter().any(|b: &LeafBox| b.node == id) {
                    continue;
                }
                let Some(Tree::Leaf { source, .. }) = t.find(id) else { continue };
                let mut bbox = Bbox::empty();
                for p in self.placed(e.id, id, source) {
                    bbox.union(p.bbox());
                }
                let nb = source.bbox();
                boxes.push(LeafBox {
                    node: id,
                    bbox,
                    stretchable: source.stretchable(),
                    natural: Bbox { x: nb.x * k, y: nb.y * k, w: nb.w * k, h: nb.h * k },
                });
            }
        }
        let name = self.names.get(&e.id).cloned().unwrap_or_else(|| tree.as_ref().map(|t| self.auto_name(t)).unwrap_or("empty".into()));
        CanvasView {
            id: e.id,
            output: e.to,
            name,
            layers: tree.as_ref().map(|t| self.layer_view(e.id, t, None)),
            svg: self.svg_of(&render),
            render,
            boxes,
        }
    }

    pub fn export_svg(&self, canvas: u32) -> Result<String, Error> {
        let e = self.canvas_edges().into_iter().find(|e| e.id == canvas).ok_or(Error::NoCanvas(canvas))?;
        Ok(self.canvas_view(e).svg)
    }

    pub fn view(&self) -> ProjectView {
        ProjectView {
            settings: self.settings.clone(),
            nodes: self.nodes.clone(),
            edges: self.edges.clone(),
            canvases: self.canvas_edges().into_iter().map(|e| self.canvas_view(e)).collect(),
        }
    }
}

#[cfg(test)]
mod tests;
