use crate::object_io::find_object_dir;
use crate::sprite_rml_io::{ensure_rml_sprite, unique_frame_rel_path};
use eframe::egui::{Color32, Mesh, Painter, Pos2, Rect, RichText, TextureHandle, Ui};
use rusti_player::animation::{atlas_frame_logical_size, compute_atlas_frame_quad_params, AtlasFrame};
use rusti_player::atlas_xml::{parse_sparrow_xml, split_anim_prefix_and_index, DEFAULT_SPARROW_FPS};
use rusti_player::costume::load_costume_image;
use rusti_player::project::SpriteDef;
use rusti_player::rml::{parse_rml, RmlCategory, RmlLoopMode, RmlSprite};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

const ATLAS_PAD: u32 = 2;
const MAX_ATLAS_DIM: u32 = 4096;

fn decode_rgba(path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("png").to_ascii_lowercase();
    let img = load_costume_image(path, &ext);
    if img.width == 0 || img.height == 0 || img.rgba.is_empty() { return Err(format!("No se pudo decodificar '{}'", path.display())); }
    Ok((img.width as u32, img.height as u32, img.rgba))
}

fn crop_sub_rgba(src_w: u32, src_h: u32, rgba: &[u8], af: AtlasFrame) -> (u32, u32, Vec<u8>) {
    let (cw, ch) = (af.w.min(src_w.saturating_sub(af.x)).max(1), af.h.min(src_h.saturating_sub(af.y)).max(1));
    let mut out = vec![0u8; (cw * ch * 4) as usize];
    for y in 0..ch {
        for x in 0..cw {
            let si = (((af.y + y) * src_w + (af.x + x)) * 4) as usize;
            let di = ((y * cw + x) * 4) as usize;
            if si + 4 <= rgba.len() { out[di..di + 4].copy_from_slice(&rgba[si..si + 4]); }
        }
    }
    if !af.rotated { return (cw, ch, out); }
    // Sparrow rotated=true stores frames rotated 90 deg CW; rotate 90 deg CCW back upright.
    let (ow, oh) = (ch, cw);
    let mut rot = vec![0u8; (ow * oh * 4) as usize];
    for y in 0..oh {
        for x in 0..ow {
            let sx = cw - 1 - y;
            let sy = x;
            let si = ((sy * cw + sx) * 4) as usize;
            let di = ((y * ow + x) * 4) as usize;
            rot[di..di + 4].copy_from_slice(&out[si..si + 4]);
        }
    }
    (ow, oh, rot)
}

#[derive(Clone)]
struct PackedInput { w: u32, h: u32, rgba: Vec<u8> }

/// Shelf packing con padding de 2 px y tope duro de 4096×4096.
fn shelf_pack(items: &[PackedInput]) -> Result<(u32, u32, Vec<u8>, Vec<(u32, u32)>), String> {
    if items.is_empty() { return Err("No hay frames para empaquetar".into()); }
    let total_area: u64 = items.iter().map(|i| (i.w as u64 + ATLAS_PAD as u64) * (i.h as u64 + ATLAS_PAD as u64)).sum();
    let max_item_w = items.iter().map(|i| i.w + ATLAS_PAD * 2).max().unwrap_or(64);
    let target_w = ((total_area as f64).sqrt().ceil() as u32).max(max_item_w).clamp(16, MAX_ATLAS_DIM);
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by(|&a, &b| items[b].h.cmp(&items[a].h).then_with(|| items[b].w.cmp(&items[a].w)));

    let (mut cx, mut cy, mut shelf_h, mut sheet_w) = (ATLAS_PAD, ATLAS_PAD, 0u32, 0u32);
    let mut coords = vec![(0u32, 0u32); items.len()];
    for idx in order {
        let it = &items[idx];
        if cx + it.w + ATLAS_PAD > target_w && cx > ATLAS_PAD {
            cx = ATLAS_PAD;
            cy = cy.saturating_add(shelf_h).saturating_add(ATLAS_PAD);
            shelf_h = 0;
        }
        if cy + it.h + ATLAS_PAD > MAX_ATLAS_DIM || cx + it.w + ATLAS_PAD > MAX_ATLAS_DIM {
            return Err("El atlas supera el límite máximo de 4096×4096 px".into());
        }
        coords[idx] = (cx, cy);
        sheet_w = sheet_w.max(cx + it.w + ATLAS_PAD);
        cx += it.w + ATLAS_PAD;
        shelf_h = shelf_h.max(it.h);
    }
    let sheet_h = (cy + shelf_h + ATLAS_PAD).clamp(1, MAX_ATLAS_DIM);
    let sheet_w = sheet_w.clamp(1, MAX_ATLAS_DIM);
    let mut canvas = vec![0u8; (sheet_w * sheet_h * 4) as usize];
    for (idx, &(px, py)) in coords.iter().enumerate() {
        let it = &items[idx];
        for y in 0..it.h {
            let src_row = (y * it.w * 4) as usize;
            let dst_row = (((py + y) * sheet_w + px) * 4) as usize;
            let len = (it.w * 4) as usize;
            canvas[dst_row..dst_row + len].copy_from_slice(&it.rgba[src_row..src_row + len]);
        }
    }
    Ok((sheet_w, sheet_h, canvas, coords))
}

