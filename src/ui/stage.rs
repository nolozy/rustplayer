use std::path::PathBuf;
use std::sync::Arc;

use egui::{
    Align2, Color32, Context, CornerRadius, FontId, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, Vec2,
};

use crate::app::RustPlayerApp;
use crate::media::{is_openable_media, is_subtitle_file};
use crate::ui::theme::*;
use crate::ui::widgets::centered_text_button;
use crate::updater::{open_url, HELP_PAGE};

const CURSOR_HIDE_SEC: f32 = 2.0;

impl RustPlayerApp {
    pub(crate) fn draw_video_stage(&mut self, ctx: &Context) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG_VIDEO).inner_margin(Margin::ZERO))
            .show(ctx, |ui| {
                let stage_rect = ui.available_rect_before_wrap();

                if self.init_error.is_some() {
                    self.draw_engine_error(ui, stage_rect);
                } else if self.load_failed {
                    self.draw_load_error(ui, stage_rect);
                } else if self.current_path.is_some() {
                    if let (Some(mpv), Some(presenter)) =
                        (self.mpv.as_ref(), self.presenter.as_ref())
                    {
                        let mpv_arc = Arc::clone(mpv);
                        let pres_arc = Arc::clone(presenter);
                        let cb = egui::PaintCallback {
                            rect: stage_rect,
                            callback: Arc::new(eframe::egui_glow::CallbackFn::new(
                                move |info, painter| {
                                    let vp = info.viewport_in_pixels();
                                    let fb_w = vp.width_px.max(16);
                                    let fb_h = vp.height_px.max(16);
                                    if let (Ok(mpv_g), Ok(mut pres_g)) =
                                        (mpv_arc.lock(), pres_arc.lock())
                                    {
                                        pres_g.render_video_stage(
                                            painter.gl(),
                                            &mpv_g,
                                            fb_w,
                                            fb_h,
                                        );
                                    }
                                },
                            )),
                        };
                        ui.painter().add(cb);

                        let click_resp = ui.allocate_rect(stage_rect, Sense::click());
                        if click_resp.double_clicked() {
                            // Undo the first click's play/pause toggle so double-click toggles
                            // fullscreen seamlessly without pausing playback.
                            self.toggle_play_pause();
                            self.toggle_fullscreen(ctx);
                        } else if click_resp.clicked() && !self.popup_was_open {
                            self.toggle_play_pause();
                        }

                        // Nothing but video in fullscreen: the pointer goes away as well.
                        if self.is_fullscreen && !self.snap.paused && click_resp.hovered() {
                            let idle = ctx.input(|i| {
                                i.pointer
                                    .time_since_last_movement()
                                    .min(i.pointer.time_since_last_click())
                            });
                            if idle > CURSOR_HIDE_SEC {
                                ctx.set_cursor_icon(egui::CursorIcon::None);
                            } else {
                                ctx.request_repaint_after(std::time::Duration::from_secs_f32(
                                    CURSOR_HIDE_SEC - idle + 0.02,
                                ));
                            }
                        }
                    }
                } else {
                    self.draw_empty_welcome(ui, stage_rect);
                }

                let hovered: Vec<PathBuf> = ctx.input(|i| {
                    i.raw
                        .hovered_files
                        .iter()
                        .filter_map(|f| f.path.clone())
                        .collect()
                });
                if !hovered.is_empty() {
                    let ok = |p: &PathBuf| is_subtitle_file(p) || is_openable_media(p) || p.is_dir();
                    let (text, accent) = if !hovered.iter().any(ok) {
                        (
                            self.tr("対応していないファイルです", "This file type isn't supported"),
                            ACCENT_ERR,
                        )
                    } else if hovered.iter().all(|p| is_subtitle_file(p)) {
                        (
                            self.tr("ドロップして字幕を追加", "Drop to add subtitles"),
                            ACCENT_WHITE,
                        )
                    } else {
                        (self.tr("ドロップして再生", "Drop to play"), ACCENT_WHITE)
                    };
                    ui.painter().rect_filled(
                        stage_rect,
                        CornerRadius::ZERO,
                        Color32::from_rgba_unmultiplied(12, 12, 15, 236),
                    );
                    ui.painter().rect_stroke(
                        stage_rect.shrink(16.0),
                        CornerRadius::same(12),
                        Stroke::new(2.0_f32, accent),
                        StrokeKind::Inside,
                    );
                    ui.painter().text(
                        stage_rect.center(),
                        Align2::CENTER_CENTER,
                        text,
                        FontId::proportional(18.0),
                        TEXT_PRIMARY,
                    );
                }
            });
    }

    /// Nothing can be played: say why and how to fix it, whether or not a video was opened.
    fn draw_engine_error(&mut self, ui: &mut egui::Ui, stage_rect: Rect) {
        let en = self.is_en();
        let Some((title, detail)) = self.init_error.as_ref().map(|e| e.message(en)) else {
            return;
        };
        let w = 480.0_f32.min(stage_rect.width() - 32.0);
        let h = 220.0_f32.min(stage_rect.height() - 24.0);
        let rect = Rect::from_center_size(stage_rect.center(), Vec2::new(w, h));
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect), |ui| {
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(title)
                        .size(17.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.add_space(10.0);
                ui.add(
                    egui::Label::new(RichText::new(detail).size(13.0).color(TEXT_SECONDARY))
                        .wrap(),
                );
                ui.add_space(18.0);
                if centered_text_button(
                    ui,
                    Vec2::new(190.0, 34.0),
                    if en { "How to fix it" } else { "直し方を見る" },
                    12.5,
                    BG_SURFACE,
                    BG_HOVER,
                    TEXT_PRIMARY,
                    Stroke::new(1.0_f32, BORDER_SUBTLE),
                )
                .on_hover_text(HELP_PAGE)
                .clicked()
                {
                    open_url(HELP_PAGE);
                }
            });
        });
    }

    fn draw_load_error(&mut self, ui: &mut egui::Ui, stage_rect: Rect) {
        let en = self.is_en();
        let name = self
            .current_path
            .as_ref()
            .and_then(|p| p.file_name())
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let w = 420.0_f32.min(stage_rect.width() - 32.0);
        let rect = Rect::from_center_size(stage_rect.center(), Vec2::new(w, 150.0));
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect), |ui| {
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(if en {
                        "This file couldn't be played"
                    } else {
                        "この動画は再生できませんでした"
                    })
                    .size(16.0)
                    .strong()
                    .color(TEXT_PRIMARY),
                );
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(RichText::new(name).size(12.0).color(TEXT_SECONDARY))
                        .truncate(),
                );
                ui.add_space(2.0);
                ui.label(
                    RichText::new(if en {
                        "It may be damaged, still being written, or in an unsupported format."
                    } else {
                        "ファイルが壊れているか、書き込み中か、対応していない形式です。"
                    })
                    .size(12.0)
                    .color(TEXT_SECONDARY),
                );
                ui.add_space(16.0);
                if centered_text_button(
                    ui,
                    Vec2::new(190.0, 34.0),
                    if en { "Open another file" } else { "別の動画を開く" },
                    12.5,
                    BG_SURFACE,
                    BG_HOVER,
                    TEXT_PRIMARY,
                    Stroke::new(1.0_f32, BORDER_SUBTLE),
                )
                .clicked()
                {
                    self.open_file_dialog_async();
                }
            });
        });
    }

    fn draw_empty_welcome(&mut self, ui: &mut egui::Ui, stage_rect: Rect) {
        let en = self.is_en();
        let card_w = 400.0_f32.min(stage_rect.width() - 32.0);
        let card_h = 260.0_f32.min(stage_rect.height() - 32.0);
        let card_rect = Rect::from_center_size(stage_rect.center(), Vec2::new(card_w, card_h));

        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(card_rect), |ui| {
            egui::Frame::new()
                .fill(BG_DOCK)
                .corner_radius(CornerRadius::same(12))
                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                .inner_margin(Margin::same(24))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("RustPlayer")
                                .size(22.0)
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(if en {
                                "Drop a video or folder here"
                            } else {
                                "動画やフォルダーをここにドロップ"
                            })
                            .size(12.5)
                            .color(TEXT_SECONDARY),
                        );
                        ui.add_space(18.0);

                        if centered_text_button(
                            ui,
                            Vec2::new(210.0, 36.0),
                            if en {
                                "Open video"
                            } else {
                                "動画を開く"
                            },
                            13.0,
                            ACCENT_WHITE,
                            Color32::WHITE,
                            ICON_ON_WHITE,
                            Stroke::NONE,
                        )
                        .clicked()
                        {
                            self.open_file_dialog_async();
                        }

                        if !self.workspace.recent_files.is_empty() {
                            ui.add_space(16.0);
                            ui.separator();
                            ui.add_space(8.0);
                            let recents: Vec<String> = self
                                .workspace
                                .recent_files
                                .iter()
                                .take(3)
                                .cloned()
                                .collect();
                            for path_str in recents {
                                let p = PathBuf::from(&path_str);
                                let name = p
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .to_string();
                                if centered_text_button(
                                    ui,
                                    Vec2::new(card_w - 60.0, 28.0),
                                    &name,
                                    12.0,
                                    BG_SURFACE,
                                    BG_HOVER,
                                    TEXT_PRIMARY,
                                    Stroke::new(1.0_f32, BORDER_SUBTLE),
                                )
                                .on_hover_text(&path_str)
                                .clicked()
                                {
                                    self.open_video(ui.ctx(), p);
                                }
                                ui.add_space(4.0);
                            }
                        }
                    });
                });
        });
    }
}
