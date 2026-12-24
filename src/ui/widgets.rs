use egui::{
    Align2, Color32, Context, CornerRadius, FontId, Id, Margin, Pos2, Rect, RichText, Sense, Shape,
    Stroke, StrokeKind, Vec2,
};

use super::theme::*;

/// Single-line text cut with `…` when it does not fit into `max_w`.
pub fn elided_galley(
    painter: &egui::Painter,
    text: &str,
    font: FontId,
    color: Color32,
    max_w: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w.max(8.0));
    painter.layout_job(job)
}

/// `1.0x`, `1.5x`, `0.25x`
pub fn format_speed(speed: f64) -> String {
    let two = format!("{speed:.2}");
    let trimmed = two.strip_suffix('0').unwrap_or(&two);
    format!("{trimmed}x")
}

/// Close the options / speed popup after an item was chosen.
pub fn close_popup(ui: &egui::Ui) {
    ui.memory_mut(|m| m.close_popup());
}

pub fn centered_text_button(
    ui: &mut egui::Ui,
    size: Vec2,
    text: &str,
    font_size: f32,
    fill: Color32,
    hover_fill: Color32,
    text_color: Color32,
    stroke: Stroke,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let bg = if response.is_pointer_button_down_on() {
            BG_ACTIVE
        } else if response.hovered() {
            hover_fill
        } else {
            fill
        };
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(6), bg);
        if stroke.width > 0.0 {
            painter.rect_stroke(rect, CornerRadius::same(6), stroke, StrokeKind::Inside);
        }
        let galley = elided_galley(
            painter,
            text,
            FontId::proportional(font_size),
            text_color,
            rect.width() - 12.0,
        );
        painter.galley(rect.center() - galley.size() * 0.5, galley, text_color);
    }
    response
}

pub fn icon_button(
    ui: &mut egui::Ui,
    size: Vec2,
    tooltip: &str,
    active: bool,
    enabled: bool,
    draw_icon: impl FnOnce(&egui::Painter, Pos2, Color32),
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let bg = if !enabled {
            Color32::TRANSPARENT
        } else if active || response.is_pointer_button_down_on() {
            BG_ACTIVE
        } else if response.hovered() {
            BG_HOVER
        } else {
            Color32::TRANSPARENT
        };
        if bg != Color32::TRANSPARENT {
            painter.rect_filled(rect, CornerRadius::same(6), bg);
        }
        let col = if !enabled {
            TEXT_DISABLED
        } else if active || response.hovered() {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        };
        draw_icon(painter, rect.center(), col);
    }
    response.on_hover_text(tooltip)
}

pub fn play_pause_circle_button(
    ui: &mut egui::Ui,
    diameter: f32,
    playing: bool,
    enabled: bool,
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(diameter), sense);
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let c = rect.center();
        let r = diameter * 0.5;
        let pressed = enabled && response.is_pointer_button_down_on();
        let r = if pressed { r - 1.0 } else { r };
        let fill = if !enabled {
            BG_SURFACE
        } else if pressed {
            Color32::from_rgb(212, 212, 216)
        } else if response.hovered() {
            Color32::WHITE
        } else {
            ACCENT_WHITE
        };
        let icon_col = if enabled { ICON_ON_WHITE } else { TEXT_DISABLED };

        painter.circle_filled(c, r, fill);

        if playing {
            let bar_w = 3.2;
            let bar_h = 13.0;
            let gap = 3.2;
            let left_bar =
                Rect::from_center_size(Pos2::new(c.x - gap, c.y), Vec2::new(bar_w, bar_h));
            let right_bar =
                Rect::from_center_size(Pos2::new(c.x + gap, c.y), Vec2::new(bar_w, bar_h));
            painter.rect_filled(left_bar, CornerRadius::same(1), icon_col);
            painter.rect_filled(right_bar, CornerRadius::same(1), icon_col);
        } else {
            let p1 = Pos2::new(c.x - 4.2, c.y - 7.0);
            let p2 = Pos2::new(c.x - 4.2, c.y + 7.0);
            let p3 = Pos2::new(c.x + 7.4, c.y);
            painter.add(Shape::convex_polygon(
                vec![p1, p2, p3],
                icon_col,
                Stroke::NONE,
            ));
        }
    }
    response
}

