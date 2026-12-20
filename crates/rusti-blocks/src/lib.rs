pub mod canvas;
pub mod catalog;
pub mod context_menu;
pub mod drag;
pub mod inline_inputs;
pub mod layout;
pub mod ops;
pub mod palette;
pub mod shapes;
pub mod snap;

pub use canvas::BlocksCanvas;
pub use catalog::{BlockCatalog, BlockShape, BlockSpec, CategoryDef, InputSpec, ThemeTokens};

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Pos2, Rect, Vec2};
    use rusti_player::RustiProject;
    use std::path::Path;

    fn is_monotone_x(pts: &[Pos2]) -> bool {
        pts.windows(2).all(|w| w[1].x + 1e-4 >= w[0].x)
    }

    #[test]
    fn loads_embedded_blocks_catalog_with_all_categories() {
        let cat = BlockCatalog::load_embedded().expect("embedded catalog should load");
        assert!(cat.categories.len() >= 9);
        assert!(cat.blocks.len() >= 60);
        assert!(cat.get_block("event_whenflagclicked").is_some());
        assert!(cat.get_block("pmCamera_followTargetSmooth").is_some());
        assert!(cat.get_block("rustiTime_changeXYWithDt").is_some());
    }

    #[test]
    fn resolves_demo_rusti_folder_blocks_against_catalog() {
        let cat = BlockCatalog::load_embedded().unwrap();
        let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo_rusti_folder");
        if demo.is_dir() {
            let proj = RustiProject::load_from_folder(&demo).unwrap();
            let dango = proj.objects.iter().find(|o| o.name == "Dango").unwrap();
            assert!(!dango.blocks.is_empty());
            for blk in dango.blocks.values() {
                assert!(
                    cat.get_block(&blk.opcode).is_some() || blk.shadow,
                    "Opcode no encontrado en catálogo: {}",
                    blk.opcode
                );
            }
        }
    }

    #[test]
    fn hat_has_curved_dome_and_bottom_notch() {
        let rect = Rect::from_min_size(Pos2::new(20.0, 40.0), Vec2::new(220.0, 32.0));
        let (top, bottom) = shapes::build_block_edges(rect, BlockShape::Hat, 1.0);
        assert!(is_monotone_x(&top));
        assert!(is_monotone_x(&bottom));
        assert!(top.iter().any(|p| p.y < rect.min.y - 6.0));
        assert!(bottom.iter().any(|p| p.y > rect.max.y + 3.0));
    }

    #[test]
    fn stack_has_top_and_bottom_notches() {
        let rect = Rect::from_min_size(Pos2::new(20.0, 40.0), Vec2::new(220.0, 30.0));
        let (top, bottom) = shapes::build_block_edges(rect, BlockShape::Stack, 1.0);
        assert!(is_monotone_x(&top));
        assert!(is_monotone_x(&bottom));
        assert!(top.iter().any(|p| p.y > rect.min.y + 3.0));
        assert!(bottom.iter().any(|p| p.y > rect.max.y + 3.0));
    }

    #[test]
    fn cap_has_top_notch_and_flat_bottom() {
        let rect = Rect::from_min_size(Pos2::new(20.0, 40.0), Vec2::new(220.0, 30.0));
        let (top, bottom) = shapes::build_block_edges(rect, BlockShape::Cap, 1.0);
        assert!(is_monotone_x(&top));
        assert!(is_monotone_x(&bottom));
        assert!(top.iter().any(|p| p.y > rect.min.y + 3.0));
        assert!(bottom.iter().all(|p| p.y <= rect.max.y + 0.01));
    }
}
