//! Centerline geometry: lines, circular arcs and cubic Beziers, plus the knockout cut.

use std::f64::consts::{PI, TAU};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

pub const fn pt(x: f64, y: f64) -> Pt {
    Pt { x, y }
}

impl Pt {
    pub fn sub(self, o: Pt) -> Pt { pt(self.x - o.x, self.y - o.y) }
    pub fn add(self, o: Pt) -> Pt { pt(self.x + o.x, self.y + o.y) }
    pub fn mul(self, k: f64) -> Pt { pt(self.x * k, self.y * k) }
    pub fn dot(self, o: Pt) -> f64 { self.x * o.x + self.y * o.y }
    pub fn len(self) -> f64 { self.dot(self).sqrt() }
    pub fn dist(self, o: Pt) -> f64 { self.sub(o).len() }
    /// Quarter turns clockwise (screen coordinates, y down) about `c`.
    pub fn rotate(self, c: Pt, quarters: u8) -> Pt {
        let mut d = self.sub(c);
        for _ in 0..quarters % 4 {
            d = pt(-d.y, d.x);
        }
        c.add(d)
    }
    pub fn scale(self, c: Pt, k: f64) -> Pt { c.add(self.sub(c).mul(k)) }
}

/// One piece of a centerline. Arc angles are radians, y-down (positive sweep = clockwise).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Seg {
    Line(Pt, Pt),
    Arc { c: Pt, r: f64, a0: f64, sweep: f64 },
    /// Cubic Bezier: start, control 1, control 2, end.
    Cubic(Pt, Pt, Pt, Pt),
}

fn cubic_at(a: Pt, b: Pt, c: Pt, d: Pt, t: f64) -> Pt {
    let u = 1.0 - t;
    a.mul(u * u * u).add(b.mul(3.0 * u * u * t)).add(c.mul(3.0 * u * t * t)).add(d.mul(t * t * t))
}

/// De Casteljau split at t: (left, right).
fn cubic_split(a: Pt, b: Pt, c: Pt, d: Pt, t: f64) -> ([Pt; 4], [Pt; 4]) {
    let lerp = |p: Pt, q: Pt| p.add(q.sub(p).mul(t));
    let (ab, bc, cd) = (lerp(a, b), lerp(b, c), lerp(c, d));
    let (abc, bcd) = (lerp(ab, bc), lerp(bc, cd));
    let m = lerp(abc, bcd);
    ([a, ab, abc, m], [m, bcd, cd, d])
}

impl Seg {
    pub fn at(&self, t: f64) -> Pt {
        match *self {
            Seg::Line(a, b) => a.add(b.sub(a).mul(t)),
            Seg::Arc { c, r, a0, sweep } => {
                let a = a0 + sweep * t;
                pt(c.x + r * a.cos(), c.y + r * a.sin())
            }
            Seg::Cubic(a, b, c, d) => cubic_at(a, b, c, d, t),
        }
    }

    pub fn len(&self) -> f64 {
        match *self {
            Seg::Line(a, b) => a.dist(b),
            Seg::Arc { r, sweep, .. } => r * sweep.abs(),
            Seg::Cubic(..) => {
                let n = 48;
                (0..n).map(|k| self.at(k as f64 / n as f64).dist(self.at((k + 1) as f64 / n as f64))).sum()
            }
        }
    }

    /// Distance from `p` to this segment.
    pub fn dist(&self, p: Pt) -> f64 {
        match *self {
            Seg::Line(a, b) => {
                let ab = b.sub(a);
                let l2 = ab.dot(ab);
                let t = if l2 == 0.0 { 0.0 } else { (p.sub(a).dot(ab) / l2).clamp(0.0, 1.0) };
                p.dist(a.add(ab.mul(t)))
            }
            Seg::Arc { c, r, a0, sweep } => {
                let d = p.dist(c);
                if sweep.abs() >= TAU - 1e-9 {
                    return (d - r).abs();
                }
                let theta = (p.y - c.y).atan2(p.x - c.x);
                let u = ((theta - a0) * sweep.signum()).rem_euclid(TAU);
                if u <= sweep.abs() {
                    (d - r).abs()
                } else {
                    p.dist(self.at(0.0)).min(p.dist(self.at(1.0)))
                }
            }
            Seg::Cubic(..) => {
                // Coarse samples, then narrow in around the closest one.
                let n = 32;
                let mut best = (0.0, f64::INFINITY);
                for k in 0..=n {
                    let t = k as f64 / n as f64;
                    let d = p.dist(self.at(t));
                    if d < best.1 {
                        best = (t, d);
                    }
                }
                let (mut lo, mut hi) = ((best.0 - 1.0 / n as f64).max(0.0), (best.0 + 1.0 / n as f64).min(1.0));
                for _ in 0..24 {
                    let m1 = lo + (hi - lo) / 3.0;
                    let m2 = hi - (hi - lo) / 3.0;
                    if p.dist(self.at(m1)) < p.dist(self.at(m2)) { hi = m2 } else { lo = m1 }
                }
                best.1.min(p.dist(self.at((lo + hi) / 2.0)))
            }
        }
    }

