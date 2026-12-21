use egui::{Pos2, Vec2};
use rusti_blocks::drag::{
    bring_to_front, collect_subtree_ids, compute_top_origins, detach_block, hit_test_stacks,
    sort_origins_by_z, ActiveStackDrag,
};
use rusti_blocks::layout::{extract_input_block_id, layout_stack};
use rusti_blocks::snap::{apply_snap, find_snap_target, has_cycle, SnapKind, SnapTarget};
use rusti_blocks::BlockCatalog;
use rusti_player::project::BlockDef;
use serde_json::json;
use std::collections::{HashMap, HashSet};

fn mk(opcode: &str, parent: Option<&str>, next: Option<&str>, top_level: bool) -> BlockDef {
    BlockDef {
        opcode: opcode.to_string(),
        parent: parent.map(str::to_string),
        next: next.map(str::to_string),
        inputs: HashMap::new(),
        fields: HashMap::new(),
        top_level,
        shadow: false,
        collapsed: false,
    }
}

fn drag_state(root_id: &str, blocks: &HashMap<String, BlockDef>) -> ActiveStackDrag {
    ActiveStackDrag {
        root_id: root_id.to_string(),
        grab_offset: Vec2::ZERO,
        world_pos: Pos2::ZERO,
        start_world_pos: Pos2::ZERO,
        subtree_ids: collect_subtree_ids(root_id, blocks),
        snap_target: None,
        sticky_drag: false,
        cancel_deletes_root: false,
        started_frame: 0,
    }
}

#[test]
fn detach_from_next_and_substack_keeps_trailing_chain() {
    let mut blocks = HashMap::new();
    let mut c = mk("control_if_else", None, None, true);
    c.inputs.insert("SUBSTACK".into(), json!([2, "a"]));
    c.inputs.insert("SUBSTACK2".into(), json!([2, "s2"]));
    blocks.insert("c".into(), c);
    blocks.insert("a".into(), mk("motion_movesteps", Some("c"), Some("b"), false));
    blocks.insert("b".into(), mk("motion_turnright", Some("a"), None, false));
    blocks.insert("s2".into(), mk("motion_movesteps", Some("c"), None, false));

    assert!(detach_block("a", &mut blocks));
    assert!(extract_input_block_id(&blocks["c"].inputs, "SUBSTACK").is_none());
    assert!(blocks["a"].top_level && blocks["a"].parent.is_none());
    assert_eq!(blocks["a"].next.as_deref(), Some("b"));
    assert_eq!(blocks["b"].parent.as_deref(), Some("a"));

    assert!(detach_block("s2", &mut blocks));
    assert!(extract_input_block_id(&blocks["c"].inputs, "SUBSTACK2").is_none());
    assert!(blocks["s2"].top_level && blocks["s2"].parent.is_none());
    assert!(!has_cycle(&blocks));
}

#[test]
fn snap_insert_middle_and_reattach_tail() {
    let cat = BlockCatalog::load_embedded().unwrap();
    let mut blocks = HashMap::new();
    blocks.insert("hat".into(), mk("event_whenflagclicked", None, Some("end"), true));
    blocks.insert("end".into(), mk("motion_turnright", Some("hat"), None, false));
    blocks.insert("d1".into(), mk("motion_movesteps", None, Some("d2"), true));
    blocks.insert("d2".into(), mk("motion_movesteps", Some("d1"), None, false));

    let mut dropped = HashMap::from([("hat".into(), Pos2::new(0.0, 0.0)), ("d1".into(), Pos2::new(300.0, 0.0))]);
    let mut z = vec!["hat".into(), "d1".into()];

    let (target_layouts, _) = layout_stack("hat", Pos2::ZERO, &cat, &blocks, 1.0, &mut HashSet::new());
    let seam = Pos2::new(target_layouts[0].pos.x, target_layouts[0].pos.y + target_layouts[0].total_h);
    let drag = drag_state("d1", &blocks);
    let found = find_snap_target(&drag, seam + Vec2::new(8.0, 6.0), &[target_layouts], &blocks, &cat, 1.0)
        .expect("should snap between hat and end");
    assert_eq!(found.kind, SnapKind::After { prev_id: "hat".into() });

    assert!(apply_snap("d1", &found, &mut blocks, &mut dropped, &mut z, &cat));
    assert_eq!(blocks["hat"].next.as_deref(), Some("d1"));
    assert_eq!(blocks["d1"].parent.as_deref(), Some("hat"));
    assert!(!blocks["d1"].top_level);
    assert_eq!(blocks["d2"].next.as_deref(), Some("end"));
    assert_eq!(blocks["end"].parent.as_deref(), Some("d2"));
    assert!(!dropped.contains_key("d1"));
    assert!(!has_cycle(&blocks));
}

