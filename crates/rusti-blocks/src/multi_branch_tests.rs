use crate::catalog::BlockCatalog;
use crate::collapse;
use crate::layout::layout_stack;
use crate::multi_branch::{
    add_branch, branch_count, has_else_branch, remove_branch, toggle_else,
};
use crate::ops;
use crate::palette;
use crate::quick_add;
use egui::Pos2;
use rusti_player::project::BlockDef;
use serde_json::json;
use std::collections::{HashMap, HashSet};

fn mk_block(opcode: &str, parent: Option<&str>) -> BlockDef {
    BlockDef {
        opcode: opcode.into(),
        next: None,
        parent: parent.map(String::from),
        inputs: HashMap::new(),
        fields: HashMap::new(),
        shadow: false,
        top_level: parent.is_none(),
        collapsed: false,
    }
}

#[test]
fn if_else_if_and_switch_add_remove_branches_keep_layout_and_links() {
    let cat = BlockCatalog::load_embedded().unwrap();
    let mut blocks = HashMap::new();
    let ie_id = palette::instantiate_block(cat.get_block("control_if_else_if").unwrap(), &mut blocks);
    assert_eq!(branch_count(&blocks[&ie_id]), 1);
    assert!(has_else_branch(&blocks[&ie_id]));

    let (mut dropped, mut z) = (HashMap::new(), Vec::new());
    let mut vis = HashSet::new();
    let (l1, h1) = layout_stack(&ie_id, Pos2::ZERO, &cat, &blocks, 1.0, &mut vis);
    assert_eq!(l1[0].extra_branches.len(), 2); // else-if 1 + else

    // Añadir segunda rama else-if y enlazar condición + substack dentro de ella.
    assert_eq!(add_branch(blocks.get_mut(&ie_id).unwrap()), Some(2));
    assert_eq!(branch_count(&blocks[&ie_id]), 2);
    blocks.insert("c2".into(), mk_block("sensing_mousedown", Some(&ie_id)));
    blocks.insert("s2".into(), mk_block("looks_show", Some(&ie_id)));
    blocks.get_mut(&ie_id).unwrap().inputs.insert("CONDITION_2".into(), json!([2, "c2"]));
    blocks.get_mut(&ie_id).unwrap().inputs.insert("SUBSTACK_2".into(), json!([2, "s2"]));
    assert!(ops::verify_links_integrity(&blocks).is_ok());

    vis.clear();
    let (l2, h2) = layout_stack(&ie_id, Pos2::ZERO, &cat, &blocks, 1.0, &mut vis);
    assert_eq!(l2[0].extra_branches.len(), 3);
    assert!(h2 > h1, "expected dynamic height to grow ({h2} > {h1})");

    // Plegado cuenta todos los bloques internos de las ramas.
    assert_eq!(collapse::count_collapsed_children(&ie_id, l2[0].shape, &blocks), 1);

    // Quitar rama 2 debe expulsar c2 y s2 sin borrarlos ni romper enlaces.
    assert!(remove_branch(&ie_id, &mut blocks, &mut dropped, &mut z, Pos2::new(10.0, 20.0)));
    assert_eq!(branch_count(&blocks[&ie_id]), 1);
    assert!(blocks["c2"].top_level && blocks["c2"].parent.is_none());
    assert!(blocks["s2"].top_level && blocks["s2"].parent.is_none());
    assert!(dropped.contains_key("c2") && dropped.contains_key("s2"));
    assert!(ops::verify_links_integrity(&blocks).is_ok());

    // Desactivar `else` también debe mantener enlaces íntegros y reducir altura.
    assert!(toggle_else(&ie_id, &mut blocks, &mut dropped, &mut z, Pos2::ZERO));
    assert!(!has_else_branch(&blocks[&ie_id]));
    vis.clear();
    let (l_no_else, h_no_else) = layout_stack(&ie_id, Pos2::ZERO, &cat, &blocks, 1.0, &mut vis);
    assert_eq!(l_no_else[0].extra_branches.len(), 1);
    assert!(h_no_else < h1);
    assert!(ops::verify_links_integrity(&blocks).is_ok());

    // Switch: mínimo 1 caso, añade caso 2 y lo quita limpiamente.
    let mut sw_blocks = HashMap::new();
    let sw_id = palette::instantiate_block(cat.get_block("control_switch").unwrap(), &mut sw_blocks);
    assert_eq!(branch_count(&sw_blocks[&sw_id]), 1);
    assert!(!remove_branch(&sw_id, &mut sw_blocks, &mut dropped, &mut z, Pos2::ZERO));
    assert_eq!(add_branch(sw_blocks.get_mut(&sw_id).unwrap()), Some(2));
    assert_eq!(branch_count(&sw_blocks[&sw_id]), 2);
    sw_blocks.insert("sb2".into(), mk_block("looks_hide", Some(&sw_id)));
    sw_blocks.get_mut(&sw_id).unwrap().inputs.insert("SUBSTACK_2".into(), json!([2, "sb2"]));
    assert!(ops::verify_links_integrity(&sw_blocks).is_ok());
    vis.clear();
    let (lsw, _) = layout_stack(&sw_id, Pos2::ZERO, &cat, &sw_blocks, 1.0, &mut vis);
    assert_eq!(lsw[0].extra_branches.len(), 3); // caso 1, caso 2, por defecto
    assert!(remove_branch(&sw_id, &mut sw_blocks, &mut dropped, &mut z, Pos2::ZERO));
    assert_eq!(branch_count(&sw_blocks[&sw_id]), 1);
    assert!(sw_blocks["sb2"].top_level && sw_blocks["sb2"].parent.is_none());
    assert!(ops::verify_links_integrity(&sw_blocks).is_ok());
}

#[test]
fn quick_add_and_collapse_find_new_control_blocks() {
    let cat = BlockCatalog::load_embedded().unwrap();
    for query in ["según", "mientras", "todo de una vez", "salir del bucle", "siguiente iteración", "esperar hasta que", "control_for", "control_if_else_if"] {
        let hits = quick_add::filter_catalog_blocks(&cat, query);
        assert!(!hits.is_empty(), "Quick Add should find '{}'", query);
    }
}

