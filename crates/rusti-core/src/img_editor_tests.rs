//! Tests for v0.4.4a pure SVG document, operations, PixelCanvas, and CanvasHistory.

use crate::pixel_doc::{blend_pixel_over, BrushShape, PixelCanvas, MAX_PIXEL_CANVAS_DIM};
use crate::svg_doc::{PathCmd, Rgba8, SvgDocument, SvgShapeKind, SvgStyle, Transform2D};
use crate::svg_ops::{
    add_layer, add_shape, delete_layer, delete_shape, duplicate_shape, move_shape_order,
    pick_shape_at, reorder_layer, rotate_shape, scale_shape, shape_bounds, translate_shape,
    CanvasHistory,
};

#[test]
fn svg_round_trip_layers_shapes_alpha_and_transforms() {
    let mut doc = SvgDocument::new(128.0, 96.0);
    doc.layers[0].name = "Fondo".into();
    let r_id = add_shape(
        &mut doc,
        0,
        "Caja",
        SvgStyle {
            fill: Some(Rgba8::new(255, 102, 128, 128)),
            stroke: Some(Rgba8::new(16, 32, 64, 200)),
            stroke_width: 2.5,
            opacity: 0.75,
        },
        SvgShapeKind::Rect { x: 10.0, y: 12.0, w: 40.0, h: 30.0, rx: 4.0 },
    )
    .unwrap();
    let _ = translate_shape(&mut doc, 0, 0, 5.0, -3.0);
    let _ = rotate_shape(&mut doc, 0, 0, 15.0);
    let _ = scale_shape(&mut doc, 0, 0, 1.5, 0.5);

    let l2 = add_layer(&mut doc, "Detalle & \"Trazo\"");
    doc.layers[l2].locked = true;
    let _ = add_shape(
        &mut doc,
        l2,
        "Ovalo",
        SvgStyle { fill: Some(Rgba8::new(0, 191, 165, 255)), stroke: None, stroke_width: 1.0, opacity: 1.0 },
        SvgShapeKind::Ellipse { cx: 64.0, cy: 48.0, rx: 20.0, ry: 10.0 },
    );
    let _ = add_shape(
        &mut doc,
        l2,
        "Linea",
        SvgStyle { fill: None, stroke: Some(Rgba8::WHITE), stroke_width: 3.0, opacity: 1.0 },
        SvgShapeKind::Line { x1: 2.0, y1: 4.0, x2: 50.0, y2: 60.0 },
    );
    let _ = add_shape(
        &mut doc,
        l2,
        "Curva",
        SvgStyle { fill: None, stroke: Some(Rgba8::new(255, 200, 0, 255)), stroke_width: 2.0, opacity: 1.0 },
        SvgShapeKind::Path {
            commands: vec![
                PathCmd::MoveTo(1.0, 2.0),
                PathCmd::LineTo(10.0, 2.0),
                PathCmd::QuadTo(15.0, 20.0, 25.0, 12.0),
                PathCmd::CubicTo(30.0, 0.0, 40.0, 30.0, 50.0, 10.0),
                PathCmd::Close,
            ],
        },
    );

    let svg = doc.to_svg_string();
    assert!(svg.contains(r#"xmlns="http://www.w3.org/2000/svg""#));
    assert!(svg.contains(r#"viewBox="0 0 128 96""#));
    assert!(svg.contains("data-rusti-layer="));

    let parsed = SvgDocument::from_svg_string(&svg).expect("round-trip parse failed");
    assert_eq!(parsed.width, doc.width);
    assert_eq!(parsed.height, doc.height);
    assert_eq!(parsed.layers.len(), 2);
    assert_eq!(parsed.layers[0].name, "Fondo");
    assert_eq!(parsed.layers[1].name, "Detalle & \"Trazo\"");
    assert!(parsed.layers[1].locked);

    let s0 = &parsed.layers[0].shapes[0];
    assert_eq!(s0.id, r_id);
    assert_eq!(s0.style.fill, Some(Rgba8::new(255, 102, 128, 128)));
    assert_eq!(s0.style.stroke, Some(Rgba8::new(16, 32, 64, 200)));
    assert_eq!(s0.style.opacity, 0.75);
    assert_eq!(s0.transform, Transform2D { tx: 5.0, ty: -3.0, sx: 1.5, sy: 0.5, rot_deg: 15.0 });
    assert_eq!(s0.kind, doc.layers[0].shapes[0].kind);
    assert_eq!(parsed.layers[1].shapes[2].kind, doc.layers[1].shapes[2].kind);
    assert!(parsed.next_id > doc.layers[1].shapes[2].id);
}

#[test]
fn svg_parser_handles_basic_circle_and_rejects_missing_root() {
    assert!(SvgDocument::from_svg_string("<rect width=\"10\" height=\"10\"/>").is_err());
    let doc = SvgDocument::from_svg_string(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><circle cx="16" cy="16" r="8" fill="#0F0"/></svg>"##,
    )
    .unwrap();
    assert_eq!(doc.layers.len(), 1);
    assert_eq!(
        doc.layers[0].shapes[0].kind,
        SvgShapeKind::Ellipse { cx: 16.0, cy: 16.0, rx: 8.0, ry: 8.0 }
    );
    assert_eq!(doc.layers[0].shapes[0].style.fill, Some(Rgba8::new(0, 255, 0, 255)));
}

#[test]
fn hit_testing_respects_z_order_visibility_and_locked_layers() {
    let mut doc = SvgDocument::new(100.0, 100.0);
    let _ = add_shape(
        &mut doc,
        0,
        "Fondo",
        SvgStyle::default(),
        SvgShapeKind::Rect { x: 10.0, y: 10.0, w: 50.0, h: 50.0, rx: 0.0 },
    );
    let _ = add_shape(
        &mut doc,
        0,
        "Frente",
        SvgStyle::default(),
        SvgShapeKind::Rect { x: 20.0, y: 20.0, w: 20.0, h: 20.0, rx: 0.0 },
    );
    assert_eq!(pick_shape_at(&doc, 30.0, 30.0, 1.0), Some((0, 1)));

    doc.layers[0].shapes[1].visible = false;
    assert_eq!(pick_shape_at(&doc, 30.0, 30.0, 1.0), Some((0, 0)));

    let top = add_layer(&mut doc, "Top");
    let _ = add_shape(
        &mut doc,
        top,
        "Bloqueada",
        SvgStyle::default(),
        SvgShapeKind::Rect { x: 0.0, y: 0.0, w: 100.0, h: 100.0, rx: 0.0 },
    );
    assert_eq!(pick_shape_at(&doc, 30.0, 30.0, 1.0), Some((top, 0)));

    doc.layers[top].locked = true;
    assert_eq!(pick_shape_at(&doc, 30.0, 30.0, 1.0), Some((0, 0)));

    doc.layers[top].locked = false;
    doc.layers[top].visible = false;
    assert_eq!(pick_shape_at(&doc, 30.0, 30.0, 1.0), Some((0, 0)));
}

#[test]
fn shape_bounds_and_layer_ops_behave_safely() {
    let mut doc = SvgDocument::new(64.0, 64.0);
    assert!(delete_layer(&mut doc, 0).is_none());
    let _ = add_shape(
        &mut doc,
        0,
        "R",
        SvgStyle { fill: Some(Rgba8::BLACK), stroke: Some(Rgba8::WHITE), stroke_width: 4.0, opacity: 1.0 },
        SvgShapeKind::Rect { x: 10.0, y: 10.0, w: 20.0, h: 10.0, rx: 0.0 },
    );
    assert_eq!(shape_bounds(&doc.layers[0].shapes[0]), Some((8.0, 8.0, 32.0, 22.0)));
    let dup = duplicate_shape(&mut doc, 0, 0, 5.0, 5.0).unwrap();
    assert_eq!(doc.layers[0].shapes[1].id, dup);
    assert_eq!(move_shape_order(&mut doc, 0, 1, 0), Some(0));
    assert_eq!(doc.layers[0].shapes[0].id, dup);
    assert!(delete_shape(&mut doc, 0, 0).is_some());
    let l1 = add_layer(&mut doc, "L2");
    assert_eq!(reorder_layer(&mut doc, l1, 0), Some(0));
    assert_eq!(doc.layers[0].name, "L2");
    assert!(delete_layer(&mut doc, 0).is_some());
}

#[test]
fn pixel_canvas_brush_erase_line_flood_fill_and_resize() {
    let canvas = PixelCanvas::new(2048, 0);
    assert_eq!(canvas.width, MAX_PIXEL_CANVAS_DIM);
    assert_eq!(canvas.height, 1);

    let mut c = PixelCanvas::new(16, 16);
    let red = Rgba8::new(255, 0, 0, 255);
    let blue = Rgba8::new(0, 0, 255, 255);
    let green = Rgba8::new(0, 255, 0, 255);

    c.paint_brush(8, 8, 2, red, BrushShape::Circle);
    assert_eq!((c.get_pixel(8, 8), c.get_pixel(10, 10)), (Some(red), Some(Rgba8::TRANSPARENT)));
    c.erase_brush(8, 8, 2, BrushShape::Square);
    assert_eq!(c.get_pixel(8, 8), Some(Rgba8::TRANSPARENT));
    for (a, b) in [((2, 2), (8, 2)), ((8, 2), (8, 8)), ((8, 8), (2, 8)), ((2, 8), (2, 2))] {
        c.draw_line(a.0, a.1, b.0, b.1, 0, blue, BrushShape::Square);
    }
    assert_eq!((c.flood_fill(5, 5, green), c.get_pixel(5, 5)), (25, Some(green)));
    assert_eq!((c.get_pixel(0, 0), c.get_pixel(10, 10), c.flood_fill(5, 5, green)), (Some(Rgba8::TRANSPARENT), Some(Rgba8::TRANSPARENT), 0));
    c.resize_canvas(32, 32);
    assert_eq!((c.width, c.height, c.get_pixel(5, 5), c.get_pixel(25, 25)), (32, 32, Some(green), Some(Rgba8::TRANSPARENT)));
}

#[test]
fn canvas_history_undo_redo_dedup_and_cap() {
    let mut h = CanvasHistory::with_limit(80);
    assert!(!h.can_undo() && !h.can_redo());
    let mut cur = 0usize;
    assert!(h.push_if_changed(cur) && !h.push_if_changed(cur));
    cur = 1; assert!(h.push_if_changed(cur)); cur = 2;
    let prev = h.undo(&cur).unwrap(); assert_eq!(prev, 1); cur = prev; assert!(h.can_redo());
    let next = h.redo(&cur).unwrap(); assert_eq!(next, 2); cur = next; assert!(!h.can_redo());
    for i in 10..120 { h.push_if_changed(i); }
    assert_eq!((h.undo_len(), cur), (80, 2));
}

#[test]
fn svg_hardening_utf8_nonfinite_escaping_groups_and_scientific_paths() {
    assert_eq!(Rgba8::from_hex("#éa"), None);
    assert_eq!(Rgba8::from_hex("#12"), None);
    let doc_bad = SvgDocument::new(f32::INFINITY, f32::NAN);
    assert_eq!((doc_bad.width, doc_bad.height), (64.0, 64.0));

    let raw = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 -10 inf" width="40" height="20">
      <g id="layer-1" data-rusti-layer="empty"/>
      <rect id="shape-2" data-rusti-name="a &gt; b &apos;c&apos;" x="1" y="2" width="10" height="5" fill-opacity="0.5"/>
      <g id="layer-3" data-rusti-layer="outer">
        <g id="layer-4" data-rusti-layer="inner">
          <path d="M 1e-2 2E+1 L 10,20" fill="NONE" stroke="#F00" stroke-width="-3" opacity="NaN"/>
        </g>
        <rect x="0" y="0" width="4" height="4" fill="#00F"/>
      </g>
    </svg>"##;
    let parsed = SvgDocument::from_svg_string(raw).unwrap();
    assert_eq!((parsed.width, parsed.height), (40.0, 20.0));
    // Self-closing <g/> did not capture the subsequent top-level <rect>.
    assert_eq!(parsed.layers[0].shapes.len(), 0);
    assert_eq!(parsed.layers[1].shapes.len(), 1);
    assert_eq!(parsed.layers[1].shapes[0].name, "a > b 'c'");
    assert_eq!(parsed.layers[1].shapes[0].style.fill, Some(Rgba8::new(0, 0, 0, 128)));
    // Nested <g> pops back to outer layer instead of None.
    assert_eq!(parsed.layers[2].shapes.len(), 1);
    assert_eq!(parsed.layers[3].shapes.len(), 1);
    let path_shape = &parsed.layers[3].shapes[0];
    assert_eq!(path_shape.style.fill, None);
    assert_eq!(path_shape.style.stroke_width, 0.0);
    assert_eq!(path_shape.style.opacity, 1.0);
    assert_eq!(
        path_shape.kind,
        SvgShapeKind::Path { commands: vec![PathCmd::MoveTo(0.01, 20.0), PathCmd::LineTo(10.0, 20.0)] }
    );

    // Apostrophe round-trip and `>` inside quoted attribute value.
    let mut doc = SvgDocument::new(32.0, 32.0);
    doc.layers[0].name = "O'Neil".into();
    let s = doc.to_svg_string();
    assert!(s.contains("&#39;"));
    assert_eq!(SvgDocument::from_svg_string(&s).unwrap().layers[0].name, "O'Neil");
    let gt_attr = r#"<svg viewBox="0 0 10 10"><rect data-rusti-name="a>b" x="0" y="0" width="2" height="2"/></svg>"#;
    assert_eq!(SvgDocument::from_svg_string(gt_attr).unwrap().layers[0].shapes[0].name, "a>b");
}

#[test]
fn svg_ops_transformed_ellipse_bounds_zero_scale_flip_and_empty_layers() {
    let mut doc = SvgDocument::new(100.0, 100.0);
    let _ = add_shape(
        &mut doc,
        0,
        "E",
        SvgStyle { fill: Some(Rgba8::BLACK), stroke: None, stroke_width: 0.0, opacity: 1.0 },
        SvgShapeKind::Ellipse { cx: 0.0, cy: 0.0, rx: 20.0, ry: 10.0 },
    );
    let _ = rotate_shape(&mut doc, 0, 0, 90.0);
    let b = shape_bounds(&doc.layers[0].shapes[0]).unwrap();
    assert!((b.0 + 10.0).abs() < 1e-3 && (b.2 - 10.0).abs() < 1e-3);
    assert!((b.1 + 20.0).abs() < 1e-3 && (b.3 - 20.0).abs() < 1e-3);

    // Negative scale (flip) stays pickable; zero scale never panics or divides by zero.
    doc.layers[0].shapes[0].transform = Transform2D { tx: 50.0, ty: 50.0, sx: -1.0, sy: 1.0, rot_deg: 0.0 };
    assert_eq!(pick_shape_at(&doc, 65.0, 50.0, 0.5), Some((0, 0)));
    doc.layers[0].shapes[0].transform.sx = 0.0;
    assert_eq!(pick_shape_at(&doc, 50.0, 50.0, 1.0), None);
    assert!(move_shape_order(&mut doc, 0, 99, 0).is_none());
    assert!(reorder_layer(&mut doc, 99, 0).is_none());
    doc.layers.clear();
    assert!(add_shape(&mut doc, 0, "X", SvgStyle::default(), SvgShapeKind::Line { x1: 0.0, y1: 0.0, x2: 1.0, y2: 1.0 }).is_none());
    assert!(delete_layer(&mut doc, 0).is_none());
}

#[test]
fn pixel_canvas_edges_extremes_and_large_flood_fill() {
    let mut one = PixelCanvas::new(1, 1);
    let red = Rgba8::new(255, 0, 0, 255);
    assert_eq!(one.flood_fill(5, 5, red), 0);
    assert_eq!(one.flood_fill(0, 0, red), 1);
    assert_eq!(one.get_pixel(0, 0), Some(red));

    let mut c = PixelCanvas::new(16, 16);
    c.paint_brush(0, 0, 2, red, BrushShape::Circle);
    c.erase_brush(15, 15, 2, BrushShape::Square);
    // Extreme coordinates & huge radius/size must never overflow or hang.
    c.paint_brush(i32::MIN, i32::MAX, u32::MAX, red, BrushShape::Circle);
    c.draw_line(i32::MIN, 0, i32::MAX, 0, 1, red, BrushShape::Square);
    c.fill_rect(0, 0, u32::MAX, 2, red);
    assert_eq!(c.get_pixel(0, 0), Some(red));

    let mut big = PixelCanvas::new(200, 200);
    assert_eq!(big.flood_fill(100, 100, red), 40_000);
    assert_eq!((big.get_pixel(0, 0), big.get_pixel(199, 199)), (Some(red), Some(red)));
}

#[test]
fn pixel_size_1_brush_line_and_rect_outline_are_exact_1px() {
    let c = Rgba8::new(255, 120, 40, 255);
    let count = |cv: &PixelCanvas| cv.pixels.chunks_exact(4).filter(|p| p[3] > 0).count();
    let mut b = PixelCanvas::new(12, 12);
    b.paint_brush(5, 5, 1, c, BrushShape::Circle);
    assert_eq!((count(&b), b.get_pixel(5, 5)), (1, Some(c)));
    let mut l = PixelCanvas::new(12, 12);
    l.draw_line(2, 5, 8, 5, 1, c, BrushShape::Circle);
    assert_eq!(count(&l), 7);
    for x in 2..=8 { assert_eq!(l.get_pixel(x, 5), Some(c)); }
    assert_eq!((l.get_pixel(5, 4), l.get_pixel(5, 6)), (Some(Rgba8::TRANSPARENT), Some(Rgba8::TRANSPARENT)));
    let mut r = PixelCanvas::new(12, 12);
    r.draw_rect_outline(2, 2, 7, 7, 1, c);
    assert_eq!(count(&r), 20);
    for y in 3..=6 { for x in 3..=6 { assert_eq!(r.get_pixel(x, y), Some(Rgba8::TRANSPARENT)); } }
    assert_eq!((r.get_pixel(1, 2), r.get_pixel(8, 2)), (Some(Rgba8::TRANSPARENT), Some(Rgba8::TRANSPARENT)));
}

#[test]
fn pixel_transparency_source_over_and_transparent_flood_fill() {
    assert_eq!(blend_pixel_over([255, 0, 0, 180], [0, 0, 255, 0]), [255, 0, 0, 180]);
    assert_eq!(blend_pixel_over([255, 0, 0, 180], [0, 0, 255, 255]), [0, 0, 255, 255]);
    let mut c = PixelCanvas::new(8, 8);
    let (red, blue) = (Rgba8::new(255, 0, 0, 180), Rgba8::new(0, 0, 255, 128));
    c.set_pixel(3, 3, red);
    c.paint_brush(3, 3, 1, blue, BrushShape::Square);
    let mixed = c.get_pixel(3, 3).unwrap();
    assert!(mixed.r > 0 && mixed.b > 0 && mixed.a > 180, "expected Source-Over blend, got {mixed:?}");
    let mut f = PixelCanvas::new(4, 2);
    f.set_pixel(1, 0, Rgba8::new(255, 10, 20, 0));
    f.set_pixel(2, 1, Rgba8::new(10, 200, 30, 0));
    assert_eq!(f.flood_fill(0, 0, Rgba8::new(0, 255, 0, 255)), 8);
    f.set_pixel(0, 0, Rgba8::new(255, 0, 0, 180));
    assert_eq!(f.flood_fill(0, 0, Rgba8::new(0, 0, 255, 128)), 1);
    let fb = f.get_pixel(0, 0).unwrap();
    assert!(fb.r > 0 && fb.b > 0 && fb.a > 180);
}
