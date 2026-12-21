use crate::catalog::BlockCatalog;
use crate::collapse;
use crate::layout::layout_stack;
use crate::layout_cache::{self, LayoutCache};
use crate::ops;
use crate::quick_add;
use crate::viewport_nav;
use egui::{Pos2, Rect, Vec2};
use rusti_player::project::{parse_blocks, BlockDef};
use serde_json::json;
use std::collections::{HashMap, HashSet};

fn mk(opcode: &str, parent: Option<&str>, next: Option<&str>, top: bool) -> BlockDef {
    BlockDef {
        opcode: opcode.to_string(),
        parent: parent.map(str::to_string),
        next: next.map(str::to_string),
        inputs: HashMap::new(),
        fields: HashMap::new(),
        shadow: false,
        top_level: top,
        collapsed: false,
    }
}

#[test]
fn layout_cache_hits_on_pan_invalidates_on_edit_and_culls_offscreen_stacks() {
    let cat = BlockCatalog::load_embedded().unwrap();
    let mut blocks = HashMap::from([
        ("visible_root".into(), mk("motion_movesteps", None, None, true)),
        ("far_root".into(), mk("looks_show", None, None, true)),
    ]);
    let mut dropped = HashMap::from([
        ("visible_root".into(), Pos2::new(20.0, 20.0)),
        ("far_root".into(), Pos2::new(4000.0, 3000.0)),
    ]);
    let z = Vec::new();
    let mut cache = LayoutCache::default();

    // Primera evaluación calcula el layout una vez.
    assert!(cache.ensure(&blocks, &dropped, &z, None, 1.0, &cat));
    assert_eq!(cache.recompute_count, 1);

    // Sin cambios ni al hacer pan: caché HIT (no recalcula).
    assert!(!cache.ensure(&blocks, &dropped, &z, None, 1.0, &cat));
    assert_eq!(cache.recompute_count, 1);

    let viewport = Rect::from_min_size(Pos2::new(100.0, 80.0), Vec2::new(600.0, 400.0));
    let offset = viewport.min.to_vec2();
    let visible = cache.visible_stack_indices(offset, viewport);
    assert_eq!(visible.len(), 1, "solo visible_root debe intersectar el viewport");
    let (stacks, bounds) = cache.screen_stacks(offset);
    let visible_id = &stacks[visible[0]].0;
    assert_eq!(visible_id, "visible_root");
    assert!(!layout_cache::is_stack_visible(
        *bounds.iter().enumerate().find(|(i, _)| *i != visible[0]).unwrap().1,
        viewport
    ));

    // Editar un bloque invalida automáticamente la caché.
    blocks.insert("extra".into(), mk("looks_hide", None, None, true));
    assert!(cache.ensure(&blocks, &dropped, &z, None, 1.0, &cat));
    assert_eq!(cache.recompute_count, 2);

    // Mover posición también invalida.
    dropped.insert("far_root".into(), Pos2::new(60.0, 120.0));
    assert!(cache.ensure(&blocks, &dropped, &z, None, 1.0, &cat));
    assert_eq!(cache.recompute_count, 3);

    // Invalidación manual fuerza recálculo en el siguiente ensure.
    cache.invalidate();
    assert!(!cache.is_valid());
    assert!(cache.ensure(&blocks, &dropped, &z, None, 1.0, &cat));
    assert_eq!(cache.recompute_count, 4);
}

#[test]
fn zoom_at_cursor_keeps_world_point_anchored_and_clamps_bounds() {
    let canvas_min = Pos2::new(280.0, 90.0);
    let pan = Vec2::new(45.0, -30.0);
    let zoom = 1.0;
    let cursor = Pos2::new(612.0, 344.0);

    let world_before = viewport_nav::screen_to_world(canvas_min, pan, zoom, cursor);
    let (new_pan, new_zoom) = viewport_nav::zoom_at_cursor(canvas_min, pan, zoom, cursor, 1.35);
    let world_after = viewport_nav::screen_to_world(canvas_min, new_pan, new_zoom, cursor);

    assert!((new_zoom - 1.35).abs() < 1e-4);
    assert!((world_after.x - world_before.x).abs() < 1e-3);
    assert!((world_after.y - world_before.y).abs() < 1e-3);

    // Zoom out extremo sigue respetando MIN_ZOOM y mantiene anclado el punto.
    let (min_pan, min_zoom) = viewport_nav::zoom_at_cursor(canvas_min, new_pan, new_zoom, cursor, 0.01);
    assert!((min_zoom - viewport_nav::MIN_ZOOM).abs() < 1e-5);
    let world_min = viewport_nav::screen_to_world(canvas_min, min_pan, min_zoom, cursor);
    assert!((world_min.x - world_before.x).abs() < 1e-3);
    assert!((world_min.y - world_before.y).abs() < 1e-3);

    // Zoom in extremo respeta MAX_ZOOM.
    let (_, max_zoom) = viewport_nav::zoom_at_cursor(canvas_min, min_pan, min_zoom, cursor, 100.0);
    assert!((max_zoom - viewport_nav::MAX_ZOOM).abs() < 1e-5);
}