    /// The point of this segment closest to `p`.
    pub fn closest(&self, p: Pt) -> Pt {
        match *self {
            Seg::Line(a, b) => {
                let ab = b.sub(a);
                let l2 = ab.dot(ab);
                let t = if l2 == 0.0 { 0.0 } else { (p.sub(a).dot(ab) / l2).clamp(0.0, 1.0) };
                a.add(ab.mul(t))
            }
            Seg::Arc { c, r, a0, sweep } => {
                let theta = (p.y - c.y).atan2(p.x - c.x);
                let u = ((theta - a0) * sweep.signum()).rem_euclid(TAU);
                if sweep.abs() >= TAU - 1e-9 || u <= sweep.abs() {
                    pt(c.x + r * theta.cos(), c.y + r * theta.sin())
                } else {
                    let (s0, s1) = (self.at(0.0), self.at(1.0));
                    if p.dist(s0) <= p.dist(s1) { s0 } else { s1 }
                }
            }
            Seg::Cubic(..) => {
                let n = 32;
                let mut best = (0.0, f64::INFINITY);
                for k in 0..=n {
                    let t = k as f64 / n as f64;
                    let d = p.dist(self.at(t));
                    if d < best.1 {
                        best = (t, d);
                    }
                }
                let (mut lo, mut hi) = ((best.0 - 1.0 / n as f64).max(0.0), (best.0 + 1.0 / n as f64).min(1.0));
                for _ in 0..24 {
                    let m1 = lo + (hi - lo) / 3.0;
                    let m2 = hi - (hi - lo) / 3.0;
                    if p.dist(self.at(m1)) < p.dist(self.at(m2)) { hi = m2 } else { lo = m1 }
                }
                self.at((lo + hi) / 2.0)
            }
        }
    }

    /// The same segment, run the other way.
    pub fn reversed(&self) -> Seg {
        match *self {
            Seg::Line(a, b) => Seg::Line(b, a),
            Seg::Arc { c, r, a0, sweep } => Seg::Arc { c, r, a0: a0 + sweep, sweep: -sweep },
            Seg::Cubic(a, b, c, d) => Seg::Cubic(d, c, b, a),
        }
    }

    pub fn sub(&self, t0: f64, t1: f64) -> Seg {
        match *self {
            Seg::Line(..) => Seg::Line(self.at(t0), self.at(t1)),
            Seg::Arc { c, r, a0, sweep } => Seg::Arc { c, r, a0: a0 + sweep * t0, sweep: sweep * (t1 - t0) },
            Seg::Cubic(a, b, c, d) => {
                let (_, right) = cubic_split(a, b, c, d, t0);
                let t = if t0 >= 1.0 { 0.0 } else { (t1 - t0) / (1.0 - t0) };
                let (left, _) = cubic_split(right[0], right[1], right[2], right[3], t);
                Seg::Cubic(left[0], left[1], left[2], left[3])
            }
        }
    }

    pub fn transform(&self, f: impl Fn(Pt) -> Pt, scale: f64, quarters: u8) -> Seg {
        match *self {
            Seg::Line(a, b) => Seg::Line(f(a), f(b)),
            Seg::Arc { c, r, a0, sweep } => {
                Seg::Arc { c: f(c), r: r * scale, a0: a0 + PI / 2.0 * (quarters % 4) as f64, sweep }
            }
            Seg::Cubic(a, b, c, d) => Seg::Cubic(f(a), f(b), f(c), f(d)),
        }
    }
}

