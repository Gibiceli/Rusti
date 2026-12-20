use eframe::egui::{self, Color32, Rounding, Stroke, Visuals};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorTheme {
    Dark,
    OledBlack,
    Light,
}

impl EditorTheme {
    pub fn next(self) -> Self {
        match self {
            Self::Dark => Self::OledBlack,
            Self::OledBlack => Self::Light,
            Self::Light => Self::Dark,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "Tema: Oscuro",
            Self::OledBlack => "Tema: OLED Negro",
            Self::Light => "Tema: Claro",
        }
    }
}

pub const ACCENT_SAGE: Color32 = Color32::from_rgb(92, 141, 118);
pub const ACCENT_PLAY: Color32 = Color32::from_rgb(77, 124, 100);
pub const ACCENT_STOP: Color32 = Color32::from_rgb(176, 78, 84);

pub fn apply_theme(ctx: &egui::Context, theme: EditorTheme) {
    let mut v = match theme {
        EditorTheme::Dark => {
            let mut vis = Visuals::dark();
            vis.panel_fill = Color32::from_rgb(20, 25, 23); // #141917
            vis.window_fill = Color32::from_rgb(24, 31, 28);
            vis.extreme_bg_color = Color32::from_rgb(15, 19, 17);
            vis.faint_bg_color = Color32::from_rgb(28, 36, 32);
            vis.widgets.noninteractive.bg_fill = Color32::from_rgb(28, 36, 32);
            vis.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(46, 60, 53));
            vis.widgets.inactive.bg_fill = Color32::from_rgb(33, 43, 38);
            vis.widgets.hovered.bg_fill = Color32::from_rgb(46, 62, 54);
            vis.widgets.active.bg_fill = ACCENT_SAGE;
            vis.selection.bg_fill = Color32::from_rgb(59, 97, 80);
            vis
        }
        EditorTheme::OledBlack => {
            let mut vis = Visuals::dark();
            vis.panel_fill = Color32::BLACK; // #000000
            vis.window_fill = Color32::from_rgb(8, 11, 10);
            vis.extreme_bg_color = Color32::BLACK;
            vis.faint_bg_color = Color32::from_rgb(14, 18, 16);
            vis.widgets.noninteractive.bg_fill = Color32::from_rgb(12, 16, 14);
            vis.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(34, 46, 40));
            vis.widgets.inactive.bg_fill = Color32::from_rgb(18, 24, 21);
            vis.widgets.hovered.bg_fill = Color32::from_rgb(32, 44, 38);
            vis.widgets.active.bg_fill = ACCENT_SAGE;
            vis.selection.bg_fill = Color32::from_rgb(52, 88, 72);
            vis
        }
        EditorTheme::Light => {
            let mut vis = Visuals::light();
            vis.panel_fill = Color32::from_rgb(235, 242, 238);
            vis.window_fill = Color32::from_rgb(244, 248, 245);
            vis.extreme_bg_color = Color32::from_rgb(248, 251, 249);
            vis.faint_bg_color = Color32::from_rgb(225, 235, 229);
            vis.widgets.inactive.bg_fill = Color32::from_rgb(218, 229, 223);
            vis.widgets.hovered.bg_fill = Color32::from_rgb(196, 214, 204);
            vis.widgets.active.bg_fill = ACCENT_PLAY;
            vis.selection.bg_fill = Color32::from_rgb(164, 201, 183);
            vis
        }
    };

    v.window_rounding = Rounding::same(8.0);
    v.widgets.inactive.rounding = Rounding::same(5.0);
    v.widgets.hovered.rounding = Rounding::same(5.0);
    v.widgets.active.rounding = Rounding::same(5.0);
    ctx.set_visuals(v);
}