/// Crisp, unmistakable skip button: `◀◀ 5s` (back) or `5s ▶▶` (forward).
pub fn skip_button(
    ui: &mut egui::Ui,
    size: Vec2,
    seconds: f64,
    forward: bool,
    enabled: bool,
    tooltip: &str,
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if enabled {
            let bg = if response.is_pointer_button_down_on() {
                BG_ACTIVE
            } else if response.hovered() {
                BG_HOVER
            } else {
                BG_SURFACE
            };
            painter.rect_filled(rect, CornerRadius::same(6), bg);
            painter.rect_stroke(
                rect,
                CornerRadius::same(6),
                Stroke::new(1.0_f32, BORDER_SUBTLE),
                StrokeKind::Inside,
            );
        }
        let col = if !enabled {
            TEXT_DISABLED
        } else if response.hovered() {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        };

        let cy = rect.center().y;
        let label = format!("{seconds:.0}s");
        let font = FontId::proportional(11.5);
        let galley = painter.layout_no_wrap(label, font, col);
        let text_w = galley.size().x;
        let chevrons_w = 12.0_f32;
        let gap = 4.0_f32;
        let content_w = text_w + chevrons_w + gap;
        let start_x = rect.center().x - content_w * 0.5;

        if forward {
            // Text on left, `▶▶` on right
            let text_pos = Pos2::new(start_x, cy - galley.size().y * 0.5);
            painter.galley(text_pos, galley, col);

            let cx1 = start_x + text_w + gap + 3.0;
            let cx2 = cx1 + 5.5;
            for cx in [cx1, cx2] {
                let pts = vec![
                    Pos2::new(cx - 2.6, cy - 4.2),
                    Pos2::new(cx - 2.6, cy + 4.2),
                    Pos2::new(cx + 3.0, cy),
                ];
                painter.add(Shape::convex_polygon(pts, col, Stroke::NONE));
            }
        } else {
            // `◀◀` on left, text on right
            let cx1 = start_x + 3.0;
            let cx2 = cx1 + 5.5;
            for cx in [cx1, cx2] {
                let pts = vec![
                    Pos2::new(cx + 2.6, cy - 4.2),
                    Pos2::new(cx + 2.6, cy + 4.2),
                    Pos2::new(cx - 3.0, cy),
                ];
                painter.add(Shape::convex_polygon(pts, col, Stroke::NONE));
            }

            let text_pos = Pos2::new(start_x + chevrons_w + gap, cy - galley.size().y * 0.5);
            painter.galley(text_pos, galley, col);
        }
    }
    response.on_hover_text(tooltip)
}

pub fn draw_prev_track_icon(painter: &egui::Painter, c: Pos2, col: Color32) {
    let bar = Rect::from_center_size(Pos2::new(c.x - 5.5, c.y), Vec2::new(2.0, 11.0));
    painter.rect_filled(bar, CornerRadius::same(1), col);
    let pts = vec![
        Pos2::new(c.x - 3.5, c.y),
        Pos2::new(c.x + 5.5, c.y - 5.5),
        Pos2::new(c.x + 5.5, c.y + 5.5),
    ];
    painter.add(Shape::convex_polygon(pts, col, Stroke::NONE));
}

pub fn draw_next_track_icon(painter: &egui::Painter, c: Pos2, col: Color32) {
    let pts = vec![
        Pos2::new(c.x + 3.5, c.y),
        Pos2::new(c.x - 5.5, c.y - 5.5),
        Pos2::new(c.x - 5.5, c.y + 5.5),
    ];
    painter.add(Shape::convex_polygon(pts, col, Stroke::NONE));
    let bar = Rect::from_center_size(Pos2::new(c.x + 5.5, c.y), Vec2::new(2.0, 11.0));
    painter.rect_filled(bar, CornerRadius::same(1), col);
}

pub fn draw_folder_icon(painter: &egui::Painter, c: Pos2, col: Color32) {
    let body = Rect::from_center_size(Pos2::new(c.x, c.y + 1.0), Vec2::new(14.0, 10.0));
    painter.rect_stroke(
        body,
        CornerRadius::same(2),
        Stroke::new(1.4_f32, col),
        StrokeKind::Inside,
    );
    painter.line_segment(
        [
            Pos2::new(body.left() + 1.0, body.top()),
            Pos2::new(body.left() + 5.5, body.top()),
        ],
        Stroke::new(2.2_f32, col),
    );
}

