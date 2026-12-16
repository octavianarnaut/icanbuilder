//! Icon Builder core. All geometry lives here, in 24-unit icon space.
//! The UI only scales it for display; it never owns geometry.
//!
//! Each artboard holds a layer tree. Leaves are parametric shapes; a Boolean
//! layer combines exactly two children non-destructively. Loose layers never
//! affect each other: gaps only happen inside a Boolean.

pub mod geom;
pub mod library;

use geom::{fmt, knockout, Path, Pt, Seg};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Side length of the icon space, in icon units.
pub const ICON_SIZE: f64 = 24.0;
/// Snap step for moving shapes, in icon units.
pub const GRID_STEP: f64 = 1.0;
/// Default empty space a Subtract leaves between strokes (Lucide's 2px spacing).
pub const DEFAULT_GAP: f64 = 2.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Style {
    pub stroke_width: f64,
    pub linecap: String,
    pub linejoin: String,
}

impl Default for Style {
    fn default() -> Self {
        Self { stroke_width: 2.0, linecap: "round".into(), linejoin: "round".into() }
    }
}

// ---------- geometry of one shape ----------

/// Resolved centerline geometry of one shape, in absolute icon units.
#[derive(Debug, Clone, PartialEq)]
pub enum Outline {
    Rect { x: f64, y: f64, w: f64, h: f64, rx: f64 },
    Circle { c: Pt, r: f64 },
    Lines(Vec<Path>),
}

impl Outline {
    fn offset(self, dx: f64, dy: f64) -> Outline {
        let mv = |p: Pt| geom::pt(p.x + dx, p.y + dy);
        match self {
            Outline::Rect { x, y, w, h, rx } => Outline::Rect { x: x + dx, y: y + dy, w, h, rx },
            Outline::Circle { c, r } => Outline::Circle { c: mv(c), r },
            Outline::Lines(ps) => Outline::Lines(
                ps.into_iter()
                    .map(|p| Path { segs: p.segs.iter().map(|s| s.transform(mv, 1.0, 0)).collect(), closed: p.closed })
                    .collect(),
            ),
        }
    }

    /// Pieces of this outline; rect and circle keep their clean SVG element.
    fn pieces(&self, shape: u32) -> Vec<Piece> {
        match *self {
            Outline::Rect { x, y, w, h, rx } => vec![Piece {
                shape,
                path: Path::rounded_rect(x, y, w, h, rx),
                clean: Some(Element::Rect { x, y, w, h, rx }),
            }],
            Outline::Circle { c, r } => vec![Piece {
                shape,
                path: Path::circle(c, r),
                clean: Some(Element::Circle { cx: c.x, cy: c.y, r }),
            }],
            Outline::Lines(ref ps) => ps.iter().map(|p| Piece { shape, path: p.clone(), clean: None }).collect(),
        }
    }
}

/// A run of stroke that came from one shape leaf.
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

/// One drawable SVG element, in icon units.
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
            Element::Rect { x, y, w, h, rx } => format!(
                r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}"/>"#,
                fmt(*x), fmt(*y), fmt(*w), fmt(*h), fmt(*rx)
            ),
            Element::Circle { cx, cy, r } => {
                format!(r#"<circle cx="{}" cy="{}" r="{}"/>"#, fmt(*cx), fmt(*cy), fmt(*r))
            }
            Element::Path { d } => format!(r#"<path d="{}"/>"#, d),
        }
    }
}

// ---------- layers ----------

/// A placed primitive: offset (x, y) in icon units, direction octant, size step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    pub primitive: String,
    pub x: f64,
    pub y: f64,
    pub direction: u8,
    pub size: i32,
}

