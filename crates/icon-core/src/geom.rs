//! Centerline geometry: lines and circular arcs, plus the knockout cut.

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
    fn dot(self, o: Pt) -> f64 { self.x * o.x + self.y * o.y }
    fn len(self) -> f64 { self.dot(self).sqrt() }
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
}

impl Seg {
    pub fn at(&self, t: f64) -> Pt {
        match *self {
            Seg::Line(a, b) => a.add(b.sub(a).mul(t)),
            Seg::Arc { c, r, a0, sweep } => {
                let a = a0 + sweep * t;
                pt(c.x + r * a.cos(), c.y + r * a.sin())
            }
        }
    }

    pub fn len(&self) -> f64 {
        match *self {
            Seg::Line(a, b) => a.dist(b),
            Seg::Arc { r, sweep, .. } => r * sweep.abs(),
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
        }
    }

    pub fn sub(&self, t0: f64, t1: f64) -> Seg {
        match *self {
            Seg::Line(..) => Seg::Line(self.at(t0), self.at(t1)),
            Seg::Arc { c, r, a0, sweep } => Seg::Arc { c, r, a0: a0 + sweep * t0, sweep: sweep * (t1 - t0) },
        }
    }

    pub fn transform(&self, f: impl Fn(Pt) -> Pt, scale: f64, quarters: u8) -> Seg {
        match *self {
            Seg::Line(a, b) => Seg::Line(f(a), f(b)),
            Seg::Arc { c, r, a0, sweep } => {
                Seg::Arc { c: f(c), r: r * scale, a0: a0 + PI / 2.0 * (quarters % 4) as f64, sweep }
            }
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
            }
        }
        if self.closed {
            d += "Z";
        }
        d
    }
}

fn min_dist(p: Pt, cutters: &[Seg]) -> f64 {
    cutters.iter().map(|s| s.dist(p)).fold(f64::INFINITY, f64::min)
}

/// Pieces shorter than this are dropped, so a gap never leaves a lone dot.
const MIN_PIECE: f64 = 2.0;
const STEP: f64 = 0.05;

/// Removes every part of `path` whose centerline is closer than `clearance`
/// to any cutter centerline. With round caps, `clearance = stroke + gap`
/// leaves exactly `gap` of empty space between the two strokes.
/// Returns `None` when nothing is removed.
pub fn knockout(path: &Path, cutters: &[Seg], clearance: f64) -> Option<Vec<Path>> {
    if cutters.is_empty() {
        return None;
    }
    let keep = |s: &Seg, t: f64| min_dist(s.at(t), cutters) >= clearance;
    let mut pieces: Vec<(usize, f64, f64)> = vec![];
    let mut cut = false;
    for (i, s) in path.segs.iter().enumerate() {
        let n = ((s.len() / STEP).ceil() as usize).max(8);
        let mut prev_t = 0.0;
        let mut prev_k = keep(s, 0.0);
        let mut start = if prev_k { Some(0.0) } else { None };
        cut |= !prev_k;
        for j in 1..=n {
            let t = j as f64 / n as f64;
            let k = keep(s, t);
            if k != prev_k {
                cut = true;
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
    if !cut {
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

    Some(
        chains
            .into_iter()
            .map(|c| Path { segs: c.iter().map(|&(i, a, b)| path.segs[i].sub(a, b)).collect(), closed: false })
            .filter(|p| p.len() >= MIN_PIECE)
            .collect(),
    )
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

/// Parses SVG path data into centerline paths. Supports M L H V A Z (absolute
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
        let arity = match cmd.to_ascii_uppercase() { 'H' | 'V' => 1, 'A' => 7, _ => 2 };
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

pub fn fmt(v: f64) -> String {
    let s = format!("{:.3}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}