fn save_rgba_png(path: &Path, w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
    if let Some(p) = path.parent() { fs::create_dir_all(p).map_err(|e| e.to_string())?; }
    image::save_buffer(path, rgba, w, h, image::ColorType::Rgba8).map_err(|e| format!("Error guardando PNG '{}': {}", path.display(), e))
}

#[derive(Hash, Eq, PartialEq)]
struct FrameKey { path: String, rect: Option<(u32, u32, u32, u32, bool)> }

fn pack_rml_frames(obj_dir: &Path, rml: &RmlSprite) -> Result<(u32, u32, Vec<u8>, Vec<Vec<AtlasFrame>>), String> {
    let mut decoded: HashMap<String, (u32, u32, Vec<u8>)> = HashMap::new();
    let mut key_to_idx: HashMap<FrameKey, usize> = HashMap::new();
    let mut inputs: Vec<PackedInput> = Vec::new();
    let mut cat_slots: Vec<Vec<(usize, Option<AtlasFrame>)>> = Vec::new();

    for cat in &rml.categories {
        let mut slots = Vec::with_capacity(cat.frames.len());
        for (fi, rel) in cat.frames.iter().enumerate() {
            let norm = rel.replace('\\', "/");
            let af = cat.frame_rect(fi);
            let fkey = FrameKey { path: norm.clone(), rect: af.map(|r| (r.x, r.y, r.w, r.h, r.rotated)) };
            let idx = if let Some(&existing) = key_to_idx.get(&fkey) {
                existing
            } else {
                if !decoded.contains_key(&norm) {
                    let data = decode_rgba(&obj_dir.join(&norm))?;
                    decoded.insert(norm.clone(), data);
                }
                let (sw, sh, ref rgba) = decoded[&norm];
                let (iw, ih, irgba) = match af {
                    Some(r) => crop_sub_rgba(sw, sh, rgba, r),
                    None => (sw, sh, rgba.clone()),
                };
                let new_i = inputs.len();
                inputs.push(PackedInput { w: iw, h: ih, rgba: irgba });
                key_to_idx.insert(fkey, new_i);
                new_i
            };
            slots.push((idx, af));
        }
        cat_slots.push(slots);
    }
    let (sw, sh, rgba, coords) = shelf_pack(&inputs)?;
    let mut out_rects = Vec::with_capacity(cat_slots.len());
    for slots in cat_slots {
        out_rects.push(slots.into_iter().map(|(idx, prev)| {
            let (px, py) = coords[idx];
            let it = &inputs[idx];
            let (fx, fy, fw, fh) = prev.map_or((0, 0, None, None), |r| (r.frame_x, r.frame_y, r.frame_w, r.frame_h));
            AtlasFrame { x: px, y: py, w: it.w, h: it.h, frame_x: fx, frame_y: fy, frame_w: fw, frame_h: fh, rotated: false }
        }).collect());
    }
    Ok((sw, sh, rgba, out_rects))
}

