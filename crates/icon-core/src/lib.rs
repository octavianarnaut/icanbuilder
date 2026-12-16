//! Icon Builder core. All geometry lives here, in 24-unit icon space.
//! The UI only scales it for display; it never owns geometry.

pub mod geom;
pub mod library;

use geom::{fmt, knockout, Path, Pt, Seg};
use serde::{Deserialize, Serialize};

/// Side length of the icon space, in icon units.
pub const ICON_SIZE: f64 = 24.0;
/// Snap step for moving shapes, in icon units.
pub const GRID_STEP: f64 = 1.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Style {
    pub stroke_width: f64,
    pub linecap: String,
    pub linejoin: String,
    /// Empty space left where a shape on top crosses one below, in icon units.
    pub gap: f64,
}

impl Default for Style {
    fn default() -> Self {
        Self { stroke_width: 2.0, linecap: "round".into(), linejoin: "round".into(), gap: 2.0 }
    }
}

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

    pub fn paths(&self) -> Vec<Path> {
        match self {
            Outline::Rect { x, y, w, h, rx } => vec![Path::rounded_rect(*x, *y, *w, *h, *rx)],
            Outline::Circle { c, r } => vec![Path::circle(*c, *r)],
            Outline::Lines(ps) => ps.clone(),
        }
    }

    pub fn segs(&self) -> Vec<Seg> {
        self.paths().into_iter().flat_map(|p| p.segs).collect()
    }

    /// Clean SVG elements: plain rect/circle when untouched, paths otherwise.
    fn elements(&self, cutters: &[Seg], clearance: f64) -> Vec<Element> {
        let mut out = vec![];
        let uncut: Vec<Path> = match self {
            Outline::Lines(ps) => {
                for p in ps {
                    match knockout(p, cutters, clearance) {
                        None => out.push(Element::Path { d: p.to_d() }),
                        Some(pieces) => out.extend(pieces.iter().map(|q| Element::Path { d: q.to_d() })),
                    }
                }
                return out;
            }
            _ => self.paths(),
        };
        match knockout(&uncut[0], cutters, clearance) {
            None => out.push(match *self {
                Outline::Rect { x, y, w, h, rx } => Element::Rect { x, y, w, h, rx },
                Outline::Circle { c, r } => Element::Circle { cx: c.x, cy: c.y, r },
                Outline::Lines(_) => unreachable!(),
            }),
            Some(pieces) => out.extend(pieces.iter().map(|q| Element::Path { d: q.to_d() })),
        }
        out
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

/// A placed primitive: offset (x, y) in icon units, direction octant, size step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    pub id: u32,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Artboard {
    pub id: u32,
    pub name: String,
    pub shapes: Vec<Shape>,
}

impl Artboard {
    /// Elements per shape. Each shape is knocked out by every shape above it.
    pub fn render(&self, style: &Style) -> Vec<Vec<Element>> {
        let outlines: Vec<Outline> = self.shapes.iter().map(Shape::outline).collect();
        let clearance = style.stroke_width + style.gap;
        (0..outlines.len())
            .map(|i| {
                let cutters: Vec<Seg> = outlines[i + 1..].iter().flat_map(Outline::segs).collect();
                outlines[i].elements(&cutters, clearance)
            })
            .collect()
    }

