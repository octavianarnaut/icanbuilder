//! Built-in sources. Each is drawn once on a 24-unit grid (2-unit padding,
//! Lucide's keylines) as lines, circular arcs, circles and rounded rects.
//! Nodes never size or place them: that's a per-canvas tweak.

use crate::geom::{self, pt, Bbox, Seg};
use crate::Part;
use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Category {
    pub id: &'static str,
    pub name: &'static str,
}

pub const CATEGORIES: &[Category] = &[
    Category { id: "primitives", name: "Primitives" },
    Category { id: "symbols", name: "Symbols" },
];

/// One drawing instruction. A rect's `rx` of 2 means "the family corner
/// radius"; 1 means half of it (small shapes), 0 means square corners.
#[derive(Debug, Clone, Copy)]
pub enum Item {
    Rect(f64, f64, f64, f64, f64),
    Circle(f64, f64, f64),
    D(&'static str),
}
use Item::*;

#[derive(Debug, Clone, Copy)]
pub struct Primitive {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub items: &'static [Item],
}

impl Primitive {
    /// Geometry on the 24 grid; rect radii are still template values.
    pub fn parts(&self) -> Vec<Part> {
        let mut out = vec![];
        for it in self.items {
            match *it {
                Rect(x, y, w, h, rx) => out.push(Part::Rect { x, y, w, h, rx }),
                Circle(cx, cy, r) => out.push(Part::Circle { c: pt(cx, cy), r }),
                D(d) => out.extend(geom::parse_d(d).into_iter().map(Part::Path)),
            }
        }
        out
    }

    /// Only shapes without curves (rects and straight lines) may stretch
    /// on one axis; anything round scales uniformly so it stays round.
    pub fn stretchable(&self) -> bool {
        self.parts().iter().all(|p| match p {
            Part::Rect { .. } => true,
            Part::Circle { .. } => false,
            Part::Path(path) => path.segs.iter().all(|s| matches!(s, Seg::Line(..))),
        })
    }

    pub fn bbox(&self) -> Bbox {
        let mut b = Bbox::empty();
        for p in self.parts() {
            b.union(p.bbox());
        }
        b
    }
}

const fn prim(id: &'static str, name: &'static str, category: &'static str, items: &'static [Item]) -> Primitive {
    Primitive { id, name, category, items }
}

/// Primitives are the most frequent Lucide bases (by family size); symbols are
/// small glyphs that usually sit inside or on a corner of a primitive.
pub const PRIMITIVES: &[Primitive] = &[
    prim("square", "Square", "primitives", &[Rect(3.0, 3.0, 18.0, 18.0, 2.0)]),
    // Optical sizing: the circle (d=20) is larger than the square (18).
    prim("circle", "Circle", "primitives", &[Circle(12.0, 12.0, 10.0)]),
    prim("screen", "Wide rect", "primitives", &[Rect(2.0, 5.0, 20.0, 14.0, 2.0)]),
    prim("page", "Tall rect", "primitives", &[Rect(5.0, 2.0, 14.0, 20.0, 2.0)]),
    prim("file", "File", "primitives", &[D("M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"), D("M14 2v6h6")]),
    prim("folder", "Folder", "primitives", &[D("M4 20h16a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-8L10 4H4a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2z")]),
    prim("user", "User", "primitives", &[Circle(12.0, 8.0, 4.0), D("M5 21a7 7 0 0 1 14 0")]),
    prim("message", "Message", "primitives", &[D("M3 5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H8l-5 4z")]),
    prim("calendar", "Calendar", "primitives", &[Rect(3.0, 4.0, 18.0, 18.0, 2.0), D("M3 10h18"), D("M8 2v4"), D("M16 2v4")]),
    prim("shield", "Shield", "primitives", &[D("M12 2l8 3.5V11a13 13 0 0 1-8 11a13 13 0 0 1-8-11V5.5z")]),
    prim("mail", "Mail", "primitives", &[Rect(2.0, 4.0, 20.0, 16.0, 2.0), D("M2 7l10 6l10-6")]),
    prim("monitor", "Monitor", "primitives", &[Rect(2.0, 3.0, 20.0, 14.0, 2.0), D("M8 21h8"), D("M12 17v4")]),
    prim("house", "House", "primitives", &[D("M3 10l9-7l9 7v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z"), D("M9 21v-6h6v6")]),
    prim("clock", "Clock", "primitives", &[Circle(12.0, 12.0, 10.0), D("M12 6v6l4 2")]),
    // Symbols: no arrows this round.
    prim("cloud", "Cloud", "symbols", &[D("M7 19a4.5 4.5 0 1 1 0.08-9a6 6 0 0 1 11.91 1.29a4 4 0 0 1-1.49 7.71z")]),
    prim("users", "Users", "symbols", &[Circle(9.0, 8.0, 4.0), D("M2 21a7 7 0 0 1 14 0"), D("M16 4.3a4 4 0 0 1 0 7.4"), D("M18.5 14.5a7 7 0 0 1 3.5 6.5")]),
    prim("heart", "Heart", "symbols", &[D("M12 20l-7.5-7.5a4.6 4.6 0 0 1 7.5-5.4a4.6 4.6 0 0 1 7.5 5.4z")]),
    prim("zap", "Zap", "symbols", &[D("M13 2L4 14h7l-1 8l9-12h-7z")]),
    prim("search", "Search", "symbols", &[Circle(11.0, 11.0, 5.0), D("M14.5 14.5L18 18")]),
    prim("plus", "Plus", "symbols", &[D("M12 7v10"), D("M7 12h10")]),
    prim("minus", "Minus", "symbols", &[D("M7 12h10")]),
    prim("check", "Check", "symbols", &[D("M7 12l3 3l7-7")]),
    prim("x", "X", "symbols", &[D("M8 8l8 8"), D("M16 8l-8 8")]),
    prim("slash", "Off slash", "symbols", &[D("M2 2l20 20")]),
    prim("dot", "Dot", "symbols", &[D("M12 12h.01")]),
];

pub fn get(id: &str) -> Option<&'static Primitive> {
    PRIMITIVES.iter().find(|p| p.id == id)
}
