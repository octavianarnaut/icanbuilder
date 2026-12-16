//! Built-in primitives, grouped by category. Geometry is in 24-unit icon space,
//! drawn with a 2-unit stroke and kept inside the 2-unit padding (2..22).

use crate::Element;
use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Category {
    pub id: &'static str,
    pub name: &'static str,
}

pub const CATEGORIES: &[Category] = &[
    Category { id: "base", name: "Base" },
    Category { id: "arrows", name: "Symbols · Arrows" },
];

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Primitive {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    #[serde(skip)]
    geometry: Geometry,
}

#[derive(Debug, Clone, Copy)]
enum Geometry {
    Rect { x: f64, y: f64, w: f64, h: f64, rx: f64 },
    Circle { cx: f64, cy: f64, r: f64 },
    Paths(&'static [&'static str]),
}

impl Primitive {
    pub fn elements(&self) -> Vec<Element> {
        match self.geometry {
            Geometry::Rect { x, y, w, h, rx } => vec![Element::Rect { x, y, w, h, rx }],
            Geometry::Circle { cx, cy, r } => vec![Element::Circle { cx, cy, r }],
            Geometry::Paths(ds) => ds.iter().map(|d| Element::Path { d: (*d).into() }).collect(),
        }
    }
}

const fn arrow(id: &'static str, name: &'static str, paths: &'static [&'static str]) -> Primitive {
    Primitive { id, name, category: "arrows", geometry: Geometry::Paths(paths) }
}

/// Optical sizing: the circle (d=20) is larger than the square (18)
/// so both read as the same size.
pub const PRIMITIVES: &[Primitive] = &[
    Primitive { id: "square", name: "Square", category: "base", geometry: Geometry::Rect { x: 3.0, y: 3.0, w: 18.0, h: 18.0, rx: 2.0 } },
    Primitive { id: "circle", name: "Circle", category: "base", geometry: Geometry::Circle { cx: 12.0, cy: 12.0, r: 10.0 } },
    arrow("arrow-up", "Arrow up", &["M12 19V5", "M5 12l7-7 7 7"]),
    arrow("arrow-right", "Arrow right", &["M5 12h14", "M12 5l7 7-7 7"]),
    arrow("arrow-down", "Arrow down", &["M12 5v14", "M19 12l-7 7-7-7"]),
    arrow("arrow-left", "Arrow left", &["M19 12H5", "M12 19l-7-7 7-7"]),
    arrow("arrow-up-right", "Arrow up right", &["M7 17L17 7", "M7 7h10v10"]),
    arrow("arrow-down-right", "Arrow down right", &["M7 7l10 10", "M17 7v10H7"]),
    arrow("arrow-down-left", "Arrow down left", &["M17 7L7 17", "M17 17H7V7"]),
    arrow("arrow-up-left", "Arrow up left", &["M17 17L7 7", "M7 17V7h10"]),
    arrow("chevron-up", "Chevron up", &["M18 15l-6-6-6 6"]),
    arrow("chevron-right", "Chevron right", &["M9 18l6-6-6-6"]),
    arrow("chevron-down", "Chevron down", &["M6 9l6 6 6-6"]),
    arrow("chevron-left", "Chevron left", &["M15 18l-6-6 6-6"]),
    arrow("chevrons-right", "Double chevron right", &["M6 17l5-5-5-5", "M13 17l5-5-5-5"]),
    arrow("chevrons-left", "Double chevron left", &["M18 17l-5-5 5-5", "M11 17l-5-5 5-5"]),
    arrow("arrow-left-right", "Arrow left right", &["M8 3L4 7l4 4", "M4 7h16", "M16 21l4-4-4-4", "M20 17H4"]),
    arrow("arrow-up-down", "Arrow up down", &["M3 8l4-4 4 4", "M7 4v16", "M21 16l-4 4-4-4", "M17 20V4"]),
    arrow("move", "Move", &["M12 2v20", "M2 12h20", "M9 5l3-3 3 3", "M9 19l3 3 3-3", "M5 9l-3 3 3 3", "M19 9l3 3-3 3"]),
    arrow("corner-down-right", "Corner down right", &["M15 10l5 5-5 5", "M4 4v7a4 4 0 0 0 4 4h12"]),
    arrow("corner-up-left", "Corner up left", &["M9 14L4 9l5-5", "M20 20v-7a4 4 0 0 0-4-4H4"]),
];

pub fn get(id: &str) -> Option<&'static Primitive> {
    PRIMITIVES.iter().find(|p| p.id == id)
}

/// A primitive as a standalone 24x24 SVG body, for sidebar thumbnails.
pub fn preview_svg(p: &Primitive) -> String {
    p.elements().iter().map(Element::to_svg).collect()
}