    pub fn to_svg(&self, style: &Style) -> String {
        let body: String = self.render(style).iter().flatten().map(Element::to_svg).collect();
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="{}" stroke-linecap="{}" stroke-linejoin="{}">{}</svg>"#,
            fmt(style.stroke_width), style.linecap, style.linejoin, body
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    NoArtboard(u32),
    NoShape(u32),
    NoPrimitive(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::NoArtboard(id) => write!(f, "no artboard {id}"),
            Error::NoShape(id) => write!(f, "no shape {id}"),
            Error::NoPrimitive(id) => write!(f, "no primitive {id}"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub style: Style,
    pub artboards: Vec<Artboard>,
    next_id: u32,
}

/// What the UI draws: shapes with their resolved, knocked-out elements.
#[derive(Debug, Serialize)]
pub struct WorkspaceView {
    pub style: Style,
    pub artboards: Vec<ArtboardView>,
}

#[derive(Debug, Serialize)]
pub struct ArtboardView {
    pub id: u32,
    pub name: String,
    pub shapes: Vec<ShapeView>,
}

#[derive(Debug, Serialize)]
pub struct ShapeView {
    #[serde(flatten)]
    pub shape: Shape,
    pub elements: Vec<Element>,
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
                    shapes: a
                        .shapes
                        .iter()
                        .zip(a.render(&self.style))
                        .map(|(s, elements)| ShapeView { shape: s.clone(), elements })
                        .collect(),
                })
                .collect(),
        }
    }

    pub fn add_artboard(&mut self) -> u32 {
        let id = self.next();
        let name = format!("Icon {}", self.artboards.len() + 1);
        self.artboards.push(Artboard { id, name, shapes: vec![] });
        id
    }

    pub fn artboard(&self, id: u32) -> Result<&Artboard, Error> {
        self.artboards.iter().find(|a| a.id == id).ok_or(Error::NoArtboard(id))
    }

    fn artboard_mut(&mut self, id: u32) -> Result<&mut Artboard, Error> {
        self.artboards.iter_mut().find(|a| a.id == id).ok_or(Error::NoArtboard(id))
    }

    fn shape_mut(&mut self, artboard: u32, shape: u32) -> Result<&mut Shape, Error> {
        self.artboard_mut(artboard)?.shapes.iter_mut().find(|s| s.id == shape).ok_or(Error::NoShape(shape))
    }

    /// Adds a library primitive with its default direction and size. Returns the shape id.
    pub fn add_shape(&mut self, artboard: u32, primitive: &str) -> Result<u32, Error> {
        let p = library::get(primitive).ok_or_else(|| Error::NoPrimitive(primitive.into()))?;
        self.artboard(artboard)?;
        let id = self.next();
        let shape = Shape { id, primitive: p.id.into(), x: 0.0, y: 0.0, direction: p.default_direction, size: 0 };
        self.artboard_mut(artboard)?.shapes.push(shape);
        Ok(id)
    }

    /// Moves a shape to offset (x, y), snapped to the icon grid.
    pub fn move_shape(&mut self, artboard: u32, shape: u32, x: f64, y: f64) -> Result<(), Error> {
        let s = self.shape_mut(artboard, shape)?;
        s.x = snap(x);
        s.y = snap(y);
        Ok(())
    }

    /// Sets the direction octant; unsupported directions fall back to the default.
    pub fn set_direction(&mut self, artboard: u32, shape: u32, direction: u8) -> Result<(), Error> {
        let s = self.shape_mut(artboard, shape)?;
        s.direction = library::get(&s.primitive).unwrap().clamp_direction(direction);
        Ok(())
    }

    /// Sets the size step (2-unit steps, at most 4 below the default).
    pub fn set_size(&mut self, artboard: u32, shape: u32, size: i32) -> Result<(), Error> {
        let s = self.shape_mut(artboard, shape)?;
        s.size = library::get(&s.primitive).unwrap().clamp_size(size);
        Ok(())
    }

    pub fn set_gap(&mut self, gap: f64) {
        self.style.gap = (gap * 2.0).round().clamp(0.0, 8.0) / 2.0;
    }

    pub fn delete_shape(&mut self, artboard: u32, shape: u32) -> Result<(), Error> {
        let a = self.artboard_mut(artboard)?;
        let before = a.shapes.len();
        a.shapes.retain(|s| s.id != shape);
        if a.shapes.len() == before { Err(Error::NoShape(shape)) } else { Ok(()) }
    }

    pub fn export_svg(&self, artboard: u32) -> Result<String, Error> {
        Ok(self.artboard(artboard)?.to_svg(&self.style))
    }
}

/// Rounds a value in icon units to the nearest grid step.
pub fn snap(v: f64) -> f64 {
    (v / GRID_STEP).round() * GRID_STEP
}

#[cfg(test)]
mod tests;