/// Opción A — Empaqueta los frames actuales del `.rml` en `frames/atlas_packed.png` (padding 2 px).
pub fn pack_rml_into_single_atlas(work_dir: &Path, obj: &mut SpriteDef) -> Result<usize, String> {
    let obj_dir = find_object_dir(&work_dir.join("objects"), &obj.name)
        .ok_or_else(|| format!("No se encontró carpeta para '{}'", obj.name))?;
    let rml = ensure_rml_sprite(obj);
    if !rml.categories.iter().any(|c| !c.frames.is_empty()) {
        return Err("No hay frames para unir en atlas".into());
    }
    let (sw, sh, rgba, out_rects) = pack_rml_frames(&obj_dir, rml)?;
    save_rgba_png(&obj_dir.join("frames/atlas_packed.png"), sw, sh, &rgba)?;
    let mut count = 0usize;
    for (ci, rects) in out_rects.into_iter().enumerate() {
        let cat = &mut rml.categories[ci];
        cat.frames = vec!["frames/atlas_packed.png".to_string(); rects.len()];
        cat.frame_rects = rects.into_iter().map(Some).collect();
        count += cat.frames.len();
    }
    Ok(count)
}

/// Opción B — Importa un `.xml` Sparrow + su 1 sola imagen `.png` como categorías `.rml` con `rect/trim/rotated`.
pub fn import_sparrow_xml_into_rml(
    work_dir: &Path, obj: &mut SpriteDef, xml_path: &Path, png_override: Option<&Path>,
) -> Result<usize, String> {
    let obj_dir = find_object_dir(&work_dir.join("objects"), &obj.name)
        .ok_or_else(|| format!("No se encontró carpeta para '{}'", obj.name))?;
    let xml = fs::read_to_string(xml_path).map_err(|e| format!("Error leyendo XML: {}", e))?;
    let parsed = parse_sparrow_xml(&xml)?;
    let png_src = png_override.map(Path::to_path_buf)
        .or_else(|| parsed.image_path.as_deref().map(|ip| xml_path.parent().unwrap_or(Path::new(".")).join(ip)))
        .unwrap_or_else(|| xml_path.with_extension("png"));
    if !png_src.is_file() { return Err(format!("No se encontró la imagen '{}'", png_src.display())); }

    let frames_dir = obj_dir.join("frames");
    fs::create_dir_all(&frames_dir).map_err(|e| e.to_string())?;
    let rml = ensure_rml_sprite(obj);
    let stem = png_src.file_stem().and_then(|s| s.to_str()).unwrap_or("atlas");
    let ext = png_src.extension().and_then(|e| e.to_str()).unwrap_or("png").to_ascii_lowercase();
    let rel = unique_frame_rel_path(&frames_dir, rml, stem, &ext);
    fs::copy(&png_src, obj_dir.join(&rel)).map_err(|e| format!("Error copiando PNG: {}", e))?;

    let fps = parsed.fps.unwrap_or(DEFAULT_SPARROW_FPS);
    let mut groups: BTreeMap<String, Vec<(Option<u32>, usize, AtlasFrame)>> = BTreeMap::new();
    for (ord, st) in parsed.subtextures.iter().enumerate() {
        let (prefix, num) = split_anim_prefix_and_index(&st.name);
        groups.entry(prefix).or_default().push((num, ord, st.frame));
    }
    let mut added_cats = 0usize;
    for (name, mut entries) in groups {
        entries.sort_by_key(|(num, ord, _)| (num.unwrap_or(u32::MAX), *ord));
        let mut cat = RmlCategory { name: name.clone(), fps, loop_mode: RmlLoopMode::Loop, ..RmlCategory::default() };
        for (_, _, af) in entries { cat.push_frame(rel.clone(), Some(af)); }
        if !rml.categories.is_empty() {
            if let Some(pos) = rml.categories.iter().position(|c| c.name.eq_ignore_ascii_case(&name)) { rml.categories[pos] = cat; }
            else { rml.categories.push(cat); }
        } else { rml.categories.push(cat); }
        added_cats += 1;
    }
    Ok(added_cats)
}