pub fn draw_volume_icon(painter: &egui::Painter, c: Pos2, col: Color32, muted: bool) {
    let cone = vec![
        Pos2::new(c.x - 6.5, c.y - 2.5),
        Pos2::new(c.x - 3.0, c.y - 2.5),
        Pos2::new(c.x + 1.0, c.y - 6.0),
        Pos2::new(c.x + 1.0, c.y + 6.0),
        Pos2::new(c.x - 3.0, c.y + 2.5),
        Pos2::new(c.x - 6.5, c.y + 2.5),
    ];
    painter.add(Shape::convex_polygon(cone, col, Stroke::NONE));
    if muted {
        painter.line_segment(
            [
                Pos2::new(c.x + 3.5, c.y - 3.0),
                Pos2::new(c.x + 8.0, c.y + 3.0),
            ],
            Stroke::new(1.5_f32, col),
        );
        painter.line_segment(
            [
                Pos2::new(c.x + 8.0, c.y - 3.0),
                Pos2::new(c.x + 3.5, c.y + 3.0),
            ],
            Stroke::new(1.5_f32, col),
        );
    } else {
        painter.line_segment(
            [
                Pos2::new(c.x + 4.0, c.y - 3.0),
                Pos2::new(c.x + 4.0, c.y + 3.0),
            ],
            Stroke::new(1.5_f32, col),
        );
        painter.line_segment(
            [
                Pos2::new(c.x + 7.0, c.y - 5.0),
                Pos2::new(c.x + 7.0, c.y + 5.0),
            ],
            Stroke::new(1.5_f32, col),
        );
    }
}

pub fn draw_dots_icon(painter: &egui::Painter, c: Pos2, col: Color32) {
    for dx in [-4.5_f32, 0.0, 4.5] {
        painter.circle_filled(Pos2::new(c.x + dx, c.y), 1.5, col);
    }
}

pub fn draw_sidebar_toggle_icon(painter: &egui::Painter, c: Pos2, col: Color32) {
    let box_rect = Rect::from_center_size(c, Vec2::new(15.0, 12.0));
    painter.rect_stroke(
        box_rect,
        CornerRadius::same(2),
        Stroke::new(1.4_f32, col),
        StrokeKind::Inside,
    );
    let split_x = box_rect.right() - 5.0;
    painter.line_segment(
        [
            Pos2::new(split_x, box_rect.top() + 1.0),
            Pos2::new(split_x, box_rect.bottom() - 1.0),
        ],
        Stroke::new(1.4_f32, col),
    );
}

/// Volume slider: press / drag anywhere on it, or use the wheel. Returns the new value.
pub fn draw_compact_volume_bar(
    ui: &mut egui::Ui,
    volume: f32,
    active: bool,
    tooltip: &str,
) -> Option<f32> {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(58.0, 26.0), Sense::click_and_drag());
    let mut next = None;
    if response.is_pointer_button_down_on() || response.dragged() {
        if let Some(pos) = response.interact_pointer_pos() {
            let v = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
            if (volume - v).abs() > 0.005 || !active {
                next = Some(v);
            }
        }
    }
    if response.hovered() {
        let notches = ui.input(|i| {
            i.events
                .iter()
                .map(|e| match e {
                    egui::Event::MouseWheel { delta, .. } => delta.y.signum(),
                    _ => 0.0,
                })
                .sum::<f32>()
        });
        if notches != 0.0 {
            next = Some(((volume + notches * 0.05) * 100.0).round().clamp(0.0, 100.0) / 100.0);
        }
    }
    let volume = next.unwrap_or(volume);
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let lit = active || next.is_some();
        let track = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), 3.5));
        painter.rect_filled(track, CornerRadius::same(2), ACCENT_TRACK);
        let frac = if lit { volume.clamp(0.0, 1.0) } else { 0.0 };
        let fill_x = track.left() + track.width() * frac;
        let fill = Rect::from_min_max(track.min, Pos2::new(fill_x, track.max.y));
        painter.rect_filled(fill, CornerRadius::same(2), ACCENT_WHITE);
        if response.hovered() || response.dragged() {
            painter.circle_filled(Pos2::new(fill_x, track.center().y), 5.0, ACCENT_WHITE);
        }
    }
    response.on_hover_text(format!("{tooltip}  {:.0}%", volume * 100.0));
    next
}

