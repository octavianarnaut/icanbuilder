//! Prints an HTML page with every source and the sample family:
//! `cargo run -p icon-core --example gallery > gallery.html`
use icon_core::{library, NodeKind, Project};

fn main() {
    let mut html = String::from("<html><body style='background:#fff;display:flex;flex-wrap:wrap;gap:24px;font:12px system-ui;padding:24px'>");
    let mut add = |svg: String, caption: &str| {
        let big = svg.replacen(r#"width="24" height="24""#, r#"width="144" height="144" style="background:#f4f4f5""#, 1);
        html += &format!("<figure style='margin:0'>{big}<div style='display:flex;gap:8px;align-items:center;margin-top:6px'>{svg}<span>{caption}</span></div></figure>");
    };
    for src in library::PRIMITIVES {
        let mut p = Project::empty();
        let i = p.add_node(NodeKind::Input { source: src.id.into() }, 0.0, 0.0).unwrap();
        let o = p.add_node(NodeKind::Output, 0.0, 0.0).unwrap();
        let c = p.connect(i, o, 0).unwrap();
        add(p.export_svg(c).unwrap(), src.name);
    }
    let p = Project::sample();
    for c in p.view().canvases {
        add(c.svg, &c.name);
    }
    html += "</body></html>";
    println!("{html}");
}