/// Opción C — Importa un `sprite.rml` externo copiando solo sus imágenes referenciadas a `frames/`.
pub fn import_external_rml_into_object(work_dir: &Path, obj: &mut SpriteDef, rml_path: &Path) -> Result<usize, String> {
    let obj_dir = find_object_dir(&work_dir.join("objects"), &obj.name).ok_or_else(|| format!("No se encontró carpeta para '{}'", obj.name))?;
    let src_dir = rml_path.parent().unwrap_or(Path::new("."));
    let ext_doc = parse_rml(&fs::read_to_string(rml_path).map_err(|e| format!("Error leyendo .rml: {}", e))?)?;
    let frames_dir = obj_dir.join("frames"); fs::create_dir_all(&frames_dir).map_err(|e| e.to_string())?;
    let rml = ensure_rml_sprite(obj);
    let mut remap: HashMap<String, String> = HashMap::new();
    for old_rel in ext_doc.all_frame_paths() {
        let src_file = src_dir.join(&old_rel);
        if !src_file.is_file() { continue; }
        let stem = src_file.file_stem().and_then(|s| s.to_str()).unwrap_or("frame");
        let ext = src_file.extension().and_then(|e| e.to_str()).unwrap_or("png").to_ascii_lowercase();
        let new_rel = unique_frame_rel_path(&frames_dir, rml, stem, &ext);
        fs::copy(&src_file, obj_dir.join(&new_rel)).map_err(|e| e.to_string())?;
        remap.insert(old_rel, new_rel);
    }
    let mut added = 0usize;
    for mut cat in ext_doc.categories {
        cat.ensure_frame_rects_len();
        for f in &mut cat.frames { if let Some(nr) = remap.get(&f.replace('\\', "/")) { *f = nr.clone(); } }
        if let Some(pos) = rml.categories.iter().position(|c| c.name.eq_ignore_ascii_case(&cat.name)) { rml.categories[pos] = cat; }
        else { rml.categories.push(cat); }
        added += 1;
    }
    Ok(added)
}

/// Opción D — Exporta a Sparrow `<stem>.xml` + `<stem>.png`, reutilizando la hoja si ya estaba unida.
pub fn export_rml_to_sparrow_xml(work_dir: &Path, obj: &SpriteDef, out_xml_path: &Path) -> Result<(PathBuf, PathBuf), String> {
    let obj_dir = find_object_dir(&work_dir.join("objects"), &obj.name)
        .ok_or_else(|| format!("No se encontró carpeta para '{}'", obj.name))?;
    let rml = obj.rml_sprite.as_ref().ok_or_else(|| "El objeto no tiene sprite.rml".to_string())?;
    if !rml.categories.iter().any(|c| !c.frames.is_empty()) { return Err("El sprite no tiene frames".into()); }
    let stem = out_xml_path.file_stem().and_then(|s| s.to_str()).unwrap_or("sprite");
    let png_name = format!("{}.png", stem);
    let out_png = out_xml_path.with_file_name(&png_name);
    let unique_paths = rml.all_frame_paths();
    let all_packed = unique_paths.len() == 1 && rml.categories.iter().all(|c| (0..c.frames.len()).all(|i| c.frame_rect(i).is_some()));

    if let Some(p) = out_xml_path.parent() { fs::create_dir_all(p).map_err(|e| e.to_string())?; }
    let rects_by_cat: Vec<Vec<AtlasFrame>> = if all_packed {
        fs::copy(obj_dir.join(&unique_paths[0]), &out_png).map_err(|e| format!("Error copiando atlas: {}", e))?;
        rml.categories.iter().map(|c| (0..c.frames.len()).filter_map(|i| c.frame_rect(i)).collect()).collect()
    } else {
        let (sw, sh, rgba, packed) = pack_rml_frames(&obj_dir, rml)?;
        save_rgba_png(&out_png, sw, sh, &rgba)?;
        packed
    };
    let mut xml = format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<TextureAtlas imagePath=\"{}\">\n", png_name);
    for (ci, cat) in rml.categories.iter().enumerate() {
        for (fi, af) in rects_by_cat[ci].iter().enumerate() {
            let mut attrs = format!("name=\"{}{:04}\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"", cat.name, fi, af.x, af.y, af.w, af.h);
            if af.frame_x != 0 || af.frame_y != 0 || af.frame_w.is_some() || af.frame_h.is_some() {
                let (lw, lh) = atlas_frame_logical_size(af);
                attrs.push_str(&format!(" frameX=\"{}\" frameY=\"{}\" frameWidth=\"{}\" frameHeight=\"{}\"", af.frame_x, af.frame_y, lw.round() as u32, lh.round() as u32));
            }
            if af.rotated { attrs.push_str(" rotated=\"true\""); }
            xml.push_str(&format!("  <SubTexture {} />\n", attrs));
        }
    }
    xml.push_str("</TextureAtlas>\n");
    fs::write(out_xml_path, xml).map_err(|e| format!("Error escribiendo XML: {}", e))?;
    Ok((out_png, out_xml_path.to_path_buf()))
}