/// 2D affine map: x' = a x + c y + e, y' = b x + d y + f.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Affine {
    pub fn translate(dx: f64, dy: f64) -> Affine {
        Affine { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: dx, f: dy }
    }
    /// Rotation by `angle` radians (clockwise on screen) about `p`.
    pub fn rotate_about(p: Pt, angle: f64) -> Affine {
        let (s, c) = angle.sin_cos();
        Affine::linear_about(p, c, s, -s, c)
    }
    /// Linear map (a b c d) that keeps `p` in place.
    pub fn linear_about(p: Pt, a: f64, b: f64, c: f64, d: f64) -> Affine {
        Affine { a, b, c, d, e: p.x - a * p.x - c * p.y, f: p.y - b * p.x - d * p.y }
    }
    pub const IDENTITY: Affine = Affine { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };
    /// `self` after `first`: x ↦ self(first(x)).
    pub fn after(&self, first: &Affine) -> Affine {
        let (m, n) = (self, first);
        Affine {
            a: m.a * n.a + m.c * n.b,
            b: m.b * n.a + m.d * n.b,
            c: m.a * n.c + m.c * n.d,
            d: m.b * n.c + m.d * n.d,
            e: m.a * n.e + m.c * n.f + m.e,
            f: m.b * n.e + m.d * n.f + m.f,
        }
    }
    pub fn inverse(&self) -> Option<Affine> {
        let det = self.a * self.d - self.b * self.c;
        if det.abs() < 1e-12 {
            return None;
        }
        let (a, b, c, d) = (self.d / det, -self.b / det, -self.c / det, self.a / det);
        Some(Affine { a, b, c, d, e: -(a * self.e + c * self.f), f: -(b * self.e + d * self.f) })
    }
    /// The map without its translation, for vectors.
    pub fn vec(&self, x: f64, y: f64) -> (f64, f64) {
        (self.a * x + self.c * y, self.b * x + self.d * y)
    }
    /// Keeps the axes as axes (scale and move only, no turn or slant).
    pub fn is_axis_aligned(&self) -> bool {
        self.b.abs() < 1e-9 && self.c.abs() < 1e-9
    }
    pub fn apply(&self, p: Pt) -> Pt {
        pt(self.a * p.x + self.c * p.y + self.e, self.b * p.x + self.d * p.y + self.f)
    }
    pub fn is_translation(&self) -> bool {
        (self.a - 1.0).abs() < 1e-12 && self.b.abs() < 1e-12 && self.c.abs() < 1e-12 && (self.d - 1.0).abs() < 1e-12
    }
    /// (scale, rotation) when the map keeps circles round and isn't mirrored.
    /// Mirror across the vertical line x = `x0` and/or the horizontal line y = `y0`.
    pub fn mirror(x0: Option<f64>, y0: Option<f64>) -> Affine {
        let (a, e) = x0.map_or((1.0, 0.0), |x| (-1.0, 2.0 * x));
        let (d, f) = y0.map_or((1.0, 0.0), |y| (-1.0, 2.0 * y));
        Affine { a, b: 0.0, c: 0.0, d, e, f }
    }
    /// A mirror (with uniform scale): (scale, angle of the mirror's φ).
    fn reflection(&self) -> Option<(f64, f64)> {
        if (self.a + self.d).abs() < 1e-9 && (self.b - self.c).abs() < 1e-9 {
            Some((self.a.hypot(self.b), self.b.atan2(self.a)))
        } else {
            None
        }
    }
    fn similarity(&self) -> Option<(f64, f64)> {
        if (self.a - self.d).abs() < 1e-9 && (self.b + self.c).abs() < 1e-9 {
            Some((self.a.hypot(self.b), self.b.atan2(self.a)))
        } else {
            None
        }
    }
}

impl Seg {
    /// Circular arc as cubics, at most a quarter turn each.
    pub fn arc_cubics(c: Pt, r: f64, a0: f64, sweep: f64) -> Vec<Seg> {
        let n = (sweep.abs() / (PI / 2.0)).ceil().max(1.0) as usize;
        let th = sweep / n as f64;
        let k = 4.0 / 3.0 * (th / 4.0).tan();
        (0..n)
            .map(|i| {
                let (s0, s1) = (a0 + th * i as f64, a0 + th * (i + 1) as f64);
                let p0 = pt(c.x + r * s0.cos(), c.y + r * s0.sin());
                let p3 = pt(c.x + r * s1.cos(), c.y + r * s1.sin());
                let p1 = p0.add(pt(-s0.sin(), s0.cos()).mul(k * r));
                let p2 = p3.sub(pt(-s1.sin(), s1.cos()).mul(k * r));
                Seg::Cubic(p0, p1, p2, p3)
            })
            .collect()
    }

    pub fn affine(&self, m: &Affine) -> Vec<Seg> {
        match *self {
            Seg::Line(a, b) => vec![Seg::Line(m.apply(a), m.apply(b))],
            Seg::Cubic(a, b, c, d) => vec![Seg::Cubic(m.apply(a), m.apply(b), m.apply(c), m.apply(d))],
            Seg::Arc { c, r, a0, sweep } => match m.similarity() {
                Some((s, rot)) => vec![Seg::Arc { c: m.apply(c), r: r * s, a0: a0 + rot, sweep }],
                // A mirror turns angle θ into φ − θ and runs the arc the other way.
                None if m.reflection().is_some() => {
                    let (s, phi) = m.reflection().unwrap();
                    vec![Seg::Arc { c: m.apply(c), r: r * s, a0: phi - a0, sweep: -sweep }]
                }
                None => Self::arc_cubics(c, r, a0, sweep).iter().flat_map(|s| s.affine(m)).collect(),
            },
        }
    }
}

/// A connected run of segments.
#[derive(Debug, Clone, PartialEq)]
pub struct Path {
    pub segs: Vec<Seg>,
    pub closed: bool,
}