#[test]
fn snap_inside_c_else_substack_and_substack2() {
    let cat = BlockCatalog::load_embedded().unwrap();
    let mut blocks = HashMap::new();
    blocks.insert("c".into(), mk("control_if_else", None, None, true));
    blocks.insert("b1".into(), mk("motion_movesteps", None, None, true));
    blocks.insert("b2".into(), mk("motion_turnright", None, None, true));
    let mut dropped = HashMap::from([("c".into(), Pos2::ZERO), ("b1".into(), Pos2::new(300.0, 0.0)), ("b2".into(), Pos2::new(300.0, 80.0))]);
    let mut z = vec!["c".into(), "b1".into(), "b2".into()];

    let (cl, _) = layout_stack("c", Pos2::ZERO, &cat, &blocks, 1.0, &mut HashSet::new());
    let sub1_pt = Pos2::new(cl[0].pos.x + 16.0, cl[0].pos.y + cl[0].header_h);
    let d1 = drag_state("b1", &blocks);
    let t1 = find_snap_target(&d1, sub1_pt + Vec2::new(5.0, 4.0), &[cl.clone()], &blocks, &cat, 1.0).unwrap();
    assert_eq!(t1.kind, SnapKind::InsideSubstack { parent_id: "c".into(), input_name: "SUBSTACK".into() });
    assert!(apply_snap("b1", &t1, &mut blocks, &mut dropped, &mut z, &cat));

    let (cl2, _) = layout_stack("c", Pos2::ZERO, &cat, &blocks, 1.0, &mut HashSet::new());
    let sub2_pt = Pos2::new(cl2[0].pos.x + 16.0, cl2[0].pos.y + cl2[0].header_h + cl2[0].sub1_h + 20.0);
    let d2 = drag_state("b2", &blocks);
    let t2 = find_snap_target(&d2, sub2_pt + Vec2::new(2.0, 2.0), &[cl2], &blocks, &cat, 1.0).unwrap();
    assert_eq!(t2.kind, SnapKind::InsideSubstack { parent_id: "c".into(), input_name: "SUBSTACK2".into() });
    assert!(apply_snap("b2", &t2, &mut blocks, &mut dropped, &mut z, &cat));

    assert_eq!(extract_input_block_id(&blocks["c"].inputs, "SUBSTACK").as_deref(), Some("b1"));
    assert_eq!(extract_input_block_id(&blocks["c"].inputs, "SUBSTACK2").as_deref(), Some("b2"));
    assert!(!has_cycle(&blocks));
}

