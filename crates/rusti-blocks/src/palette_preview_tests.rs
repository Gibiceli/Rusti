use crate::catalog::{BlockCatalog, BlockShape};
use crate::inline_inputs::{tokenize_label, LabelSegment};
use crate::palette_preview::{
    effective_header_label, preview_badges, preview_badges_width, preview_branches,
    preview_total_height,
};

#[test]
fn previews_for_if_else_multi_branch_and_join_are_complete() {
    let cat = BlockCatalog::load_embedded().unwrap();

    let if_else = cat.get_block("control_if_else").unwrap();
    assert_eq!(effective_header_label(if_else), "si [CONDITION] entonces");
    let b_ie = preview_branches(if_else);
    assert_eq!(b_ie.len(), 1);
    assert_eq!(b_ie[0].label, "si no");

    let if_else_if = cat.get_block("control_if_else_if").unwrap();
    assert_eq!(effective_header_label(if_else_if), "si [CONDITION] entonces");
    assert_eq!(preview_badges(&if_else_if.opcode), &["-", "+", "else"]);
    let b_iei = preview_branches(if_else_if);
    assert_eq!(b_iei.len(), 2);
    assert_eq!(b_iei[0].label, "si no si");
    assert!(b_iei[0].is_boolean);
    assert_eq!(b_iei[1].label, "si no");
    assert!(b_iei[1].pill_default.is_none());

    let sw = cat.get_block("control_switch").unwrap();
    assert_eq!(effective_header_label(sw), "según [VALUE]");
    assert_eq!(preview_badges(&sw.opcode), &["-", "+"]);
    let b_sw = preview_branches(sw);
    assert_eq!(b_sw.len(), 2);
    assert_eq!(b_sw[0].label, "caso");
    assert_eq!(b_sw[0].pill_default.as_deref(), Some("1"));
    assert!(!b_sw[0].is_boolean);
    assert_eq!(b_sw[1].label, "por defecto");

    let join = cat.get_block("operator_join").unwrap();
    assert_eq!(preview_badges(&join.opcode), &["-", "+"]);
    assert!(preview_badges_width(&join.opcode, 1.0) > 25.0);

    let h_single = preview_total_height(cat.get_block("control_if").unwrap(), 27.0, 0.86);
    let h_else = preview_total_height(if_else, 27.0, 0.86);
    let h_multi = preview_total_height(if_else_if, 27.0, 0.86);
    assert!(h_else > h_single);
    assert!(h_multi > h_else);
    assert_eq!(h_multi, preview_total_height(sw, 27.0, 0.86));
}

#[test]
fn all_catalog_blocks_have_consistent_preview_metadata() {
    let cat = BlockCatalog::load_embedded().unwrap();
    for spec in &cat.blocks {
        let hdr = effective_header_label(spec);
        assert!(!hdr.trim().is_empty(), "empty preview header for {}", spec.opcode);
        if matches!(spec.shape, BlockShape::CElse | BlockShape::CMulti) {
            assert!(!preview_branches(spec).is_empty(), "missing branches for {}", spec.opcode);
        }
        let h = preview_total_height(spec, 27.0, 0.86);
        assert!(h >= 27.0, "invalid preview height {} for {}", h, spec.opcode);
        for seg in tokenize_label(hdr) {
            if let LabelSegment::Slot(name) = seg {
                assert!(
                    spec.inputs.iter().any(|i| i.name == name),
                    "slot [{}] in {} has no matching input",
                    name,
                    spec.opcode
                );
            }
        }
    }
}