impl Path {
    pub fn len(&self) -> f64 {
        self.segs.iter().map(Seg::len).sum()
    }

    pub fn polyline(points: &[Pt]) -> Path {
        Path { segs: points.windows(2).map(|w| Seg::Line(w[0], w[1])).collect(), closed: false }
    }

    pub fn circle(c: Pt, r: f64) -> Path {
        Path { segs: vec![Seg::Arc { c, r, a0: -PI / 2.0, sweep: TAU }], closed: true }
    }

    /// Rounded rectangle, clockwise from the top edge.
    pub fn rounded_rect(x: f64, y: f64, w: f64, h: f64, rx: f64) -> Path {
        let r = rx.min(w / 2.0).min(h / 2.0);
        let (x1, y1) = (x + w, y + h);
        let q = PI / 2.0;
        let mut segs = vec![];
        let corner = |c: Pt, a0: f64| Seg::Arc { c, r, a0, sweep: q };
        segs.push(Seg::Line(pt(x + r, y), pt(x1 - r, y)));
        if r > 0.0 { segs.push(corner(pt(x1 - r, y + r), -q)); }
        segs.push(Seg::Line(pt(x1, y + r), pt(x1, y1 - r)));
        if r > 0.0 { segs.push(corner(pt(x1 - r, y1 - r), 0.0)); }
        segs.push(Seg::Line(pt(x1 - r, y1), pt(x + r, y1)));
        if r > 0.0 { segs.push(corner(pt(x + r, y1 - r), q)); }
        segs.push(Seg::Line(pt(x, y1 - r), pt(x, y + r)));
        if r > 0.0 { segs.push(corner(pt(x + r, y + r), 2.0 * q)); }
        Path { segs, closed: true }
    }

    pub fn affine(&self, m: &Affine) -> Path {
        Path { segs: self.segs.iter().flat_map(|s| s.affine(m)).collect(), closed: self.closed }
    }

    /// The outline as a polygon (for inside tests).
    pub fn polygon(&self) -> Vec<Pt> {
        let mut out = vec![];
        for s in &self.segs {
            let n = if matches!(s, Seg::Line(..)) { 1 } else { 24 };
            for k in 0..n {
                out.push(s.at(k as f64 / n as f64));
            }
        }
        out
    }

    /// Ellipse as four cubics, clockwise from the top.
    pub fn ellipse(c: Pt, rx: f64, ry: f64) -> Path {
        let k = 0.552_284_749_8;
        let (t, r, b, l) = (pt(c.x, c.y - ry), pt(c.x + rx, c.y), pt(c.x, c.y + ry), pt(c.x - rx, c.y));
        let segs = vec![
            Seg::Cubic(t, pt(t.x + rx * k, t.y), pt(r.x, r.y - ry * k), r),
            Seg::Cubic(r, pt(r.x, r.y + ry * k), pt(b.x + rx * k, b.y), b),
            Seg::Cubic(b, pt(b.x - rx * k, b.y), pt(l.x, l.y + ry * k), l),
            Seg::Cubic(l, pt(l.x, l.y - ry * k), pt(t.x - rx * k, t.y), t),
        ];
        Path { segs, closed: true }
    }

    /// Closed polygon with every corner rounded by `radius` (clamped so
    /// neighbouring corners never overlap).
    pub fn rounded_polygon(points: &[Pt], radius: f64) -> Path {
        let n = points.len();
        if n < 3 {
            return Path::polyline(points);
        }
        if radius <= 0.0 {
            let mut p = Path::polyline(points);
            p.segs.push(Seg::Line(points[n - 1], points[0]));
            p.closed = true;
            return p;
        }
        // Per corner: (tangent in, arc, tangent out).
        let corners: Vec<(Pt, Option<Seg>, Pt)> = (0..n)
            .map(|i| {
                let (a, p, b) = (points[(i + n - 1) % n], points[i], points[(i + 1) % n]);
                let (la, lb) = (a.dist(p), b.dist(p));
                if la < 1e-9 || lb < 1e-9 {
                    return (p, None, p);
                }
                let u = a.sub(p).mul(1.0 / la);
                let v = b.sub(p).mul(1.0 / lb);
                let theta = u.dot(v).clamp(-1.0, 1.0).acos();
                if theta < 1e-6 || (PI - theta) < 1e-6 {
                    return (p, None, p);
                }
                let half = (theta / 2.0).tan();
                let d = (radius / half).min(la / 2.0).min(lb / 2.0);
                let r = d * half;
                let (t1, t2) = (p.add(u.mul(d)), p.add(v.mul(d)));
                let bis = u.add(v);
                let bis = bis.mul(1.0 / bis.len());
                let c = p.add(bis.mul(r / (theta / 2.0).sin()));
                let a0 = (t1.y - c.y).atan2(t1.x - c.x);
                let a1 = (t2.y - c.y).atan2(t2.x - c.x);
                let mut sweep = a1 - a0;
                while sweep > PI { sweep -= TAU; }
                while sweep < -PI { sweep += TAU; }
                (t1, Some(Seg::Arc { c, r, a0, sweep }), t2)
            })
            .collect();
        let mut segs = vec![];
        for i in 0..n {
            let (_, arc, out) = corners[i];
            if let Some(a) = arc {
                segs.push(a);
            }
            let next_in = corners[(i + 1) % n].0;
            if out.dist(next_in) > 1e-9 {
                segs.push(Seg::Line(out, next_in));
            }
        }
        Path { segs, closed: true }
    }