/// Dim translucent backdrop behind modals. Returns `true` if clicked (when `dismissible`).
pub fn draw_modal_backdrop(ctx: &Context, id_salt: &str, dismissible: bool) -> bool {
    let mut clicked = false;
    let screen = ctx.screen_rect();
    egui::Area::new(Id::new(id_salt))
        .fixed_pos(screen.min)
        // The card itself is `Order::Foreground`, so a click here can never raise the dim layer
        // above it.
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(
                rect,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(0, 0, 0, 145),
            );
            if dismissible && resp.clicked() {
                clicked = true;
            }
        });
    clicked
}

pub fn modal_close_button(ui: &mut egui::Ui, enabled: bool) -> egui::Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(26.0), sense);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if enabled && resp.hovered() {
            p.rect_filled(rect, CornerRadius::same(6), BG_HOVER);
        }
        let col = if !enabled {
            TEXT_DISABLED
        } else if resp.hovered() {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        };
        let c = rect.center();
        let d = 4.5;
        let st = Stroke::new(1.5_f32, col);
        p.line_segment([Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)], st);
        p.line_segment([Pos2::new(c.x + d, c.y - d), Pos2::new(c.x - d, c.y + d)], st);
    }
    resp
}

pub fn draw_up_arrow_icon(p: &egui::Painter, c: Pos2, half: f32, col: Color32) {
    let st = Stroke::new(1.7_f32, col);
    let top = Pos2::new(c.x, c.y - half);
    let bot = Pos2::new(c.x, c.y + half);
    p.line_segment([bot, top], st);
    p.line_segment([top, Pos2::new(c.x - half * 0.72, c.y - half * 0.12)], st);
    p.line_segment([top, Pos2::new(c.x + half * 0.72, c.y - half * 0.12)], st);
}

pub fn draw_inline_pill(ui: &mut egui::Ui, text: &str, fill: Color32, fg: Color32, border: Color32) {
    egui::Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(6))
        .stroke(Stroke::new(1.0_f32, border))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).monospace().size(11.5).strong().color(fg));
        });
}

pub fn rounded_action_button(
    ui: &mut egui::Ui,
    size: Vec2,
    text: &str,
    font_size: f32,
    bold: bool,
    fill: Color32,
    hover_fill: Color32,
    text_color: Color32,
    stroke: Stroke,
    enabled: bool,
) -> egui::Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        let bg = if !enabled {
            fill
        } else if response.is_pointer_button_down_on() {
            if fill == ACCENT_UPDATE_FG {
                TOGGLE_ON
            } else {
                BG_ACTIVE
            }
        } else if response.hovered() {
            hover_fill
        } else {
            fill
        };
        let fg = if enabled && response.hovered() && text_color == TEXT_SECONDARY {
            TEXT_PRIMARY
        } else {
            text_color
        };
        let painter = ui.painter();
        if bg != Color32::TRANSPARENT {
            painter.rect_filled(rect, CornerRadius::same(8), bg);
        }
        if stroke.width > 0.0 {
            let border = if enabled && response.hovered() {
                Stroke::new(stroke.width, Color32::from_rgb(82, 82, 92))
            } else {
                stroke
            };
            painter.rect_stroke(rect, CornerRadius::same(8), border, StrokeKind::Inside);
        }
        let mut job = egui::text::LayoutJob::default();
        job.append(
            text,
            0.0,
            egui::TextFormat {
                font_id: FontId::proportional(font_size),
                color: fg,
                ..Default::default()
            },
        );
        let galley = painter.layout_job(job);
        let pos = Pos2::new(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        );
        painter.galley(pos, galley.clone(), fg);
        if bold {
            // Crisp faux-medium pass (0.35px horizontal offset) for clear CTA hierarchy
            painter.galley(Pos2::new(pos.x + 0.35, pos.y), galley, fg);
        }
    }
    response
}

