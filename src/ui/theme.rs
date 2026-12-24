use egui::{Color32, Context, CornerRadius, Margin, Stroke};

// Clean Flat Neutral Dark Mode Palette
pub const BG_VIDEO: Color32 = Color32::from_rgb(9, 9, 11);
pub const BG_DOCK: Color32 = Color32::from_rgb(24, 24, 27);
pub const BG_SURFACE: Color32 = Color32::from_rgb(34, 34, 38);
pub const BG_HOVER: Color32 = Color32::from_rgb(46, 46, 52);
pub const BG_ACTIVE: Color32 = Color32::from_rgb(60, 60, 68);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(48, 48, 54);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(244, 244, 245);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(161, 161, 170);
pub const TEXT_DISABLED: Color32 = Color32::from_rgb(92, 92, 100);
pub const ICON_ON_WHITE: Color32 = Color32::from_rgb(18, 18, 20);
pub const ACCENT_WHITE: Color32 = Color32::from_rgb(244, 244, 245);
pub const ACCENT_TRACK: Color32 = Color32::from_rgb(63, 63, 70);
pub const ACCENT_LOOP: Color32 = Color32::from_rgb(161, 161, 170);
pub const ACCENT_ERR: Color32 = Color32::from_rgb(248, 113, 113);
pub const ACCENT_UPDATE_BG: Color32 = Color32::from_rgb(24, 38, 16);
pub const ACCENT_UPDATE_HOVER: Color32 = Color32::from_rgb(35, 56, 22);
pub const ACCENT_UPDATE_FG: Color32 = Color32::from_rgb(163, 230, 53);
pub const ACCENT_UPDATE_FG_HOVER: Color32 = Color32::from_rgb(190, 242, 100);
pub const ACCENT_UPDATE_BORDER: Color32 = Color32::from_rgb(82, 132, 22);
pub const BG_MODAL: Color32 = Color32::from_rgb(20, 20, 24);
pub const DIVIDER_HAIRLINE: Color32 = Color32::from_rgb(40, 40, 46);
pub const TOGGLE_ON: Color32 = Color32::from_rgb(132, 204, 22);
pub const TOGGLE_OFF: Color32 = Color32::from_rgb(56, 56, 64);

pub fn apply_neutral_dark_theme(ctx: &Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = BG_DOCK;
    visuals.panel_fill = BG_DOCK;
    visuals.extreme_bg_color = BG_VIDEO;
    visuals.faint_bg_color = BG_SURFACE;
    visuals.selection.bg_fill = BG_ACTIVE;
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_WHITE);
    visuals.widgets.noninteractive.bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.bg_fill = BG_SURFACE;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.bg_fill = BG_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, TEXT_SECONDARY);
    visuals.widgets.active.bg_fill = BG_ACTIVE;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_WHITE);
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.menu_corner_radius = CornerRadius::same(10);
    visuals.popup_shadow = egui::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(150),
    };
    ctx.set_visuals(visuals);
}

pub fn modal_card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(BG_MODAL)
        .corner_radius(CornerRadius::same(12))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(56, 56, 64)))
        .inner_margin(Margin::same(20))
        .shadow(egui::Shadow {
            offset: [0, 14],
            blur: 36,
            spread: 0,
            color: Color32::from_black_alpha(175),
        })
}

