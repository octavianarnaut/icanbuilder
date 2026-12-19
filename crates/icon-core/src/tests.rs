use super::*;
use geom::pt;

const HEAD: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"#;

fn one() -> (Project, u32) {
    let mut p = Project::empty();
    let c = p.add_canvas(None);
    (p, c)
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Geom {
    Geom::Rect { x, y, w, h }
}

#[test]
fn a_new_file_is_an_empty_artboard() {
    let p = Project::empty();
    let v = p.view();
    assert!(v.canvases.is_empty() && v.nodes.is_empty() && v.assets.is_empty());
}

#[test]
fn icons_line_up_in_grid_order() {
    let mut p = Project::empty();
    let a = p.add_canvas(None);
    let b = p.add_canvas(None);
    let c = p.add_canvas(None);
    let v = p.view();
    assert_eq!(v.canvases[0].name, "Icon");
    assert_eq!(v.canvases[1].name, "Icon 2");
    assert_ne!(a, b);
    let order = |p: &Project| p.canvases.iter().filter(|c| !c.asset).map(|c| c.id).collect::<Vec<_>>();
    p.move_canvas_to(c, 0).unwrap();
    assert_eq!(order(&p), vec![c, a, b]);
    p.move_canvas_to(c, 9).unwrap();
    assert_eq!(order(&p), vec![a, b, c]);
    let d = p.duplicate_canvas(a).unwrap();
    assert_eq!(order(&p), vec![a, d, b, c]);
}

#[test]
fn free_placed_icons_become_a_grid_in_reading_order() {
    let old = serde_json::json!({
        "format": 2,
        "settings": {"size": 24.0, "stroke": 2.0, "linecap": "round", "linejoin": "round", "radius": 2.0, "color": "currentColor"},
        "canvases": [
            {"id": 1, "name": "B", "x": 40.0, "y": 0.0},
            {"id": 2, "name": "Asset", "x": 0.0, "y": 0.0, "asset": true},
            {"id": 3, "name": "C", "x": -30.0, "y": 60.0},
            {"id": 4, "name": "A", "x": 0.0, "y": 5.0},
            {"id": 5, "name": "D", "x": 10.0, "y": 61.0}
        ],
        "nodes": [], "edges": [], "next_id": 5
    });
    let mut v = old.clone();
    store::upgrade(&mut v);
    let p: Project = serde_json::from_value(v).unwrap();
    let names: Vec<&str> = p.canvases.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, vec!["A", "B", "C", "D", "Asset"]);
    assert_eq!(p.format, 3);
}

