//! Built-in primitives. Each is parametric: a direction and a size step.
//! Templates are drawn in 24-unit icon space around the center (12, 12),
//! pointing up; other directions are exact quarter turns.

use crate::geom::{pt, Path, Pt};
use crate::Outline;
use serde::Serialize;

pub const CENTER: Pt = pt(12.0, 12.0);
/// Size steps go down by at most this much from the default span.
pub const MIN_SIZE: i32 = -4;
/// Largest span any primitive can reach, in icon units.
pub const MAX_SPAN: f64 = 22.0;
pub const SIZE_STEP: i32 = 2;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Category {
    pub id: &'static str,
    pub name: &'static str,
}

pub const CATEGORIES: &[Category] = &[
    Category { id: "base", name: "Base" },
    Category { id: "symbols", name: "Symbols" },
];

/// Which directions a primitive supports. Directions are octants:
/// 0 up, 1 up-right, 2 right, 3 down-right, 4 down, 5 down-left, 6 left, 7 up-left.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Directions {
    None,
    /// Vertical (0) or horizontal (2).
    Two,
    Four,
    Eight,
}

impl Directions {
    pub fn allowed(self) -> Vec<u8> {
        match self {
            Directions::None => vec![0],
            Directions::Two => vec![0, 2],
            Directions::Four => vec![0, 2, 4, 6],
            Directions::Eight => (0..8).collect(),
        }
    }
}

type Lines = &'static [&'static [(f64, f64)]];

#[derive(Debug, Clone, Copy)]
enum Kind {
    Square { rx: f64 },
    Circle,
    /// Polylines pointing up, and optionally a diagonal variant pointing up-right.
    Lines { up: Lines, diag: Option<Lines> },
}

#[derive(Debug, Clone, Copy)]
pub struct Primitive {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub directions: Directions,
    pub default_direction: u8,
    /// Default extent in icon units; size steps add to this.
    pub span: f64,
    kind: Kind,
}

impl Primitive {
    pub fn max_size(&self) -> i32 {
        (((MAX_SPAN - self.span) as i32) / SIZE_STEP) * SIZE_STEP
    }

    pub fn clamp_size(&self, size: i32) -> i32 {
        let s = (size as f64 / SIZE_STEP as f64).round() as i32 * SIZE_STEP;
        s.clamp(MIN_SIZE, self.max_size())
    }

    pub fn clamp_direction(&self, d: u8) -> u8 {
        let allowed = self.directions.allowed();
        if allowed.contains(&(d % 8)) { d % 8 } else { self.default_direction }
    }

    /// Geometry centered on the icon, before the shape's offset.
    pub fn outline(&self, direction: u8, size: i32) -> Outline {
        let span = self.span + self.clamp_size(size) as f64;
        let k = span / self.span;
        let d = self.clamp_direction(direction);
        match self.kind {
            Kind::Square { rx } => {
                let x = CENTER.x - span / 2.0;
                Outline::Rect { x, y: CENTER.y - span / 2.0, w: span, h: span, rx }
            }
            Kind::Circle => Outline::Circle { c: CENTER, r: span / 2.0 },
            Kind::Lines { up, diag } => {
                let (tpl, quarters) = match diag {
                    Some(dg) if d % 2 == 1 => (dg, (d - 1) / 2),
                    _ => (up, d / 2),
                };
                Outline::Lines(
                    tpl.iter()
                        .map(|line| {
                            let pts: Vec<Pt> = line
                                .iter()
                                .map(|&(x, y)| pt(x, y).rotate(CENTER, quarters).scale(CENTER, k))
                                .collect();
                            Path::polyline(&pts)
                        })
                        .collect(),
                )
            }
        }
    }
}

pub const PRIMITIVES: &[Primitive] = &[
    // Optical sizing: the circle (d=20) is larger than the square (18).
    Primitive { id: "square", name: "Square", category: "base", directions: Directions::None, default_direction: 0, span: 18.0, kind: Kind::Square { rx: 2.0 } },
    Primitive { id: "circle", name: "Circle", category: "base", directions: Directions::None, default_direction: 0, span: 20.0, kind: Kind::Circle },
    Primitive {
        id: "arrow", name: "Arrow", category: "symbols", directions: Directions::Eight, default_direction: 2, span: 14.0,
        kind: Kind::Lines {
            up: &[&[(12.0, 19.0), (12.0, 5.0)], &[(5.0, 12.0), (12.0, 5.0), (19.0, 12.0)]],
            diag: Some(&[&[(7.0, 17.0), (17.0, 7.0)], &[(7.0, 7.0), (17.0, 7.0), (17.0, 17.0)]]),
        },
    },
    Primitive {
        id: "chevron", name: "Chevron", category: "symbols", directions: Directions::Four, default_direction: 2, span: 12.0,
        kind: Kind::Lines { up: &[&[(6.0, 15.0), (12.0, 9.0), (18.0, 15.0)]], diag: None },
    },
    Primitive {
        id: "chevrons", name: "Double chevron", category: "symbols", directions: Directions::Four, default_direction: 2, span: 12.0,
        kind: Kind::Lines { up: &[&[(7.0, 11.0), (12.0, 6.0), (17.0, 11.0)], &[(7.0, 18.0), (12.0, 13.0), (17.0, 18.0)]], diag: None },
    },
    Primitive {
        id: "two-way", name: "Two-way arrow", category: "symbols", directions: Directions::Two, default_direction: 2, span: 18.0,
        kind: Kind::Lines {
            up: &[
                &[(3.0, 8.0), (7.0, 4.0), (11.0, 8.0)], &[(7.0, 4.0), (7.0, 20.0)],
                &[(13.0, 16.0), (17.0, 20.0), (21.0, 16.0)], &[(17.0, 20.0), (17.0, 4.0)],
            ],
            diag: None,
        },
    },
    Primitive {
        id: "move", name: "Move", category: "symbols", directions: Directions::None, default_direction: 0, span: 20.0,
        kind: Kind::Lines {
            up: &[
                &[(12.0, 2.0), (12.0, 22.0)], &[(2.0, 12.0), (22.0, 12.0)],
                &[(9.0, 5.0), (12.0, 2.0), (15.0, 5.0)], &[(9.0, 19.0), (12.0, 22.0), (15.0, 19.0)],
                &[(5.0, 9.0), (2.0, 12.0), (5.0, 15.0)], &[(19.0, 9.0), (22.0, 12.0), (19.0, 15.0)],
            ],
            diag: None,
        },
    },
];

pub fn get(id: &str) -> Option<&'static Primitive> {
    PRIMITIVES.iter().find(|p| p.id == id)
}
