//! I/O helpers for the integrated Image Editor (`PixelCanvas` PNG, `SvgDocument` SVG,
//! new drawing creation in `work_dir/frames/`, OS external launch, and `mtime` polling).

use crate::object_io::find_object_dir;
use crate::sprite_rml_io::{
    ensure_rml_sprite, sync_object_from_rml_in_memory, unique_frame_rel_path, write_rml_to_dir,
};
use image::ImageFormat;
use rusti_core::pixel_doc::{PixelCanvas, MAX_PIXEL_CANVAS_DIM};
use rusti_core::svg_doc::SvgDocument;
use rusti_player::project::SpriteDef;
use rusti_player::rml::{RmlCategory, RmlHitbox, RmlLoopMode, RmlPivot};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStamp {
    pub mtime_ns: u128,
    pub size: u64,
}

pub fn read_file_stamp(path: &Path) -> Option<FileStamp> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Some(FileStamp { mtime_ns, size: meta.len() })
}

/// Lightweight throttled watcher checking `mtime` + byte size of the active frame file.
#[derive(Debug, Default)]
pub struct ExternalFileWatch {
    path: Option<PathBuf>,
    stamp: Option<FileStamp>,
    last_poll: Option<Instant>,
}

impl ExternalFileWatch {
    pub fn watch(&mut self, path: &Path) {
        self.path = Some(path.to_path_buf());
        self.stamp = read_file_stamp(path);
        self.last_poll = Some(Instant::now());
    }

    pub fn watch_if_different(&mut self, path: &Path) {
        if self.path.as_deref() != Some(path) {
            self.watch(path);
        }
    }

    pub fn clear(&mut self) {
        self.path = None;
        self.stamp = None;
        self.last_poll = None;
    }

    /// Returns `Some(path)` when the file exists and its `(mtime_ns, size)` changed since last stamp.
    /// Temporarily missing files (e.g. atomic temp-replace save) are ignored safely without panicking.
    pub fn poll_changed(&mut self, interval: Duration) -> Option<PathBuf> {
        let path = self.path.as_ref()?;
        if let Some(last) = self.last_poll {
            if last.elapsed() < interval {
                return None;
            }
        }
        self.last_poll = Some(Instant::now());
        let cur = read_file_stamp(path)?;
        match self.stamp {
            Some(prev) if prev == cur => None,
            Some(_) => {
                self.stamp = Some(cur);
                Some(path.clone())
            }
            None => {
                self.stamp = Some(cur);
                Some(path.clone())
            }
        }
    }
}

pub fn is_svg_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
}

pub fn load_png_to_canvas(path: &Path) -> Result<PixelCanvas, String> {
    let img = image::open(path)
        .map_err(|e| format!("No se pudo abrir '{}': {}", path.display(), e))?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w > MAX_PIXEL_CANVAS_DIM || h > MAX_PIXEL_CANVAS_DIM {
        return Err(format!(
            "La imagen mide {}×{} px y supera el límite de {}×{} px para editar píxeles. Usa 'Abrir fuera'.",
            w, h, MAX_PIXEL_CANVAS_DIM, MAX_PIXEL_CANVAS_DIM
        ));
    }
    PixelCanvas::from_rgba(w, h, rgba.into_raw())
}

pub fn save_canvas_to_png(canvas: &PixelCanvas, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Error creando carpeta: {}", e))?;
    }
    let img = image::RgbaImage::from_raw(canvas.width, canvas.height, canvas.pixels.clone())
        .ok_or_else(|| "Buffer RGBA inválido al guardar PNG".to_string())?;
    img.save_with_format(path, ImageFormat::Png)
        .map_err(|e| format!("Error guardando PNG '{}': {}", path.display(), e))
}

fn has_unsupported_svg_tags(src: &str) -> bool {
    let lower = src.to_ascii_lowercase();
    [
        "<polygon", "<polyline", "<text", "<tspan", "<image",
        "<use", "<filter", "<clippath", "<mask", "<foreignobject",
        "<lineargradient", "<radialgradient", "<pattern",
    ]
    .iter()
    .any(|tag| lower.contains(tag))
}

