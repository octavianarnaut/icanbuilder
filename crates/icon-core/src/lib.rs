//! Icon Builder core. All geometry lives here, in 24-unit icon space.
//! The UI only scales it for display; it never owns geometry.

pub mod library;

use serde::{Deserialize, Serialize};

/// Side length of the icon space, in icon units.
pub const ICON_SIZE: f64 = 24.0;
/// Snap step for moving shapes, in icon units.
pub const GRID_STEP: f64 = 1.0;

/// Lucide-like stroke defaults.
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

/// One drawable piece of a shape, in icon units.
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

/// A primitive placed on an artboard, offset by (x, y) icon units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    pub id: u32,
    pub primitive: String,
    pub x: f64,
    pub y: f64,
    pub elements: Vec<Element>,
}

impl Shape {
    pub fn to_svg(&self) -> String {
        let body: String = self.elements.iter().map(Element::to_svg).collect();
        if self.x == 0.0 && self.y == 0.0 {
            format!("<g>{}</g>", body)
        } else {
            format!(r#"<g transform="translate({} {})">{}</g>"#, fmt(self.x), fmt(self.y), body)
        }
    }
}

/// One 24x24 icon canvas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Artboard {
    pub id: u32,
    pub name: String,
    pub shapes: Vec<Shape>,
}

impl Artboard {
    pub fn to_svg(&self, style: &Style) -> String {
        let body: String = self.shapes.iter().map(Shape::to_svg).collect();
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

/// The whole document: a row of artboards sharing one style.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub style: Style,
    pub artboards: Vec<Artboard>,
    next_id: u32,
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
        self.artboard_mut(artboard)?
            .shapes
            .iter_mut()
            .find(|s| s.id == shape)
            .ok_or(Error::NoShape(shape))
    }

    /// Adds a library primitive at its template position. Returns the shape id.
    pub fn add_shape(&mut self, artboard: u32, primitive: &str) -> Result<u32, Error> {
        let p = library::get(primitive).ok_or_else(|| Error::NoPrimitive(primitive.into()))?;
        self.artboard(artboard)?;
        let id = self.next();
        let shape = Shape { id, primitive: p.id.into(), x: 0.0, y: 0.0, elements: p.elements() };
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

fn fmt(v: f64) -> String {
    let s = format!("{:.3}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_with_one_artboard_and_adds_more() {
        let mut w = Workspace::new();
        assert_eq!(w.artboards.len(), 1);
        w.add_artboard();
        assert_eq!(w.artboards[1].name, "Icon 2");
    }

    #[test]
    fn base_primitives_use_lucide_defaults() {
        let mut w = Workspace::new();
        let a = w.artboards[0].id;
        w.add_shape(a, "square").unwrap();
        w.add_shape(a, "circle").unwrap();
        assert_eq!(
            w.export_svg(a).unwrap(),
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><g><rect x="3" y="3" width="18" height="18" rx="2"/></g><g><circle cx="12" cy="12" r="10"/></g></svg>"#
        );
    }

    #[test]
    fn moves_snap_to_grid() {
        let mut w = Workspace::new();
        let a = w.artboards[0].id;
        let s = w.add_shape(a, "arrow-up").unwrap();
        w.move_shape(a, s, 2.4, -3.6).unwrap();
        let shape = &w.artboards[0].shapes[0];
        assert_eq!((shape.x, shape.y), (2.0, -4.0));
        assert!(w.export_svg(a).unwrap().contains(r#"translate(2 -4)"#));
    }

    #[test]
    fn delete_and_errors() {
        let mut w = Workspace::new();
        let a = w.artboards[0].id;
        let s = w.add_shape(a, "circle").unwrap();
        w.delete_shape(a, s).unwrap();
        assert!(w.artboards[0].shapes.is_empty());
        assert_eq!(w.add_shape(a, "nope"), Err(Error::NoPrimitive("nope".into())));
        assert_eq!(w.add_shape(999, "circle"), Err(Error::NoArtboard(999)));
    }

    #[test]
    fn circle_is_optically_larger_than_square() {
        let sq = library::get("square").unwrap().elements();
        let ci = library::get("circle").unwrap().elements();
        let (Element::Rect { w, .. }, Element::Circle { r, .. }) = (&sq[0], &ci[0]) else { panic!() };
        assert!(2.0 * r > *w);
    }
}
