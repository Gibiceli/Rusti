use crate::costume_visual_editor::StudioTool;
use rusti_player::animation::AtlasFrame;
use rusti_player::project::CostumeRef;

/// Converts a pivot from base costume world space `(bpx, bpy)` (`0..=bw, 0..=bh`)
/// into active frame local space `(px, py)` (`0..=lw, 0..=lh`).
#[inline]
pub fn base_pivot_to_frame_pivot(bpx: f32, bpy: f32, bw: f32, bh: f32, lw: f32, lh: f32) -> (f32, f32) {
    (lw * (bpx / bw.max(1.0)), lh * (bpy / bh.max(1.0)))
}

/// Converts a pivot from active frame local space `(px, py)` (`0..=lw, 0..=lh`)
/// back into base costume world space `(bpx, bpy)` (`0..=bw, 0..=bh`).
#[inline]
pub fn frame_pivot_to_base_pivot(px: f32, py: f32, lw: f32, lh: f32, bw: f32, bh: f32) -> (f32, f32) {
    (bw * (px / lw.max(1.0)), bh * (py / lh.max(1.0)))
}

pub fn tool_label(t: StudioTool) -> &'static str {
    match t {
        StudioTool::ViewPan => "Vista/Pan",
        StudioTool::Pivot => "Pivote",
        StudioTool::NineSlice => "Nine-Slice",
    }
}

pub fn tool_hint(t: StudioTool) -> &'static str {
    match t {
        StudioTool::ViewPan => "Arrastra para mover · Rueda=zoom · P=Pivote · N=Nine-Slice",
        StudioTool::Pivot => "Clic o arrastra dentro del sprite para fijar el pivote · S=Imán",
        StudioTool::NineSlice => "Arrastra las líneas cian para definir bordes fijos",
    }
}

/// Builds the top-bar technical badge using strictly the costume/frame currently rendered.
pub fn studio_badge_text(
    cref: &CostumeRef,
    tex_size: Option<(usize, usize)>,
    atlas_frame: Option<AtlasFrame>,
    lw: f32,
    lh: f32,
) -> String {
    let real = tex_size.map(|(w, h)| format!("{}×{}", w, h)).unwrap_or_else(|| "-".into());
    if let Some(af) = atlas_frame {
        return format!("Atlas: {} · Frame {}×{} (Hoja {})", cref.name, af.frame_w.unwrap_or(af.w), af.frame_h.unwrap_or(af.h), real);
    }
    if cref.data_format.eq_ignore_ascii_case("svg") {
        format!("SVG {} · {} (lógico {:.0}×{:.0})", cref.svg_scale.map(|s| format!("{}x", s)).unwrap_or_else(|| "Auto".into()), real, lw, lh)
    } else {
        format!("{} x{:.0} · {}", cref.data_format.to_uppercase(), cref.bitmap_resolution, real)
    }
}
