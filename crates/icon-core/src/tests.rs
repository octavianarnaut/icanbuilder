use super::*;
use geom::pt;

fn ws_with(prims: &[&str]) -> (Workspace, u32, Vec<u32>) {
    let mut w = Workspace::new();
    let a = w.artboards[0].id;
    let ids = prims.iter().map(|p| w.add_shape(a, p).unwrap()).collect();
    (w, a, ids)
}

const HEAD: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"#;

#[test]
fn artboards() {
    let mut w = Workspace::new();
    assert_eq!(w.artboards.len(), 1);
    w.add_artboard();
    assert_eq!(w.artboards[1].name, "Icon 2");
}

#[test]
fn base_primitives_use_lucide_defaults() {
    let (w, a, _) = ws_with(&["square"]);
    assert_eq!(w.export_svg(a).unwrap(), format!(r#"{HEAD}<rect x="3" y="3" width="18" height="18" rx="2"/></svg>"#));
    let (w, a, _) = ws_with(&["circle"]);
    assert_eq!(w.export_svg(a).unwrap(), format!(r#"{HEAD}<circle cx="12" cy="12" r="10"/></svg>"#));
}

#[test]
fn chevron_directions_are_quarter_turns() {
    let (mut w, a, ids) = ws_with(&["chevron"]);
    let svg = |w: &Workspace| w.export_svg(a).unwrap();
    assert!(svg(&w).contains(r#"d="M9 6L15 12L9 18""#), "{}", svg(&w)); // default: right
    w.set_direction(a, ids[0], 6).unwrap();
    assert!(svg(&w).contains(r#"d="M15 18L9 12L15 6""#), "{}", svg(&w)); // left
    w.set_direction(a, ids[0], 1).unwrap(); // diagonal not supported: back to default
    assert_eq!(w.artboards[0].shapes[0].direction, 2);
}

#[test]
fn arrow_has_diagonals() {
    let (mut w, a, ids) = ws_with(&["arrow"]);
    w.set_direction(a, ids[0], 1).unwrap();
    assert!(w.export_svg(a).unwrap().contains(r#"d="M7 17L17 7""#));
}

#[test]
fn size_steps_by_two_and_floors_at_minus_four() {
    let (mut w, a, ids) = ws_with(&["chevron"]);
    w.set_size(a, ids[0], -10).unwrap();
    assert_eq!(w.artboards[0].shapes[0].size, -4);
    // span 12 -> 8: the right-pointing chevron becomes 4 wide, 8 tall around the center
    assert!(w.export_svg(a).unwrap().contains(r#"d="M10 8L14 12L10 16""#), "{}", w.export_svg(a).unwrap());
    w.set_size(a, ids[0], 3).unwrap();
    assert_eq!(w.artboards[0].shapes[0].size, 4);
    w.set_size(a, ids[0], 99).unwrap();
    assert_eq!(w.artboards[0].shapes[0].size, 10); // capped at span 22
}

#[test]
fn moves_snap_to_grid() {
    let (mut w, a, ids) = ws_with(&["arrow"]);
    w.move_shape(a, ids[0], 2.4, -3.6).unwrap();
    let s = &w.artboards[0].shapes[0];
    assert_eq!((s.x, s.y), (2.0, -4.0));
}

#[test]
fn shape_on_top_cuts_gaps_in_shape_below() {
    let (mut w, a, ids) = ws_with(&["circle", "arrow"]);
    // Small arrow far inside the circle: no contact, circle stays a clean <circle>.
    w.set_size(a, ids[1], -4).unwrap();
    assert!(w.export_svg(a).unwrap().contains("<circle"));
    // Full-size arrow at the left edge crosses the circle: circle is cut into paths.
    w.set_size(a, ids[1], 0).unwrap();
    w.move_shape(a, ids[1], -6.0, 0.0).unwrap();
    let view = w.view();
    let circle = &view.artboards[0].shapes[0].elements;
    assert!(circle.iter().all(|e| matches!(e, Element::Path { .. })));
    assert!(!circle.is_empty());
    // The arrow on top is never cut.
    assert_eq!(view.artboards[0].shapes[1].elements.len(), 2);
}

#[test]
fn gap_leaves_exact_clearance() {
    let style = Style::default();
    let clearance = style.stroke_width + style.gap;
    let circle = geom::Path::circle(pt(12.0, 12.0), 10.0);
    let cutter = geom::Path::polyline(&[pt(0.0, 12.0), pt(24.0, 12.0)]);
    let pieces = geom::knockout(&circle, &cutter.segs, clearance).unwrap();
    assert_eq!(pieces.len(), 2, "a line through a circle makes two gaps");
    for p in &pieces {
        for s in &p.segs {
            for t in [0.0, 0.5, 1.0] {
                let d = cutter.segs[0].dist(s.at(t));
                assert!(d >= clearance - 1e-6, "kept point too close: {d}");
            }
        }
    }
    // Ends sit right at the clearance.
    let end = pieces[0].segs.last().unwrap().at(1.0);
    assert!((cutter.segs[0].dist(end) - clearance).abs() < 1e-6);
}

#[test]
fn corner_overlap_cuts_rounded_square() {
    let (mut w, a, ids) = ws_with(&["square", "chevron"]);
    w.move_shape(a, ids[1], -8.0, -8.0).unwrap();
    let view = w.view();
    let sq = &view.artboards[0].shapes[0].elements;
    assert!(matches!(sq[0], Element::Path { .. }), "square cut near its top-left corner");
}

#[test]
fn errors() {
    let (mut w, a, ids) = ws_with(&["circle"]);
    w.delete_shape(a, ids[0]).unwrap();
    assert!(w.artboards[0].shapes.is_empty());
    assert_eq!(w.add_shape(a, "nope"), Err(Error::NoPrimitive("nope".into())));
    assert_eq!(w.add_shape(999, "circle"), Err(Error::NoArtboard(999)));
}
