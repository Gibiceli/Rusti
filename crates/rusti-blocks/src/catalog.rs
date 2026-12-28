use egui::Color32;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

pub const EMBEDDED_CATALOG_JSON: &str = include_str!("../../../assets/blocks_catalog.json");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeTokens {
    pub name: String,
    pub bg: String,
    pub panel: String,
    pub canvas: String,
    pub grid: String,
    pub accent: String,
    pub text: String,
    #[serde(rename = "textMuted")]
    pub text_muted: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryDef {
    pub id: String,
    pub name: String,
    pub color: String,
    #[serde(rename = "colorSecondary")]
    pub color_secondary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extension: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockShape {
    Hat,
    Stack,
    CBlock,
    CElse,
    CMulti,
    Cap,
    Reporter,
    Boolean,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputSpec {
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub default: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockSpec {
    pub opcode: String,
    pub category: String,
    pub shape: BlockShape,
    pub label: String,
    #[serde(default)]
    pub inputs: Vec<InputSpec>,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extension: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockCatalog {
    pub version: u32,
    #[serde(default)]
    pub themes: HashMap<String, ThemeTokens>,
    pub categories: Vec<CategoryDef>,
    pub blocks: Vec<BlockSpec>,
    #[serde(skip)]
    by_opcode: HashMap<String, usize>,
    #[serde(skip)]
    cat_colors: HashMap<String, (Color32, Color32)>,
}

impl BlockCatalog {
    pub fn load_embedded() -> Result<Self, String> {
        Self::from_json_str(EMBEDDED_CATALOG_JSON)
    }

    pub fn load_from_file(path: impl AsRef<Path>) -> Result<Self, String> {
        let raw = fs::read_to_string(path.as_ref())
            .map_err(|e| format!("No se pudo leer catálogo '{}': {}", path.as_ref().display(), e))?;
        Self::from_json_str(&raw)
    }

    pub fn from_json_str(raw: &str) -> Result<Self, String> {
        let mut cat: Self =
            serde_json::from_str(raw).map_err(|e| format!("Catálogo JSON inválido: {}", e))?;
        cat.rebuild_indices();
        Ok(cat)
    }

    fn rebuild_indices(&mut self) {
        self.by_opcode.clear();
        for (idx, b) in self.blocks.iter().enumerate() {
            self.by_opcode.insert(b.opcode.clone(), idx);
        }
        self.cat_colors.clear();
        for c in &self.categories {
            let primary = parse_hex(&c.color).unwrap_or(Color32::from_rgb(92, 141, 118));
            let secondary = parse_hex(&c.color_secondary).unwrap_or(Color32::from_rgb(56, 86, 72));
            self.cat_colors.insert(c.id.clone(), (primary, secondary));
        }
    }

    pub fn get_block(&self, opcode: &str) -> Option<&BlockSpec> {
        self.by_opcode.get(opcode).and_then(|&i| self.blocks.get(i))
    }

    pub fn colors_for_opcode(&self, opcode: &str) -> (Color32, Color32) {
        if let Some(spec) = self.get_block(opcode) {
            if let Some(&pair) = self.cat_colors.get(&spec.category) {
                return pair;
            }
        }
        (
            Color32::from_rgb(92, 141, 118),
            Color32::from_rgb(56, 86, 72),
        )
    }

    pub fn is_extension_active(ext: Option<&str>, active_extensions: &[String]) -> bool {
        match ext {
            None => true,
            Some(id) => active_extensions.iter().any(|a| a.eq_ignore_ascii_case(id)),
        }
    }

    pub fn visible_categories(&self, active_extensions: &[String]) -> Vec<&CategoryDef> {
        self.categories
            .iter()
            .filter(|c| Self::is_extension_active(c.extension.as_deref(), active_extensions))
            .collect()
    }

    pub fn is_block_visible_for_extensions(&self, spec: &BlockSpec, active_extensions: &[String]) -> bool {
        if spec.hidden {
            return false;
        }
        if !Self::is_extension_active(spec.extension.as_deref(), active_extensions) {
            return false;
        }
        if let Some(cat) = self.categories.iter().find(|c| c.id == spec.category) {
            if !Self::is_extension_active(cat.extension.as_deref(), active_extensions) {
                return false;
            }
        }
        true
    }

    pub fn blocks_in_category(&self, category_id: &str) -> Vec<&BlockSpec> {
        self.blocks
            .iter()
            .filter(|b| b.category == category_id && !b.hidden)
            .collect()
    }

    pub fn blocks_in_category_for_extensions(
        &self,
        category_id: &str,
        active_extensions: &[String],
    ) -> Vec<&BlockSpec> {
        self.blocks
            .iter()
            .filter(|b| b.category == category_id && self.is_block_visible_for_extensions(b, active_extensions))
            .collect()
    }
}

pub fn parse_hex(hex: &str) -> Option<Color32> {
    let s = hex.trim().trim_start_matches('#');
    if s.len() == 6 {
        let r = u8::from_str_radix(&s[0..2], 16).ok()?;
        let g = u8::from_str_radix(&s[2..4], 16).ok()?;
        let b = u8::from_str_radix(&s[4..6], 16).ok()?;
        return Some(Color32::from_rgb(r, g, b));
    }
    None
}