#[test]
fn every_drawn_shape_is_its_own_node() {
    let (mut p, c) = one();
    let r = p.add_shape(c, rect(3.0, 3.0, 18.0, 18.0)).unwrap();
    let e = p.add_shape(c, Geom::Ellipse { x: 2.0, y: 2.0, w: 20.0, h: 20.0 }).unwrap();
    assert!(p.edges.is_empty());
    assert_eq!(p.node(r).unwrap().name, "Rectangle");
    assert_eq!(p.node(e).unwrap().name, "Ellipse");
    assert_eq!(
        p.export_svg(c).unwrap(),
        format!(r#"{HEAD}<rect x="3" y="3" width="18" height="18" rx="2"/><circle cx="12" cy="12" r="10"/></svg>"#)
    );
}

#[test]
fn corner_radius_comes_from_the_family() {
    let (mut p, c) = one();
    p.add_shape(c, rect(3.0, 3.0, 18.0, 18.0)).unwrap();
    p.set_settings(Settings { radius: 4.0, ..Settings::default() });
    assert!(p.export_svg(c).unwrap().contains(r#"rx="4""#));
    p.set_settings(Settings { radius: 0.0, ..Settings::default() });
    assert!(!p.export_svg(c).unwrap().contains("rx="));
}

#[test]
fn polygon_fills_its_box() {
    let (mut p, c) = one();
    p.set_settings(Settings { radius: 0.0, ..Settings::default() });
    p.add_shape(c, Geom::Polygon { x: 4.0, y: 4.0, w: 16.0, h: 14.0, sides: 3 }).unwrap();
    let svg = p.export_svg(c).unwrap();
    assert!(svg.contains("M12 4L20 18L4 18L12 4Z"), "{svg}");
}

#[test]
fn rounded_triangle_stays_inside_its_box() {
    let (mut p, c) = one();
    let t = p.add_shape(c, Geom::Polygon { x: 4.0, y: 4.0, w: 16.0, h: 14.0, sides: 3 }).unwrap();
    let parts = p.leaf_parts(p.node(t).unwrap());
    let b = parts[0].bbox();
    assert!(b.x >= 3.99 && b.y >= 3.99 && b.x + b.w <= 20.01 && b.y + b.h <= 18.01, "{b:?}");
    assert!(b.y > 4.2, "top corner should be rounded: {b:?}");
}

#[test]
fn pen_paths_draw_lines_and_curves() {
    let (mut p, c) = one();
    let a = |x, y| Anchor { x, y, ix: 0.0, iy: 0.0, ox: 0.0, oy: 0.0 };
    let curve = Anchor { x: 12.0, y: 4.0, ix: -4.0, iy: 0.0, ox: 4.0, oy: 0.0 };
    p.add_shape(c, Geom::Path { points: vec![a(4.0, 12.0), curve, a(20.0, 12.0)], closed: false, round: false }).unwrap();
    let svg = p.export_svg(c).unwrap();
    assert!(svg.contains("M4 12C4 12 8 4 12 4C16 4 20 12 20 12"), "{svg}");
}

#[test]
fn ellipse_that_isnt_round_is_a_path() {
    let (mut p, c) = one();
    p.add_shape(c, Geom::Ellipse { x: 2.0, y: 6.0, w: 20.0, h: 12.0 }).unwrap();
    let svg = p.export_svg(c).unwrap();
    assert!(svg.contains("<path d=\"M12 6C"), "{svg}");
}

#[test]
fn subtract_cuts_the_base_with_the_cutter() {
    let (mut p, c) = one();
    let line = p.add_shape(c, Geom::Line { x1: 3.0, y1: 12.0, x2: 21.0, y2: 12.0 }).unwrap();
    let dot = p.add_shape(c, Geom::Ellipse { x: 10.0, y: 10.0, w: 4.0, h: 4.0 }).unwrap();
    let s = p.combine(&[line, dot], true).unwrap();
    assert!(p.node(s).unwrap().kind.is_subtract());
    let v = p.canvas_view(&p.canvases[0].clone());
    // The line is cut into two pieces around the dot, the dot stays whole.
    let line_items: Vec<_> = v.render.iter().filter(|i| i.shape == line).collect();
    assert_eq!(line_items[0].elements.len(), 2, "{:?}", v.render);
    // Gap: dot radius 2 + clearance (stroke 2 + gap 2) = 6 from the center.
    assert!(v.svg.contains("M3 12L6 12"), "{}", v.svg);
    assert!(v.svg.contains("M18 12L21 12"), "{}", v.svg);
    assert!(v.svg.contains(r#"<circle cx="12" cy="12" r="2"/>"#));
}

#[test]
fn bezier_cutters_and_bases_work() {
    let (mut p, c) = one();
    let base = p.add_shape(c, Geom::Ellipse { x: 2.0, y: 6.0, w: 20.0, h: 12.0 }).unwrap();
    let cut = p.add_shape(c, Geom::Line { x1: 12.0, y1: 0.0, x2: 12.0, y2: 24.0 }).unwrap();
    p.combine(&[base, cut], true).unwrap();
    let v = p.canvas_view(&p.canvases[0].clone());
    let pieces = &v.render.iter().find(|i| i.shape == base).unwrap().elements;
    assert_eq!(pieces.len(), 2, "{pieces:?}");
}

#[test]
fn nodes_only_connect_on_their_canvas() {
    let mut p = Project::empty();
    let a = p.add_canvas(None);
    let b = p.add_canvas(None);
    let r = p.add_shape(a, rect(3.0, 3.0, 18.0, 18.0)).unwrap();
    let u = p.add_op(b, NodeKind::union(), 0.0, 0.0).unwrap();
    assert_eq!(p.connect(r, u, 0), Err(Error::OtherCanvas));
}

#[test]
fn connections_dont_loop() {
    let (mut p, c) = one();
    let r = p.add_shape(c, rect(3.0, 3.0, 18.0, 18.0)).unwrap();
    let u1 = p.add_op(c, NodeKind::union(), 0.0, 0.0).unwrap();
    let u2 = p.add_op(c, NodeKind::union(), 0.0, 0.0).unwrap();
    p.connect(r, u1, 0).unwrap();
    p.connect(u1, u2, 0).unwrap();
    assert_eq!(p.connect(u2, u1, 1), Err(Error::Cycle));
}

#[test]
fn combining_many_subtracts_the_rest_from_the_bottom_one() {
    let (mut p, c) = one();
    let base = p.add_shape(c, rect(3.0, 3.0, 18.0, 18.0)).unwrap();
    let a = p.add_shape(c, Geom::Line { x1: 0.0, y1: 8.0, x2: 24.0, y2: 8.0 }).unwrap();
    let b = p.add_shape(c, Geom::Line { x1: 0.0, y1: 16.0, x2: 24.0, y2: 16.0 }).unwrap();
    let s = p.combine(&[b, a, base], true).unwrap();
    let base_in = p.edges.iter().find(|e| e.to == s && e.port == 0).unwrap();
    assert_eq!(base_in.from, base);
    assert_eq!(p.roots_on(c), vec![s]);
}

#[test]
fn moving_an_operation_moves_its_shapes() {
    let (mut p, c) = one();
    let a = p.add_shape(c, rect(3.0, 3.0, 8.0, 8.0)).unwrap();
    let b = p.add_shape(c, rect(13.0, 13.0, 8.0, 8.0)).unwrap();
    let u = p.combine(&[a, b], false).unwrap();
    p.move_shapes(&[u], 1.0, 2.0).unwrap();
    assert_eq!(p.node(a).unwrap().kind, NodeKind::Shape { geom: rect(4.0, 5.0, 8.0, 8.0) });
    assert_eq!(p.node(b).unwrap().kind, NodeKind::Shape { geom: rect(14.0, 15.0, 8.0, 8.0) });
}

#[test]
fn resizing_a_path_scales_its_handles() {
    let (mut p, c) = one();
    let pts = vec![
        Anchor { x: 0.0, y: 0.0, ix: 0.0, iy: 0.0, ox: 2.0, oy: 0.0 },
        Anchor { x: 10.0, y: 10.0, ix: 0.0, iy: -2.0, ox: 0.0, oy: 0.0 },
    ];
    let id = p.add_shape(c, Geom::Path { points: pts, closed: false, round: false }).unwrap();
    let NodeKind::Shape { geom } = &p.node(id).unwrap().kind else { panic!() };
    let b = geom.bbox();
    p.set_box(id, b.x, b.y, b.w * 2.0, b.h * 2.0).unwrap();
    let NodeKind::Shape { geom: Geom::Path { points, .. } } = &p.node(id).unwrap().kind else { panic!() };
    assert!((points[0].ox - 4.0).abs() < 1e-9 && (points[1].iy + 4.0).abs() < 1e-9, "{points:?}");
}

#[test]
fn canvas_size_scales_the_drawings() {
    let (mut p, c) = one();
    let r = p.add_shape(c, rect(3.0, 3.0, 18.0, 18.0)).unwrap();
    p.set_settings(Settings { size: 48.0, ..Settings::default() });
    assert_eq!(p.node(r).unwrap().kind, NodeKind::Shape { geom: rect(6.0, 6.0, 36.0, 36.0) });
}

#[test]
fn assets_save_a_whole_boolean_and_place_anywhere() {
    let mut p = Project::empty();
    let a = p.add_canvas(None);
    let b = p.add_canvas(None);
    let line = p.add_shape(a, Geom::Line { x1: 3.0, y1: 12.0, x2: 21.0, y2: 12.0 }).unwrap();
    let dot = p.add_shape(a, Geom::Ellipse { x: 10.0, y: 10.0, w: 4.0, h: 4.0 }).unwrap();
    let s = p.combine(&[line, dot], true).unwrap();
    p.rename_node(s, "Slider").unwrap();
    let before = p.export_svg(a).unwrap();
    let asset = p.save_asset(s, None).unwrap();
    // The drawing moved into the asset; an instance draws it in the same place.
    assert_eq!(p.export_svg(a).unwrap(), before);
    assert_eq!(p.node(s).unwrap().canvas, asset);
    let v = p.view();
    assert_eq!(v.assets[0].name, "Slider");
    assert!((v.assets[0].w - 18.0).abs() < 1e-6 && (v.assets[0].h - 4.0).abs() < 1e-6, "{:?}", v.assets[0]);
    assert!(!v.canvases.iter().find(|c| c.id == a).unwrap().asset && v.canvases.iter().find(|c| c.id == asset).unwrap().asset);
    let inst = p.place_asset(asset, b, 12.0, 12.0).unwrap();
    let svg = p.export_svg(b).unwrap();
    assert!(svg.contains("M3 12L6 12"), "{svg}");
    assert_eq!(p.view().assets[0].uses, 2);
    assert_eq!(p.view().assets[0].used_in, vec![a, b]);
    // Deleting the asset removes its placements.
    p.delete_asset(asset).unwrap();
    assert!(p.node(inst).is_err());
    assert!(p.roots_on(a).is_empty());
}

#[test]
fn editing_an_asset_updates_every_placement() {
    let mut p = Project::empty();
    let a = p.add_canvas(None);
    let b = p.add_canvas(None);
    let r = p.add_shape(a, rect(4.0, 6.0, 16.0, 12.0)).unwrap();
    let cut = p.add_shape(a, Geom::Line { x1: 4.0, y1: 10.0, x2: 20.0, y2: 10.0 }).unwrap();
    let s = p.combine(&[r, cut], true).unwrap();
    let asset = p.save_asset(s, Some("Folder")).unwrap();
    let i2 = p.place_asset(asset, b, 12.0, 12.0).unwrap();
    // The instance on b feeds a node, like any shape.
    let cl = p.add_op(b, NodeKind::cloner("linear", 24.0), 300.0, 0.0).unwrap();
    p.connect(i2, cl, 0).unwrap();
    let (sa, sb) = (p.export_svg(a).unwrap(), p.export_svg(b).unwrap());
    p.set_geom(r, rect(2.0, 5.0, 20.0, 14.0)).unwrap();
    assert_ne!(p.export_svg(a).unwrap(), sa);
    assert_ne!(p.export_svg(b).unwrap(), sb);
    // Family style reaches inside: a new radius rounds the asset's corners.
    let mut st = p.settings.clone();
    st.radius = 3.0;
    p.set_settings(st);
    assert!(p.export_svg(a).unwrap().contains("A3 3"), "{}", p.export_svg(a).unwrap());
}

#[test]
fn stretching_an_instance_refits_shapes_and_scales_paths() {
    let (mut p, c) = one();
    let host = p.add_canvas(None);
    let r = p.add_shape(c, rect(6.0, 6.0, 12.0, 12.0)).unwrap();
    let asset = p.save_asset(r, None).unwrap();
    let i = p.place_asset(asset, host, 12.0, 12.0).unwrap();
    p.set_box(i, 2.0, 8.0, 20.0, 8.0).unwrap();
    // Still a rectangle with the family radius, not a squashed one.
    let svg = p.export_svg(host).unwrap();
    assert!(svg.contains(r#"<rect x="2" y="8" width="20" height="8" rx="2"/>"#), "{svg}");
    // The asset itself keeps its shape.
    assert!(p.export_svg(c).unwrap().contains(r#"<rect x="6" y="6" width="12" height="12" rx="2"/>"#));
    // A pen path just scales.
    let pen = p.add_shape(asset, Geom::Path { points: vec![
        Anchor { x: 6.0, y: 6.0, ix: 0.0, iy: 0.0, ox: 0.0, oy: 0.0 },
        Anchor { x: 18.0, y: 18.0, ix: 0.0, iy: 0.0, ox: 0.0, oy: 0.0 },
    ], closed: false, round: false }).unwrap();
    let _ = pen;
    assert!(p.export_svg(host).unwrap().contains("M2 8L22 16"), "{}", p.export_svg(host).unwrap());
    // Turning works too.
    p.transform(&[i], Affine::rotate_about(pt(12.0, 12.0), 90f64.to_radians())).unwrap();
    let svg = p.export_svg(host).unwrap();
    assert!(svg.contains(r#"width="8" height="20""#), "{svg}");
}

#[test]
fn assets_nest_but_never_loop() {
    let (mut p, c) = one();
    let tab = p.add_shape(c, rect(4.0, 4.0, 6.0, 3.0)).unwrap();
    let tab_a = p.save_asset(tab, Some("Tab")).unwrap();
    let body = p.add_shape(c, rect(3.0, 7.0, 18.0, 12.0)).unwrap();
    let folder = p.save_asset(body, Some("Folder")).unwrap();
    // The tab goes inside the folder asset.
    p.place_asset(tab_a, folder, 7.0, 5.5).unwrap();
    let host = p.add_canvas(None);
    p.place_asset(folder, host, 12.0, 12.0).unwrap();
    let svg = p.export_svg(host).unwrap();
    assert_eq!(svg.matches("<rect").count(), 2, "{svg}");
    // Editing the tab shows through two levels.
    p.set_geom(tab, rect(4.0, 4.0, 8.0, 3.0)).unwrap();
    assert!(p.export_svg(host).unwrap().contains(r#"width="8""#));
    // The folder can't go inside the tab, nor inside itself.
    assert_eq!(p.place_asset(folder, tab_a, 12.0, 12.0), Err(Error::AssetLoop));
    assert_eq!(p.place_asset(folder, folder, 12.0, 12.0), Err(Error::AssetLoop));
    assert_eq!(p.view().assets.iter().find(|a| a.id == tab_a).unwrap().icons, vec![c, host]);
}

#[test]
fn detaching_an_instance_leaves_plain_editable_nodes() {
    let (mut p, c) = one();
    let a = p.add_shape(c, rect(3.0, 3.0, 8.0, 8.0)).unwrap();
    let b = p.add_shape(c, Geom::Ellipse { x: 13.0, y: 13.0, w: 8.0, h: 8.0 }).unwrap();
    let g = p.group(&[a, b]).unwrap();
    let asset = p.save_asset(g, Some("Pair")).unwrap();
    let inst = p.roots_on(c)[0];
    let cl = p.add_op(c, NodeKind::cloner("linear", 24.0), 300.0, 0.0).unwrap();
    p.connect(inst, cl, 0).unwrap();
    p.set_box(inst, 2.0, 2.0, 10.0, 10.0).unwrap();
    let before = p.export_svg(c).unwrap();
    let out = p.detach(inst).unwrap();
    assert_eq!(p.export_svg(c).unwrap(), before);
    assert!(p.edges.iter().any(|e| e.from == out && e.to == cl));
    assert!(p.node(inst).is_err());
    // The asset is untouched and editing it no longer changes this canvas.
    p.set_geom(a, rect(1.0, 1.0, 4.0, 4.0)).unwrap();
    assert_eq!(p.export_svg(c).unwrap(), before);
    assert_eq!(p.view().assets.iter().find(|x| x.id == asset).unwrap().uses, 0);
}

#[test]
fn old_frozen_assets_become_asset_canvases() {
    let old = serde_json::json!({
        "format": 2,
        "settings": {"size": 24.0, "stroke": 2.0, "linecap": "round", "linejoin": "round", "radius": 2.0, "color": "currentColor"},
        "canvases": [{"id": 1, "name": "Icon", "x": 0.0, "y": 0.0}],
        "nodes": [{"id": 3, "canvas": 1, "name": "Bar", "x": 20.0, "y": 20.0, "type": "instance", "asset": 2, "left": 3.0, "top": 11.0, "scale": 0.5}],
        "edges": [],
        "assets": [{"id": 2, "name": "Bar", "w": 18.0, "h": 4.0, "paths": ["M0 2L18 2", "M2 0A2 2 0 0 1 4 2"]}],
        "next_id": 3
    });
    let mut v = old.clone();
    store::upgrade(&mut v);
    let p: Project = serde_json::from_value(v).unwrap();
    let asset = p.canvases.iter().find(|c| c.id == 2).unwrap();
    assert!(asset.asset && asset.name == "Bar");
    assert_eq!(p.roots_on(2).len(), 2);
    // Same place as before: 18 wide at half size, from (3, 11).
    let svg = p.export_svg(1).unwrap();
    assert!(svg.contains("M3 12L12 12"), "{svg}");
    assert!(p.next_id >= 5);
}

#[test]
fn copies_keep_their_wiring() {
    let mut p = Project::empty();
    let a = p.add_canvas(None);
    let b = p.add_canvas(None);
    let line = p.add_shape(a, Geom::Line { x1: 3.0, y1: 12.0, x2: 21.0, y2: 12.0 }).unwrap();
    let dot = p.add_shape(a, Geom::Ellipse { x: 10.0, y: 10.0, w: 4.0, h: 4.0 }).unwrap();
    let s = p.combine(&[line, dot], true).unwrap();
    let out = p.copy_nodes(&[s], b, 0.0, 0.0, 0.0).unwrap();
    assert_eq!(out.len(), 1);
    assert_eq!(p.export_svg(a).unwrap(), p.export_svg(b).unwrap());
    assert_eq!(p.roots_on(b), out);
}

#[test]
fn deleting_a_canvas_removes_its_nodes() {
    let (mut p, c) = one();
    p.add_shape(c, rect(3.0, 3.0, 18.0, 18.0)).unwrap();
    p.delete_canvas(c).unwrap();
    assert!(p.nodes.is_empty());
}

#[test]
fn hidden_shapes_dont_draw() {
    let (mut p, c) = one();
    let r = p.add_shape(c, rect(3.0, 3.0, 18.0, 18.0)).unwrap();
    p.set_hidden(r, true);
    assert_eq!(p.export_svg(c).unwrap(), format!("{HEAD}</svg>"));
}

#[test]
fn arcs_parse_to_the_right_center() {
    let paths = geom::parse_d("M5 21a7 7 0 0 1 14 0");
    let Seg::Arc { c, r, sweep, .. } = paths[0].segs[0] else { panic!() };
    assert!((c.x - 12.0).abs() < 1e-9 && (c.y - 21.0).abs() < 1e-9 && (r - 7.0).abs() < 1e-9);
    assert!(sweep > 0.0);
}

#[test]
fn cubic_round_trips_through_path_data() {
    let path = Path { segs: vec![Seg::Cubic(pt(0.0, 0.0), pt(4.0, 0.0), pt(8.0, 4.0), pt(8.0, 8.0))], closed: false };
    let back = geom::parse_d(&path.to_d());
    assert_eq!(back[0], path);
}

#[test]
fn files_save_rename_and_switch() {
    let dir = std::env::temp_dir().join(format!("icon-builder-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut w = store::Workspace::open(dir.clone());
    assert_eq!(w.current, "Untitled");
    w.call("add_canvas", &serde_json::json!({})).unwrap();
    w.call("rename_file", &serde_json::json!({"to": "Heroicons"})).unwrap();
    w.call("new_file", &serde_json::json!({})).unwrap();
    assert_eq!(w.current, "Untitled");
    assert!(w.app.project.canvases.is_empty());
    let list = w.list();
    let names: Vec<&str> = list["files"].as_array().unwrap().iter().map(|f| f["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"Heroicons") && names.contains(&"Untitled"));
    w.call("open_file", &serde_json::json!({"name": "Heroicons"})).unwrap();
    assert_eq!(w.app.project.canvases.len(), 1);
    // Reopening the folder brings back the last file.
    let w2 = store::Workspace::open(dir.clone());
    assert_eq!(w2.current, "Heroicons");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cloner_linear_with_occlusion_makes_the_duplicate_icon() {
    let (mut p, c) = one();
    p.set_settings(Settings { radius: 0.0, ..Settings::default() });
    let r = p.add_shape(c, rect(4.0, 4.0, 12.0, 12.0)).unwrap();
    let cl = p.add_op(c, NodeKind::cloner("linear", 24.0), 0.0, 0.0).unwrap();
    p.connect(r, cl, 0).unwrap();
    // Without occlusion: two plain squares, 4 px apart.
    let NodeKind::Cloner { .. } = p.node(cl).unwrap().kind else { panic!() };
    let svg = p.export_svg(c).unwrap();
    assert!(svg.contains(r#"<rect x="4" y="4" width="12" height="12"/><rect x="8" y="8" width="12" height="12"/>"#), "{svg}");
    let mut k = p.node(cl).unwrap().kind.clone();
    if let NodeKind::Cloner { occlude, .. } = &mut k { *occlude = true; }
    p.set_kind(cl, k).unwrap();
    let v = p.canvas_view(&p.canvases[0].clone());
    let all: Vec<_> = v.render.iter().flat_map(|i| i.elements.clone()).collect();
    // The front square is whole; the back one loses the part under the front one.
    assert!(all.contains(&Element::Rect { x: 8.0, y: 8.0, w: 12.0, h: 12.0, rx: 0.0 }), "{all:?}");
    let back: Vec<_> = all.iter().filter(|e| matches!(e, Element::Path { .. })).collect();
    assert!(!back.is_empty());
    for e in back {
        let Element::Path { d } = e else { unreachable!() };
        for path in geom::parse_d(d) {
            for s in &path.segs {
                let m = s.at(0.5);
                assert!(!(m.x > 7.0 && m.y > 7.0), "back copy shows inside the front one: {d}");
            }
        }
    }
}

#[test]
fn cloner_radial_turns_copies_around_the_center() {
    let (mut p, c) = one();
    let ray = p.add_shape(c, Geom::Line { x1: 12.0, y1: 2.0, x2: 12.0, y2: 4.0 }).unwrap();
    let cl = p.add_op(c, NodeKind::cloner("radial", 24.0), 0.0, 0.0).unwrap();
    p.connect(ray, cl, 0).unwrap();
    let svg = p.export_svg(c).unwrap();
    assert_eq!(svg.matches("<path").count(), 8, "{svg}");
    assert!(svg.contains("M22 12L20 12"), "{svg}");
}

#[test]
fn cloner_grid_makes_rows_and_columns() {
    let (mut p, c) = one();
    let r = p.add_shape(c, rect(3.0, 3.0, 7.0, 7.0)).unwrap();
    let cl = p.add_op(c, NodeKind::cloner("grid", 24.0), 0.0, 0.0).unwrap();
    p.connect(r, cl, 0).unwrap();
    let svg = p.export_svg(c).unwrap();
    assert_eq!(svg.matches("<rect").count(), 4, "{svg}");
}

#[test]
fn isometric_top_turns_a_square_into_a_rhombus() {
    let (mut p, c) = one();
    p.set_settings(Settings { radius: 0.0, ..Settings::default() });
    let r = p.add_shape(c, rect(4.0, 4.0, 16.0, 16.0)).unwrap();
    let iso = p.add_op(c, NodeKind::Isometric { face: "top".into(), angle: 30.0 }, 0.0, 0.0).unwrap();
    p.connect(r, iso, 0).unwrap();
    let v = p.canvas_view(&p.canvases[0].clone());
    let b = v.boxes.iter().find(|b| b.node == iso).unwrap().bbox;
    assert!((b.w - 16.0).abs() < 1e-6, "{b:?}");
    assert!((b.h - 16.0 * (30f64).to_radians().tan()).abs() < 1e-6, "{b:?}");
    assert!((b.center().x - 12.0).abs() < 1e-6 && (b.center().y - 12.0).abs() < 1e-6);
}

#[test]
fn early_subtract_and_union_files_still_open() {
    let dir = std::env::temp_dir().join(format!("icon-builder-migrate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut p = Project::empty();
    let c = p.add_canvas(None);
    let a = p.add_shape(c, rect(3.0, 3.0, 8.0, 8.0)).unwrap();
    let b = p.add_shape(c, rect(9.0, 9.0, 8.0, 8.0)).unwrap();
    let s = p.combine(&[a, b], true).unwrap();
    let mut json = serde_json::to_value(&p).unwrap();
    for n in json["nodes"].as_array_mut().unwrap() {
        if n["id"] == s {
            n.as_object_mut().unwrap().remove("op");
            n["type"] = serde_json::json!("subtract");
        }
    }
    std::fs::write(dir.join("Old.iconfamily"), json.to_string()).unwrap();
    let w = store::Workspace::open(dir.clone());
    assert_eq!(w.current, "Old");
    assert!(w.app.project.node(s).unwrap().kind.is_subtract());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn group_bundles_shapes_and_ungroups() {
    let mut p = Project::empty();
    let c = p.add_canvas(None);
    let bars: Vec<u32> = (0..3)
        .map(|i| p.add_shape(c, Geom::Line { x1: 4.0, y1: 6.0 + 6.0 * i as f64, x2: 20.0, y2: 6.0 + 6.0 * i as f64 }).unwrap())
        .collect();
    let dot = p.add_shape(c, Geom::Ellipse { x: 10.0, y: 10.0, w: 4.0, h: 4.0 }).unwrap();
    let g = p.group(&bars).unwrap();
    assert_eq!(p.inputs_of(g), bars);
    assert!(p.is_root(g));
    // Drawn exactly as before.
    let v = p.canvas_view(&p.canvases[0]);
    assert_eq!(v.layers.len(), 2);
    // One wire subtracts the dot from all three bars.
    let s = p.combine(&[g, dot], true).unwrap();
    assert_eq!(p.inputs_of(s), vec![g, dot]);
    let pieces = p.resolve(&p.eval(s, 0).unwrap(), false);
    assert!(pieces.len() > 4, "the middle bar is cut in two");
    // A group inside the group.
    let inner = p.group(&bars[..2]).unwrap();
    assert_eq!(p.inputs_of(g), vec![inner, bars[2]]);
    assert_eq!(p.inputs_of(inner), bars[..2].to_vec());
    // Ungrouping puts the members back in its place.
    assert_eq!(p.ungroup(inner).unwrap(), bars[..2].to_vec());
    assert_eq!(p.inputs_of(g), bars);
    // A group feeding a two-input node can't spill three members into it.
    assert!(p.ungroup(g).is_err());
    p.delete_nodes(&[s]);
    let kids = p.ungroup(g).unwrap();
    assert_eq!(kids, bars);
    assert!(bars.iter().all(|b| p.is_root(*b)));
    // Saved as an asset, a group keeps all its members.
    let g2 = p.group(&bars).unwrap();
    let a = p.save_asset(g2, None).unwrap();
    assert_eq!(p.subtree(&p.roots_on(a)).len(), 4);
}

#[test]
fn wiring_into_a_group_appends_and_disconnect_closes_the_hole() {
    let mut p = Project::empty();
    let c = p.add_canvas(None);
    let a = p.add_shape(c, Geom::Rect { x: 2.0, y: 2.0, w: 6.0, h: 6.0 }).unwrap();
    let b = p.add_shape(c, Geom::Rect { x: 12.0, y: 2.0, w: 6.0, h: 6.0 }).unwrap();
    let d = p.add_shape(c, Geom::Rect { x: 2.0, y: 12.0, w: 6.0, h: 6.0 }).unwrap();
    let g = p.add_op(c, NodeKind::Group { open: true }, 300.0, 0.0).unwrap();
    p.connect(a, g, 0).unwrap();
    p.connect(b, g, 99).unwrap();
    p.connect(d, g, 1).unwrap();
    assert_eq!(p.inputs_of(g), vec![a, d, b]);
    let e = p.edges.iter().find(|e| e.from == d).unwrap().id;
    p.disconnect(e).unwrap();
    assert_eq!(p.inputs_of(g), vec![a, b]);
    assert_eq!(p.edges.iter().filter(|e| e.to == g).map(|e| e.port).collect::<Vec<_>>().len(), 2);
    assert!(p.edges.iter().filter(|e| e.to == g).all(|e| e.port < 2));
}

#[test]
fn cloner_reverse_puts_the_first_copy_in_front() {
    let (mut p, c) = one();
    let r = p.add_shape(c, rect(4.0, 4.0, 10.0, 10.0)).unwrap();
    let cl = p.add_op(c, NodeKind::cloner("linear", 24.0), 300.0, 0.0).unwrap();
    p.connect(r, cl, 0).unwrap();
    let mut k = p.node(cl).unwrap().kind.clone();
    if let NodeKind::Cloner { occlude, dx, dy, count, .. } = &mut k {
        *occlude = true;
        *dx = 5.0;
        *dy = 5.0;
        *count = 2;
    }
    p.set_kind(cl, k.clone()).unwrap();
    let front = |p: &Project| {
        let pieces = p.resolve(&p.eval(cl, 0).unwrap(), false);
        // The copy drawn whole (a clean closed rect) is the front one.
        pieces.iter().filter(|x| x.path.closed).map(|x| x.path.bbox().x).collect::<Vec<_>>()
    };
    assert_eq!(front(&p), vec![9.0]);
    if let NodeKind::Cloner { reverse, .. } = &mut k {
        *reverse = true;
    }
    p.set_kind(cl, k).unwrap();
    assert_eq!(front(&p), vec![4.0]);
}

fn set_bool(p: &mut Project, id: u32, f: impl FnOnce(&mut NodeKind)) {
    let mut k = p.node(id).unwrap().kind.clone();
    f(&mut k);
    p.set_kind(id, k).unwrap();
}

/// The "controls" row: a bar with a ring knob near its left end.
fn controls() -> (Project, u32) {
    let (mut p, c) = one();
    let bar = p.add_shape(c, Geom::Line { x1: 4.0, y1: 12.0, x2: 20.0, y2: 12.0 }).unwrap();
    let ring = p.add_shape(c, Geom::Ellipse { x: 6.5, y: 10.0, w: 4.0, h: 4.0 }).unwrap();
    let s = p.combine(&[bar, ring], true).unwrap();
    (p, s)
}

fn bar_pieces(p: &Project, s: u32) -> Vec<(f64, f64)> {
    let mut v: Vec<(f64, f64)> = p
        .resolve(&p.eval(s, 0).unwrap(), false)
        .iter()
        .filter(|x| !x.path.closed)
        .map(|x| {
            let b = x.path.bbox();
            ((b.x * 100.0).round() / 100.0, ((b.x + b.w) * 100.0).round() / 100.0)
        })
        .collect();
    v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    v
}

#[test]
fn subtract_keeps_a_stub_by_squeezing_the_gap() {
    let (mut p, s) = controls();
    // Kept: the left end survives as a dot 0.5 px clear of the ring.
    assert_eq!(bar_pieces(&p, s), vec![(4.0, 4.0), (14.5, 20.0)]);
    set_bool(&mut p, s, |k| if let NodeKind::Boolean { stubs, .. } = k { *stubs = false });
    assert_eq!(bar_pieces(&p, s), vec![(14.5, 20.0)]);
}

#[test]
fn subtract_gap_per_side_joins_where_it_is_zero() {
    let (mut p, s) = controls();
    set_bool(&mut p, s, |k| {
        if let NodeKind::Boolean { linked, sides, stubs, .. } = k {
            *linked = false;
            *sides = [1.0, 0.0, 1.0, 1.0];
            *stubs = false;
        }
    });
    // Nothing cut to the right of the ring: the bar runs into it.
    let v = bar_pieces(&p, s);
    assert_eq!(v.len(), 1);
    assert!(v[0].0 <= 10.5 && v[0].1 == 20.0, "{v:?}");
}

#[test]
fn subtract_hollow_clears_the_inside_of_closed_cutters() {
    let (mut p, c) = one();
    let ray = p.add_shape(c, Geom::Line { x1: 12.0, y1: 2.0, x2: 12.0, y2: 22.0 }).unwrap();
    let sun = p.add_shape(c, Geom::Ellipse { x: 6.0, y: 6.0, w: 12.0, h: 12.0 }).unwrap();
    let s = p.combine(&[ray, sun], true).unwrap();
    let count = |p: &Project| p.resolve(&p.eval(s, 0).unwrap(), false).iter().filter(|x| !x.path.closed).count();
    assert_eq!(count(&p), 3, "two rays and the bit inside");
    set_bool(&mut p, s, |k| if let NodeKind::Boolean { hollow, .. } = k { *hollow = true });
    assert_eq!(count(&p), 2);
}

#[test]
fn union_as_outline_merges_areas_and_rounds_the_result() {
    let (mut p, c) = one();
    let body = p.add_shape(c, rect(6.0, 10.0, 12.0, 11.0)).unwrap();
    let pts = [(12.0, 2.0), (3.0, 10.0), (21.0, 10.0)];
    let roof = p
        .add_shape(c, Geom::Path { points: pts.iter().map(|&(x, y)| Anchor { x, y, ix: 0.0, iy: 0.0, ox: 0.0, oy: 0.0 }).collect(), closed: true, round: false })
        .unwrap();
    let u = p.combine(&[body, roof], false).unwrap();
    set_bool(&mut p, u, |k| if let NodeKind::Boolean { outline, .. } = k { *outline = true });
    let pieces = p.resolve(&p.eval(u, 0).unwrap(), false);
    assert_eq!(pieces.len(), 1, "one outline");
    let ring = pieces[0].corners.clone().unwrap();
    // Roof apex, two eaves, two inner corners where roof meets body, two feet.
    assert_eq!(ring.len(), 7, "{ring:?}");
    assert!(!ring.iter().any(|q| (q.y - 10.0).abs() < 1e-6 && q.x > 6.5 && q.x < 17.5), "no line across the middle");
    let b = pieces[0].path.bbox();
    assert!(b.x > 3.0 && b.x < 5.0 && (b.y + b.h - 21.0).abs() < 1e-6, "{b:?}");
}

#[test]
fn symmetry_mirrors_its_input_live() {
    let (mut p, c) = one();
    let r = p.add_shape(c, rect(3.0, 4.0, 6.0, 5.0)).unwrap();
    let s = p.add_op(c, NodeKind::Symmetry { mode: "left-right".into(), around: "canvas".into(), cx: 12.0, cy: 12.0 }, 300.0, 0.0).unwrap();
    p.connect(r, s, 0).unwrap();
    let boxes = |p: &Project| {
        let mut v: Vec<(f64, f64, f64, f64)> = p
            .resolve(&p.eval(s, 0).unwrap(), false)
            .iter()
            .map(|x| {
                let b = x.path.bbox();
                let q = |v: f64| (v * 1000.0).round() / 1000.0;
                (q(b.x), q(b.y), q(b.w), q(b.h))
            })
            .collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v
    };
    assert_eq!(boxes(&p), vec![(3.0, 4.0, 6.0, 5.0), (15.0, 4.0, 6.0, 5.0)]);
    // Arcs stay arcs (rounded corners mirror exactly).
    let pieces = p.resolve(&p.eval(s, 0).unwrap(), false);
    assert!(pieces[1].path.segs.iter().any(|x| matches!(x, Seg::Arc { .. })));
    // Editing the original moves the mirror the other way.
    p.move_shapes(&[r], 1.0, 0.0).unwrap();
    assert_eq!(boxes(&p), vec![(4.0, 4.0, 6.0, 5.0), (14.0, 4.0, 6.0, 5.0)]);
    // Both axes: four quadrants.
    let mut k = p.node(s).unwrap().kind.clone();
    if let NodeKind::Symmetry { mode, .. } = &mut k { *mode = "both".into(); }
    p.set_kind(s, k).unwrap();
    assert_eq!(boxes(&p).len(), 4);
    assert!(boxes(&p).contains(&(14.0, 15.0, 6.0, 5.0)));
}

#[test]
fn isometric_faces_from_equal_squares_close_into_a_cube() {
    let (mut p, c) = one();
    let corners = |p: &mut Project, face: &str| {
        let r = p.add_shape(c, rect(6.5, 6.5, 11.0, 11.0)).unwrap();
        let iso = p.add_op(c, NodeKind::Isometric { face: face.into(), angle: 30.0 }, 300.0, 0.0).unwrap();
        p.connect(r, iso, 0).unwrap();
        let pieces = p.resolve(&p.eval(iso, 0).unwrap(), false);
        pieces[0].corners.clone().unwrap()
    };
    let top = corners(&mut p, "top");
    let left = corners(&mut p, "left");
    let right = corners(&mut p, "right");
    let len = |a: Pt, b: Pt| (a.dist(b) * 1000.0).round() / 1000.0;
    // Every edge of every face has the same length.
    let e = len(top[0], top[1]);
    for f in [&top, &left, &right] {
        for i in 0..4 {
            assert_eq!(len(f[i], f[(i + 1) % 4]), e, "{f:?}");
        }
    }
    // Shared corners: the faces meet edge to edge.
    let has = |f: &Vec<Pt>, q: Pt| f.iter().any(|x| x.dist(q) < 1e-6);
    let shared = |a: &Vec<Pt>, b: &Vec<Pt>| a.iter().filter(|q| has(b, **q)).count();
    assert_eq!(shared(&top, &left), 2);
    assert_eq!(shared(&top, &right), 2);
    assert_eq!(shared(&left, &right), 2);
}

#[test]
fn tiny_end_handles_are_written_as_none() {
    let p = Path {
        segs: vec![Seg::Cubic(pt(11.0, 9.4), pt(11.001, 9.39), pt(6.0, 16.0), pt(11.0, 21.1)), Seg::Cubic(pt(11.0, 21.1), pt(12.0, 22.0), pt(15.05, 20.0), pt(15.0, 20.0))],
        closed: false,
    };
    assert_eq!(p.to_d(), "M11 9.4C11 9.4 6 16 11 21.1C12 22 15 20 15 20");
}

fn drawn(p: &Project, id: u32) -> Vec<Pt> {
    // Sample points along everything a node draws.
    p.resolve(&p.eval(id, 0).unwrap(), false)
        .iter()
        .flat_map(|x| x.path.segs.iter().flat_map(|s| (0..=4).map(move |k| s.at(k as f64 / 4.0))).collect::<Vec<_>>())
        .collect()
}

fn same_points(a: &[Pt], b: &[Pt]) -> bool {
    a.iter().all(|p| b.iter().any(|q| p.dist(*q) < 1e-3)) && b.iter().all(|p| a.iter().any(|q| p.dist(*q) < 1e-3))
}

#[test]
fn transform_scales_and_turns_shapes_in_place() {
    let (mut p, c) = one();
    let r = p.add_shape(c, rect(4.0, 4.0, 8.0, 6.0)).unwrap();
    // Twice as big about (4, 4): still a rectangle.
    p.transform(&[r], Affine { a: 2.0, b: 0.0, c: 0.0, d: 2.0, e: -4.0, f: -4.0 }).unwrap();
    assert!(matches!(p.node(r).unwrap().kind, NodeKind::Shape { geom: Geom::Rect { x: 4.0, y: 4.0, w: 16.0, h: 12.0 } }));
    // A 30° turn makes it a path that keeps the family's rounded corners.
    p.transform(&[r], Affine::rotate_about(pt(12.0, 10.0), 30f64.to_radians())).unwrap();
    match &p.node(r).unwrap().kind {
        NodeKind::Shape { geom: Geom::Path { points, closed: true, round: true } } => assert_eq!(points.len(), 4),
        k => panic!("{k:?}"),
    }
    let pieces = p.resolve(&p.eval(r, 0).unwrap(), false);
    assert!(pieces[0].path.segs.iter().any(|s| matches!(s, Seg::Arc { .. })));
}

#[test]
fn transforming_a_composition_moves_its_whole_drawing() {
    let (mut p, c) = one();
    // Corner radius and gaps stay the family's size, so leave them out here.
    p.settings.radius = 0.0;
    let r = p.add_shape(c, rect(6.5, 6.5, 11.0, 11.0)).unwrap();
    let iso = p.add_op(c, NodeKind::Isometric { face: "top".into(), angle: 30.0 }, 300.0, 0.0).unwrap();
    p.connect(r, iso, 0).unwrap();
    let cl = p.add_op(c, NodeKind::cloner("linear", 24.0), 500.0, 0.0).unwrap();
    p.connect(iso, cl, 0).unwrap();
    let mut k = p.node(cl).unwrap().kind.clone();
    if let NodeKind::Cloner { occlude, .. } = &mut k { *occlude = false; }
    p.set_kind(cl, k).unwrap();
    for m in [
        Affine { a: 1.5, b: 0.0, c: 0.0, d: 1.5, e: -6.0, f: -6.0 },
        Affine { a: 0.5, b: 0.0, c: 0.0, d: 1.0, e: 6.0, f: 0.0 },
        Affine::rotate_about(pt(12.0, 12.0), 40f64.to_radians()),
    ] {
        let before: Vec<Pt> = drawn(&p, cl).iter().map(|q| m.apply(*q)).collect();
        p.transform(&[cl], m).unwrap();
        assert!(same_points(&before, &drawn(&p, cl)), "{m:?}");
    }
}

#[test]
fn swapping_a_shape_keeps_its_wiring() {
    let (mut p, c) = one();
    let r = p.add_shape(c, rect(4.0, 4.0, 8.0, 6.0)).unwrap();
    let cl = p.add_op(c, NodeKind::cloner("linear", 24.0), 300.0, 0.0).unwrap();
    p.connect(r, cl, 0).unwrap();
    p.swap_shape(r, "ellipse", None).unwrap();
    let n = p.node(r).unwrap();
    assert!(matches!(n.kind, NodeKind::Shape { geom: Geom::Ellipse { x: 4.0, y: 4.0, w: 8.0, h: 6.0 } }));
    assert_eq!(n.name, "Ellipse");
    assert!(p.edges.iter().any(|e| e.from == r && e.to == cl));
}

#[test]
fn many_instances_stay_quick() {
    let (mut p, c) = one();
    let tab = p.add_shape(c, rect(4.0, 4.0, 6.0, 3.0)).unwrap();
    let tab_a = p.save_asset(tab, Some("Tab")).unwrap();
    let body = p.add_shape(c, rect(3.0, 7.0, 18.0, 12.0)).unwrap();
    let line = p.add_shape(c, Geom::Line { x1: 3.0, y1: 10.0, x2: 21.0, y2: 10.0 }).unwrap();
    let s = p.combine(&[body, line], true).unwrap();
    let folder = p.save_asset(s, Some("Folder")).unwrap();
    p.place_asset(tab_a, folder, 7.0, 5.5).unwrap();
    for _ in 0..40 {
        let h = p.add_canvas(None);
        let i = p.place_asset(folder, h, 12.0, 12.0).unwrap();
        let x = p.add_shape(h, Geom::Ellipse { x: 14.0, y: 12.0, w: 6.0, h: 6.0 }).unwrap();
        p.combine(&[i, x], true).unwrap();
    }
    let t = std::time::Instant::now();
    let _ = p.view();
    eprintln!("view took {:?}", t.elapsed());
}