/// Sleek capsule notification pill for the bottom dock (`↑ v0.4.1`).
pub fn update_dock_pill(ui: &mut egui::Ui, tag_name: &str, compact: bool) -> egui::Response {
    let painter = ui.painter();
    let font = FontId::monospace(11.0);
    let galley = if compact {
        None
    } else {
        Some(painter.layout_no_wrap(tag_name.to_string(), font, ACCENT_UPDATE_FG))
    };
    let pill_h = 26.0;
    let pill_w = match galley.as_ref() {
        Some(g) => (28.0 + g.size().x + 11.0).clamp(72.0, 124.0),
        None => 28.0,
    };

    let (rect, resp) = ui.allocate_exact_size(Vec2::new(pill_w, pill_h), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let hovered = resp.hovered();
        let bg = if resp.is_pointer_button_down_on() {
            Color32::from_rgb(44, 70, 26)
        } else if hovered {
            ACCENT_UPDATE_HOVER
        } else {
            ACCENT_UPDATE_BG
        };
        let border = if hovered {
            ACCENT_UPDATE_FG
        } else {
            ACCENT_UPDATE_BORDER
        };
        let radius = CornerRadius::same(13);
        p.rect_filled(rect, radius, bg);
        p.rect_stroke(rect, radius, Stroke::new(1.0_f32, border), StrokeKind::Inside);

        if let Some(g) = galley {
            let icon_center = Pos2::new(rect.left() + 14.0, rect.center().y);
            draw_up_arrow_icon(p, icon_center, 4.2, ACCENT_UPDATE_FG);
            let text_pos = Pos2::new(
                rect.left() + 24.0,
                rect.center().y - g.size().y * 0.5,
            );
            p.galley(text_pos, g, ACCENT_UPDATE_FG);
        } else {
            draw_up_arrow_icon(p, rect.center(), 4.5, ACCENT_UPDATE_FG);
        }
    }
    resp
}

pub fn menu_section_label(ui: &mut egui::Ui, label: &str) {
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.add_space(6.0);
        ui.label(
            RichText::new(label)
                .size(10.0)
                .strong()
                .color(Color32::from_rgb(118, 118, 128)),
        );
    });
    ui.add_space(1.0);
}

pub fn menu_divider(ui: &mut egui::Ui) {
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::ZERO, DIVIDER_HAIRLINE);
    ui.add_space(4.0);
}

/// Full-width hoverable row with a crisp macOS/iOS-style pill toggle switch on the right.
pub fn menu_toggle_row(ui: &mut egui::Ui, label: &str, value: &mut bool, tooltip: &str) -> bool {
    let row_h = 29.0;
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, row_h), Sense::click());
    let mut changed = false;
    if resp.clicked() {
        *value = !*value;
        changed = true;
    }

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if resp.hovered() {
            p.rect_filled(rect, CornerRadius::same(6), BG_HOVER);
        }
        let text_col = if resp.hovered() {
            TEXT_PRIMARY
        } else {
            Color32::from_rgb(228, 228, 232)
        };
        let galley =
            elided_galley(p, label, FontId::proportional(12.2), text_col, rect.width() - 56.0);
        p.galley(
            Pos2::new(rect.left() + 7.0, rect.center().y - galley.size().y * 0.5),
            galley,
            text_col,
        );

        // Pill toggle switch (32 x 17)
        let sw_w = 32.0;
        let sw_h = 17.0;
        let sw_rect = Rect::from_min_size(
            Pos2::new(rect.right() - sw_w - 6.0, rect.center().y - sw_h * 0.5),
            Vec2::new(sw_w, sw_h),
        );
        let track_col = if *value { TOGGLE_ON } else { TOGGLE_OFF };
        p.rect_filled(sw_rect, CornerRadius::same(9), track_col);

        let thumb_r = 6.2;
        let thumb_x = if *value {
            sw_rect.right() - thumb_r - 2.4
        } else {
            sw_rect.left() + thumb_r + 2.4
        };
        let thumb_col = if *value {
            Color32::WHITE
        } else {
            Color32::from_rgb(196, 196, 204)
        };
        p.circle_filled(Pos2::new(thumb_x, sw_rect.center().y), thumb_r, thumb_col);
    }

    let _ = resp.on_hover_text(tooltip);
    changed
}

