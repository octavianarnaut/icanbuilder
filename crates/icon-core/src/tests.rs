use super::*;
use geom::pt;

const HEAD: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"#;

fn ws_with(prims: &[&str]) -> (Workspace, u32, Vec<u32>) {
    let mut w = Workspace::new();
    let a = w.artboards[0].id;
    let ids = prims.iter().map(|p| w.add_shape(a, p).unwrap()).collect();
    (w, a, ids)
}

fn svg(w: &Workspace, a: u32) -> String {
    w.export_svg(a).unwrap()
}

#[test]
fn artboards() {
    let mut w = Workspace::new();
    assert_eq!(w.artboards.len(), 1);
    w.add_artboard();
    assert_eq!(w.artboards[1].name, "Icon 2");
    let id = w.artboards[1].id;
    w.rename_artboard(id, "  Weather ").unwrap();
    w.rename_artboard(id, "   ").unwrap(); // blank names are ignored
    assert_eq!(w.artboards[1].name, "Weather");
}

#[test]
fn base_primitives_use_lucide_defaults() {
    let (w, a, _) = ws_with(&["square"]);
    assert_eq!(svg(&w, a), format!(r#"{HEAD}<rect x="3" y="3" width="18" height="18" rx="2"/></svg>"#));
    let (w, a, _) = ws_with(&["circle"]);
    assert_eq!(svg(&w, a), format!(r#"{HEAD}<circle cx="12" cy="12" r="10"/></svg>"#));
}

#[test]
fn layer_names_count_up() {
    let (w, _, _) = ws_with(&["circle", "chevron", "circle"]);
    let names: Vec<_> = w.artboards[0].layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["Circle", "Chevron", "Circle 2"]);
}

#[test]
fn chevron_directions_are_quarter_turns() {
    let (mut w, a, ids) = ws_with(&["chevron"]);
    assert!(svg(&w, a).contains(r#"d="M9 6L15 12L9 18""#)); // default: right
    w.set_direction(a, ids[0], 6).unwrap();
    assert!(svg(&w, a).contains(r#"d="M15 18L9 12L15 6""#)); // left
    w.set_direction(a, ids[0], 1).unwrap(); // diagonal not supported
    assert!(svg(&w, a).contains(r#"d="M9 6L15 12L9 18""#));
}

#[test]
fn arrow_has_diagonals() {
    let (mut w, a, ids) = ws_with(&["arrow"]);
    w.set_direction(a, ids[0], 1).unwrap();
    assert!(svg(&w, a).contains(r#"d="M7 17L17 7""#));
}

#[test]
fn size_steps_by_two_and_floors_at_minus_four() {
    let (mut w, a, ids) = ws_with(&["chevron"]);
    w.set_size(a, ids[0], -10).unwrap();
    assert!(svg(&w, a).contains(r#"d="M10 8L14 12L10 16""#));
    w.set_size(a, ids[0], 99).unwrap();
    let LayerKind::Shape(s) = &w.artboards[0].layers[0].kind else { panic!() };
    assert_eq!(s.size, 10); // capped at span 22
}

#[test]
fn moves_snap_to_grid() {
    let (mut w, a, ids) = ws_with(&["arrow"]);
    w.move_layers(a, &ids, 2.4, -3.6).unwrap();
    let LayerKind::Shape(s) = &w.artboards[0].layers[0].kind else { panic!() };
    assert_eq!((s.x, s.y), (2.0, -4.0));
}

#[test]
fn loose_layers_never_cut_each_other() {
    let (mut w, a, ids) = ws_with(&["circle", "arrow"]);
    w.move_layers(a, &ids[1..], -6.0, 0.0).unwrap();
    assert!(svg(&w, a).contains("<circle"), "no Boolean, no gap");
}

#[test]
fn subtract_boolean_cuts_lower_with_upper() {
    let (mut w, a, ids) = ws_with(&["circle", "arrow"]);
    w.move_layers(a, &ids[1..], -6.0, 0.0).unwrap();
    let b = w.make_boolean(a, ids[1], ids[0]).unwrap(); // selection order doesn't matter
    let layers = &w.artboards[0].layers;
    assert_eq!(layers.len(), 1);
    assert_eq!(layers[0].id, b);
    let render = w.artboards[0].render(&w.style);
    let circle = render.iter().find(|r| r.shape == ids[0]).unwrap();
    assert!(circle.elements.iter().all(|e| matches!(e, Element::Path { .. })), "circle got gaps");
    let arrow = render.iter().find(|r| r.shape == ids[1]).unwrap();
    assert_eq!(arrow.elements.len(), 2, "cutter stays whole");

    // Swapping makes the circle the cutter: now the arrow is cut instead.
    w.swap_boolean(a, b).unwrap();
    assert!(svg(&w, a).contains("<circle"));

    // Hiding the cutter turns the cut off, like disabling a Boolean child.
    w.swap_boolean(a, b).unwrap();
    w.set_visible(a, ids[1], false).unwrap();
    assert!(svg(&w, a).contains("<circle") && !svg(&w, a).contains("<path"));

    // Releasing gives back the two untouched layers.
    w.set_visible(a, ids[1], true).unwrap();
    w.release_boolean(a, b).unwrap();
    assert_eq!(w.artboards[0].layers.iter().map(|l| l.id).collect::<Vec<_>>(), ids);
    assert!(svg(&w, a).contains("<circle"));
}

#[test]
fn gap_setting_changes_clearance() {
    let (mut w, a, ids) = ws_with(&["circle", "chevron"]);
    w.move_layers(a, &ids[1..], -5.0, 0.0).unwrap();
    let b = w.make_boolean(a, ids[0], ids[1]).unwrap();
    let path_len = |w: &Workspace| svg(w, a).len();
    w.set_boolean(a, b, BoolOp::Subtract, 0.0).unwrap();
    let small = path_len(&w);
    w.set_boolean(a, b, BoolOp::Subtract, 6.0).unwrap();
    assert_ne!(small, path_len(&w));
}

#[test]
fn nested_boolean_acts_as_one_operand() {
    // Two strokes cut a square together: (square − chevron) − arrow.
    let (mut w, a, ids) = ws_with(&["square", "chevron", "arrow"]);
    w.move_layers(a, &ids[1..2], -8.0, 0.0).unwrap();
    w.move_layers(a, &ids[2..3], 8.0, 0.0).unwrap();
    let inner = w.make_boolean(a, ids[0], ids[1]).unwrap();
    let outer = w.make_boolean(a, inner, ids[2]).unwrap();
    assert_eq!(w.artboards[0].layers.len(), 1);
    let render = w.artboards[0].render(&w.style);
    let square = render.iter().find(|r| r.shape == ids[0]).unwrap();
    assert!(square.elements.len() >= 2, "cut on both sides: {:?}", square.elements);

    // Moving the outer Boolean moves every shape in it once.
    w.move_layers(a, &[outer, ids[0]], 1.0, 0.0).unwrap();
    let Some(Layer { kind: LayerKind::Shape(s), .. }) = w.artboards[0].layer(ids[0]) else { panic!() };
    assert_eq!(s.x, 1.0);

    // A nested Boolean can't be released into a parent that would get three children.
    assert_eq!(w.release_boolean(a, inner), Err(Error::NotTopLevel(inner)));
}

#[test]
fn deleting_a_child_unwraps_its_boolean() {
    let (mut w, a, ids) = ws_with(&["circle", "arrow"]);
    w.make_boolean(a, ids[0], ids[1]).unwrap();
    w.delete_layer(a, ids[1]).unwrap();
    let layers = &w.artboards[0].layers;
    assert_eq!(layers.len(), 1);
    assert_eq!(layers[0].id, ids[0]);
}

#[test]
fn boolean_needs_two_top_level_layers() {
    let (mut w, a, ids) = ws_with(&["circle", "arrow", "square"]);
    assert_eq!(w.make_boolean(a, ids[0], ids[0]), Err(Error::NeedTwoTopLevel));
    w.make_boolean(a, ids[0], ids[1]).unwrap();
    assert_eq!(w.make_boolean(a, ids[0], ids[2]), Err(Error::NeedTwoTopLevel));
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
fn errors() {
    let (mut w, a, ids) = ws_with(&["circle"]);
    assert_eq!(w.add_shape(a, "nope"), Err(Error::NoPrimitive("nope".into())));
    assert_eq!(w.add_shape(999, "circle"), Err(Error::NoArtboard(999)));
    assert_eq!(w.swap_boolean(a, ids[0]), Err(Error::NotABoolean(ids[0])));
    w.delete_layer(a, ids[0]).unwrap();
    assert_eq!(w.delete_layer(a, ids[0]), Err(Error::NoLayer(ids[0])));
}