#[test]
fn snap_before_loose_head_and_reject_cap_and_cycles() {
    let cat = BlockCatalog::load_embedded().unwrap();
    let mut blocks = HashMap::new();
    blocks.insert("loose".into(), mk("motion_turnright", None, None, true));
    blocks.insert("mover".into(), mk("motion_movesteps", None, None, true));
    blocks.insert("forever".into(), mk("control_forever", None, None, true));
    blocks.insert("hat".into(), mk("event_whenflagclicked", None, None, true));

    let mut dropped = HashMap::from([("loose".into(), Pos2::new(40.0, 100.0)), ("mover".into(), Pos2::new(320.0, 100.0))]);
    let mut z = vec!["loose".into(), "mover".into()];

    // Hat nunca hace snap
    let (loose_l, _) = layout_stack("loose", Pos2::new(40.0, 100.0), &cat, &blocks, 1.0, &mut HashSet::new());
    let hat_drag = drag_state("hat", &blocks);
    assert!(find_snap_target(&hat_drag, Pos2::new(40.0, 70.0), &[loose_l.clone()], &blocks, &cat, 1.0).is_none());

    // Cap/forever no puede encajarse ENCIMA de otra pila suelta
    let forever_drag = drag_state("forever", &blocks);
    assert!(find_snap_target(&forever_drag, Pos2::new(40.0, 50.0), &[loose_l.clone()], &blocks, &cat, 1.0).is_none());
    let bad_before = SnapTarget { kind: SnapKind::Before { next_id: "loose".into() }, preview_pos: Pos2::ZERO, preview_w: 100.0 };
    assert!(!apply_snap("forever", &bad_before, &mut blocks, &mut dropped, &mut z, &cat));

    // No se permite snap debajo de control_forever
    let bad_after = SnapTarget { kind: SnapKind::After { prev_id: "forever".into() }, preview_pos: Pos2::ZERO, preview_w: 100.0 };
    assert!(!apply_snap("mover", &bad_after, &mut blocks, &mut dropped, &mut z, &cat));

    // Bloque normal sí encaja encima de cabeza suelta
    let mover_drag = drag_state("mover", &blocks);
    let t = find_snap_target(&mover_drag, Pos2::new(44.0, 72.0), &[loose_l], &blocks, &cat, 1.0).unwrap();
    assert_eq!(t.kind, SnapKind::Before { next_id: "loose".into() });
    assert!(apply_snap("mover", &t, &mut blocks, &mut dropped, &mut z, &cat));
    assert_eq!(blocks["mover"].next.as_deref(), Some("loose"));
    assert_eq!(blocks["loose"].parent.as_deref(), Some("mover"));
    assert!(blocks["mover"].top_level && !blocks["loose"].top_level);
    assert_eq!(dropped.get("mover").copied(), Some(Pos2::new(40.0, 70.0)));

    // Ciclo bloqueado: mover no puede encajar sobre su propio hijo loose
    let self_cycle = SnapTarget { kind: SnapKind::After { prev_id: "loose".into() }, preview_pos: Pos2::ZERO, preview_w: 100.0 };
    assert!(!apply_snap("mover", &self_cycle, &mut blocks, &mut dropped, &mut z, &cat));
    assert!(!has_cycle(&blocks));
}

#[test]
fn z_order_and_hit_test_prioritize_front_and_inner_blocks() {
    let cat = BlockCatalog::load_embedded().unwrap();
    let mut blocks = HashMap::new();
    let mut c = mk("control_if", None, None, true);
    c.inputs.insert("SUBSTACK".into(), json!([2, "inner"]));
    blocks.insert("a".into(), c);
    blocks.insert("inner".into(), mk("motion_movesteps", Some("a"), None, false));
    blocks.insert("b".into(), mk("motion_turnright", None, None, true));

    let dropped = HashMap::new();
    let mut origins = compute_top_origins(&blocks, &dropped, Pos2::ZERO, Vec2::ZERO, 1.0);
    let orig_b_x = origins.iter().find(|(id, _)| id == "b").unwrap().1.x;

    let mut z = Vec::new();
    bring_to_front(&mut z, "a");
    sort_origins_by_z(&mut origins, &z, None);
    assert_eq!(origins.last().unwrap().0, "a");
    assert!((origins.iter().find(|(id, _)| id == "b").unwrap().1.x - orig_b_x).abs() < 0.01);

    // Dragged stack always draws last even above z_order.
    sort_origins_by_z(&mut origins, &z, Some("b"));
    assert_eq!(origins.last().unwrap().0, "b");

    // Hit-test inside C-block picks inner block before outer C-block.
    let (cl, _) = layout_stack("a", Pos2::ZERO, &cat, &blocks, 1.0, &mut HashSet::new());
    let inner_pt = Pos2::new(cl[0].pos.x + 40.0, cl[0].pos.y + cl[0].header_h + 12.0);
    assert_eq!(hit_test_stacks(inner_pt, &[cl], 1.0).unwrap().id, "inner");
}