/// Pinta un frame `.rml` en Sprite Studio recortando UV (y rotando 90° si `rotated == true`).
pub fn paint_rml_frame(painter: &Painter, tex: &TextureHandle, sr: Rect, af_opt: Option<AtlasFrame>) {
    let Some(af) = af_opt else {
        painter.image(tex.id(), sr, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        return;
    };
    let sz = tex.size_vec2();
    let p = compute_atlas_frame_quad_params(sz.x.max(1.0), sz.y.max(1.0), af);
    let mut mesh = Mesh::with_texture(tex.id());
    let pts = [sr.left_top(), sr.right_top(), sr.right_bottom(), sr.left_bottom()];
    for i in 0..4 {
        mesh.vertices.push(eframe::egui::epaint::Vertex { pos: pts[i], uv: Pos2::new(p.uv_corners[i][0], p.uv_corners[i][1]), color: Color32::WHITE });
    }
    mesh.add_triangle(0, 1, 2); mesh.add_triangle(0, 2, 3);
    painter.add(eframe::egui::Shape::mesh(mesh));
}

/// Botones compactos de herramientas Atlas / XML / RML para Editar y Ajustes.
pub fn show_atlas_tools_card(ui: &mut Ui, work_dir: &Path, obj: &mut SpriteDef) -> Option<(bool, bool, Option<RmlSprite>, String)> {
    let mut res = None;
    let before = obj.rml_sprite.clone();
    crate::sprite_studio_theme::studio_card(ui, "Atlas / XML / RML", |ui| {
        if ui.button("Unir en 1 imagen (Atlas)").on_hover_text("Empaqueta los frames en frames/atlas_packed.png (padding 2px, reversible con Ctrl+Z)").clicked() {
            res = Some(match pack_rml_into_single_atlas(work_dir, obj) {
                Ok(n) => (true, true, before.clone(), format!("Atlas unido: {} frames en 1 imagen", n)),
                Err(e) => (false, false, None, e),
            });
        }
        ui.horizontal(|ui| {
            if ui.button("Importar XML...").clicked() {
                if let Some(xml) = rfd::FileDialog::new().add_filter("Sparrow XML", &["xml"]).pick_file() {
                    let png_opt = {
                        let raw = fs::read_to_string(&xml).unwrap_or_default();
                        let guess = parse_sparrow_xml(&raw).ok().and_then(|a| a.image_path)
                            .map(|ip| xml.parent().unwrap_or(Path::new(".")).join(ip)).unwrap_or_else(|| xml.with_extension("png"));
                        if guess.is_file() { Some(guess) } else { rfd::FileDialog::new().set_title("Selecciona la imagen PNG del atlas").add_filter("PNG", &["png"]).pick_file() }
                    };
                    if let Some(png) = png_opt {
                        res = Some(match import_sparrow_xml_into_rml(work_dir, obj, &xml, Some(&png)) {
                            Ok(n) => (true, true, before.clone(), format!("XML importado: {} animación(es)", n)),
                            Err(e) => (false, false, None, e),
                        });
                    }
                }
            }
            if ui.button("Importar .rml...").clicked() {
                if let Some(rp) = rfd::FileDialog::new().add_filter("Rusti Sprite", &["rml"]).pick_file() {
                    res = Some(match import_external_rml_into_object(work_dir, obj, &rp) {
                        Ok(n) => (true, true, before.clone(), format!("RML importado: {} categoría(s)", n)),
                        Err(e) => (false, false, None, e),
                    });
                }
            }
        });
        if ui.button("Exportar XML...").clicked() {
            if let Some(out) = rfd::FileDialog::new().set_file_name(format!("{}.xml", obj.name)).add_filter("Sparrow XML", &["xml"]).save_file() {
                res = Some(match export_rml_to_sparrow_xml(work_dir, obj, &out) {
                    Ok((_, xp)) => (false, false, None, format!("XML exportado: {}", xp.display())),
                    Err(e) => (false, false, None, e),
                });
            }
        }
        ui.label(RichText::new("Opcional · conserva pivotes, FPS, hitboxes y sensores.").small().weak());
    });
    res
}
