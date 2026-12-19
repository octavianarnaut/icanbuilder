//! Icon Builder core. All geometry lives here; the UI only draws it.
//!
//! Canvas first: a file holds canvases the user creates. Every shape drawn on
//! a canvas is a node of its own, with no connections. Wiring nodes into a
//! Subtract or Union combines them; whatever isn't fed into another node is
//! drawn on its canvas. Style (stroke, corner radius, caps, joins, color)
//! comes from the family settings, never from a shape.
//!
//! Assets: any node (a shape or a whole boolean) can be saved as an asset.
//! An asset is a canvas of its own, kept off the board, with live nodes.
//! Placing it makes an instance: a node that draws the asset's canvas
//! through a map, so every edit to the asset shows in every placement.
//! Instances move, scale (unevenly too: shapes re-fit their new box and
//! keep the family corners), turn and wire like any shape.

pub mod api;
pub mod geom;
pub mod store;

use geom::{fmt, knockout, knockout_with, pt, Affine, Bbox, Cut, Path, Pt, Seg};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Default empty space a Subtract leaves between strokes, in canvas px.
pub const DEFAULT_GAP: f64 = 2.0;
/// Smallest side a resized shape may have, in canvas px.
pub const MIN_SIDE: f64 = 1.0;
/// Space between canvases created one after another, in canvas sides.
const CANVAS_GAP: f64 = 0.75;

// ---------- family settings ----------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Canvas side in px (24 by default, 16 for a small set...).
    pub size: f64,
    pub stroke: f64,
    pub linecap: String,
    pub linejoin: String,
    /// Corner radius of rectangles and polygons, in px.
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
        self.radius = ((self.radius * 4.0).round() / 4.0).clamp(0.0, 12.0);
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

// ---------- drawn geometry ----------

/// One anchor of a pen path. Handles are offsets from the anchor; (0, 0)
/// means no handle on that side.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Anchor {
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub ix: f64,
    #[serde(default)]
    pub iy: f64,
    #[serde(default)]
    pub ox: f64,
    #[serde(default)]
    pub oy: f64,
}

impl Anchor {
    fn p(&self) -> Pt {
        pt(self.x, self.y)
    }
    fn has_in(&self) -> bool {
        self.ix != 0.0 || self.iy != 0.0
    }
    fn has_out(&self) -> bool {
        self.ox != 0.0 || self.oy != 0.0
    }
}

/// A shape as drawn, in canvas px. Boxes are the stroke's centerline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "lowercase")]
pub enum Geom {
    Rect { x: f64, y: f64, w: f64, h: f64 },
    Ellipse { x: f64, y: f64, w: f64, h: f64 },
    Line { x1: f64, y1: f64, x2: f64, y2: f64 },
    /// Regular polygon (3 sides = triangle) stretched to fill its box, point up.
    Polygon { x: f64, y: f64, w: f64, h: f64, sides: u32 },
    /// `round`: a closed straight path takes the family corner radius, like
    /// the rectangle or polygon it was turned from.
    Path {
        points: Vec<Anchor>,
        closed: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        round: bool,
    },
}

impl Geom {
    /// A pen path with the same centerline as `p` (arcs become curves).
    pub fn from_path(p: &Path) -> Geom {
        let anchor = |q: Pt| Anchor { x: q.x, y: q.y, ix: 0.0, iy: 0.0, ox: 0.0, oy: 0.0 };
        let segs: Vec<Seg> = p.segs.iter().flat_map(|s| match *s {
            Seg::Arc { c, r, a0, sweep } => Seg::arc_cubics(c, r, a0, sweep),
            s => vec![s],
        }).collect();
        let mut points: Vec<Anchor> = vec![];
        for s in &segs {
            let (a, c1, c2, b) = match *s {
                Seg::Cubic(a, c1, c2, b) => (a, Some(c1), Some(c2), b),
                Seg::Line(a, b) => (a, None, None, b),
                Seg::Arc { .. } => continue,
            };
            if points.last().map_or(true, |l| l.p().dist(a) > 1e-6) {
                points.push(anchor(a));
            }
            if let Some(c1) = c1 {
                let l = points.last_mut().unwrap();
                (l.ox, l.oy) = (c1.x - a.x, c1.y - a.y);
            }
            let mut end = anchor(b);
            if let Some(c2) = c2 {
                (end.ix, end.iy) = (c2.x - b.x, c2.y - b.y);
            }
            points.push(end);
        }
        let closed = p.closed || (points.len() > 2 && points[0].p().dist(points.last().unwrap().p()) < 1e-6);
        if closed && points.len() > 2 && points[0].p().dist(points.last().unwrap().p()) < 1e-6 {
            let last = points.pop().unwrap();
            (points[0].ix, points[0].iy) = (last.ix, last.iy);
        }
        Geom::Path { points, closed, round: false }.clean()
    }

    pub fn kind_name(&self) -> &'static str {
        match self {
            Geom::Rect { .. } => "Rectangle",
            Geom::Ellipse { .. } => "Ellipse",
            Geom::Line { .. } => "Line",
            Geom::Polygon { sides: 3, .. } => "Triangle",
            Geom::Polygon { .. } => "Polygon",
            Geom::Path { .. } => "Path",
        }
    }

    /// Corners of a straight-sided closed shape, before rounding.
    fn sharp_corners(&self) -> Option<Vec<Pt>> {
        match self {
            Geom::Polygon { x, y, w, h, sides } => Some(Self::polygon_points(*x, *y, *w, *h, *sides)),
            Geom::Path { points, closed: true, .. } if points.len() > 2 && points.iter().all(|a| !a.has_in() && !a.has_out()) => {
                Some(points.iter().map(|a| a.p()).collect())
            }
            _ => None,
        }
    }

    fn polygon_points(x: f64, y: f64, w: f64, h: f64, sides: u32) -> Vec<Pt> {
        let n = sides.max(3);
        let raw: Vec<Pt> = (0..n)
            .map(|i| {
                let a = -std::f64::consts::FRAC_PI_2 + std::f64::consts::TAU * i as f64 / n as f64;
                pt(a.cos(), a.sin())
            })
            .collect();
        let mut b = Bbox::empty();
        raw.iter().for_each(|p| b.add_pt(*p));
        raw.iter().map(|p| pt(x + (p.x - b.x) / b.w * w, y + (p.y - b.y) / b.h * h)).collect()
    }

    /// The centerline, styled with the family corner radius.
    pub fn parts(&self, radius: f64) -> Vec<Part> {
        match *self {
            Geom::Rect { x, y, w, h } => vec![Part::Rect { x, y, w, h, rx: radius.min(w / 2.0).min(h / 2.0).max(0.0) }],
            Geom::Ellipse { x, y, w, h } => {
                let c = pt(x + w / 2.0, y + h / 2.0);
                if (w - h).abs() < 1e-9 {
                    vec![Part::Circle { c, r: w / 2.0 }]
                } else {
                    vec![Part::Path(Path::ellipse(c, w / 2.0, h / 2.0))]
                }
            }
            Geom::Line { x1, y1, x2, y2 } => vec![Part::Path(Path::polyline(&[pt(x1, y1), pt(x2, y2)]))],
            Geom::Polygon { x, y, w, h, sides } => {
                vec![Part::Path(Path::rounded_polygon(&Self::polygon_points(x, y, w, h, sides), radius))]
            }
            Geom::Path { ref points, closed, round } => {
                if points.len() < 2 {
                    return vec![];
                }
                if round && closed && points.len() > 2 && points.iter().all(|a| !a.has_in() && !a.has_out()) {
                    return vec![Part::Path(Path::rounded_polygon(&points.iter().map(|a| a.p()).collect::<Vec<_>>(), radius))];
                }
                let seg = |a: &Anchor, b: &Anchor| {
                    if a.has_out() || b.has_in() {
                        Seg::Cubic(a.p(), pt(a.x + a.ox, a.y + a.oy), pt(b.x + b.ix, b.y + b.iy), b.p())
                    } else {
                        Seg::Line(a.p(), b.p())
                    }
                };
                let mut segs: Vec<Seg> = points.windows(2).map(|w| seg(&w[0], &w[1])).collect();
                if closed && points.len() > 2 {
                    segs.push(seg(points.last().unwrap(), &points[0]));
                }
                vec![Part::Path(Path { segs, closed: closed && points.len() > 2 })]
            }
        }
    }

    pub fn bbox(&self) -> Bbox {
        match *self {
            Geom::Rect { x, y, w, h } | Geom::Ellipse { x, y, w, h } | Geom::Polygon { x, y, w, h, .. } => Bbox { x, y, w, h },
            Geom::Line { x1, y1, x2, y2 } => {
                let mut b = Bbox::empty();
                b.add_pt(pt(x1, y1));
                b.add_pt(pt(x2, y2));
                b
            }
            Geom::Path { .. } => {
                let mut b = Bbox::empty();
                for p in self.parts(0.0) {
                    b.union(p.bbox());
                }
                b
            }
        }
    }

    pub fn translate(&mut self, dx: f64, dy: f64) {
        match self {
            Geom::Rect { x, y, .. } | Geom::Ellipse { x, y, .. } | Geom::Polygon { x, y, .. } => {
                *x += dx;
                *y += dy;
            }
            Geom::Line { x1, y1, x2, y2 } => {
                *x1 += dx;
                *y1 += dy;
                *x2 += dx;
                *y2 += dy;
            }
            Geom::Path { points, .. } => points.iter_mut().for_each(|a| {
                a.x += dx;
                a.y += dy;
            }),
        }
    }

    /// Applies a map to the shape. Rectangles, ellipses and polygons stay
    /// what they are while the map keeps their sides upright; otherwise they
    /// turn into paths with the same outline.
    pub fn affine(&mut self, m: &Affine) {
        let b = self.bbox();
        let mapped_box = || {
            let (p, q) = (m.apply(pt(b.x, b.y)), m.apply(pt(b.x + b.w, b.y + b.h)));
            Bbox { x: p.x.min(q.x), y: p.y.min(q.y), w: (q.x - p.x).abs(), h: (q.y - p.y).abs() }
        };
        let quarter = m.a.abs() < 1e-9 && m.d.abs() < 1e-9;
        let anchor = |p: Pt| Anchor { x: p.x, y: p.y, ix: 0.0, iy: 0.0, ox: 0.0, oy: 0.0 };
        match self {
            Geom::Rect { .. } | Geom::Ellipse { .. } if m.is_axis_aligned() => self.fit(mapped_box()),
            Geom::Polygon { .. } if m.is_axis_aligned() && m.a > 0.0 && m.d > 0.0 => self.fit(mapped_box()),
            Geom::Rect { x, y, w, h } | Geom::Ellipse { x, y, w, h } if quarter => {
                // A quarter turn swaps width and height.
                let (p, q) = (m.apply(pt(*x, *y)), m.apply(pt(*x + *w, *y + *h)));
                (*x, *y, *w, *h) = (p.x.min(q.x), p.y.min(q.y), (q.x - p.x).abs(), (q.y - p.y).abs());
            }
            Geom::Rect { x, y, w, h } => {
                let pts = [pt(*x, *y), pt(*x + *w, *y), pt(*x + *w, *y + *h), pt(*x, *y + *h)];
                *self = Geom::Path { points: pts.iter().map(|p| anchor(m.apply(*p))).collect(), closed: true, round: true };
            }
            Geom::Polygon { x, y, w, h, sides } => {
                let pts = Self::polygon_points(*x, *y, *w, *h, *sides);
                *self = Geom::Path { points: pts.iter().map(|p| anchor(m.apply(*p))).collect(), closed: true, round: true };
            }
            Geom::Ellipse { x, y, w, h } => {
                let (rx, ry) = (*w / 2.0, *h / 2.0);
                let c = pt(*x + rx, *y + ry);
                let k = 0.552_284_749_8;
                let quad = |px: f64, py: f64, tx: f64, ty: f64| {
                    let p = m.apply(pt(c.x + px, c.y + py));
                    let (vx, vy) = m.vec(tx, ty);
                    Anchor { x: p.x, y: p.y, ix: -vx, iy: -vy, ox: vx, oy: vy }
                };
                let points = vec![
                    quad(rx, 0.0, 0.0, k * ry),
                    quad(0.0, ry, -k * rx, 0.0),
                    quad(-rx, 0.0, 0.0, -k * ry),
                    quad(0.0, -ry, k * rx, 0.0),
                ];
                *self = Geom::Path { points, closed: true, round: false };
            }
            Geom::Line { x1, y1, x2, y2 } => {
                let (p, q) = (m.apply(pt(*x1, *y1)), m.apply(pt(*x2, *y2)));
                (*x1, *y1, *x2, *y2) = (p.x, p.y, q.x, q.y);
            }
            Geom::Path { points, .. } => points.iter_mut().for_each(|a| {
                let p = m.apply(a.p());
                let (ix, iy) = m.vec(a.ix, a.iy);
                let (ox, oy) = m.vec(a.ox, a.oy);
                *a = Anchor { x: p.x, y: p.y, ix, iy, ox, oy };
            }),
        }
    }

    /// Scales about the origin (used when the canvas size changes).
    fn scale(&mut self, k: f64) {
        let b = self.bbox();
        self.fit(Bbox { x: b.x * k, y: b.y * k, w: b.w * k, h: b.h * k });
    }

    /// Maps the shape from its box onto `to`.
    pub fn fit(&mut self, to: Bbox) {
        let from = self.bbox();
        if from.is_empty() {
            return;
        }
        let map = |v: f64, o0: f64, s0: f64, o1: f64, s1: f64| if s0.abs() < 1e-9 { v - o0 + o1 } else { o1 + (v - o0) / s0 * s1 };
        let mx = |v: f64| map(v, from.x, from.w, to.x, to.w);
        let my = |v: f64| map(v, from.y, from.h, to.y, to.h);
        let kx = if from.w.abs() < 1e-9 { 1.0 } else { to.w / from.w };
        let ky = if from.h.abs() < 1e-9 { 1.0 } else { to.h / from.h };
        match self {
            Geom::Rect { x, y, w, h } | Geom::Ellipse { x, y, w, h } | Geom::Polygon { x, y, w, h, .. } => {
                *x = to.x;
                *y = to.y;
                *w = to.w.max(0.0);
                *h = to.h.max(0.0);
            }
            Geom::Line { x1, y1, x2, y2 } => {
                *x1 = mx(*x1);
                *y1 = my(*y1);
                *x2 = mx(*x2);
                *y2 = my(*y2);
            }
            Geom::Path { points, .. } => points.iter_mut().for_each(|a| {
                a.x = mx(a.x);
                a.y = my(a.y);
                a.ix *= kx;
                a.iy *= ky;
                a.ox *= kx;
                a.oy *= ky;
            }),
        }
    }

    fn clean(mut self) -> Self {
        let r = |v: &mut f64| *v = (*v * 1000.0).round() / 1000.0;
        match &mut self {
            Geom::Rect { x, y, w, h } | Geom::Ellipse { x, y, w, h } | Geom::Polygon { x, y, w, h, .. } => {
                for v in [x, y, w, h] {
                    r(v);
                }
            }
            Geom::Line { x1, y1, x2, y2 } => {
                for v in [x1, y1, x2, y2] {
                    r(v);
                }
            }
            Geom::Path { points, .. } => {
                for a in points.iter_mut() {
                    for v in [&mut a.x, &mut a.y, &mut a.ix, &mut a.iy, &mut a.ox, &mut a.oy] {
                        r(v);
                    }
                }
            }
        }
        if let Geom::Polygon { sides, .. } = &mut self {
            *sides = (*sides).clamp(3, 12);
        }
        self
    }
}

