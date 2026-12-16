use super::*;
use geom::pt;

const HEAD: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"#;

/// One input straight into an output.
fn single(src: &str) -> (Project, u32, u32) {
    let mut p = Project::empty();
    let i = p.add_node(NodeKind::Input { source: src.into() }, 0.0, 0.0).unwrap();
    let o = p.add_node(NodeKind::Output, 0.0, 0.0).unwrap();
    let c = p.connect(i, o, 0).unwrap();
    (p, i, c)
}

/// base − cutter into an output.
fn subtract(base: &str, cutter: &str) -> (Project, [u32; 3], u32) {
    let mut p = Project::empty();
    let a = p.add_node(NodeKind::Input { source: base.into() }, 0.0, 0.0).unwrap();
    let b = p.add_node(NodeKind::Input { source: cutter.into() }, 0.0, 0.0).unwrap();
    let s = p.add_node(NodeKind::Subtract { gap: DEFAULT_GAP }, 0.0, 0.0).unwrap();
    let o = p.add_node(NodeKind::Output, 0.0, 0.0).unwrap();
    p.connect(a, s, 0).unwrap();
    p.connect(b, s, 1).unwrap();
    let c = p.connect(s, o, 0).unwrap();
    (p, [a, b, s], c)
}

#[test]
fn primitives_use_lucide_keylines() {
    let (p, _, c) = single("square");
    assert_eq!(p.export_svg(c).unwrap(), format!(r#"{HEAD}<rect x="3" y="3" width="18" height="18" rx="2"/></svg>"#));
    let (p, _, c) = single("circle");
    assert_eq!(p.export_svg(c).unwrap(), format!(r#"{HEAD}<circle cx="12" cy="12" r="10"/></svg>"#));
}

#[test]
fn every_source_parses_and_stays_in_the_live_area() {
    for src in library::PRIMITIVES {
        let b = src.bbox();
        assert!(!b.is_empty(), "{} is empty", src.id);
        assert!(b.x >= 1.9 && b.y >= 1.9 && b.x + b.w <= 22.1 && b.y + b.h <= 22.1, "{} out of bounds: {b:?}", src.id);
        let (p, _, c) = single(src.id);
        assert!(p.export_svg(c).unwrap().len() > HEAD.len(), "{} renders nothing", src.id);
    }
}

#[test]
fn arcs_parse_to_the_right_center() {
    let paths = geom::parse_d("M5 21a7 7 0 0 1 14 0");
    let Seg::Arc { c, r, sweep, .. } = paths[0].segs[0] else { panic!() };
    assert!((c.x - 12.0).abs() < 1e-9 && (c.y - 21.0).abs() < 1e-9 && (r - 7.0).abs() < 1e-9);
    assert!(sweep > 0.0);
    // Clockwise from the left goes over the top.
    assert!((paths[0].segs[0].at(0.5).y - 14.0).abs() < 1e-9);
}

#[test]
fn subtract_cuts_the_base_with_the_cutter() {
    let (mut p, [a, b, _], c) = subtract("folder", "plus");
    p.set_box(c, b, 14.0, 14.0, 8.0, 8.0).unwrap();
    let v = p.view();
    let folder = v.canvases[0].render.iter().find(|r| r.shape == a).unwrap();
    let Element::Path { d } = &folder.elements[0] else { panic!() };
    assert!(!d.ends_with('Z'), "folder got a gap: {d}");
    let plus = v.canvases[0].render.iter().find(|r| r.shape == b).unwrap();
    assert_eq!(plus.elements.len(), 2, "cutter stays whole");
    // Hiding the cutter on this canvas turns the cut off.
    p.set_hidden(c, b, true);
    assert_eq!(p.view().canvases[0].render.len(), 1);
}

#[test]
fn swapping_a_source_keeps_tweaks_on_every_canvas() {
    let mut p = Project::sample();
    let folder = p.nodes.iter().find(|n| n.name == "Folder").unwrap().id;
    let before: Vec<_> = p.view().canvases.iter().map(|c| c.boxes.iter().find(|b| b.node != folder).unwrap().bbox).collect();
    p.swap_source(folder, "file").unwrap();
    let v = p.view();
    assert_eq!(v.canvases.len(), 3);
    assert_eq!(v.canvases.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["file-plus", "file-check", "file-search"]);
    let after: Vec<_> = v.canvases.iter().map(|c| c.boxes.iter().find(|b| b.node != folder).unwrap().bbox).collect();
    assert_eq!(before, after, "badges stay where they were tweaked");
    assert_eq!(p.node(folder).unwrap().name, "File");
}

#[test]
fn each_output_connection_is_a_canvas() {
    let mut p = Project::sample();
    assert_eq!(p.view().canvases.len(), 3);
    let first = p.view().canvases[0].id;
    p.disconnect(first).unwrap();
    assert_eq!(p.view().canvases.len(), 2);
}

#[test]
fn connect_rules() {
    let (mut p, [a, _, s], _) = subtract("circle", "plus");
    assert_eq!(p.connect(s, a, 0), Err(Error::BadPort), "inputs take no inputs");
    assert_eq!(p.connect(a, s, 2), Err(Error::BadPort));
    let s2 = p.add_node(NodeKind::Union, 0.0, 0.0).unwrap();
    p.connect(s, s2, 0).unwrap();
    assert_eq!(p.connect(s2, s, 0), Err(Error::Cycle));
    // Connecting into a used port replaces the old connection.
    let n = p.edges.len();
    p.connect(a, s2, 0).unwrap();
    assert_eq!(p.edges.len(), n);
}

#[test]
fn moves_are_relative_to_the_canvas() {
    let (mut p, i, c) = single("circle");
    p.move_layers(c, &[i], 2.4, -3.6).unwrap();
    assert!(p.export_svg(c).unwrap().contains(r#"<circle cx="14" cy="8" r="10"/>"#));
    // At 48px the same tweak lands in the same relative spot.
    p.set_settings(Settings { size: 48.0, ..Settings::default() });
    assert!(p.export_svg(c).unwrap().contains(r#"<circle cx="28" cy="16" r="20"/>"#));
}

#[test]
fn resize_keeps_round_shapes_round_and_has_a_minimum() {
    let (mut p, i, c) = single("circle");
    p.set_box(c, i, 2.0, 2.0, 10.0, 4.0).unwrap();
    let b = p.view().canvases[0].boxes[0].bbox;
    assert!((b.w - b.h).abs() < 1e-9 && (b.w - 10.0).abs() < 1e-9);
    p.set_box(c, i, 2.0, 2.0, 0.1, 0.1).unwrap();
    let b = p.view().canvases[0].boxes[0].bbox;
    assert!((b.w - MIN_SIDE).abs() < 1e-9, "{b:?}");

    // Rects stretch freely and keep the family radius.
    let (mut p, i, c) = single("square");
    p.set_box(c, i, 2.0, 6.0, 20.0, 12.0).unwrap();
    assert!(p.export_svg(c).unwrap().contains(r#"<rect x="2" y="6" width="20" height="12" rx="2"/>"#));
}

#[test]
fn family_settings_apply_everywhere() {
    let (mut p, _, c) = single("square");
    p.set_settings(Settings { size: 16.0, stroke: 1.5, radius: 1.0, ..Settings::default() });
    let svg = p.export_svg(c).unwrap();
    assert!(svg.contains(r#"width="16" height="16" viewBox="0 0 16 16""#) && svg.contains(r#"stroke-width="1.5""#));
    assert!(svg.contains(r#"<rect x="2" y="2" width="12" height="12" rx="1"/>"#), "{svg}");
}

#[test]
fn gap_leaves_exact_clearance() {
    let clearance = 2.0 + DEFAULT_GAP;
    let circle = geom::Path::circle(pt(12.0, 12.0), 10.0);
    let cutter = geom::Path::polyline(&[pt(0.0, 12.0), pt(24.0, 12.0)]);
    let pieces = geom::knockout(&circle, &cutter.segs, clearance).unwrap();
    assert_eq!(pieces.len(), 2, "a line through a circle makes two gaps");
    for p in &pieces {
        for s in &p.segs {
            for t in [0.0, 0.5, 1.0] {
                assert!(cutter.segs[0].dist(s.at(t)) >= clearance - 1e-6);
            }
        }
    }
}

#[test]
fn api_undo_and_merge() {
    let mut app = api::App::default();
    let v = app.call("get_project", &serde_json::json!({})).unwrap();
    let canvas = v["view"]["canvases"][0]["id"].as_u64().unwrap();
    let node = v["view"]["canvases"][0]["boxes"][0]["node"].as_u64().unwrap();
    let mv = |m: bool| serde_json::json!({"canvas": canvas, "nodes": [node], "dx": 1, "dy": 0, "merge": m});
    app.call("move_layers", &mv(false)).unwrap();
    app.call("move_layers", &mv(true)).unwrap();
    app.call("move_layers", &mv(true)).unwrap();
    let after = app.project.clone();
    app.call("undo", &serde_json::json!({})).unwrap();
    assert_eq!(app.project, Project::sample(), "a drag undoes in one step");
    app.call("redo", &serde_json::json!({})).unwrap();
    assert_eq!(app.project, after);
    let saved = app.call("save", &serde_json::json!({})).unwrap();
    app.call("reset", &serde_json::json!({"empty": true})).unwrap();
    app.call("load", &serde_json::json!({"project": saved})).unwrap();
    assert_eq!(app.project, after);
}