    pub fn to_d(&self) -> String {
        let mut d = String::new();
        let Some(first) = self.segs.first() else { return d };
        let p0 = first.at(0.0);
        d += &format!("M{} {}", fmt(p0.x), fmt(p0.y));
        for s in &self.segs {
            match *s {
                Seg::Line(_, b) => d += &format!("L{} {}", fmt(b.x), fmt(b.y)),
                Seg::Arc { r, sweep, .. } => {
                    // Split long arcs so each SVG arc command is unambiguous.
                    let n = (sweep.abs() / PI).ceil().max(1.0) as usize;
                    for k in 1..=n {
                        let e = s.at(k as f64 / n as f64);
                        let flag = if sweep > 0.0 { 1 } else { 0 };
                        d += &format!("A{} {} 0 0 {} {} {}", fmt(r), fmt(r), flag, fmt(e.x), fmt(e.y));
                    }
                }
                Seg::Cubic(a, b, c, e) => {
                    // WebKit draws broken round caps when an end handle is tiny
                    // but not zero, so near-zero handles are written as zero.
                    let b = if a.dist(b) < TINY_HANDLE { a } else { b };
                    let c = if e.dist(c) < TINY_HANDLE { e } else { c };
                    d += &format!("C{} {} {} {} {} {}", fmt(b.x), fmt(b.y), fmt(c.x), fmt(c.y), fmt(e.x), fmt(e.y))
                }
            }
        }
        if self.closed {
            d += "Z";
        }
        d
    }
}

/// Even-odd point in polygon.
pub fn inside(poly: &[Pt], p: Pt) -> bool {
    let mut inside = false;
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Pieces shorter than this are dropped, so a gap never leaves a lone dot.
const MIN_PIECE: f64 = 2.0;
const STEP: f64 = 0.05;

/// Removes every part of `path` whose centerline is closer than `clearance`
/// to any cutter centerline. With round caps, `clearance = stroke + gap`
/// leaves exactly `gap` of empty space between the two strokes.
/// Anything inside one of `regions` (filled shapes in front) goes too.
/// Returns `None` when nothing is removed.
pub fn knockout(path: &Path, cutters: &[Seg], clearance: f64, regions: &[Vec<Pt>]) -> Option<Vec<Path>> {
    knockout_with(path, cutters, &Cut { sides: [clearance; 4], regions, stub: None })
}

/// How a cut behaves.
pub struct Cut<'a> {
    /// Clearance (centerline to centerline) on the cutter's left, right,
    /// top and bottom. 0 = no cut on that side: the shapes join there.
    pub sides: [f64; 4],
    /// Anything inside these polygons goes too.
    pub regions: &'a [Vec<Pt>],
    /// Keep short ends: (min length, least clearance). An end of the path
    /// that the cut would shorten below `min length` is kept, as long as
    /// it stays `least clearance` away from the cutters.
    pub stub: Option<(f64, f64)>,
}

impl Cut<'_> {
    /// Clearance needed at `p`, given its nearest cutter point `q`: each
    /// side's value, blended by direction.
    fn clearance(&self, p: Pt, q: Pt) -> f64 {
        let [l, r, t, b] = self.sides;
        if l == r && r == t && t == b {
            return l;
        }
        let v = p.sub(q);
        let d2 = v.dot(v);
        if d2 < 1e-12 {
            return l.max(r).max(t).max(b);
        }
        let cx = if v.x < 0.0 { l } else { r };
        let cy = if v.y < 0.0 { t } else { b };
        (cx * v.x * v.x + cy * v.y * v.y) / d2
    }
    fn nearest(p: Pt, cutters: &[Seg]) -> (f64, Pt) {
        let mut best = (f64::INFINITY, p);
        for s in cutters {
            let q = s.closest(p);
            let d = p.dist(q);
            if d < best.0 {
                best = (d, q);
            }
        }
        best
    }
    fn ok(&self, p: Pt, cutters: &[Seg], cap: Option<f64>) -> bool {
        if self.regions.iter().any(|r| inside(r, p)) {
            return false;
        }
        let (d, q) = Self::nearest(p, cutters);
        let c = self.clearance(p, q);
        d >= cap.map_or(c, |k| c.min(k))
    }
}

