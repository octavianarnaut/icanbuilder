//! Icon Builder core: geometry lives here, in 24-unit icon space.
//! The UI only scales this for display; it never owns geometry.

use serde::{Deserialize, Serialize};

/// Side length of the icon space, in icon units.
pub const ICON_SIZE: f64 = 24.0;

/// Lucide-like stroke defaults.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Style {
    pub stroke_width: f64,
    /// "round" for caps and joins.
    pub linecap: String,
    pub linejoin: String,
}

impl Default for Style {
    fn default() -> Self {
        Self { stroke_width: 2.0, linecap: "round".into(), linejoin: "round".into() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShapeKind {
    Square,
    Circle,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Shape {
    /// Axis-aligned rounded square; x, y is the top-left corner.
    Square { id: u32, x: f64, y: f64, size: f64, radius: f64 },
    Circle { id: u32, cx: f64, cy: f64, r: f64 },
}

impl Shape {
    /// Default primitive with optical sizing: the circle (d=20) is drawn
    /// larger than the square (18) so both read as the same size,
    /// matching Lucide's `circle` and `square` icons.
    pub fn default_of(kind: ShapeKind, id: u32) -> Self {
        let c = ICON_SIZE / 2.0;
        match kind {
            ShapeKind::Square => Shape::Square { id, x: 3.0, y: 3.0, size: 18.0, radius: 2.0 },
            ShapeKind::Circle => Shape::Circle { id, cx: c, cy: c, r: 10.0 },
        }
    }

    pub fn to_svg(&self) -> String {
        match *self {
            Shape::Square { x, y, size, radius, .. } => format!(
                r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}"/>"#,
                fmt(x), fmt(y), fmt(size), fmt(size), fmt(radius)
            ),
            Shape::Circle { cx, cy, r, .. } => {
                format!(r#"<circle cx="{}" cy="{}" r="{}"/>"#, fmt(cx), fmt(cy), fmt(r))
            }
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Document {
    pub style: Style,
    pub shapes: Vec<Shape>,
    next_id: u32,
}

impl Document {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, kind: ShapeKind) -> &Shape {
        self.next_id += 1;
        self.shapes.push(Shape::default_of(kind, self.next_id));
        self.shapes.last().unwrap()
    }

    /// The icon as a standalone 24x24 SVG, Lucide-style attributes.
    pub fn to_svg(&self) -> String {
        let s = &self.style;
        let body: String = self.shapes.iter().map(Shape::to_svg).collect();
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="{}" stroke-linecap="{}" stroke-linejoin="{}">{}</svg>"#,
            fmt(s.stroke_width), s.linecap, s.linejoin, body
        )
    }
}

fn fmt(v: f64) -> String {
    let s = format!("{:.3}", v);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_shapes_with_lucide_defaults() {
        let mut d = Document::new();
        d.add(ShapeKind::Square);
        d.add(ShapeKind::Circle);
        assert_eq!(
            d.to_svg(),
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18" rx="2"/><circle cx="12" cy="12" r="10"/></svg>"#
        );
    }

    #[test]
    fn circle_is_optically_larger_than_square() {
        let Shape::Circle { r, .. } = Shape::default_of(ShapeKind::Circle, 1) else { panic!() };
        let Shape::Square { size, .. } = Shape::default_of(ShapeKind::Square, 2) else { panic!() };
        assert!(2.0 * r > size);
    }
}