/// Full-width borderless menu action row with optional right-aligned subtle hint.
pub fn menu_action_row(
    ui: &mut egui::Ui,
    label: &str,
    right_hint: Option<&str>,
    fg_override: Option<Color32>,
    enabled: bool,
) -> egui::Response {
    let row_h = 28.0;
    let w = ui.available_width();
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, row_h), sense);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if enabled {
            if resp.is_pointer_button_down_on() {
                p.rect_filled(rect, CornerRadius::same(6), BG_ACTIVE);
            } else if resp.hovered() {
                p.rect_filled(rect, CornerRadius::same(6), BG_HOVER);
            }
        }
        let fg = fg_override.unwrap_or_else(|| {
            if !enabled {
                TEXT_DISABLED
            } else if resp.hovered() {
                TEXT_PRIMARY
            } else {
                Color32::from_rgb(228, 228, 232)
            }
        });
        let hint_w = right_hint.map_or(0.0, |h| {
            p.layout_no_wrap(h.to_string(), FontId::monospace(11.0), fg).size().x + 10.0
        });
        let label_w = rect.width() - 14.0 - hint_w;
        let galley = elided_galley(p, label, FontId::proportional(12.2), fg, label_w);
        p.galley(
            Pos2::new(rect.left() + 7.0, rect.center().y - galley.size().y * 0.5),
            galley,
            fg,
        );

        if let Some(hint) = right_hint {
            let hint_col = if fg_override.is_some() {
                fg
            } else {
                TEXT_DISABLED
            };
            let hg = p.layout_no_wrap(hint.to_string(), FontId::monospace(11.0), hint_col);
            p.galley(
                Pos2::new(
                    rect.right() - hg.size().x - 8.0,
                    rect.center().y - hg.size().y * 0.5,
                ),
                hg,
                hint_col,
            );
        }
    }
    resp
}

/// Label on the left, controls (added right to left) on the right, both centred on one line.
pub fn menu_control_row(ui: &mut egui::Ui, label: &str, controls: impl FnOnce(&mut egui::Ui)) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 29.0), Sense::hover());
    let fg = Color32::from_rgb(228, 228, 232);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(12.2), fg);
    ui.painter().galley(
        Pos2::new(rect.left() + 7.0, rect.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.with_max_x(rect.right() - 6.0))
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    controls(&mut child);
}

/// Row that opens / closes a group of choices right inside the menu, showing the current value.
/// Returns `true` when clicked.
pub fn menu_expand_row(ui: &mut egui::Ui, label: &str, value: &str, open: bool) -> bool {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if resp.is_pointer_button_down_on() {
            p.rect_filled(rect, CornerRadius::same(6), BG_ACTIVE);
        } else if resp.hovered() || open {
            p.rect_filled(rect, CornerRadius::same(6), BG_HOVER);
        }
        let fg = if resp.hovered() || open {
            TEXT_PRIMARY
        } else {
            Color32::from_rgb(228, 228, 232)
        };
        let lg = p.layout_no_wrap(label.to_owned(), FontId::proportional(12.2), fg);
        let label_right = rect.left() + 7.0 + lg.size().x;
        p.galley(
            Pos2::new(rect.left() + 7.0, rect.center().y - lg.size().y * 0.5),
            lg,
            fg,
        );
        let c = Pos2::new(rect.right() - 12.0, rect.center().y);
        let (dx, dy) = (3.2, if open { -1.8 } else { 1.8 });
        let st = Stroke::new(1.4_f32, TEXT_SECONDARY);
        p.line_segment([Pos2::new(c.x - dx, c.y - dy), Pos2::new(c.x, c.y + dy)], st);
        p.line_segment([Pos2::new(c.x, c.y + dy), Pos2::new(c.x + dx, c.y - dy)], st);
        let vg = elided_galley(
            p,
            value,
            FontId::proportional(11.5),
            TEXT_SECONDARY,
            c.x - 10.0 - label_right - 12.0,
        );
        p.galley(
            Pos2::new(c.x - 10.0 - vg.size().x, rect.center().y - vg.size().y * 0.5),
            vg,
            TEXT_SECONDARY,
        );
    }
    resp.clicked()
}