// ---------- geometry of one node ----------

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

    fn pieces(&self, shape: u32) -> Vec<Piece> {
        match *self {
            Part::Rect { x, y, w, h, rx } => vec![Piece {
                shape,
                path: Path::rounded_rect(x, y, w, h, rx),
                clean: Some(Element::Rect { x, y, w, h, rx }),
                corners: Some(vec![pt(x, y), pt(x + w, y), pt(x + w, y + h), pt(x, y + h)]),
            }],
            Part::Circle { c, r } => vec![Piece {
                shape,
                path: Path::circle(c, r),
                clean: Some(Element::Circle { cx: c.x, cy: c.y, r }),
                corners: None,
            }],
            Part::Path(ref p) => vec![Piece { shape, path: p.clone(), clean: None, corners: None }],
        }
    }
}

/// A run of stroke that came from one leaf node.
#[derive(Debug, Clone)]
struct Piece {
    shape: u32,
    path: Path,
    /// Untouched rect/circle, emitted as a plain element instead of a path.
    clean: Option<Element>,
    /// For a closed straight-sided shape: its corners before rounding, so
    /// an outline union can merge areas and round the result once.
    corners: Option<Vec<Pt>>,
}

impl Piece {
    fn mapped(&self, m: &Affine) -> Piece {
        let clean = if m.is_translation() {
            self.clean.as_ref().map(|c| match *c {
                Element::Rect { x, y, w, h, rx } => Element::Rect { x: x + m.e, y: y + m.f, w, h, rx },
                Element::Circle { cx, cy, r } => Element::Circle { cx: cx + m.e, cy: cy + m.f, r },
                ref e => e.clone(),
            })
        } else {
            None
        };
        Piece { shape: self.shape, path: self.path.affine(m), clean, corners: self.corners.as_ref().map(|c| c.iter().map(|p| m.apply(*p)).collect()) }
    }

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
    fn to_path(&self) -> String {
        match self {
            Element::Rect { x, y, w, h, rx } => Path::rounded_rect(*x, *y, *w, *h, *rx).to_d(),
            Element::Circle { cx, cy, r } => Path::circle(pt(*cx, *cy), *r).to_d(),
            Element::Path { d } => d.clone(),
        }
    }
}

// ---------- the file ----------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Canvas {
    pub id: u32,
    pub name: String,
    /// Position on the board, in canvas px.
    pub x: f64,
    pub y: f64,
    /// An asset's own canvas: off the board, drawn wherever it's placed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub asset: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum NodeKind {
    /// A shape drawn on the canvas.
    Shape { geom: Geom },
    /// A placed asset: draws the asset's canvas through `m` (a b c d e f,
    /// asset canvas px to this canvas's px).
    Instance { asset: u32, m: [f64; 6] },
    /// Boolean of two inputs. "subtract": input 0 is the base, input 1 the
    /// cutter, which leaves `gap` of space in the base. "union": both drawn as they are.
    /// Subtract options: `linked` uses `gap` on every side, else `sides`
    /// (left, right, top, bottom; 0 = join there). `stubs` keeps ends the
    /// cut would shorten below `stub` px. `hollow`: closed cutters are empty
    /// inside, so nothing shows through.
    Boolean {
        op: String,
        gap: f64,
        #[serde(default = "yes")]
        linked: bool,
        #[serde(default = "one_each")]
        sides: [f64; 4],
        #[serde(default = "yes")]
        stubs: bool,
        #[serde(default = "two")]
        stub: f64,
        #[serde(default)]
        hollow: bool,
        /// Union only: merge the shapes' areas and draw just the outline.
        #[serde(default)]
        outline: bool,
    },
    /// Repeats its input: "linear" (count copies, each moved by dx, dy),
    /// "grid" (cols × rows, dx and dy apart) or "radial" (count copies turned
    /// around cx, cy, the first turned by `start` degrees). With `occlude`, copies in front hide the ones behind,
    /// leaving `gap` of space.
    Cloner {
        mode: String,
        count: u32,
        cols: u32,
        rows: u32,
        dx: f64,
        dy: f64,
        cx: f64,
        cy: f64,
        #[serde(default)]
        start: f64,
        /// The first copy is in front instead of the last.
        #[serde(default)]
        reverse: bool,
        occlude: bool,
        gap: f64,
    },
    /// Projects its input onto an isometric face ("top", "left", "right"),
    /// about the input's center. `angle` is the slope of the receding axes.
    Isometric { face: String, angle: f64 },
    /// Mirrors its input: "left-right" (across a vertical line), "top-bottom"
    /// (across a horizontal line) or "both". The mirror lines go through
    /// the canvas center ("canvas"), the input's center ("shape") or cx, cy ("point").
    Symmetry { mode: String, around: String, cx: f64, cy: f64 },
    /// Bundles any number of inputs into one output without changing them:
    /// downstream nodes treat the group as one shape. Input 0 draws at the
    /// back. `open`: the node editor shows the members.
    Group {
        #[serde(default)]
        open: bool,
    },
}

fn yes() -> bool {
    true
}
fn one_each() -> [f64; 4] {
    [DEFAULT_GAP; 4]
}
fn two() -> f64 {
    2.0
}