/// From the start of `path`, the longest run (up to `max_len`) whose every
/// point passes `ok`, as (segment, t0, t1) pieces; None if the start fails.
fn run_from_start(path: &Path, max_len: f64, ok: &dyn Fn(Pt) -> bool) -> Option<(Vec<(usize, f64, f64)>, f64)> {
    let first = path.segs.first()?;
    if !ok(first.at(0.0)) {
        return None;
    }
    let mut out = vec![];
    let mut len = 0.0;
    for (i, s) in path.segs.iter().enumerate() {
        let n = ((s.len() / STEP).ceil() as usize).max(8);
        let mut prev = s.at(0.0);
        for j in 1..=n {
            let t = j as f64 / n as f64;
            let p = s.at(t);
            let step = prev.dist(p);
            if !ok(p) || len + step > max_len {
                out.push((i, 0.0, (j - 1) as f64 / n as f64));
                return Some((out, len));
            }
            len += step;
            prev = p;
        }
        out.push((i, 0.0, 1.0));
    }
    Some((out, len))
}

pub fn knockout_with(path: &Path, cutters: &[Seg], cut: &Cut) -> Option<Vec<Path>> {
    if cutters.is_empty() {
        return None;
    }
    let keep = |s: &Seg, t: f64| cut.ok(s.at(t), cutters, None);
    let mut pieces: Vec<(usize, f64, f64)> = vec![];
    let mut any_cut = false;
    for (i, s) in path.segs.iter().enumerate() {
        let n = ((s.len() / STEP).ceil() as usize).max(8);
        let mut prev_t = 0.0;
        let mut prev_k = keep(s, 0.0);
        let mut start = if prev_k { Some(0.0) } else { None };
        any_cut |= !prev_k;
        for j in 1..=n {
            let t = j as f64 / n as f64;
            let k = keep(s, t);
            if k != prev_k {
                any_cut = true;
                let (mut lo, mut hi) = (prev_t, t);
                for _ in 0..40 {
                    let m = (lo + hi) / 2.0;
                    if keep(s, m) == prev_k { lo = m } else { hi = m }
                }
                let b = (lo + hi) / 2.0;
                match start.take() {
                    Some(s0) => pieces.push((i, s0, b)),
                    None => start = Some(b),
                }
            }
            prev_t = t;
            prev_k = k;
        }
        if let Some(s0) = start {
            pieces.push((i, s0, 1.0));
        }
    }
    if !any_cut {
        return None;
    }

    // Chain pieces that continue across segment boundaries.
    let mut chains: Vec<Vec<(usize, f64, f64)>> = vec![];
    for p in pieces {
        let joins = chains.last().and_then(|c| c.last()).is_some_and(|&(i, _, t1)| {
            t1 >= 1.0 && p.1 <= 0.0 && i + 1 == p.0
        });
        if joins { chains.last_mut().unwrap().push(p) } else { chains.push(vec![p]) }
    }
    // A closed path wraps: its last run continues into its first.
    if path.closed && chains.len() > 1 {
        let last_seg = path.segs.len() - 1;
        let first = chains[0][0];
        let last = *chains.last().unwrap().last().unwrap();
        if first.0 == 0 && first.1 <= 0.0 && last.0 == last_seg && last.2 >= 1.0 {
            let mut tail = chains.pop().unwrap();
            tail.extend(chains.remove(0));
            chains.insert(0, tail);
        }
    }

    let mut out: Vec<Path> = chains
        .into_iter()
        .map(|c| Path { segs: c.iter().map(|&(i, a, b)| path.segs[i].sub(a, b)).collect(), closed: false })
        .filter(|p| p.len() >= MIN_PIECE)
        .collect();

    // Keep stubs: an end the cut shortened (or removed) comes back, squeezed
    // closer to the cutter, up to the minimum length.
    if let (Some((min_len, least)), false) = (cut.stub, path.closed) {
        let ok = |p: Pt| cut.ok(p, cutters, Some(least));
        let to_path = |run: &[(usize, f64, f64)], segs: &[Seg]| Path { segs: run.iter().map(|&(i, a, b)| segs[i].sub(a, b)).collect(), closed: false };
        let rev = Path { segs: path.segs.iter().rev().map(Seg::reversed).collect(), closed: false };
        let total = path.len();
        let head = run_from_start(path, min_len, &ok);
        let tail = run_from_start(&rev, min_len, &ok);
        let (start, end) = (path.segs[0].at(0.0), path.segs[path.segs.len() - 1].at(1.0));
        let near = |a: Pt, b: Pt| a.dist(b) < 1e-6;
        let add = |run: Option<(Vec<(usize, f64, f64)>, f64)>, segs: &[Seg], at: Pt, out: &mut Vec<Path>| {
            let Some((run, len)) = run else { return };
            // An end piece already at least this long stays as it is.
            let existing = out.iter().position(|p| near(p.segs[0].at(0.0), at) || near(p.segs[p.segs.len() - 1].at(1.0), at));
            if let Some(k) = existing {
                if out[k].len() >= len {
                    return;
                }
                out.remove(k);
            }
            let mut p = to_path(&run, segs);
            if p.segs.is_empty() || len < 1e-6 {
                // Too tight for a dash: a dot.
                p = Path { segs: vec![Seg::Line(at, at)], closed: false };
            }
            out.push(p);
        };
        let both = head.as_ref().map_or(0.0, |h| h.1) + tail.as_ref().map_or(0.0, |t| t.1) >= total - 1e-6;
        if both {
            // The whole path is one short stub: keep the longer end.
            let h = head.as_ref().map_or(-1.0, |h| h.1);
            let t = tail.as_ref().map_or(-1.0, |t| t.1);
            if h >= t { add(head, &path.segs, start, &mut out) } else { add(tail, &rev.segs, end, &mut out) }
        } else {
            add(head, &path.segs, start, &mut out);
            add(tail, &rev.segs, end, &mut out);
        }
    }
    Some(out)
}