impl Shape {
    pub fn outline(&self) -> Outline {
        let p = library::get(&self.primitive).expect("known primitive");
        p.outline(self.direction, self.size).offset(self.x, self.y)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BoolOp {
    /// The upper child cuts gaps in the lower child; both stay visible.
    Subtract,
}

/// Exactly two children, stored bottom to top: `children[1]` acts on `children[0]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Boolean {
    pub op: BoolOp,
    pub gap: f64,
    pub children: Vec<Layer>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum LayerKind {
    Shape(Shape),
    Boolean(Boolean),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub id: u32,
    pub name: String,
    pub visible: bool,
    #[serde(flatten)]
    pub kind: LayerKind,
}

impl Layer {
    fn children(&self) -> &[Layer] {
        match &self.kind {
            LayerKind::Boolean(b) => &b.children,
            LayerKind::Shape(_) => &[],
        }
    }

    fn children_mut(&mut self) -> Option<&mut Vec<Layer>> {
        match &mut self.kind {
            LayerKind::Boolean(b) => Some(&mut b.children),
            LayerKind::Shape(_) => None,
        }
    }

    /// Ids of every shape leaf under this layer (itself included).
    fn leaves(&self, out: &mut BTreeSet<u32>) {
        match &self.kind {
            LayerKind::Shape(_) => {
                out.insert(self.id);
            }
            LayerKind::Boolean(b) => b.children.iter().for_each(|c| c.leaves(out)),
        }
    }

    fn contains(&self, id: u32) -> bool {
        self.id == id || self.children().iter().any(|c| c.contains(id))
    }

    /// Stroke pieces this layer contributes, bottom to top. Hidden layers contribute nothing.
    fn resolve(&self, style: &Style) -> Vec<Piece> {
        if !self.visible {
            return vec![];
        }
        match &self.kind {
            LayerKind::Shape(s) => s.outline().pieces(self.id),
            LayerKind::Boolean(b) => {
                let lower = b.children.first().map(|c| c.resolve(style)).unwrap_or_default();
                let upper = b.children.get(1).map(|c| c.resolve(style)).unwrap_or_default();
                match b.op {
                    BoolOp::Subtract => {
                        let cutters: Vec<Seg> = upper.iter().flat_map(|p| p.path.segs.iter().copied()).collect();
                        let clearance = style.stroke_width + b.gap;
                        let mut out: Vec<Piece> = lower
                            .into_iter()
                            .flat_map(|p| match knockout(&p.path, &cutters, clearance) {
                                None => vec![p],
                                Some(parts) => parts
                                    .into_iter()
                                    .map(|path| Piece { shape: p.shape, path, clean: None })
                                    .collect(),
                            })
                            .collect();
                        out.extend(upper);
                        out
                    }
                }
            }
        }
    }
}

fn find<'a>(layers: &'a [Layer], id: u32) -> Option<&'a Layer> {
    layers.iter().find_map(|l| if l.id == id { Some(l) } else { find(l.children(), id) })
}

fn find_mut<'a>(layers: &'a mut [Layer], id: u32) -> Option<&'a mut Layer> {
    for l in layers.iter_mut() {
        if l.id == id {
            return Some(l);
        }
        if l.contains(id) {
            return find_mut(l.children_mut()?, id);
        }
    }
    None
}

/// Removes a layer anywhere in the tree. A Boolean left with one child is
/// replaced by that child, so the tree never holds a half-empty Boolean.
fn remove(layers: &mut Vec<Layer>, id: u32) -> Option<Layer> {
    if let Some(i) = layers.iter().position(|l| l.id == id) {
        return Some(layers.remove(i));
    }
    for i in 0..layers.len() {
        if !layers[i].contains(id) {
            continue;
        }
        let kids = layers[i].children_mut()?;
        let taken = remove(kids, id);
        if kids.len() == 1 {
            let only = kids.pop().unwrap();
            layers[i] = only;
        }
        return taken;
    }
    None
}

// ---------- artboards ----------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Artboard {
    pub id: u32,
    pub name: String,
    /// Bottom to top.
    pub layers: Vec<Layer>,
}

/// Drawable output for one shape leaf.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RenderItem {
    pub shape: u32,
    pub elements: Vec<Element>,
}

impl Artboard {
    /// Draw order, bottom to top, grouped by the shape each run came from.
    pub fn render(&self, style: &Style) -> Vec<RenderItem> {
        let mut out: Vec<RenderItem> = vec![];
        for piece in self.layers.iter().flat_map(|l| l.resolve(style)) {
            match out.last_mut() {
                Some(item) if item.shape == piece.shape => item.elements.push(piece.element()),
                _ => out.push(RenderItem { shape: piece.shape, elements: vec![piece.element()] }),
            }
        }
        out
    }

    pub fn to_svg(&self, style: &Style) -> String {
        let body: String = self.render(style).iter().flat_map(|i| &i.elements).map(Element::to_svg).collect();
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="{}" stroke-linecap="{}" stroke-linejoin="{}">{}</svg>"#,
            fmt(style.stroke_width), style.linecap, style.linejoin, body
        )
    }

    pub fn layer(&self, id: u32) -> Option<&Layer> {
        find(&self.layers, id)
    }
}

