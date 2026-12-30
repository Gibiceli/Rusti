use crate::rml_atlas_tools::{
    export_rml_to_sparrow_xml, import_external_rml_into_object, import_sparrow_xml_into_rml,
    pack_rml_into_single_atlas,
};
use rusti_player::project::SpriteDef;
use rusti_player::rml::{parse_rml, serialize_rml, RmlCategory, RmlPivot, RmlSprite};
use rusti_player::rml_bridge::build_from_rml;
use std::collections::HashMap;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

fn write_png(path: &std::path::Path, w: u32, h: u32, rgba: [u8; 4]) {
    let mut buf = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..(w * h) { buf.extend_from_slice(&rgba); }
    image::save_buffer(path, &buf, w, h, image::ColorType::Rgba8).unwrap();
}

fn empty_sprite(name: &str) -> SpriteDef {
    SpriteDef {
        name: name.into(), is_stage: false, folder: String::new(), spawn_on_start: true,
        tags: Vec::new(), hitbox: Default::default(), hitboxes: Vec::new(),
        x: 0.0, y: 0.0, size: 100.0, direction: 90.0, visible: true, layer_order: 1,
        current_costume: 0, rotation_style: "all around".into(), variables: HashMap::new(),
        costumes: Vec::new(), animations: Vec::new(), rml_sprite: Some(RmlSprite::empty()),
        category_defs: Vec::new(), blocks: HashMap::new(), nodes: Vec::new(),
    }
}

#[test]
fn pack_export_xml_import_xml_and_import_external_rml_roundtrip() {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let root = std::env::temp_dir().join(format!("rusti_v049d_ed_{}", nanos));
    let _ = fs::remove_dir_all(&root);
    let hero_dir = root.join("objects/Hero");
    let clone_dir = root.join("objects/Clone");
    let imp_dir = root.join("objects/Imported");
    fs::create_dir_all(hero_dir.join("frames")).unwrap();
    fs::create_dir_all(clone_dir.join("frames")).unwrap();
    fs::create_dir_all(imp_dir.join("frames")).unwrap();
    fs::write(hero_dir.join("object.json"), r#"{"name":"Hero"}"#).unwrap();
    fs::write(clone_dir.join("object.json"), r#"{"name":"Clone"}"#).unwrap();
    fs::write(imp_dir.join("object.json"), r#"{"name":"Imported"}"#).unwrap();

    write_png(&hero_dir.join("frames/f0.png"), 20, 24, [255, 0, 0, 255]);
    write_png(&hero_dir.join("frames/f1.png"), 22, 24, [0, 255, 0, 255]);
    write_png(&hero_dir.join("frames/f2.png"), 18, 20, [0, 0, 255, 255]);

    let mut hero = empty_sprite("Hero");
    hero.rml_sprite = Some(RmlSprite {
        version: 1,
        settings: Default::default(),
        categories: vec![RmlCategory {
            name: "walk".into(), fps: 12.0, pivot: RmlPivot::Fixed(10.0, 24.0),
            frames: vec!["frames/f0.png".into(), "frames/f1.png".into(), "frames/f2.png".into()],
            ..RmlCategory::default()
        }],
    });

    // 1. Unir 3 PNGs sueltos en 1 sola imagen con rects válidos
    assert_eq!(pack_rml_into_single_atlas(&root, &mut hero).unwrap(), 3);
    assert!(hero_dir.join("frames/atlas_packed.png").is_file());
    let h_rml = hero.rml_sprite.as_ref().unwrap();
    assert_eq!(h_rml.all_frame_paths(), vec!["frames/atlas_packed.png"]);
    assert!(h_rml.categories[0].frame_rect(0).is_some());
    assert!(h_rml.categories[0].frame_rect(2).is_some());
    assert_eq!(h_rml.categories[0].pivot, RmlPivot::Fixed(10.0, 24.0));
    fs::write(hero_dir.join("sprite.rml"), serialize_rml(h_rml)).unwrap();

    // 2. Exportar a Sparrow .xml + .png
    let xml_out = root.join("exports/hero_sparrow.xml");
    let (png_out, xml_path) = export_rml_to_sparrow_xml(&root, &hero, &xml_out).unwrap();
    assert!(png_out.is_file() && xml_path.is_file());

    // 3. Importar ese XML en otro objeto ("Clone") sin explotar en PNGs sueltos
    let mut clone = empty_sprite("Clone");
    assert_eq!(import_sparrow_xml_into_rml(&root, &mut clone, &xml_path, Some(&png_out)).unwrap(), 1);
    let c_rml = clone.rml_sprite.as_ref().unwrap();
    assert_eq!(c_rml.all_frame_paths().len(), 1);
    assert_eq!(c_rml.categories[0].name, "walk");
    assert_eq!(c_rml.categories[0].frames.len(), 3);

    // 4. Importar .rml externo en "Imported" y validar carga en rusti_player
    let mut imported = empty_sprite("Imported");
    assert_eq!(import_external_rml_into_object(&root, &mut imported, &hero_dir.join("sprite.rml")).unwrap(), 1);
    let i_rml = imported.rml_sprite.as_ref().unwrap();
    let round_rml = parse_rml(&serialize_rml(i_rml)).unwrap();
    let loaded = build_from_rml(&imp_dir, &round_rml);
    assert_eq!(loaded.costumes.len(), 1, "debe deduplicar a 1 sola textura GPU");
    assert_eq!(loaded.animations[0].frames.len(), 3);
    assert_eq!(loaded.category_defs[0].pivot, (10.0, 24.0));

    let _ = fs::remove_dir_all(&root);
}