/// Least gap a kept stub keeps from the cutter.
const STUB_GAP: f64 = 0.5;

/// Most inputs a group takes.
pub const GROUP_MAX: u32 = 256;

impl NodeKind {
    pub fn inputs(&self) -> u32 {
        match self {
            NodeKind::Boolean { .. } => 2,
            NodeKind::Cloner { .. } | NodeKind::Isometric { .. } | NodeKind::Symmetry { .. } => 1,
            NodeKind::Group { .. } => GROUP_MAX,
            _ => 0,
        }
    }

    pub fn boolean(op: &str) -> NodeKind {
        NodeKind::Boolean { op: op.into(), gap: DEFAULT_GAP, linked: true, sides: one_each(), stubs: true, stub: two(), hollow: false, outline: false }
    }
    pub fn subtract() -> NodeKind {
        NodeKind::boolean("subtract")
    }
    pub fn union() -> NodeKind {
        NodeKind::boolean("union")
    }
    fn is_subtract(&self) -> bool {
        matches!(self, NodeKind::Boolean { op, .. } if op == "subtract")
    }

    pub fn cloner(mode: &str, size: f64) -> NodeKind {
        NodeKind::Cloner {
            mode: mode.into(),
            count: if mode == "radial" { 8 } else { 2 },
            cols: 2,
            rows: 2,
            dx: if mode == "grid" { size * 0.4 } else { size / 6.0 },
            dy: if mode == "grid" { size * 0.4 } else { size / 6.0 },
            cx: size / 2.0,
            cy: size / 2.0,
            start: 0.0,
            reverse: false,
            occlude: false,
            gap: 1.0,
        }
        .clamped()
    }

    fn clamped(self) -> NodeKind {
        match self {
            NodeKind::Cloner { mode, count, cols, rows, dx, dy, cx, cy, start, reverse, occlude, gap } => NodeKind::Cloner {
                reverse,
                start: (start * 2.0).round() / 2.0 % 360.0,
                mode: if ["linear", "grid", "radial"].contains(&mode.as_str()) { mode } else { "linear".into() },
                count: count.clamp(1, 64),
                cols: cols.clamp(1, 16),
                rows: rows.clamp(1, 16),
                dx: (dx * 4.0).round() / 4.0,
                dy: (dy * 4.0).round() / 4.0,
                cx: (cx * 4.0).round() / 4.0,
                cy: (cy * 4.0).round() / 4.0,
                occlude,
                gap: ((gap * 4.0).round() / 4.0).clamp(0.0, 8.0),
            },
            NodeKind::Symmetry { mode, around, cx, cy } => NodeKind::Symmetry {
                mode: if ["left-right", "top-bottom", "both"].contains(&mode.as_str()) { mode } else { "left-right".into() },
                around: if ["canvas", "shape", "point"].contains(&around.as_str()) { around } else { "canvas".into() },
                cx: (cx * 4.0).round() / 4.0,
                cy: (cy * 4.0).round() / 4.0,
            },
            NodeKind::Isometric { face, angle } => NodeKind::Isometric {
                face: if ["top", "left", "right"].contains(&face.as_str()) { face } else { "top".into() },
                angle: angle.clamp(5.0, 60.0),
            },
            NodeKind::Boolean { op, gap, linked, sides, stubs, stub, hollow, outline } => {
                let q = |v: f64| ((v * 4.0).round() / 4.0).clamp(0.0, 8.0);
                NodeKind::Boolean {
                    op: if op == "union" { op } else { "subtract".into() },
                    gap: q(gap),
                    linked,
                    sides: sides.map(q),
                    stubs,
                    stub: q(stub),
                    hollow,
                    outline,
                }
            }
            k => k,
        }
    }

    /// The copies a Cloner makes, first (back) to last (front).
    fn clone_maps(&self) -> Vec<Affine> {
        let NodeKind::Cloner { mode, count, cols, rows, dx, dy, cx, cy, start, .. } = self else { return vec![] };
        match mode.as_str() {
            "grid" => (0..*rows).flat_map(|r| (0..*cols).map(move |c| Affine::translate(c as f64 * dx, r as f64 * dy))).collect(),
            "radial" => (0..*count)
                .map(|i| Affine::rotate_about(pt(*cx, *cy), start.to_radians() + std::f64::consts::TAU * i as f64 / *count as f64))
                .collect(),
            _ => (0..*count).map(|i| Affine::translate(i as f64 * dx, i as f64 * dy)).collect(),
        }
    }
    fn is_leaf(&self) -> bool {
        matches!(self, NodeKind::Shape { .. } | NodeKind::Instance { .. })
    }
    pub fn is_group(&self) -> bool {
        matches!(self, NodeKind::Group { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: u32,
    /// The canvas this node draws on.
    pub canvas: u32,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    /// Format marker, so older files are recognised.
    #[serde(default = "format_version")]
    pub format: u32,
    pub settings: Settings,
    pub canvases: Vec<Canvas>,
    /// In drawing order: later nodes draw on top.
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    #[serde(default)]
    pub hidden: BTreeSet<u32>,
    pub(crate) next_id: u32,
    /// How deep inside instances this copy is being drawn (never saved).
    #[serde(skip)]
    nest: u32,
}

/// The map of an instance, as stored and as used.
pub fn aff(m: &[f64; 6]) -> Affine {
    Affine { a: m[0], b: m[1], c: m[2], d: m[3], e: m[4], f: m[5] }
}
fn arr(m: &Affine) -> [f64; 6] {
    let r = |v: f64, k: f64| (v * k).round() / k;
    [r(m.a, 1e6), r(m.b, 1e6), r(m.c, 1e6), r(m.d, 1e6), r(m.e, 1e4), r(m.f, 1e4)]
}
const IDENT: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
/// Deepest nesting of assets that still draws.
const MAX_NEST: u32 = 8;

fn format_version() -> u32 {
    2
}

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    NoNode(u32),
    NoEdge(u32),
    NoCanvas(u32),
    NoAsset(u32),
    BadPort,
    Cycle,
    OtherCanvas,
    NotAShape(u32),
    NotAnOperation(u32),
    NotEnough,
    CantUngroup,
    AssetLoop,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::NoNode(id) => write!(f, "no node {id}"),
            Error::NoEdge(id) => write!(f, "no connection {id}"),
            Error::NoCanvas(id) => write!(f, "no canvas {id}"),
            Error::NoAsset(id) => write!(f, "no asset {id}"),
            Error::BadPort => write!(f, "that node can't take this input"),
            Error::Cycle => write!(f, "that connection would make a loop"),
            Error::OtherCanvas => write!(f, "nodes can only connect to nodes on the same canvas"),
            Error::NotAShape(id) => write!(f, "node {id} is not a shape"),
            Error::NotAnOperation(id) => write!(f, "node {id} is not an operation"),
            Error::NotEnough => write!(f, "select at least two shapes"),
            Error::CantUngroup => write!(f, "this group feeds a node with one input; ungroup it there first"),
            Error::AssetLoop => write!(f, "an asset can't contain itself, even through another asset"),
        }
    }
}

/// A node evaluated into a tree.
#[derive(Debug, Clone)]
enum Tree {
    Leaf { node: u32, parts: Vec<Part> },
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
}

// ---------- views for the UI ----------

#[derive(Debug, Clone, Serialize)]
pub struct LayerView {
    pub node: u32,
    pub name: String,
    /// "rect", "ellipse", "line", "polygon", "path", "instance", "subtract", "union".
    pub kind: String,
    /// "base" or "cutter" inside a Subtract.
    pub role: Option<&'static str>,
    pub hidden: bool,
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
}