// ---------- workspace ----------

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    NoArtboard(u32),
    NoLayer(u32),
    NoPrimitive(String),
    NotAShape(u32),
    NotABoolean(u32),
    /// Booleans wrap exactly two distinct top-level layers.
    NeedTwoTopLevel,
    /// Only a top-level Boolean can be released (a nested one would leave its parent with three children).
    NotTopLevel(u32),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::NoArtboard(id) => write!(f, "no artboard {id}"),
            Error::NoLayer(id) => write!(f, "no layer {id}"),
            Error::NoPrimitive(id) => write!(f, "no primitive {id}"),
            Error::NotAShape(id) => write!(f, "layer {id} is not a shape"),
            Error::NotABoolean(id) => write!(f, "layer {id} is not a boolean"),
            Error::NeedTwoTopLevel => write!(f, "select two top-level layers"),
            Error::NotTopLevel(id) => write!(f, "layer {id} is inside another boolean"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub style: Style,
    pub artboards: Vec<Artboard>,
    next_id: u32,
}

/// What the UI needs: the layer tree for the panel and the drawable output.
#[derive(Debug, Serialize)]
pub struct WorkspaceView {
    pub style: Style,
    pub artboards: Vec<ArtboardView>,
}

#[derive(Debug, Serialize)]
pub struct ArtboardView {
    pub id: u32,
    pub name: String,
    pub layers: Vec<Layer>,
    pub render: Vec<RenderItem>,
}

impl Default for Workspace {
    fn default() -> Self {
        let mut w = Self { style: Style::default(), artboards: vec![], next_id: 0 };
        w.add_artboard();
        w
    }
}

impl Workspace {
    pub fn new() -> Self {
        Self::default()
    }