/// Axis-aligned box.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct Bbox {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Bbox {
    pub fn empty() -> Bbox {
        Bbox { x: f64::INFINITY, y: f64::INFINITY, w: f64::NEG_INFINITY, h: f64::NEG_INFINITY }
    }
    pub fn is_empty(&self) -> bool {
        !self.x.is_finite()
    }
    pub fn add_pt(&mut self, p: Pt) {
        if self.is_empty() {
            *self = Bbox { x: p.x, y: p.y, w: 0.0, h: 0.0 };
            return;
        }
        let (x1, y1) = ((self.x + self.w).max(p.x), (self.y + self.h).max(p.y));
        self.x = self.x.min(p.x);
        self.y = self.y.min(p.y);
        self.w = x1 - self.x;
        self.h = y1 - self.y;
    }
    pub fn union(&mut self, o: Bbox) {
        if o.is_empty() {
            return;
        }
        self.add_pt(pt(o.x, o.y));
        self.add_pt(pt(o.x + o.w, o.y + o.h));
    }
    pub fn center(&self) -> Pt {
        pt(self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

impl Path {
    pub fn bbox(&self) -> Bbox {
        let mut b = Bbox::empty();
        for s in &self.segs {
            let n = if matches!(s, Seg::Line(..)) { 1 } else { 64 };
            for k in 0..=n {
                b.add_pt(s.at(k as f64 / n as f64));
            }
        }
        b
    }
}

/// Parses SVG path data into centerline paths. Supports M L H V C A Z (absolute
/// and relative). Arcs must be circular (rx is used for both radii).
pub fn parse_d(d: &str) -> Vec<Path> {
    #[derive(Debug)]
    enum Tok { Cmd(char), Num(f64) }
    let mut toks = vec![];
    let b = d.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i] as char;
        if c.is_ascii_alphabetic() {
            toks.push(Tok::Cmd(c));
            i += 1;
        } else if c == '-' || c == '+' || c == '.' || c.is_ascii_digit() {
            let start = i;
            i += 1;
            let mut dot = c == '.';
            while i < b.len() {
                let ch = b[i] as char;
                if ch.is_ascii_digit() { i += 1; }
                else if ch == '.' && !dot { dot = true; i += 1; }
                else { break; }
            }
            toks.push(Tok::Num(d[start..i].parse().unwrap_or(0.0)));
        } else {
            i += 1;
        }
    }

    let mut out: Vec<Path> = vec![];
    let mut cur = Path { segs: vec![], closed: false };
    let (mut p, mut start) = (pt(0.0, 0.0), pt(0.0, 0.0));
    let mut k = 0;
    let mut cmd = 'M';
    let flush = |cur: &mut Path, out: &mut Vec<Path>| {
        if !cur.segs.is_empty() {
            out.push(std::mem::replace(cur, Path { segs: vec![], closed: false }));
        }
    };
    while k < toks.len() {
        if let Tok::Cmd(c) = toks[k] {
            cmd = c;
            k += 1;
            if c == 'Z' || c == 'z' {
                if p.dist(start) > 1e-9 {
                    cur.segs.push(Seg::Line(p, start));
                }
                cur.closed = true;
                p = start;
                flush(&mut cur, &mut out);
                continue;
            }
        }
        let arity = match cmd.to_ascii_uppercase() { 'H' | 'V' => 1, 'A' => 7, 'C' => 6, _ => 2 };
        let nums: Vec<f64> = toks[k..].iter().take(arity).map_while(|t| match t { Tok::Num(n) => Some(*n), _ => None }).collect();
        if nums.len() < arity {
            k += nums.len().max(1);
            continue;
        }
        k += arity;
        let rel = cmd.is_ascii_lowercase();
        let base = if rel { p } else { pt(0.0, 0.0) };
        match cmd.to_ascii_uppercase() {
            'M' => {
                flush(&mut cur, &mut out);
                p = base.add(pt(nums[0], nums[1]));
                start = p;
                cmd = if rel { 'l' } else { 'L' };
            }
            'L' => {
                let q = base.add(pt(nums[0], nums[1]));
                cur.segs.push(Seg::Line(p, q));
                p = q;
            }
            'H' => {
                let q = pt(if rel { p.x + nums[0] } else { nums[0] }, p.y);
                cur.segs.push(Seg::Line(p, q));
                p = q;
            }
            'V' => {
                let q = pt(p.x, if rel { p.y + nums[0] } else { nums[0] });
                cur.segs.push(Seg::Line(p, q));
                p = q;
            }
            'C' => {
                let (c1, c2, q) = (base.add(pt(nums[0], nums[1])), base.add(pt(nums[2], nums[3])), base.add(pt(nums[4], nums[5])));
                cur.segs.push(Seg::Cubic(p, c1, c2, q));
                p = q;
            }
            'A' => {
                let q = base.add(pt(nums[5], nums[6]));
                if let Some(seg) = arc_from_endpoints(p, q, nums[0].abs(), nums[3] != 0.0, nums[4] != 0.0) {
                    cur.segs.push(seg);
                }
                p = q;
            }
            _ => {}
        }
    }
    flush(&mut cur, &mut out);
    out
}

