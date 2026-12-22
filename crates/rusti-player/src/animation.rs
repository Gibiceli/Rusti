use crate::project_types::HitboxConfig;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtlasFrame {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    #[serde(default, rename = "frameX", alias = "frame_x")]
    pub frame_x: i32,
    #[serde(default, rename = "frameY", alias = "frame_y")]
    pub frame_y: i32,
    #[serde(default, rename = "frameW", alias = "frame_w", skip_serializing_if = "Option::is_none")]
    pub frame_w: Option<u32>,
    #[serde(default, rename = "frameH", alias = "frame_h", skip_serializing_if = "Option::is_none")]
    pub frame_h: Option<u32>,
    #[serde(default)]
    pub rotated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnimFrameRef {
    Atlas(AtlasFrame),
    Costume(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AnimLoopMode {
    #[default]
    Loop,
    Once,
    PingPong,
}

fn default_anim_fps() -> f32 {
    24.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimationDef {
    pub name: String,
    #[serde(default, rename = "costumeIndex", alias = "costume_index")]
    pub costume_index: usize,
    #[serde(default = "default_anim_fps")]
    pub fps: f32,
    #[serde(default, rename = "loopMode", alias = "loop_mode")]
    pub loop_mode: AnimLoopMode,
    #[serde(default)]
    pub frames: Vec<AnimFrameRef>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnimState {
    pub current_anim: Option<String>,
    pub frame_index: usize,
    pub timer: f32,
    pub speed: f32,
    pub playing: bool,
    pub paused: bool,
    pub finished: bool,
    pub ping_pong_dir: i8,
    pub active_atlas_frame: Option<AtlasFrame>,
    pub loop_mode_override: Option<AnimLoopMode>,
}

impl Default for AnimState {
    fn default() -> Self {
        Self {
            current_anim: None,
            frame_index: 0,
            timer: 0.0,
            speed: 1.0,
            playing: false,
            paused: false,
            finished: false,
            ping_pong_dir: 1,
            active_atlas_frame: None,
            loop_mode_override: None,
        }
    }
}

/// Parses a Spanish or English loop mode string into `AnimLoopMode`.
pub fn parse_anim_loop_mode(raw: &str) -> Option<AnimLoopMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "loop" | "bucle" => Some(AnimLoopMode::Loop),
        "once" | "una vez" | "una_vez" | "unavez" => Some(AnimLoopMode::Once),
        "ping_pong" | "ping-pong" | "pingpong" | "ping pong" => Some(AnimLoopMode::PingPong),
        _ => None,
    }
}

impl AnimState {
    #[inline]
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AtlasFrameQuadParams {
    /// Four quad UV corners in order: [top-left, top-right, bottom-right, bottom-left].
    pub uv_corners: [[f32; 2]; 4],
    /// Visual trimmed rectangle size `(draw_w, draw_h)` in pixels.
    pub draw_size: (f32, f32),
    /// Logical untrimmed frame size `(logical_w, logical_h)` in pixels.
    pub logical_size: (f32, f32),
    /// Trim offset from logical center to trimmed center in local sprite space (`+X` right, `+Y` up).
    pub trim_offset_local: (f32, f32),
}

/// Returns the untrimmed logical dimensions `(logical_w, logical_h)` for an `AtlasFrame`.
#[inline]
pub fn atlas_frame_logical_size(frame: &AtlasFrame) -> (f32, f32) {
    let (draw_w, draw_h) = if frame.rotated {
        (frame.h as f32, frame.w as f32)
    } else {
        (frame.w as f32, frame.h as f32)
    };
    let logical_w = frame.frame_w.map(|v| v as f32).unwrap_or(draw_w).max(1.0);
    let logical_h = frame.frame_h.map(|v| v as f32).unwrap_or(draw_h).max(1.0);
    (logical_w, logical_h)
}

/// Computes exact quad UVs, draw/logical sizes, and `+Y up` trim offset for a Sparrow/Strip frame.
pub fn compute_atlas_frame_quad_params(
    tex_w: f32,
    tex_h: f32,
    frame: AtlasFrame,
) -> AtlasFrameQuadParams {
    let tw = tex_w.max(1.0);
    let th = tex_h.max(1.0);
    let u0 = (frame.x as f32 / tw).clamp(0.0, 1.0);
    let v0 = (frame.y as f32 / th).clamp(0.0, 1.0);
    let u1 = ((frame.x as f32 + frame.w as f32) / tw).clamp(0.0, 1.0);
    let v1 = ((frame.y as f32 + frame.h as f32) / th).clamp(0.0, 1.0);

    // Sparrow stores rotated subtextures rotated 90 degrees clockwise in the atlas.
    // Upright TL maps to atlas TR (u1, v0), TR->BR (u1, v1), BR->BL (u0, v1), BL->TL (u0, v0).
    let (uv_corners, draw_w, draw_h) = if frame.rotated {
        (
            [[u1, v0], [u1, v1], [u0, v1], [u0, v0]],
            frame.h as f32,
            frame.w as f32,
        )
    } else {
        (
            [[u0, v0], [u1, v0], [u1, v1], [u0, v1]],
            frame.w as f32,
            frame.h as f32,
        )
    };

    let logical_w = frame.frame_w.map(|v| v as f32).unwrap_or(draw_w);
    let logical_h = frame.frame_h.map(|v| v as f32).unwrap_or(draw_h);
    let trim_x = -(frame.frame_x as f32);
    let trim_y = -(frame.frame_y as f32);
    let offset_x = (trim_x + draw_w * 0.5) - (logical_w * 0.5);
    let offset_y = (logical_h * 0.5) - (trim_y + draw_h * 0.5);

    AtlasFrameQuadParams {
        uv_corners,
        draw_size: (draw_w, draw_h),
        logical_size: (logical_w, logical_h),
        trim_offset_local: (offset_x, offset_y),
    }
}

/// Returns the effective primary hitbox using `logical_size` when an atlas frame is active.
/// Borrows `base` with zero allocations whenever no atlas frame is active or hitbox is `"none"`.
#[inline]
pub fn effective_hitbox_for_frame<'a>(
    base: &'a HitboxConfig,
    active_frame: Option<AtlasFrame>,
) -> Cow<'a, HitboxConfig> {
    let Some(frame) = active_frame else {
        return Cow::Borrowed(base);
    };
    if base.shape == "none" {
        return Cow::Borrowed(base);
    }
    let (lw, lh) = atlas_frame_logical_size(&frame);
    let mut cfg = base.clone();
    cfg.width = lw;
    cfg.height = lh;
    cfg.radius = lw.min(lh) * 0.5;
    Cow::Owned(cfg)
}