    fn next(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    pub fn view(&self) -> WorkspaceView {
        WorkspaceView {
            style: self.style.clone(),
            artboards: self
                .artboards
                .iter()
                .map(|a| ArtboardView {
                    id: a.id,
                    name: a.name.clone(),
                    layers: a.layers.clone(),
                    render: a.render(&self.style),
                })
                .collect(),
        }
    }

    pub fn add_artboard(&mut self) -> u32 {
        let id = self.next();
        let name = format!("Icon {}", self.artboards.len() + 1);
        self.artboards.push(Artboard { id, name, layers: vec![] });
        id
    }

    pub fn rename_artboard(&mut self, id: u32, name: &str) -> Result<(), Error> {
        let name = name.trim();
        let a = self.artboard_mut(id)?;
        if !name.is_empty() {
            a.name = name.to_string();
        }
        Ok(())
    }

    pub fn artboard(&self, id: u32) -> Result<&Artboard, Error> {
        self.artboards.iter().find(|a| a.id == id).ok_or(Error::NoArtboard(id))
    }

    fn artboard_mut(&mut self, id: u32) -> Result<&mut Artboard, Error> {
        self.artboards.iter_mut().find(|a| a.id == id).ok_or(Error::NoArtboard(id))
    }

    fn layer_mut(&mut self, artboard: u32, id: u32) -> Result<&mut Layer, Error> {
        find_mut(&mut self.artboard_mut(artboard)?.layers, id).ok_or(Error::NoLayer(id))
    }

    fn shape_mut(&mut self, artboard: u32, id: u32) -> Result<&mut Shape, Error> {
        match &mut self.layer_mut(artboard, id)?.kind {
            LayerKind::Shape(s) => Ok(s),
            _ => Err(Error::NotAShape(id)),
        }
    }

    fn boolean_mut(&mut self, artboard: u32, id: u32) -> Result<&mut Boolean, Error> {
        match &mut self.layer_mut(artboard, id)?.kind {
            LayerKind::Boolean(b) => Ok(b),
            _ => Err(Error::NotABoolean(id)),
        }
    }

    /// Adds a library primitive on top, with its default direction and size. Returns the layer id.
    pub fn add_shape(&mut self, artboard: u32, primitive: &str) -> Result<u32, Error> {
        let p = library::get(primitive).ok_or_else(|| Error::NoPrimitive(primitive.into()))?;
        self.artboard(artboard)?;
        let id = self.next();
        let a = self.artboard_mut(artboard)?;
        let n = 1 + count(&a.layers, &|l| matches!(&l.kind, LayerKind::Shape(s) if s.primitive == p.id));
        let name = if n == 1 { p.name.to_string() } else { format!("{} {}", p.name, n) };
        let shape = Shape { primitive: p.id.into(), x: 0.0, y: 0.0, direction: p.default_direction, size: 0 };
        a.layers.push(Layer { id, name, visible: true, kind: LayerKind::Shape(shape) });
        Ok(id)
    }

    /// Moves layers by a delta, snapped to the grid. Every shape under the
    /// given layers moves once, even if a layer and its parent are both given.
    pub fn move_layers(&mut self, artboard: u32, ids: &[u32], dx: f64, dy: f64) -> Result<(), Error> {
        let (dx, dy) = (snap(dx), snap(dy));
        let mut leaves = BTreeSet::new();
        for &id in ids {
            self.artboard(artboard)?.layer(id).ok_or(Error::NoLayer(id))?.leaves(&mut leaves);
        }
        for id in leaves {
            let s = self.shape_mut(artboard, id)?;
            s.x = snap(s.x + dx);
            s.y = snap(s.y + dy);
        }
        Ok(())
    }

    /// Sets the direction octant; unsupported directions fall back to the default.
    pub fn set_direction(&mut self, artboard: u32, id: u32, direction: u8) -> Result<(), Error> {
        let s = self.shape_mut(artboard, id)?;
        s.direction = library::get(&s.primitive).unwrap().clamp_direction(direction);
        Ok(())
    }

    /// Sets the size step (2-unit steps, at most 4 below the default).
    pub fn set_size(&mut self, artboard: u32, id: u32, size: i32) -> Result<(), Error> {
        let s = self.shape_mut(artboard, id)?;
        s.size = library::get(&s.primitive).unwrap().clamp_size(size);
        Ok(())
    }

    pub fn set_visible(&mut self, artboard: u32, id: u32, visible: bool) -> Result<(), Error> {
        self.layer_mut(artboard, id)?.visible = visible;
        Ok(())
    }

    pub fn rename(&mut self, artboard: u32, id: u32, name: &str) -> Result<(), Error> {
        let name = name.trim();
        if !name.is_empty() {
            self.layer_mut(artboard, id)?.name = name.to_string();
        }
        Ok(())
    }

    /// Wraps two top-level layers into a Subtract Boolean, keeping their
    /// stacking: the upper one cuts the lower one. Returns the Boolean's id.
    pub fn make_boolean(&mut self, artboard: u32, a: u32, b: u32) -> Result<u32, Error> {
        let id = self.next();
        let ab = self.artboard_mut(artboard)?;
        let ia = ab.layers.iter().position(|l| l.id == a);
        let ib = ab.layers.iter().position(|l| l.id == b);
        let (Some(ia), Some(ib)) = (ia, ib) else { return Err(Error::NeedTwoTopLevel) };
        if ia == ib {
            return Err(Error::NeedTwoTopLevel);
        }
        let (lo, hi) = (ia.min(ib), ia.max(ib));
        let upper = ab.layers.remove(hi);
        let lower = ab.layers.remove(lo);
        let boolean = Layer {
            id,
            name: "Subtract".into(),
            visible: true,
            kind: LayerKind::Boolean(Boolean { op: BoolOp::Subtract, gap: DEFAULT_GAP, children: vec![lower, upper] }),
        };
        ab.layers.insert(lo, boolean);
        Ok(id)
    }

    /// Replaces a Boolean with its two children, unchanged.
    pub fn release_boolean(&mut self, artboard: u32, id: u32) -> Result<(), Error> {
        self.boolean_mut(artboard, id)?;
        let layers = &mut self.artboard_mut(artboard)?.layers;
        let i = layers.iter().position(|l| l.id == id).ok_or(Error::NotTopLevel(id))?;
        let kids = std::mem::take(layers[i].children_mut().unwrap());
        layers.splice(i..=i, kids);
        Ok(())
    }

    /// Swaps which child cuts which.
    pub fn swap_boolean(&mut self, artboard: u32, id: u32) -> Result<(), Error> {
        self.boolean_mut(artboard, id)?.children.reverse();
        Ok(())
    }

    pub fn set_boolean(&mut self, artboard: u32, id: u32, op: BoolOp, gap: f64) -> Result<(), Error> {
        let b = self.boolean_mut(artboard, id)?;
        b.op = op;
        b.gap = (gap * 2.0).round().clamp(0.0, 8.0) / 2.0;
        Ok(())
    }

    pub fn delete_layer(&mut self, artboard: u32, id: u32) -> Result<(), Error> {
        remove(&mut self.artboard_mut(artboard)?.layers, id).map(|_| ()).ok_or(Error::NoLayer(id))
    }

    pub fn export_svg(&self, artboard: u32) -> Result<String, Error> {
        Ok(self.artboard(artboard)?.to_svg(&self.style))
    }
}

fn count(layers: &[Layer], pred: &dyn Fn(&Layer) -> bool) -> usize {
    layers.iter().map(|l| pred(l) as usize + count(l.children(), pred)).sum()
}

/// Rounds a value in icon units to the nearest grid step.
pub fn snap(v: f64) -> f64 {
    (v / GRID_STEP).round() * GRID_STEP
}

#[cfg(test)]
mod tests;