/// SVG endpoint arc to a center arc (circular, no rotation).
fn arc_from_endpoints(p1: Pt, p2: Pt, r: f64, large: bool, sweep: bool) -> Option<Seg> {
    if p1.dist(p2) < 1e-9 || r < 1e-9 {
        return None;
    }
    let h = p1.sub(p2).mul(0.5);
    let mut r = r;
    let lambda = h.dot(h) / (r * r);
    if lambda > 1.0 {
        r *= lambda.sqrt();
    }
    let num = (r * r * r * r - r * r * h.y * h.y - r * r * h.x * h.x).max(0.0);
    let den = r * r * h.y * h.y + r * r * h.x * h.x;
    let mut coef = (num / den).sqrt();
    if large == sweep {
        coef = -coef;
    }
    let cp = pt(coef * h.y, -coef * h.x);
    let mid = p1.add(p2).mul(0.5);
    let c = cp.add(mid);
    let a1 = (h.y - cp.y).atan2(h.x - cp.x);
    let a2 = (-h.y - cp.y).atan2(-h.x - cp.x);
    let mut d = a2 - a1;
    if !sweep && d > 0.0 { d -= TAU; }
    if sweep && d < 0.0 { d += TAU; }
    Some(Seg::Arc { c, r, a0: a1, sweep: d })
}

/// Handles shorter than this (canvas px) are drawn as no handle at all.
const TINY_HANDLE: f64 = 0.2;

pub fn fmt(v: f64) -> String {
    let s = format!("{:.3}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

/// Union of polygon areas: the outline rings (outer edges and holes) of
/// the merged shape, with duplicate and straight-through points dropped.
pub fn union_outline(rings: &[Vec<Pt>]) -> Vec<Vec<Pt>> {
    use geo::{BooleanOps, Coord, LineString, MultiPolygon, Polygon};
    let poly = |r: &Vec<Pt>| Polygon::new(LineString::from(r.iter().map(|p| Coord { x: p.x, y: p.y }).collect::<Vec<_>>()), vec![]);
    let mut acc = MultiPolygon::<f64>(vec![]);
    for r in rings.iter().filter(|r| r.len() >= 3) {
        acc = acc.union(&poly(r));
    }
    let mut out = vec![];
    for p in &acc.0 {
        for ls in std::iter::once(p.exterior()).chain(p.interiors()) {
            let mut pts: Vec<Pt> = ls.0.iter().map(|c| pt(c.x, c.y)).collect();
            if pts.len() > 1 && pts[0].dist(pts[pts.len() - 1]) < 1e-9 {
                pts.pop();
            }
            let pts = tidy_ring(pts);
            if pts.len() >= 3 {
                out.push(pts);
            }
        }
    }
    out
}

/// Drops repeated points and points on a straight line between neighbours.
fn tidy_ring(mut pts: Vec<Pt>) -> Vec<Pt> {
    loop {
        let n = pts.len();
        if n < 3 {
            return pts;
        }
        let drop = (0..n).find(|&i| {
            let (a, p, b) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
            if p.dist(a) < 1e-6 {
                return true;
            }
            let (u, v) = (p.sub(a), b.sub(p));
            let cross = u.x * v.y - u.y * v.x;
            cross.abs() < 1e-9 * (u.len() * v.len()).max(1e-12) && u.dot(v) > 0.0
        });
        match drop {
            Some(i) => {
                pts.remove(i);
            }
            None => return pts,
        }
    }
}