/// One choice inside an expanded group; the active one is lime with a dot.
pub fn menu_choice_row(ui: &mut egui::Ui, label: &str, selected: bool) -> egui::Response {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(10.0);
        menu_action_row(
            ui,
            label,
            selected.then_some("●"),
            selected.then_some(ACCENT_UPDATE_FG),
            true,
        )
    })
    .inner
}

/// Highlighted lime-tinted row inside the `•••` menu when an update is available.
pub fn menu_update_highlight_row(ui: &mut egui::Ui, label: &str, tag: &str) -> egui::Response {
    let row_h = 30.0;
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, row_h), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let bg = if resp.hovered() {
            ACCENT_UPDATE_HOVER
        } else {
            ACCENT_UPDATE_BG
        };
        let border = if resp.hovered() {
            ACCENT_UPDATE_FG
        } else {
            ACCENT_UPDATE_BORDER
        };
        p.rect_filled(rect, CornerRadius::same(7), bg);
        p.rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );

        let icon_c = Pos2::new(rect.left() + 14.0, rect.center().y);
        draw_up_arrow_icon(p, icon_c, 4.2, ACCENT_UPDATE_FG);

        let lg = p.layout_no_wrap(
            label.to_string(),
            FontId::proportional(12.2),
            ACCENT_UPDATE_FG,
        );
        p.galley(
            Pos2::new(rect.left() + 25.0, rect.center().y - lg.size().y * 0.5),
            lg,
            ACCENT_UPDATE_FG,
        );

        let tg = p.layout_no_wrap(tag.to_string(), FontId::monospace(10.5), ICON_ON_WHITE);
        let pill_w = tg.size().x + 12.0;
        let pill_h = 18.0;
        let pill_rect = Rect::from_min_size(
            Pos2::new(rect.right() - pill_w - 6.0, rect.center().y - pill_h * 0.5),
            Vec2::new(pill_w, pill_h),
        );
        p.rect_filled(pill_rect, CornerRadius::same(9), ACCENT_UPDATE_FG);
        p.galley(
            Pos2::new(
                pill_rect.center().x - tg.size().x * 0.5,
                pill_rect.center().y - tg.size().y * 0.5,
            ),
            tg,
            ICON_ON_WHITE,
        );
    }
    resp
}

/// Compact segmented pill tray (used for Language JA|EN and Skip presets 1s|3s|5s|10s).
pub fn menu_segmented_control(
    ui: &mut egui::Ui,
    labels: &[&str],
    selected: usize,
    total_width: f32,
    height: f32,
) -> Option<usize> {
    if labels.is_empty() {
        return None;
    }
    let (tray_rect, _) = ui.allocate_exact_size(Vec2::new(total_width, height), Sense::hover());
    let p = ui.painter();
    p.rect_filled(tray_rect, CornerRadius::same(6), BG_VIDEO);
    p.rect_stroke(
        tray_rect,
        CornerRadius::same(6),
        Stroke::new(1.0_f32, BORDER_SUBTLE),
        StrokeKind::Inside,
    );

    let inner = tray_rect.shrink(2.0);
    let seg_w = inner.width() / labels.len() as f32;
    let mut clicked_idx = None;

    for (i, &lbl) in labels.iter().enumerate() {
        let seg_rect = Rect::from_min_size(
            Pos2::new(inner.left() + seg_w * i as f32, inner.top()),
            Vec2::new(seg_w, inner.height()),
        );
        let resp = ui.interact(
            seg_rect,
            ui.id().with(("seg_item", lbl, i)),
            Sense::click(),
        );
        if resp.clicked() {
            clicked_idx = Some(i);
        }
        let active = i == selected;
        if active {
            p.rect_filled(seg_rect, CornerRadius::same(4), BG_ACTIVE);
        } else if resp.hovered() {
            p.rect_filled(seg_rect, CornerRadius::same(4), BG_SURFACE);
        }
        let col = if active {
            TEXT_PRIMARY
        } else if resp.hovered() {
            Color32::from_rgb(212, 212, 220)
        } else {
            TEXT_SECONDARY
        };
        p.text(
            seg_rect.center(),
            Align2::CENTER_CENTER,
            lbl,
            FontId::proportional(11.0),
            col,
        );
    }

    clicked_idx
}
