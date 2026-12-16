//! Prints an HTML page of knockout scenarios: `cargo run -p icon-core --example gallery > gallery.html`
use icon_core::Workspace;

fn main() {
    // (primitives with (x, y, direction, size)), caption
    let cases: &[(&[(&str, f64, f64, u8, i32)], &str)] = &[
        (&[("circle", 0., 0., 0, 0), ("arrow", -6., 0., 2, 0)], "arrow over circle, left"),
        (&[("circle", 0., 0., 0, 0), ("arrow", 0., 0., 2, -4)], "small arrow inside: no gap"),
        (&[("square", 0., 0., 0, 0), ("chevron", -8., -8., 2, 0)], "chevron at top-left corner"),
        (&[("circle", 0., 0., 0, 0), ("chevron", 0., 0., 6, 8)], "big chevron left"),
        (&[("square", 0., 0., 0, 0), ("arrow", 4., -4., 1, 0)], "diagonal arrow out of square"),
        (&[("circle", 0., 0., 0, 0), ("two-way", 0., 0., 2, 4)], "two-way through circle"),
    ];
    let mut html = String::from("<html><body style='background:#fff;display:flex;flex-wrap:wrap;gap:24px;font:12px system-ui;padding:24px'>");
    for (shapes, caption) in cases {
        let mut w = Workspace::new();
        let a = w.artboards[0].id;
        let mut ids = vec![];
        for &(p, x, y, d, s) in shapes.iter() {
            let id = w.add_shape(a, p).unwrap();
            w.move_layers(a, &[id], x, y).unwrap();
            w.set_direction(a, id, d).unwrap();
            w.set_size(a, id, s).unwrap();
            ids.push(id);
        }
        // Each case is a Subtract Boolean: the second shape cuts the first.
        w.make_boolean(a, ids[0], ids[1]).unwrap();
        let svg = w.export_svg(a).unwrap();
        let big = svg.replacen(r#"width="24" height="24""#, r#"width="192" height="192" style="background:#f4f4f5""#, 1);
        html += &format!("<figure style='margin:0'>{big}<div style='display:flex;gap:8px;align-items:center;margin-top:6px'>{svg}<span>{caption}</span></div></figure>");
    }
    html += "</body></html>";
    println!("{html}");
}