pub fn load_svg_to_doc(path: &Path) -> Result<(SvgDocument, Option<String>), String> {
    let src = fs::read_to_string(path)
        .map_err(|e| format!("No se pudo leer '{}': {}", path.display(), e))?;
    let doc = SvgDocument::from_svg_string(&src)
        .map_err(|e| format!("SVG no compatible ({}): prueba con 'Abrir fuera'", e))?;
    let warning = if has_unsupported_svg_tags(&src) {
        Some("SVG externo con etiquetas avanzadas: se cargó en modo simplificado.".to_string())
    } else if doc.layers.iter().all(|l| l.shapes.is_empty()) && src.to_ascii_lowercase().contains("<path") {
        Some("No se pudieron interpretar algunos trazos del SVG externo.".to_string())
    } else {
        None
    };
    Ok((doc, warning))
}

pub fn save_doc_to_svg(doc: &SvgDocument, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Error creando carpeta: {}", e))?;
    }
    fs::write(path, doc.to_svg_string())
        .map_err(|e| format!("Error guardando SVG '{}': {}", path.display(), e))
}

/// Creates `work_dir/objects/<Nombre>/frames/draw_<n>.(png|svg)`, ensures a category exists,
/// appends the frame, syncs runtime metadata and writes `sprite.rml` inside `work_dir`.
/// Returns `(cat_idx, frame_idx, rel_path, full_path)`.
pub fn create_new_drawing_frame(
    work_dir: &Path,
    obj: &mut SpriteDef,
    target_cat_idx: Option<usize>,
    is_svg: bool,
    width: u32,
    height: u32,
) -> Result<(usize, usize, String, PathBuf), String> {
    let w = width.clamp(1, MAX_PIXEL_CANVAS_DIM);
    let h = height.clamp(1, MAX_PIXEL_CANVAS_DIM);
    let obj_dir = find_object_dir(&work_dir.join("objects"), &obj.name)
        .ok_or_else(|| format!("No se encontró carpeta para '{}'", obj.name))?;
    let frames_dir = obj_dir.join("frames");
    fs::create_dir_all(&frames_dir).map_err(|e| format!("Error creando frames/: {}", e))?;
    let ext = if is_svg { "svg" } else { "png" };
    let (rel, full) = {
        let rml = ensure_rml_sprite(obj);
        let rel = unique_frame_rel_path(&frames_dir, rml, "draw", ext);
        let full = obj_dir.join(&rel);
        (rel, full)
    };
    if is_svg {
        save_doc_to_svg(&SvgDocument::new(w as f32, h as f32), &full)?;
    } else {
        save_canvas_to_png(&PixelCanvas::new(w, h), &full)?;
    }
    let (ci, fi) = {
        let rml = ensure_rml_sprite(obj);
        if rml.categories.is_empty() {
            rml.categories.push(RmlCategory {
                name: "default".into(), fps: 12.0, loop_mode: RmlLoopMode::Loop,
                pivot: RmlPivot::Auto, hitbox: RmlHitbox::None, sensors: Vec::new(), frames: Vec::new(),
            });
        }
        let ci = target_cat_idx.filter(|&i| i < rml.categories.len()).unwrap_or(0);
        rml.categories[ci].frames.push(rel.clone());
        let fi = rml.categories[ci].frames.len() - 1;
        (ci, fi)
    };
    sync_object_from_rml_in_memory(work_dir, obj);
    let _ = write_rml_to_dir(work_dir, obj);
    Ok((ci, fi, rel, full))
}

/// Opens `path` using the OS associated program (Aseprite, LibreSprite, Inkscape, etc.).
pub fn open_in_external_editor(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err(format!("No se encontró el archivo '{}'", path.display()));
    }
    #[cfg(target_os = "windows")]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut c = Command::new("cmd");
        c.args(["/C", "start", ""]).arg(path).creation_flags(CREATE_NO_WINDOW);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("open");
        c.arg(path);
        c
    };
    #[cfg(target_os = "linux")]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(path);
        c
    };
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        return Err(format!("Apertura externa no soportada en este sistema operativo: {}", path.display()));
    }
    #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("No se pudo abrir editor externo: {}", e))
}