#[derive(Debug, Clone, Serialize)]
pub struct CanvasView {
    pub id: u32,
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub asset: bool,
    /// Top-most first, like a layers panel.
    pub layers: Vec<LayerView>,
    pub render: Vec<RenderItem>,
    pub boxes: Vec<LeafBox>,
    pub svg: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AssetView {
    /// The asset's canvas.
    pub id: u32,
    pub name: String,
    pub w: f64,
    pub h: f64,
    pub svg: String,
    /// Instances of it, anywhere.
    pub uses: usize,
    /// Canvases with an instance of it, board canvases first.
    pub used_in: Vec<u32>,
    /// Board canvases that draw it, directly or through other assets.
    pub icons: Vec<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectView {
    pub settings: Settings,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub canvases: Vec<CanvasView>,
    pub assets: Vec<AssetView>,
    /// Each node's own drawing (its subtree), as SVG markup for thumbnails.
    pub thumbs: BTreeMap<u32, String>,
}

impl Default for Project {
    fn default() -> Self {
        Self::empty()
    }
}

impl Project {
    pub fn empty() -> Self {
        Self {
            format: format_version(),
            settings: Settings::default(),
            canvases: vec![],
            nodes: vec![],
            edges: vec![],
            hidden: BTreeSet::new(),
            next_id: 0,
            nest: 0,
        }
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

    fn canvas(&self, id: u32) -> Result<&Canvas, Error> {
        self.canvases.iter().find(|c| c.id == id).ok_or(Error::NoCanvas(id))
    }

    fn asset(&self, id: u32) -> Result<&Canvas, Error> {
        self.canvases.iter().find(|c| c.id == id && c.asset).ok_or(Error::NoAsset(id))
    }

    /// "Rectangle", "Rectangle 2"... unique among `taken`.
    fn unique(base: &str, taken: impl Iterator<Item = String>) -> String {
        let taken: Vec<String> = taken.collect();
        if !taken.iter().any(|t| t == base) {
            return base.to_string();
        }
        (2..).map(|n| format!("{base} {n}")).find(|c| !taken.contains(c)).unwrap()
    }

    /// Changing the canvas size scales every drawing and canvas position
    /// with it, so icons keep their proportions.
    pub fn set_settings(&mut self, s: Settings) {
        let s = s.clamped();
        let k = s.size / self.settings.size;
        if (k - 1.0).abs() > 1e-9 {
            for n in &mut self.nodes {
                match &mut n.kind {
                    NodeKind::Shape { geom } => {
                        geom.scale(k);
                        *geom = geom.clone().clean();
                    }
                    NodeKind::Instance { m, .. } => {
                        // The asset scales too, so only the offset changes.
                        m[4] *= k;
                        m[5] *= k;
                    }
                    _ => {}
                }
            }
            for n in &mut self.nodes {
                if let NodeKind::Cloner { dx, dy, cx, cy, .. } = &mut n.kind {
                    for v in [dx, dy, cx, cy] {
                        *v = (*v * k * 4.0).round() / 4.0;
                    }
                }
                if let NodeKind::Symmetry { cx, cy, .. } = &mut n.kind {
                    for v in [cx, cy] {
                        *v = (*v * k * 4.0).round() / 4.0;
                    }
                }
            }
            for c in &mut self.canvases {
                c.x = (c.x * k).round();
                c.y = (c.y * k).round();
            }
        }
        self.settings = s;
    }

    // ----- canvases -----

    /// Adds a canvas. Without a position, it goes right of the last one.
    pub fn add_canvas(&mut self, at: Option<(f64, f64)>, name: Option<&str>) -> u32 {
        let s = self.settings.size;
        let (x, y) = at.unwrap_or_else(|| match self.canvases.iter().filter(|c| !c.asset).last() {
            Some(c) => (c.x + s * (1.0 + CANVAS_GAP), c.y),
            None => (0.0, 0.0),
        });
        let name = match name.map(str::trim).filter(|n| !n.is_empty()) {
            Some(n) => n.to_string(),
            None => Self::unique("Icon", self.canvases.iter().map(|c| c.name.clone())),
        };
        let id = self.next();
        self.canvases.push(Canvas { id, name, x: x.round(), y: y.round(), asset: false });
        id
    }

    pub fn move_canvas(&mut self, id: u32, x: f64, y: f64) -> Result<(), Error> {
        let c = self.canvases.iter_mut().find(|c| c.id == id).ok_or(Error::NoCanvas(id))?;
        c.x = x.round();
        c.y = y.round();
        Ok(())
    }

    pub fn rename_canvas(&mut self, id: u32, name: &str) -> Result<(), Error> {
        let c = self.canvases.iter_mut().find(|c| c.id == id).ok_or(Error::NoCanvas(id))?;
        if !name.trim().is_empty() {
            c.name = name.trim().to_string();
        }
        Ok(())
    }

    /// Removes a canvas and everything drawn on it (for an asset, every
    /// placement of it too).
    pub fn delete_canvas(&mut self, id: u32) -> Result<(), Error> {
        self.canvas(id)?;
        self.canvases.retain(|c| c.id != id);
        let gone: Vec<u32> = self
            .nodes
            .iter()
            .filter(|n| n.canvas == id || matches!(n.kind, NodeKind::Instance { asset, .. } if asset == id))
            .map(|n| n.id)
            .collect();
        self.delete_nodes(&gone);
        Ok(())
    }

    /// Copies a canvas with everything on it, placed right of the original.
    pub fn duplicate_canvas(&mut self, id: u32) -> Result<u32, Error> {
        let c = self.canvas(id)?.clone();
        let s = self.settings.size;
        let name = Self::unique(&format!("{} copy", c.name), self.canvases.iter().filter(|o| o.asset == c.asset).map(|c| c.name.clone()));
        let new = self.add_canvas(Some((c.x + s * (1.0 + CANVAS_GAP), c.y)), Some(&name));
        if c.asset {
            if let Some(n) = self.canvases.iter_mut().find(|x| x.id == new) {
                (n.x, n.y, n.asset) = (0.0, 0.0, true);
            }
        }
        let roots: Vec<u32> = self.nodes.iter().filter(|n| n.canvas == id && self.is_root(n.id)).map(|n| n.id).collect();
        self.copy_nodes(&roots, new, 0.0, 0.0, 0.0)?;
        Ok(new)
    }

    // ----- nodes -----

    /// Next free spot in the node editor for a canvas: below its last node.
    fn graph_slot(&self, canvas: u32) -> (f64, f64) {
        let ys = self.nodes.iter().filter(|n| n.canvas == canvas && n.kind.is_leaf()).map(|n| n.y);
        let y = ys.fold(f64::NEG_INFINITY, f64::max);
        (20.0, if y.is_finite() { y + 96.0 } else { 20.0 })
    }

    fn push_node(&mut self, canvas: u32, kind: NodeKind, name: String, at: Option<(f64, f64)>) -> u32 {
        let (x, y) = at.unwrap_or_else(|| self.graph_slot(canvas));
        let id = self.next();
        self.nodes.push(Node { id, canvas, name, x: x.round(), y: y.round(), kind });
        id
    }

    fn auto_name(&self, canvas: u32, base: &str) -> String {
        Self::unique(base, self.nodes.iter().filter(|n| n.canvas == canvas).map(|n| n.name.clone()))
    }

    /// Adds a drawn shape to a canvas as a new, unconnected node.
    pub fn add_shape(&mut self, canvas: u32, geom: Geom) -> Result<u32, Error> {
        self.canvas(canvas)?;
        let name = self.auto_name(canvas, geom.kind_name());
        Ok(self.push_node(canvas, NodeKind::Shape { geom: geom.clean() }, name, None))
    }

    pub fn set_geom(&mut self, id: u32, geom: Geom) -> Result<(), Error> {
        match &mut self.node_mut(id)?.kind {
            NodeKind::Shape { geom: g } => {
                *g = geom.clean();
                Ok(())
            }
            _ => Err(Error::NotAShape(id)),
        }
    }

    /// Adds an operation node on a canvas, at a spot in the node editor.
    pub fn add_op(&mut self, canvas: u32, kind: NodeKind, x: f64, y: f64) -> Result<u32, Error> {
        self.canvas(canvas)?;
        if kind.is_leaf() {
            return Err(Error::NotAnOperation(0));
        }
        let base = match kind {
            NodeKind::Cloner { .. } => "Cloner",
            NodeKind::Isometric { .. } => "Isometric",
            NodeKind::Group { .. } => "Group",
            NodeKind::Symmetry { .. } => "Symmetry",
            _ => "Boolean",
        };
        let kind = kind.clamped();
        let name = self.auto_name(canvas, base);
        Ok(self.push_node(canvas, kind, name, Some((x, y))))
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

    pub fn set_gap(&mut self, id: u32, gap: f64) -> Result<(), Error> {
        match &mut self.node_mut(id)?.kind {
            NodeKind::Boolean { gap: g, .. } => {
                *g = ((gap * 4.0).round() / 4.0).clamp(0.0, 8.0);
                Ok(())
            }
            _ => Err(Error::NotAnOperation(id)),
        }
    }

    /// Replaces an operation's settings (same kind of node only).
    pub fn set_kind(&mut self, id: u32, kind: NodeKind) -> Result<(), Error> {
        let n = self.node_mut(id)?;
        if std::mem::discriminant(&n.kind) != std::mem::discriminant(&kind) || n.kind.is_leaf() {
            return Err(Error::NotAnOperation(id));
        }
        n.kind = kind.clamped();
        Ok(())
    }

    pub fn delete_nodes(&mut self, ids: &[u32]) {
        self.nodes.retain(|n| !ids.contains(&n.id));
        self.edges.retain(|e| !ids.contains(&e.from) && !ids.contains(&e.to));
        for id in ids {
            self.hidden.remove(id);
        }
        self.compact_groups();
    }

    /// Group inputs stay numbered 0, 1, 2… in order, with no holes.
    fn compact_groups(&mut self) {
        let groups: Vec<u32> = self.nodes.iter().filter(|n| n.kind.is_group()).map(|n| n.id).collect();
        for g in groups {
            let mut es: Vec<&mut Edge> = self.edges.iter_mut().filter(|e| e.to == g).collect();
            es.sort_by_key(|e| e.port);
            for (i, e) in es.into_iter().enumerate() {
                e.port = i as u32;
            }
        }
    }

    /// The inputs of a node, in port order.
    pub fn inputs_of(&self, id: u32) -> Vec<u32> {
        let mut es: Vec<&Edge> = self.edges.iter().filter(|e| e.to == id).collect();
        es.sort_by_key(|e| e.port);
        es.into_iter().map(|e| e.from).collect()
    }

    /// Replaces a group's inputs with `kids`, in order.
    fn set_inputs(&mut self, group: u32, kids: &[u32]) {
        self.edges.retain(|e| e.to != group);
        for (i, k) in kids.iter().enumerate() {
            let id = self.next();
            self.edges.push(Edge { id, from: *k, to: group, port: i as u32 });
        }
    }

    /// Moves `ids` in the drawing order to sit where `at` is, keeping their order.
    fn place_in_order(&mut self, ids: &[u32], at: u32) {
        let moved: Vec<Node> = ids.iter().filter_map(|id| self.nodes.iter().position(|n| n.id == *id).map(|i| self.nodes.remove(i))).collect();
        let i = self.nodes.iter().position(|n| n.id == at).map(|i| i + 1).unwrap_or(self.nodes.len());
        for (k, n) in moved.into_iter().enumerate() {
            self.nodes.insert(i + k, n);
        }
    }

    /// The thing a click picks for `id`: walks up until it reaches a node
    /// that feeds a group, or a root.
    fn unit_of(&self, id: u32) -> u32 {
        match self.edges.iter().find(|e| e.from == id) {
            Some(e) if self.node(e.to).is_ok_and(|n| n.kind.is_group()) => id,
            Some(e) => self.unit_of(e.to),
            None => id,
        }
    }

    /// Groups nodes (Figma's ⌘G). Members inside one group become a group
    /// inside it; anything else groups the layers that draw it. Returns the group.
    pub fn group(&mut self, ids: &[u32]) -> Result<u32, Error> {
        let mut units: Vec<u32> = vec![];
        for &id in ids {
            self.node(id)?;
            let u = self.unit_of(id);
            if !units.contains(&u) {
                units.push(u);
            }
        }
        if units.is_empty() {
            return Err(Error::NotEnough);
        }
        let parent_of = |p: &Self, u: u32| p.edges.iter().find(|e| e.from == u).map(|e| e.to);
        let parent = parent_of(self, units[0]);
        let inner = parent.is_some() && units.iter().all(|u| parent_of(self, *u) == parent);
        if !inner {
            let mut roots = vec![];
            for &id in ids {
                let r = self.root_of(id);
                if !roots.contains(&r) {
                    roots.push(r);
                }
            }
            units = roots;
        }
        let canvas = self.node(units[0])?.canvas;
        if units.iter().any(|u| self.node(*u).map(|n| n.canvas) != Ok(canvas)) {
            return Err(Error::OtherCanvas);
        }
        let x = units.iter().map(|u| self.node(*u).map(|n| n.x).unwrap_or(0.0)).fold(f64::NEG_INFINITY, f64::max) + 230.0;
        let y = units.iter().map(|u| self.node(*u).map(|n| n.y).unwrap_or(0.0)).sum::<f64>() / units.len() as f64;
        let g = self.add_op(canvas, NodeKind::Group { open: false }, x, y)?;
        if let (true, Some(p)) = (inner, parent) {
            let siblings = self.inputs_of(p);
            units.sort_by_key(|u| siblings.iter().position(|s| s == u));
            let first = siblings.iter().position(|s| units.contains(s)).unwrap_or(0);
            let mut rest: Vec<u32> = siblings.into_iter().filter(|s| !units.contains(s)).collect();
            rest.insert(first.min(rest.len()), g);
            self.set_inputs(g, &units);
            self.set_inputs(p, &rest);
            let top = *units.last().unwrap();
            self.place_in_order(&[g], top);
        } else {
            units.sort_by_key(|u| self.nodes.iter().position(|n| n.id == *u));
            self.set_inputs(g, &units);
            let top = *units.last().unwrap();
            self.place_in_order(&[g], top);
        }
        Ok(g)
    }

    /// Takes a group apart (⇧⌘G). Its members take its place. Returns them.
    pub fn ungroup(&mut self, id: u32) -> Result<Vec<u32>, Error> {
        if !self.node(id)?.kind.is_group() {
            return Err(Error::NotAnOperation(id));
        }
        let kids = self.inputs_of(id);
        match self.edges.iter().find(|e| e.from == id).cloned() {
            Some(e) if self.node(e.to)?.kind.is_group() => {
                let mut sib = self.inputs_of(e.to);
                let i = sib.iter().position(|s| *s == id).unwrap_or(sib.len());
                sib.splice(i..=i.min(sib.len() - 1), kids.iter().copied());
                self.edges.retain(|x| x.to != id);
                self.set_inputs(e.to, &sib);
            }
            Some(e) => {
                if kids.len() != 1 {
                    return Err(Error::CantUngroup);
                }
                self.edges.retain(|x| x.to != id && x.from != id);
                let nid = self.next();
                self.edges.push(Edge { id: nid, from: kids[0], to: e.to, port: e.port });
            }
            None => {
                self.edges.retain(|x| x.to != id);
                self.place_in_order(&kids, id);
            }
        }
        self.delete_nodes(&[id]);
        Ok(kids)
    }

    /// Does `node` depend on `target` (or is it `target`)?
    fn depends_on(&self, node: u32, target: u32) -> bool {
        node == target || self.edges.iter().any(|e| e.to == node && self.depends_on(e.from, target))
    }

    /// A node is drawn on its canvas when it doesn't feed another node.
    pub fn is_root(&self, id: u32) -> bool {
        !self.edges.iter().any(|e| e.from == id)
    }

    /// The top-most node that draws `id`.
    fn root_of(&self, id: u32) -> u32 {
        match self.edges.iter().find(|e| e.from == id) {
            Some(e) => self.root_of(e.to),
            None => id,
        }
    }

    /// Connects `from`'s output to input `port` of `to`, replacing what was
    /// there. Returns the connection id.
    pub fn connect(&mut self, from: u32, to: u32, port: u32) -> Result<u32, Error> {
        let (a, b) = (self.node(from)?, self.node(to)?);
        if a.canvas != b.canvas {
            return Err(Error::OtherCanvas);
        }
        if from == to || port >= b.kind.inputs() {
            return Err(Error::BadPort);
        }
        if self.depends_on(from, to) {
            return Err(Error::Cycle);
        }
        let group = b.kind.is_group();
        if group {
            // A group takes it at that slot (after the last one at most);
            // a node already in the group just moves there.
            let mut kids = self.inputs_of(to);
            kids.retain(|k| *k != from);
            kids.insert((port as usize).min(kids.len()), from);
            self.edges.retain(|e| !(e.from == from && e.to == to));
            self.set_inputs(to, &kids);
            return Ok(self.edges.iter().find(|e| e.from == from && e.to == to).map(|e| e.id).unwrap_or(0));
        }
        self.edges.retain(|e| !(e.to == to && e.port == port));
        let id = self.next();
        self.edges.push(Edge { id, from, to, port });
        Ok(id)
    }

    pub fn disconnect(&mut self, edge: u32) -> Result<Edge, Error> {
        let i = self.edges.iter().position(|e| e.id == edge).ok_or(Error::NoEdge(edge))?;
        let e = self.edges.remove(i);
        self.compact_groups();
        Ok(e)
    }

    /// Combines nodes the way Figma's boolean buttons do. Each id stands for
    /// the group that draws it. Subtract: the bottom one is the base and the
    /// rest (joined by Unions) cut it. Returns the new top node.
    pub fn combine(&mut self, ids: &[u32], subtract: bool) -> Result<u32, Error> {
        let mut roots: Vec<u32> = vec![];
        for &id in ids {
            let r = self.root_of(self.node(id)?.id);
            if !roots.contains(&r) {
                roots.push(r);
            }
        }
        if roots.len() < 2 {
            return Err(Error::NotEnough);
        }
        let canvas = self.node(roots[0])?.canvas;
        if roots.iter().any(|r| self.node(*r).map(|n| n.canvas) != Ok(canvas)) {
            return Err(Error::OtherCanvas);
        }
        // Drawing order: bottom first.
        roots.sort_by_key(|r| self.nodes.iter().position(|n| n.id == *r));
        let pos = |p: &Self, id: u32| p.node(id).map(|n| (n.x, n.y)).unwrap_or((0.0, 0.0));
        let right = |p: &Self, ids: &[u32]| {
            let x = ids.iter().map(|i| pos(p, *i).0).fold(f64::NEG_INFINITY, f64::max) + 230.0;
            let y = ids.iter().map(|i| pos(p, *i).1).sum::<f64>() / ids.len() as f64;
            (x, y)
        };
        let union_all = |p: &mut Self, ids: &[u32]| -> Result<u32, Error> {
            let mut acc = ids[0];
            for &next in &ids[1..] {
                let (x, y) = right(p, &[acc, next]);
                let u = p.add_op(canvas, NodeKind::union(), x, y)?;
                p.connect(acc, u, 0)?;
                p.connect(next, u, 1)?;
                acc = u;
            }
            Ok(acc)
        };
        if !subtract {
            return union_all(self, &roots);
        }
        let cutter = union_all(self, &roots[1..])?;
        let (x, y) = right(self, &[roots[0], cutter]);
        let s = self.add_op(canvas, NodeKind::subtract(), x, y)?;
        self.connect(roots[0], s, 0)?;
        self.connect(cutter, s, 1)?;
        Ok(s)
    }

    /// Every node under `ids` (themselves included), in drawing order.
    fn subtree(&self, ids: &[u32]) -> Vec<u32> {
        let mut set = BTreeSet::new();
        fn walk(p: &Project, id: u32, set: &mut BTreeSet<u32>) {
            if set.insert(id) {
                for e in p.edges.iter().filter(|e| e.to == id) {
                    walk(p, e.from, set);
                }
            }
        }
        ids.iter().for_each(|id| walk(self, *id, &mut set));
        self.nodes.iter().filter(|n| set.contains(&n.id)).map(|n| n.id).collect()
    }

    /// Copies nodes with everything feeding them onto `canvas`, offset by
    /// (dx, dy) on the canvas and `gy` in the node editor. Returns the copies
    /// of `ids`, in order.
    pub fn copy_nodes(&mut self, ids: &[u32], canvas: u32, dx: f64, dy: f64, gy: f64) -> Result<Vec<u32>, Error> {
        self.canvas(canvas)?;
        let all = self.subtree(ids);
        for id in &all {
            if let NodeKind::Instance { asset, .. } = self.node(*id)?.kind {
                if self.draws_asset(asset, canvas) {
                    return Err(Error::AssetLoop);
                }
            }
        }
        let mut map: BTreeMap<u32, u32> = BTreeMap::new();
        for id in &all {
            let mut n = self.node(*id)?.clone();
            match &mut n.kind {
                NodeKind::Shape { geom } => geom.translate(dx, dy),
                NodeKind::Instance { m, .. } => {
                    m[4] += dx;
                    m[5] += dy;
                }
                NodeKind::Cloner { cx, cy, .. } | NodeKind::Symmetry { cx, cy, .. } => {
                    *cx += dx;
                    *cy += dy;
                }
                _ => {}
            }
            let new = self.next();
            map.insert(*id, new);
            if n.canvas != canvas {
                n.name = self.auto_name(canvas, &n.name);
            }
            let hidden = self.hidden.contains(id);
            self.nodes.push(Node { id: new, canvas, y: n.y + gy, ..n });
            if hidden {
                self.hidden.insert(new);
            }
        }
        let edges: Vec<Edge> = self.edges.iter().filter(|e| map.contains_key(&e.from) && map.contains_key(&e.to)).cloned().collect();
        for e in edges {
            let id = self.next();
            self.edges.push(Edge { id, from: map[&e.from], to: map[&e.to], port: e.port });
        }
        Ok(ids.iter().filter_map(|i| map.get(i).copied()).collect())
    }

    // ----- moving and sizing on the canvas -----

    fn leaves_under(&self, ids: &[u32]) -> Vec<u32> {
        self.subtree(ids).into_iter().filter(|i| self.node(*i).is_ok_and(|n| n.kind.is_leaf())).collect()
    }

    /// Moves shapes (or everything under an operation) by (dx, dy) canvas px.
    pub fn move_shapes(&mut self, ids: &[u32], dx: f64, dy: f64) -> Result<(), Error> {
        // Radial cloners turn around a point that moves with their shapes.
        let half = self.settings.size / 2.0;
        for id in self.subtree(ids) {
            match &mut self.node_mut(id)?.kind {
                NodeKind::Cloner { cx, cy, .. } => {
                    *cx += dx;
                    *cy += dy;
                }
                // Moving a whole mirrored shape moves its mirror line along.
                NodeKind::Symmetry { around, cx, cy, .. } if around != "shape" => {
                    if around == "canvas" {
                        (*cx, *cy) = (half, half);
                        *around = "point".into();
                    }
                    *cx += dx;
                    *cy += dy;
                }
                _ => {}
            }
        }
        for id in self.leaves_under(ids) {
            match &mut self.node_mut(id)?.kind {
                NodeKind::Shape { geom } => {
                    geom.translate(dx, dy);
                    *geom = geom.clone().clean();
                }
                NodeKind::Instance { m, .. } => {
                    m[4] += dx;
                    m[5] += dy;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Fits one shape to a box (canvas px). Instances keep their aspect.
    pub fn set_box(&mut self, id: u32, x: f64, y: f64, w: f64, h: f64) -> Result<(), Error> {
        let b = if matches!(self.node(id)?.kind, NodeKind::Instance { .. }) { self.bbox_of(id) } else { Bbox::empty() };
        match &mut self.node_mut(id)?.kind {
            NodeKind::Shape { geom } => {
                let line = matches!(geom, Geom::Line { .. });
                let floor = |v: f64| if line { v } else { v.max(MIN_SIDE) };
                geom.fit(Bbox { x, y, w: floor(w), h: floor(h) });
                *geom = geom.clone().clean();
            }
            NodeKind::Instance { m, .. } => {
                // Maps its current box onto the new one; the shapes inside re-fit.
                if b.is_empty() {
                    return Ok(());
                }
                let k = |to: f64, from: f64| if from.abs() < 1e-9 { 1.0 } else { to.max(MIN_SIDE) / from };
                let (sx, sy) = (k(w, b.w), k(h, b.h));
                let fit = Affine { a: sx, b: 0.0, c: 0.0, d: sy, e: x - b.x * sx, f: y - b.y * sy };
                *m = arr(&fit.after(&aff(m)));
            }
            _ => return Err(Error::NotAShape(id)),
        }
        Ok(())
    }

    /// Applies a map to whatever the nodes draw, by passing it down to the
    /// shapes and settings underneath, so everything stays editable.
    pub fn transform(&mut self, ids: &[u32], m: Affine) -> Result<(), Error> {
        // A node inside another one being transformed moves with it already.
        let mut tops: Vec<u32> = vec![];
        for id in ids {
            let others: Vec<u32> = ids.iter().copied().filter(|o| o != id).collect();
            if !self.subtree(&others).contains(id) && !tops.contains(id) {
                tops.push(*id);
            }
        }
        let mut done = BTreeSet::new();
        for id in tops {
            self.push_map(id, m, &mut done)?;
        }
        Ok(())
    }

    fn push_map(&mut self, id: u32, m: Affine, done: &mut BTreeSet<u32>) -> Result<(), Error> {
        if !done.insert(id) {
            return Ok(());
        }
        let inputs: Vec<u32> = self.edges.iter().filter(|e| e.to == id).map(|e| e.from).collect();
        let size = self.settings.size;
        let kind = self.node(id)?.kind.clone();
        match kind {
            NodeKind::Shape { mut geom } => {
                geom.affine(&m);
                self.node_mut(id)?.kind = NodeKind::Shape { geom: geom.clean() };
            }
            NodeKind::Instance { asset, m: im } => {
                self.node_mut(id)?.kind = NodeKind::Instance { asset, m: arr(&m.after(&aff(&im))) };
            }
            NodeKind::Isometric { face, angle } => {
                // Find the map M for the input with iso(M x) = m(iso(x)), then
                // shift it so the face lands where it should after the input's
                // box has changed.
                let Some(&input) = inputs.first() else { return Ok(()) };
                let b0 = self.bbox_of(input);
                if b0.is_empty() {
                    return self.push_map(input, m, done);
                }
                let i0 = iso_map(&face, angle, b0);
                let inner = i0.inverse().map_or(m, |inv| inv.after(&m.after(&i0)));
                self.push_map(input, inner, done)?;
                let b1 = self.bbox_of(input);
                let i1 = iso_map(&face, angle, b1);
                let (p, q) = (i0.apply(pt(0.0, 0.0)), i1.apply(pt(0.0, 0.0)));
                if (p.x - q.x).abs() > 1e-9 || (p.y - q.y).abs() > 1e-9 {
                    let mut again = BTreeSet::new();
                    self.push_map(input, Affine::translate(p.x - q.x, p.y - q.y), &mut again)?;
                }
                return Ok(());
            }
            NodeKind::Cloner { .. } | NodeKind::Symmetry { .. } => {
                let r = |v: f64| (v * 1000.0).round() / 1000.0;
                let n = self.node_mut(id)?;
                match &mut n.kind {
                    NodeKind::Cloner { mode, dx, dy, cx, cy, .. } => {
                        let (vx, vy) = if mode == "grid" { (*dx * m.a.hypot(m.b), *dy * m.c.hypot(m.d)) } else { m.vec(*dx, *dy) };
                        let c = m.apply(pt(*cx, *cy));
                        (*dx, *dy, *cx, *cy) = (r(vx), r(vy), r(c.x), r(c.y));
                    }
                    NodeKind::Symmetry { around, cx, cy, .. } if around != "shape" => {
                        if around == "canvas" {
                            (*cx, *cy) = (size / 2.0, size / 2.0);
                        }
                        let c = m.apply(pt(*cx, *cy));
                        if around == "canvas" && (c.x - size / 2.0).abs() < 1e-9 && (c.y - size / 2.0).abs() < 1e-9 {
                            // Still on the canvas center.
                        } else {
                            *around = "point".into();
                            (*cx, *cy) = (r(c.x), r(c.y));
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        let kids: Vec<u32> = if self.node(id)?.kind.is_group() { self.inputs_of(id) } else { inputs };
        for k in kids {
            self.push_map(k, m, done)?;
        }
        Ok(())
    }

    /// The box of what a node draws.
    fn bbox_of(&self, id: u32) -> Bbox {
        let mut b = Bbox::empty();
        if let Some(t) = self.eval(id, 0) {
            self.resolve(&t, false).iter().for_each(|p| b.union(p.path.bbox()));
        }
        b
    }

    /// Puts a different shape (or an asset) in place of a drawn one, sized
    /// to its box. Its wiring stays as it was.
    pub fn swap_shape(&mut self, id: u32, shape: &str, asset: Option<u32>) -> Result<(), Error> {
        let n = self.node(id)?.clone();
        let old_box = match &n.kind {
            NodeKind::Shape { .. } | NodeKind::Instance { .. } => self.bbox_of(id),
            _ => return Err(Error::NotAShape(id)),
        };
        let b = if old_box.is_empty() { Bbox { x: 6.0, y: 6.0, w: 12.0, h: 12.0 } } else { old_box };
        let old_name = match &n.kind {
            NodeKind::Shape { geom } => geom.kind_name().to_string(),
            NodeKind::Instance { asset, .. } => self.asset(*asset).map(|a| a.name.clone()).unwrap_or_default(),
            _ => String::new(),
        };
        let (kind, base) = if let Some(aid) = asset {
            let a = self.asset(aid)?.clone();
            if self.draws_asset(aid, n.canvas) {
                return Err(Error::AssetLoop);
            }
            let ab = self.asset_box(aid);
            let m = if ab.is_empty() {
                IDENT
            } else {
                let s = (b.w / ab.w.max(1e-9)).min(b.h / ab.h.max(1e-9));
                let (c0, c1) = (ab.center(), b.center());
                arr(&Affine { a: s, b: 0.0, c: 0.0, d: s, e: c1.x - c0.x * s, f: c1.y - c0.y * s })
            };
            (NodeKind::Instance { asset: aid, m }, a.name.clone())
        } else {
            let (x, y, w, h) = (b.x, b.y, b.w.max(MIN_SIDE), b.h.max(MIN_SIDE));
            let geom = match shape {
                "ellipse" => Geom::Ellipse { x, y, w, h },
                "polygon" | "triangle" => Geom::Polygon { x, y, w, h, sides: 3 },
                "line" => Geom::Line { x1: b.x, y1: b.y + b.h, x2: b.x + b.w, y2: b.y },
                _ => Geom::Rect { x, y, w, h },
            }
            .clean();
            let base = geom.kind_name().to_string();
            (NodeKind::Shape { geom }, base)
        };
        // Names that only said what the old shape was follow the new one.
        let keep_name = !n.name.starts_with(&old_name) || old_name.is_empty();
        let name = if keep_name { n.name.clone() } else { Self::unique(&base, self.nodes.iter().filter(|o| o.canvas == n.canvas && o.id != id).map(|o| o.name.clone())) };
        let node = self.node_mut(id)?;
        node.kind = kind;
        node.name = name;
        Ok(())
    }

    pub fn set_hidden(&mut self, node: u32, hidden: bool) {
        if hidden {
            self.hidden.insert(node);
        } else {
            self.hidden.remove(&node);
        }
    }

    /// Moves nodes up or down the drawing order (+1 = toward the top).
    pub fn reorder(&mut self, id: u32, to_top: bool) -> Result<(), Error> {
        let i = self.nodes.iter().position(|n| n.id == id).ok_or(Error::NoNode(id))?;
        let n = self.nodes.remove(i);
        if to_top { self.nodes.push(n) } else { self.nodes.insert(0, n) }
        Ok(())
    }

    // ----- assets -----

    /// Does drawing `asset` draw the canvas `target` (it is it, or it holds
    /// an instance that does)? Placing `asset` on `target` would then loop.
    pub fn draws_asset(&self, asset: u32, target: u32) -> bool {
        fn walk(p: &Project, a: u32, target: u32, seen: &mut BTreeSet<u32>) -> bool {
            if a == target {
                return true;
            }
            if !seen.insert(a) {
                return false;
            }
            p.nodes.iter().any(|n| n.canvas == a && matches!(n.kind, NodeKind::Instance { asset, .. } if walk(p, asset, target, seen)))
        }
        walk(self, asset, target, &mut BTreeSet::new())
    }

    /// What an asset's canvas draws, mapped by `m`. Shapes inside re-fit
    /// the map, the way they do when transformed on a canvas.
    fn asset_pieces(&self, asset: u32, m: Affine) -> Vec<Piece> {
        if self.nest >= MAX_NEST || self.asset(asset).is_err() {
            return vec![];
        }
        let assets: BTreeSet<u32> = self.canvases.iter().filter(|c| c.asset).map(|c| c.id).collect();
        let nodes: Vec<Node> = self.nodes.iter().filter(|n| assets.contains(&n.canvas)).cloned().collect();
        let ids: BTreeSet<u32> = nodes.iter().map(|n| n.id).collect();
        let mut inner = Project {
            format: self.format,
            settings: self.settings.clone(),
            canvases: self.canvases.iter().filter(|c| c.asset).cloned().collect(),
            nodes,
            edges: self.edges.iter().filter(|e| ids.contains(&e.to)).cloned().collect(),
            hidden: self.hidden.clone(),
            next_id: self.next_id,
            nest: self.nest + 1,
        };
        let roots = inner.roots_on(asset);
        if aff(&IDENT) != m {
            let _ = inner.transform(&roots, m);
        }
        roots.iter().filter_map(|r| inner.eval(*r, 0)).flat_map(|t| inner.resolve(&t, true)).collect()
    }

    /// The box of what an asset draws, in its own canvas px.
    fn asset_box(&self, asset: u32) -> Bbox {
        let mut b = Bbox::empty();
        self.asset_pieces(asset, aff(&IDENT)).iter().for_each(|p| b.union(p.path.bbox()));
        b
    }

    /// Turns what a node draws (a shape, or a whole boolean) into an asset:
    /// the node and everything feeding it move to a new asset canvas, and an
    /// instance takes its place, wired the same way. Returns the asset.
    pub fn save_asset(&mut self, node: u32, name: Option<&str>) -> Result<u32, Error> {
        let n = self.node(node)?.clone();
        if self.bbox_of(node).is_empty() {
            return Err(Error::NotAShape(node));
        }
        let name = Self::unique(
            name.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&n.name),
            self.canvases.iter().filter(|c| c.asset).map(|c| c.name.clone()),
        );
        let id = self.next();
        self.canvases.push(Canvas { id, name: name.clone(), x: 0.0, y: 0.0, asset: true });
        for k in self.subtree(&[node]) {
            self.node_mut(k)?.canvas = id;
        }
        let inst = self.next();
        let inst_name = self.auto_name(n.canvas, &name);
        let at = self.nodes.iter().position(|x| x.id == node).unwrap_or(self.nodes.len());
        self.nodes.insert(at, Node { id: inst, canvas: n.canvas, name: inst_name, x: n.x, y: n.y, kind: NodeKind::Instance { asset: id, m: IDENT } });
        for e in self.edges.iter_mut().filter(|e| e.from == node) {
            e.from = inst;
        }
        if self.hidden.remove(&node) {
            self.hidden.insert(inst);
        }
        Ok(id)
    }

    /// Replaces an instance with a plain copy of what its asset draws, wired
    /// the same way (several layers come grouped). Returns the new node.
    pub fn detach(&mut self, id: u32) -> Result<u32, Error> {
        let n = self.node(id)?.clone();
        let NodeKind::Instance { asset, m } = n.kind else { return Err(Error::NotAShape(id)) };
        let roots = self.roots_on(asset);
        if roots.is_empty() {
            return Err(Error::NotAShape(id));
        }
        let copies = self.copy_nodes(&roots, n.canvas, 0.0, 0.0, 0.0)?;
        if m != IDENT {
            self.transform(&copies, aff(&m))?;
        }
        let mut made = self.subtree(&copies);
        let out = if copies.len() == 1 {
            copies[0]
        } else {
            let g = self.add_op(n.canvas, NodeKind::Group { open: false }, n.x, n.y)?;
            self.set_inputs(g, &copies);
            made.push(g);
            g
        };
        // In the node editor, the copy ends where the instance was.
        let (ox, oy) = { let o = self.node(out)?; (o.x, o.y) };
        if copies.len() == 1 {
            for k in &made {
                let x = self.node_mut(*k)?;
                x.x += n.x - ox;
                x.y += n.y - oy;
            }
        } else {
            for k in made.iter().filter(|k| **k != out) {
                let x = self.node_mut(*k)?;
                x.x -= 230.0;
            }
        }
        for e in self.edges.iter_mut().filter(|e| e.from == id) {
            e.from = out;
        }
        if self.hidden.contains(&id) {
            self.hidden.insert(out);
        }
        self.place_in_order(&made, id);
        self.delete_nodes(&[id]);
        Ok(out)
    }

    pub fn rename_asset(&mut self, id: u32, name: &str) -> Result<(), Error> {
        self.asset(id)?;
        self.rename_canvas(id, name)
    }

    /// Removes an asset and every placement of it.
    pub fn delete_asset(&mut self, id: u32) -> Result<(), Error> {
        self.asset(id)?;
        self.delete_canvas(id)
    }

    /// Places an asset on a canvas with its drawing's center at (cx, cy),
    /// at natural size.
    pub fn place_asset(&mut self, asset: u32, canvas: u32, cx: f64, cy: f64) -> Result<u32, Error> {
        self.canvas(canvas)?;
        let a = self.asset(asset)?.clone();
        if self.draws_asset(asset, canvas) {
            return Err(Error::AssetLoop);
        }
        let b = self.asset_box(asset);
        let c = if b.is_empty() { pt(self.settings.size / 2.0, self.settings.size / 2.0) } else { b.center() };
        // Whole pixels, so the asset stays on its own grid.
        let m = [1.0, 0.0, 0.0, 1.0, (cx - c.x).round(), (cy - c.y).round()];
        let name = self.auto_name(canvas, &a.name);
        Ok(self.push_node(canvas, NodeKind::Instance { asset, m }, name, None))
    }

    // ----- evaluation -----

    fn leaf_parts(&self, n: &Node) -> Vec<Part> {
        match &n.kind {
            NodeKind::Shape { geom } => geom.parts(self.settings.radius),
            NodeKind::Instance { asset, m } => self
                .asset_pieces(*asset, aff(m))
                .into_iter()
                .map(|p| match p.clean {
                    Some(Element::Rect { x, y, w, h, rx }) => Part::Rect { x, y, w, h, rx },
                    Some(Element::Circle { cx, cy, r }) => Part::Circle { c: pt(cx, cy), r },
                    _ => Part::Path(p.path),
                })
                .collect(),
            _ => vec![],
        }
    }

    fn eval(&self, id: u32, depth: u32) -> Option<Tree> {
        if depth > 64 {
            return None;
        }
        let n = self.node(id).ok()?;
        if n.kind.is_leaf() {
            return Some(Tree::Leaf { node: id, parts: self.leaf_parts(n) });
        }
        if n.kind.is_group() {
            let children = self.inputs_of(id).into_iter().map(|k| self.eval(k, depth + 1)).collect();
            return Some(Tree::Op { node: id, kind: n.kind.clone(), children });
        }
        let children = (0..n.kind.inputs())
            .map(|port| {
                let e = self.edges.iter().find(|e| e.to == id && e.port == port)?;
                self.eval(e.from, depth + 1)
            })
            .collect();
        Some(Tree::Op { node: id, kind: n.kind.clone(), children })
    }

    fn resolve(&self, t: &Tree, skip_hidden: bool) -> Vec<Piece> {
        if skip_hidden && self.hidden.contains(&t.node()) {
            return vec![];
        }
        match t {
            Tree::Leaf { node, parts } => {
                let mut pieces: Vec<Piece> = parts.iter().flat_map(|p| p.pieces(*node)).collect();
                // Polygons and straight closed paths know their sharp corners too.
                if let (1, Ok(NodeKind::Shape { geom })) = (pieces.len(), self.node(*node).map(|n| &n.kind)) {
                    if pieces[0].corners.is_none() && pieces[0].path.closed {
                        pieces[0].corners = geom.sharp_corners();
                    }
                }
                pieces
            }
            Tree::Op { kind: NodeKind::Group { .. }, children, .. } => {
                children.iter().flatten().flat_map(|c| self.resolve(c, skip_hidden)).collect()
            }
            Tree::Op { kind, children, .. } => {
                let mut parts = children.iter().map(|c| c.as_ref().map(|c| self.resolve(c, skip_hidden)).unwrap_or_default());
                let lower = parts.next().unwrap_or_default();
                let upper = parts.next().unwrap_or_default();
                match kind {
                    NodeKind::Boolean { op, outline: true, .. } if op == "union" => {
                        let all: Vec<Piece> = lower.into_iter().chain(upper).collect();
                        let (areas, lines): (Vec<Piece>, Vec<Piece>) = all.into_iter().partition(|p| p.path.closed);
                        let shape = areas.first().map(|p| p.shape).unwrap_or(0);
                        let rings: Vec<Vec<Pt>> = areas.iter().map(|p| p.corners.clone().unwrap_or_else(|| p.path.polygon())).collect();
                        let mut out: Vec<Piece> = geom::union_outline(&rings)
                            .into_iter()
                            .map(|ring| Piece { shape, path: Path::rounded_polygon(&ring, self.settings.radius), clean: None, corners: Some(ring) })
                            .collect();
                        // Open strokes have no area: they stay as drawn.
                        out.extend(lines);
                        out
                    }
                    NodeKind::Boolean { op, gap, linked, sides, stubs, stub, hollow, .. } if op == "subtract" => {
                        let cutters: Vec<Seg> = upper.iter().flat_map(|p| p.path.segs.iter().copied()).collect();
                        let stroke = self.settings.stroke;
                        // A side with no gap joins: nothing is cut there.
                        let side = |g: f64| if g <= 0.0 { 0.0 } else { stroke + g };
                        let sides = if *linked { [side(*gap); 4] } else { sides.map(side) };
                        let regions: Vec<Vec<Pt>> =
                            if *hollow { upper.iter().filter(|p| p.path.closed).map(|p| p.path.polygon()).collect() } else { vec![] };
                        let cut = Cut { sides, regions: &regions, stub: (*stubs && *stub > 0.0).then_some((*stub, stroke + STUB_GAP)) };
                        let mut out: Vec<Piece> = lower
                            .into_iter()
                            .flat_map(|p| match knockout_with(&p.path, &cutters, &cut) {
                                None => vec![p],
                                Some(parts) => parts.into_iter().map(|path| Piece { shape: p.shape, path, clean: None, corners: None }).collect(),
                            })
                            .collect();
                        out.extend(upper);
                        out
                    }
                    NodeKind::Symmetry { mode, around, cx, cy } => {
                        let (x0, y0) = match around.as_str() {
                            "shape" => {
                                let mut b = Bbox::empty();
                                lower.iter().for_each(|p| b.union(p.path.bbox()));
                                if b.is_empty() {
                                    return lower;
                                }
                                (b.x + b.w / 2.0, b.y + b.h / 2.0)
                            }
                            "point" => (*cx, *cy),
                            _ => (self.settings.size / 2.0, self.settings.size / 2.0),
                        };
                        let maps: Vec<Affine> = match mode.as_str() {
                            "top-bottom" => vec![Affine::mirror(None, Some(y0))],
                            "both" => vec![Affine::mirror(Some(x0), None), Affine::mirror(None, Some(y0)), Affine::mirror(Some(x0), Some(y0))],
                            _ => vec![Affine::mirror(Some(x0), None)],
                        };
                        let mirrored: Vec<Piece> = maps.iter().flat_map(|m| lower.iter().map(move |p| p.mapped(m))).collect();
                        lower.into_iter().chain(mirrored).collect()
                    }
                    NodeKind::Isometric { face, angle } => {
                        let mut b = Bbox::empty();
                        lower.iter().for_each(|p| b.union(p.path.bbox()));
                        if b.is_empty() {
                            return lower;
                        }
                        let m = iso_map(face, *angle, b);
                        lower.iter().map(|p| p.mapped(&m)).collect()
                    }
                    NodeKind::Cloner { occlude, gap, reverse, .. } => {
                        // Back to front.
                        let mut copies: Vec<Vec<Piece>> = kind.clone_maps().iter().map(|m| lower.iter().map(|p| p.mapped(m)).collect()).collect();
                        if *reverse {
                            copies.reverse();
                        }
                        if !occlude {
                            return copies.into_iter().flatten().collect();
                        }
                        // Each copy is hidden by every copy in front of it.
                        let clearance = self.settings.stroke + gap;
                        let mut out = vec![];
                        for (i, copy) in copies.iter().enumerate() {
                            let front = &copies[i + 1..];
                            let cutters: Vec<Seg> = front.iter().flatten().flat_map(|p| p.path.segs.iter().copied()).collect();
                            let regions: Vec<Vec<Pt>> = front.iter().flatten().filter(|p| p.path.closed).map(|p| p.path.polygon()).collect();
                            for p in copy {
                                match knockout(&p.path, &cutters, clearance, &regions) {
                                    None => out.push(p.clone()),
                                    Some(parts) => out.extend(parts.into_iter().map(|path| Piece { shape: p.shape, path, clean: None, corners: None })),
                                }
                            }
                        }
                        out
                    }
                    _ => lower.into_iter().chain(upper).collect(),
                }
            }
        }
    }

    fn layer_view(&self, t: &Tree, role: Option<&'static str>) -> LayerView {
        let n = self.node(t.node()).unwrap();
        let hidden = self.hidden.contains(&n.id);
        let kind = match &n.kind {
            NodeKind::Shape { geom } => match geom {
                Geom::Rect { .. } => "rect",
                Geom::Ellipse { .. } => "ellipse",
                Geom::Line { .. } => "line",
                Geom::Polygon { .. } => "polygon",
                Geom::Path { .. } => "path",
            },
            NodeKind::Instance { .. } => "instance",
            NodeKind::Boolean { op, .. } if op == "union" => "union",
            NodeKind::Boolean { .. } => "subtract",
            NodeKind::Cloner { .. } => "cloner",
            NodeKind::Isometric { .. } => "isometric",
            NodeKind::Group { .. } => "group",
            NodeKind::Symmetry { .. } => "symmetry",
        };
        let children = match t {
            Tree::Leaf { .. } => vec![],
            Tree::Op { kind: k, children, .. } => {
                let roles: [Option<&'static str>; 2] =
                    if k.is_subtract() { [Some("base"), Some("cutter")] } else { [None, None] };
                // Top-most first: the second input draws over the first.
                let mut v: Vec<LayerView> =
                    children.iter().enumerate().filter_map(|(i, c)| c.as_ref().map(|c| self.layer_view(c, roles[i.min(1)]))).collect();
                v.reverse();
                v
            }
        };
        LayerView { node: n.id, name: n.name.clone(), kind: kind.into(), role, hidden, children }
    }

    fn svg_of(&self, elements: &[Element]) -> String {
        let s = &self.settings;
        let body: String = elements.iter().map(Element::to_svg).collect();
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{0}" height="{0}" viewBox="0 0 {0} {0}" fill="none" stroke="{1}" stroke-width="{2}" stroke-linecap="{3}" stroke-linejoin="{4}">{5}</svg>"#,
            fmt(s.size), s.color, fmt(s.stroke), s.linecap, s.linejoin, body
        )
    }

    fn roots_on(&self, canvas: u32) -> Vec<u32> {
        self.nodes.iter().filter(|n| n.canvas == canvas && self.is_root(n.id)).map(|n| n.id).collect()
    }

    pub fn canvas_view(&self, c: &Canvas) -> CanvasView {
        let mut render: Vec<RenderItem> = vec![];
        let mut boxes: Vec<LeafBox> = vec![];
        let mut layers = vec![];
        for root in self.roots_on(c.id) {
            let Some(t) = self.eval(root, 0) else { continue };
            for piece in self.resolve(&t, true) {
                match render.last_mut() {
                    Some(item) if item.shape == piece.shape => item.elements.push(piece.element()),
                    _ => render.push(RenderItem { shape: piece.shape, elements: vec![piece.element()] }),
                }
            }
            let mut leaves = vec![];
            t.leaves(&mut leaves);
            for id in leaves {
                if boxes.iter().any(|b| b.node == id) {
                    continue;
                }
                let n = self.node(id).unwrap();
                let mut bbox = Bbox::empty();
                for p in self.leaf_parts(n) {
                    bbox.union(p.bbox());
                }
                if let NodeKind::Shape { geom } = &n.kind {
                    bbox = geom.bbox();
                }
                if !bbox.is_empty() {
                    boxes.push(LeafBox { node: id, bbox });
                }
            }
            // Operations get the box of what they draw.
            fn ops<'a>(t: &'a Tree, out: &mut Vec<&'a Tree>) {
                if let Tree::Op { children, .. } = t {
                    out.push(t);
                    children.iter().flatten().for_each(|c| ops(c, out));
                }
            }
            let mut op_trees = vec![];
            ops(&t, &mut op_trees);
            for op in op_trees {
                let mut bbox = Bbox::empty();
                self.resolve(op, true).iter().for_each(|p| bbox.union(p.path.bbox()));
                if !bbox.is_empty() {
                    boxes.push(LeafBox { node: op.node(), bbox });
                }
            }
            layers.push(self.layer_view(&t, None));
        }
        layers.reverse();
        let elements: Vec<Element> = render.iter().flat_map(|i| i.elements.clone()).collect();
        CanvasView { id: c.id, name: c.name.clone(), x: c.x, y: c.y, asset: c.asset, layers, svg: self.svg_of(&elements), render, boxes }
    }

    pub fn export_svg(&self, canvas: u32) -> Result<String, Error> {
        Ok(self.canvas_view(self.canvas(canvas)?).svg)
    }

    /// Inner SVG markup (no <svg> wrapper) of a set of pieces, fitted into a
    /// `box_` square viewBox starting at 0 0.
    fn thumb(&self, pieces: &[Piece]) -> String {
        let mut b = Bbox::empty();
        pieces.iter().for_each(|p| b.union(p.path.bbox()));
        if b.is_empty() {
            return String::new();
        }
        let pad = self.settings.stroke;
        let side = b.w.max(b.h) + pad * 2.0;
        let (ox, oy) = (b.x - pad - (side - b.w - pad * 2.0) / 2.0, b.y - pad - (side - b.h - pad * 2.0) / 2.0);
        let body: String = pieces.iter().map(|p| format!(r#"<path d="{}"/>"#, p.element().to_path())).collect();
        format!(r#"<svg viewBox="{} {} {} {}" fill="none" stroke="currentColor" stroke-width="{}" stroke-linecap="{}" stroke-linejoin="{}">{}</svg>"#,
            fmt(ox), fmt(oy), fmt(side), fmt(side), fmt(self.settings.stroke), self.settings.linecap, self.settings.linejoin, body)
    }

    pub fn view(&self) -> ProjectView {
        let mut thumbs = BTreeMap::new();
        for n in &self.nodes {
            if let Some(t) = self.eval(n.id, 0) {
                thumbs.insert(n.id, self.thumb(&self.resolve(&t, false)));
            }
        }
        let assets = self
            .canvases
            .iter()
            .filter(|c| c.asset)
            .map(|a| {
                let pieces = self.asset_pieces(a.id, aff(&IDENT));
                let mut b = Bbox::empty();
                pieces.iter().for_each(|p| b.union(p.path.bbox()));
                let uses: Vec<&Node> = self.nodes.iter().filter(|n| matches!(n.kind, NodeKind::Instance { asset, .. } if asset == a.id)).collect();
                let mut used_in: Vec<u32> = self.canvases.iter().filter(|c| uses.iter().any(|n| n.canvas == c.id)).map(|c| c.id).collect();
                used_in.sort_by_key(|c| self.canvas(*c).map(|c| c.asset).unwrap_or(true));
                let icons = self.canvases.iter().filter(|c| !c.asset && self.nodes.iter().any(|n| n.canvas == c.id && matches!(n.kind, NodeKind::Instance { asset, .. } if self.draws_asset(asset, a.id)))).map(|c| c.id).collect();
                AssetView {
                    id: a.id,
                    name: a.name.clone(),
                    w: if b.is_empty() { 0.0 } else { (b.w * 1000.0).round() / 1000.0 },
                    h: if b.is_empty() { 0.0 } else { (b.h * 1000.0).round() / 1000.0 },
                    svg: self.thumb(&pieces),
                    uses: uses.len(),
                    used_in,
                    icons,
                }
            })
            .collect();
        ProjectView {
            settings: self.settings.clone(),
            nodes: self.nodes.clone(),
            edges: self.edges.clone(),
            canvases: self.canvases.iter().map(|c| self.canvas_view(c)).collect(),
            assets,
            thumbs,
        }
    }
}

#[cfg(test)]
mod tests;

/// Lays a box's drawing onto one face of an isometric cube. Every cube edge
/// projects to the same length: the receding edges run at ±angle, the upright
/// ones straight down. Side faces are placed so that, from the same square as
/// the top face, the three faces close into a cube.
fn iso_map(face: &str, angle: f64, b: Bbox) -> Affine {
    let th = angle.to_radians();
    let (a, t) = (0.5, th.tan());
    let s = a / th.cos();
    let (w, h) = (b.w, b.h);
    let mut m = match face {
        "left" => Affine::linear_about(b.center(), a, t * a, 0.0, s),
        "right" => Affine::linear_about(b.center(), a, -t * a, 0.0, s),
        _ => Affine::linear_about(b.center(), a, t * a, -a, t * a),
    };
    match face {
        "left" => {
            m.e += -a * w / 2.0;
            m.f += t * a * w / 2.0 + s * h / 2.0;
        }
        "right" => {
            m.e += a * w / 2.0;
            m.f += t * a * w / 2.0 + s * h / 2.0;
        }
        _ => {}
    }
    m
}