#[test]
fn collapse_and_expand_hat_and_c_preserve_links_and_hide_expected_counts() {
    let cat = BlockCatalog::load_embedded().unwrap();
    let mut blocks = HashMap::new();
    blocks.insert("hat".into(), mk("event_whenflagclicked", None, Some("c"), true));
    let mut c_blk = mk("control_if", Some("hat"), Some("after"), false);
    c_blk.inputs.insert("SUBSTACK".into(), json!([2, "s1"]));
    blocks.insert("c".into(), c_blk);
    blocks.insert("s1".into(), mk("motion_movesteps", Some("c"), Some("s2"), false));
    blocks.insert("s2".into(), mk("motion_turnright", Some("s1"), None, false));
    blocks.insert("after".into(), mk("looks_show", Some("c"), None, false));

    assert!(ops::verify_links_integrity(&blocks).is_ok());

    // 1. Plegar bloque C: oculta solo SUBSTACK (2 bloques) y mantiene visible `after` debajo.
    assert!(collapse::toggle_collapsed("c", &mut blocks, &cat));
    assert!(blocks["c"].collapsed);
    assert!(ops::verify_links_integrity(&blocks).is_ok());
    let mut visited = HashSet::new();
    let (ls_c, _) = layout_stack("hat", Pos2::ZERO, &cat, &blocks, 1.0, &mut visited);
    assert_eq!(ls_c.len(), 3, "hat + c plegado + after siguen visibles");
    assert!(ls_c[1].collapsed);
    assert_eq!(ls_c[1].collapsed_count, 2);
    assert!(ls_c[1].sub1.is_empty());
    assert_eq!(ls_c[2].id, "after");

    // 2. Plegar bloque Hat: oculta toda la cadena descendiente (c + s1 + s2 + after = 4 bloques).
    assert!(collapse::toggle_collapsed("hat", &mut blocks, &cat));
    assert!(blocks["hat"].collapsed);
    assert!(ops::verify_links_integrity(&blocks).is_ok());
    let mut visited2 = HashSet::new();
    let (ls_hat, _) = layout_stack("hat", Pos2::ZERO, &cat, &blocks, 1.0, &mut visited2);
    assert_eq!(ls_hat.len(), 1);
    assert_eq!(ls_hat[0].collapsed_count, 4);

    // 3. No se permite plegar un bloque Stack normal.
    assert!(!collapse::toggle_collapsed("after", &mut blocks, &cat));
    assert!(!blocks["after"].collapsed);

    // 4. Desplegar ambos restaura los 3 bloques de nivel superior + 2 hijos internos intactos.
    assert!(collapse::toggle_collapsed("hat", &mut blocks, &cat));
    assert!(collapse::toggle_collapsed("c", &mut blocks, &cat));
    let mut visited3 = HashSet::new();
    let (ls_full, _) = layout_stack("hat", Pos2::ZERO, &cat, &blocks, 1.0, &mut visited3);
    assert_eq!(ls_full.len(), 3);
    assert_eq!(ls_full[1].sub1.len(), 2);
    assert!(ops::verify_links_integrity(&blocks).is_ok());

    // 5. Retrocompatibilidad JSON: ausencia de `collapsed` equivale a `false`.
    let parsed = parse_blocks(&json!({
        "legacy": {
            "opcode": "event_whenflagclicked",
            "next": null,
            "parent": null,
            "inputs": {},
            "fields": {},
            "shadow": false,
            "topLevel": true
        },
        "folded": {
            "opcode": "event_whenflagclicked",
            "next": null,
            "parent": null,
            "inputs": {},
            "fields": {},
            "shadow": false,
            "topLevel": true,
            "collapsed": true
        }
    }));
    assert!(!parsed["legacy"].collapsed);
    assert!(parsed["folded"].collapsed);
}

#[test]
fn quick_add_filter_excludes_hidden_and_ranks_matches() {
    let cat = BlockCatalog::load_embedded().unwrap();

    // Sin query: excluye siempre todos los bloques con hidden=true.
    let all = quick_add::filter_catalog_blocks(&cat, "");
    assert!(!all.is_empty());
    assert!(all.iter().all(|b| !b.hidden));
    assert!(all.iter().all(|b| b.opcode != "sensing_timer" && b.opcode != "pmCamera_moveSteps"));

    // Búsqueda por opcode exacto o subcadena legible (case-insensitive).
    let mov = quick_add::filter_catalog_blocks(&cat, "movesteps");
    assert!(mov.iter().any(|b| b.opcode == "motion_movesteps"));

    let mover = quick_add::filter_catalog_blocks(&cat, "MOVER");
    assert!(!mover.is_empty());
    assert!(mover[0].label.to_lowercase().contains("mover"));

    // Búsqueda por bloque oculto no debe aparecer aunque coincida exacto.
    let hidden_hit = quick_add::filter_catalog_blocks(&cat, "pmCamera_moveSteps");
    assert!(hidden_hit.is_empty());

    // Búsqueda multi-token por categoría + palabra.
    let tile_hits = quick_add::filter_catalog_blocks(&cat, "tilemap");
    assert_eq!(tile_hits.len(), 10);

    let none = quick_add::filter_catalog_blocks(&cat, "zzz_no_existe_bloque_123");
    assert!(none.is_empty());
}

#[test]
fn collapse_button_sits_near_header_text_on_wide_c_block() {
    let wide_hdr = Rect::from_min_size(Pos2::new(100.0, 40.0), Vec2::new(480.0, 32.0));
    let btn = collapse::toggle_button_rect(wide_hdr, 130.0, 1.0);
    assert!(btn.center().x > 230.0 && btn.center().x < 260.0);
    assert!(btn.max.x < wide_hdr.max.x - 200.0, "el botón debe quedar junto al texto, no al extremo derecho");
}

