pub mod canvas;
pub mod catalog;

pub use canvas::BlocksCanvas;
pub use catalog::{BlockCatalog, BlockShape, BlockSpec, CategoryDef, InputSpec, ThemeTokens};

#[cfg(test)]
mod tests {
    use super::*;
    use rusti_player::RustiProject;
    use std::path::Path;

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
}

