use egui::{
    Align, Align2, Color32, Context, CornerRadius, Layout, Margin, Rect, RichText, ScrollArea,
    Sense, Stroke, StrokeKind, Vec2,
};

use crate::app::RustPlayerApp;
use crate::ui::theme::*;
use crate::ui::widgets::{
    draw_inline_pill, draw_modal_backdrop, draw_up_arrow_icon, menu_divider, modal_close_button,
    rounded_action_button,
};
use crate::updater::{self, CURRENT_VERSION};

impl RustPlayerApp {
    pub(crate) fn draw_shortcuts_modal(&mut self, ctx: &Context) {
        if !self.show_shortcuts_modal {
            return;
        }
        let en = self.is_en();
        if draw_modal_backdrop(ctx, "shortcuts_backdrop", true) {
            self.show_shortcuts_modal = false;
            return;
        }

        let mut close_req = false;
        egui::Window::new("rustplayer_shortcuts_modal")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .frame(modal_card_frame())
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(450.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if en {
                            "Keyboard shortcuts"
                        } else {
                            "キーボードショートカット"
                        })
                        .size(15.5)
                        .strong()
                        .color(TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if modal_close_button(ui, true).clicked() {
                            close_req = true;
                        }
                    });
                });

                menu_divider(ui);
                ui.add_space(2.0);

                // Scrolls inside the card when the window is too short for the full list.
                let max_h = (ctx.screen_rect().height() - 150.0).max(160.0);
                ScrollArea::vertical()
                    .max_height(max_h)
                    .min_scrolled_height(max_h) // egui's default window stops at 400
                    .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::Grid::new("shortcuts_grid")
                    .num_columns(2)
                    .spacing([22.0, 7.0])
                    .show(ui, |ui| {
                        let rows: [(&str, &str, &str); 19] = [
                            ("Space / K / Click", "再生 / 一時停止", "Play / pause"),
                            ("Ctrl + Space", "入力中でも再生 / 一時停止", "Play / pause while typing"),
                            ("← / →", "スキップ（Shift で1秒）", "Skip (Shift: 1 second)"),
                            ("J / L", "10秒戻る / 進む", "Back / forward 10 seconds"),
                            (", / .", "1フレーム戻る / 進む", "Previous / next frame"),
                            ("[ / ]  1", "再生速度（1 で等速）", "Speed (1: normal)"),
                            ("↑ / ↓  M", "音量 / ミュート", "Volume / mute"),
                            ("A / B / R", "A-Bループの始点 / 終点 / 解除", "Loop start / end / clear"),
                            ("Alt + ← / →", "前 / 次の動画", "Previous / next video"),
                            ("F11 / Double-click", "フルスクリーン（Esc で戻る）", "Fullscreen (Esc to exit)"),
                            ("Tab / Ctrl + P", "プロンプト欄を開く / 閉じる", "Open / close the prompt panel"),
                            ("I / Ctrl + T", "今の時刻を挿入", "Insert the current time"),
                            ("N / Shift + N", "次 / 前のマーカーへ", "Next / previous marker"),
                            ("Ctrl + Shift + C", "今の時刻をコピー", "Copy the current time"),
                            ("Ctrl + S", "フレームを PNG で保存", "Save frame as PNG"),
                            ("Ctrl + Shift + S", "フレームをコピー", "Copy frame"),
                            ("Ctrl + I", "動画の情報", "Media info"),
                            ("Ctrl + O", "動画を開く", "Open a video"),
                            ("Esc", "閉じる / 戻る", "Close / go back"),
                        ];
                        for (k, desc_ja, desc_en) in rows {
                            ui.label(
                                RichText::new(k)
                                    .monospace()
                                    .size(12.0)
                                    .color(TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new(if en { desc_en } else { desc_ja })
                                    .size(12.5)
                                    .color(TEXT_SECONDARY),
                            );
                            ui.end_row();
                        }
                    });
                });
            });
        if close_req {
            self.show_shortcuts_modal = false;
        }
    }

    pub(crate) fn draw_media_info_modal(&mut self, ctx: &Context) {
        if !self.show_media_info_modal {
            return;
        }
        let en = self.is_en();
        if draw_modal_backdrop(ctx, "media_info_backdrop", true) {
            self.show_media_info_modal = false;
            return;
        }

        let path_opt = self.current_path.clone();
        let file_name = path_opt
            .as_deref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "—".to_string());
        let file_size_str = self
            .current_file_size
            .map(format_bytes_human)
            .unwrap_or_else(|| "—".to_string());
        let info = self.snap.media_info.clone().unwrap_or_default();
        let duration_str =
            crate::timefmt::format_seekbar_time(self.snap.duration, self.snap.duration >= 3600.0);

        let mut close_req = false;
        let mut copy_req = false;

        egui::Window::new("rustplayer_media_info_modal")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .frame(modal_card_frame())
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(430.0);
                ui.spacing_mut().item_spacing.y = 10.0;

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if en { "Media info" } else { "動画の情報" })
                            .size(15.5)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    if info.is_lazy_mp4 {
                        draw_inline_pill(
                            ui,
                            if en { "Low-memory mode" } else { "省メモリ再生" },
                            ACCENT_UPDATE_BG,
                            ACCENT_UPDATE_FG,
                            ACCENT_UPDATE_BORDER,
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if modal_close_button(ui, true).clicked() {
                            close_req = true;
                        }
                    });
                });

                menu_divider(ui);

                let res_str = if info.width > 0 && info.height > 0 {
                    if info.fps > 0.1 {
                        format!("{} × {}  ({:.2} fps)", info.width, info.height, info.fps)
                    } else {
                        format!("{} × {}", info.width, info.height)
                    }
                } else {
                    "—".to_string()
                };
                let color_str = match (
                    info.color_primaries.is_empty(),
                    info.color_gamma.is_empty(),
                ) {
                    (false, false) => format!("{} / {}", info.color_primaries, info.color_gamma),
                    (false, true) => info.color_primaries.clone(),
                    (true, false) => info.color_gamma.clone(),
                    (true, true) => "—".to_string(),
                };
                let vbr_str = if info.video_bitrate > 0 {
                    format!("{:.2} Mbps", info.video_bitrate as f64 / 1_000_000.0)
                } else if let Some(avg) =
                    average_video_mbps(self.current_file_size, self.snap.duration, info.audio_bitrate)
                {
                    // mpv only measures after a few keyframes; short clips never get there.
                    if en {
                        format!("{avg:.2} Mbps (average)")
                    } else {
                        format!("{avg:.2} Mbps（平均）")
                    }
                } else {
                    "—".to_string()
                };
                let audio_str = if !info.audio_codec.is_empty() {
                    let sr = if info.audio_sample_rate > 0 {
                        format!("{:.1} kHz", info.audio_sample_rate as f64 / 1000.0)
                    } else {
                        String::new()
                    };
                    let ch = if info.audio_channels > 0 {
                        format!("{}ch", info.audio_channels)
                    } else {
                        String::new()
                    };
                    let mut parts = vec![info.audio_codec.to_uppercase()];
                    if !ch.is_empty() {
                        parts.push(ch);
                    }
                    if !sr.is_empty() {
                        parts.push(sr);
                    }
                    if info.audio_bitrate > 0 {
                        parts.push(format!("{} kbps", info.audio_bitrate / 1000));
                    }
                    parts.join(" · ")
                } else {
                    "—".to_string()
                };
                let hwdec_str = if info.hwdec_current.is_empty() || info.hwdec_current == "no" {
                    if en {
                        "Software (CPU)".to_string()
                    } else {
                        "ソフトウェア (CPU)".to_string()
                    }
                } else {
                    let api = info.hwdec_current.trim_end_matches("-copy").to_uppercase();
                    if en {
                        format!("Hardware ({api})")
                    } else {
                        format!("ハードウェア ({api})")
                    }
                };

                let rows: Vec<(&str, String)> = vec![
                    (if en { "File" } else { "ファイル" }, file_name.clone()),
                    (
                        if en { "Size / length" } else { "容量 / 長さ" },
                        format!("{file_size_str}  ·  {duration_str}"),
                    ),
                    (
                        if en { "Video codec" } else { "映像コーデック" },
                        if info.video_codec.is_empty() {
                            "—".to_string()
                        } else {
                            // "H.264 / AVC / MPEG-4 AVC / MPEG-4 part 10" -> "H.264 / AVC"
                            info.video_codec.split(" / ").take(2).collect::<Vec<_>>().join(" / ")
                        },
                    ),
                    (if en { "Resolution" } else { "解像度" }, res_str),
                    (
                        if en { "Pixel format" } else { "ピクセル形式" },
                        if info.pixel_format.is_empty() {
                            "—".to_string()
                        } else {
                            info.pixel_format.clone()
                        },
                    ),
                    (if en { "Color" } else { "色" }, color_str),
                    (if en { "Video bitrate" } else { "映像ビットレート" }, vbr_str),
                    (if en { "Decoder" } else { "デコーダー" }, hwdec_str),
                    (if en { "Audio" } else { "音声" }, audio_str),
                    (
                        if en { "Tracks" } else { "トラック" },
                        {
                            let audio =
                                self.snap.audio_tracks.len().max(usize::from(self.snap.has_audio));
                            let subs = self.snap.subtitle_tracks.len();
                            if en {
                                format!("Audio {audio}  ·  Subtitles {subs}")
                            } else {
                                format!("音声 {audio}  ·  字幕 {subs}")
                            }
                        },
                    ),
                ];

                egui::Frame::new()
                    .fill(BG_VIDEO)
                    .corner_radius(CornerRadius::same(8))
                    .stroke(Stroke::new(1.0_f32, DIVIDER_HAIRLINE))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        egui::Grid::new("media_info_grid")
                            .num_columns(2)
                            .spacing([18.0, 7.0])
                            .show(ui, |ui| {
                                for (label, val) in &rows {
                                    ui.label(
                                        RichText::new(*label).size(12.0).color(TEXT_SECONDARY),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(val)
                                                .size(12.0)
                                                .color(TEXT_PRIMARY),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(val);
                                    ui.end_row();
                                }
                            });
                    });

                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if rounded_action_button(
                            ui,
                            Vec2::new(76.0, 32.0),
                            if en { "Close" } else { "閉じる" },
                            12.0,
                            false,
                            Color32::TRANSPARENT,
                            BG_HOVER,
                            TEXT_SECONDARY,
                            Stroke::new(1.0_f32, BORDER_SUBTLE),
                            true,
                        )
                        .clicked()
                        {
                            close_req = true;
                        }
                        if rounded_action_button(
                            ui,
                            Vec2::new(112.0, 32.0),
                            if en { "Copy" } else { "コピー" },
                            12.0,
                            false,
                            BG_SURFACE,
                            BG_HOVER,
                            TEXT_PRIMARY,
                            Stroke::new(1.0_f32, BORDER_SUBTLE),
                            true,
                        )
                        .clicked()
                        {
                            copy_req = true;
                        }
                    });
                });

                if copy_req {
                    let dump = rows
                        .iter()
                        .map(|(k, v)| format!("{k}: {v}"))
                        .collect::<Vec<_>>()
                        .join("\n");
                    if self.copy_to_clipboard(&dump) {
                        let msg = if en {
                            "Media info copied"
                        } else {
                            "動画の情報をコピーしました"
                        };
                        self.show_done(msg);
                    } else {
                        self.show_clipboard_error();
                    }
                }
            });

        if close_req {
            self.show_media_info_modal = false;
        }
    }

    pub(crate) fn draw_update_modal(&mut self, ctx: &Context) {
        if !self.show_update_modal {
            return;
        }
        let Some(rel) = self.available_update.clone() else {
            self.show_update_modal = false;
            return;
        };

        let en = self.is_en();
        let downloading = self.update_downloading;
        if draw_modal_backdrop(ctx, "update_backdrop", !downloading) && !downloading {
            self.show_update_modal = false;
            return;
        }

        let mut trigger_download = false;
        let mut close_clicked = false;

        egui::Window::new("rustplayer_update_modal")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .frame(modal_card_frame())
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(440.0);
                ui.spacing_mut().item_spacing.y = 12.0;

                // --- Custom Header Row ---
                ui.horizontal(|ui| {
                    // Lime update icon badge (28x28)
                    let (badge_rect, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
                    let painter = ui.painter();
                    painter.rect_filled(badge_rect, CornerRadius::same(8), ACCENT_UPDATE_BG);
                    painter.rect_stroke(
                        badge_rect,
                        CornerRadius::same(8),
                        Stroke::new(1.0_f32, ACCENT_UPDATE_BORDER),
                        StrokeKind::Inside,
                    );
                    draw_up_arrow_icon(painter, badge_rect.center(), 5.5, ACCENT_UPDATE_FG);

                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(
                            RichText::new(if en {
                                "Update available"
                            } else {
                                "新しいバージョンがあります"
                            })
                            .size(15.5)
                            .strong()
                            .color(TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new(if en {
                                "RustPlayer restarts and continues where you are"
                            } else {
                                "更新後は自動で再起動し、続きから再生します"
                            })
                            .size(11.5)
                            .color(TEXT_SECONDARY),
                        );
                    });

                    ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                        if modal_close_button(ui, !downloading).clicked() {
                            close_clicked = true;
                        }
                    });
                });

                // --- Version Transition Card ---
                egui::Frame::new()
                    .fill(BG_SURFACE)
                    .corner_radius(CornerRadius::same(8))
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .inner_margin(Margin::symmetric(12, 9))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            draw_inline_pill(
                                ui,
                                &format!("v{CURRENT_VERSION}"),
                                BG_DOCK,
                                TEXT_SECONDARY,
                                BORDER_SUBTLE,
                            );
                            ui.label(RichText::new("→").size(12.5).color(TEXT_DISABLED));
                            draw_inline_pill(
                                ui,
                                &rel.tag_name,
                                ACCENT_UPDATE_BG,
                                ACCENT_UPDATE_FG,
                                ACCENT_UPDATE_BORDER,
                            );

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let mut meta_parts = Vec::new();
                                if let Some(sz) = rel.exe_size {
                                    meta_parts.push(format!("{:.1} MB", sz as f64 / (1024.0 * 1024.0)));
                                }
                                if rel.exe_sha256.is_some() {
                                    meta_parts.push("SHA-256 ✓".to_string());
                                }
                                if !meta_parts.is_empty() {
                                    ui.label(
                                        RichText::new(meta_parts.join("  ·  "))
                                            .monospace()
                                            .size(11.0)
                                            .color(TEXT_SECONDARY),
                                    );
                                }
                            });
                        });
                    });

                // --- Cleaned Release Notes Box ---
                let cleaned_notes = clean_release_notes(&rel.body);
                if !cleaned_notes.is_empty() {
                    egui::Frame::new()
                        .fill(BG_VIDEO)
                        .corner_radius(CornerRadius::same(8))
                        .stroke(Stroke::new(1.0_f32, DIVIDER_HAIRLINE))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ScrollArea::vertical()
                                .id_salt("update_release_notes_scroll")
                                .max_height((ctx.screen_rect().height() - 330.0).clamp(60.0, 175.0))
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 5.0;
                                    for line in &cleaned_notes {
                                        match line {
                                            ReleaseNoteLine::Heading(text) => {
                                                ui.add_space(2.0);
                                                ui.label(
                                                    RichText::new(text)
                                                        .size(12.0)
                                                        .strong()
                                                        .color(TEXT_PRIMARY),
                                                );
                                            }
                                            ReleaseNoteLine::Bullet(text) => {
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 6.0;
                                                    ui.label(
                                                        RichText::new("•")
                                                            .size(12.0)
                                                            .color(ACCENT_UPDATE_FG),
                                                    );
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(text)
                                                                .size(12.0)
                                                                .color(TEXT_SECONDARY),
                                                        )
                                                        .wrap(),
                                                    );
                                                });
                                            }
                                            ReleaseNoteLine::Text(text) => {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(text)
                                                            .size(12.0)
                                                            .color(TEXT_SECONDARY),
                                                    )
                                                    .wrap(),
                                                );
                                            }
                                        }
                                    }
                                });
                        });
                }

                // --- Sleek Custom Progress Bar (when downloading) ---
                if downloading {
                    let (dl, total) = self.update_progress.unwrap_or((0, 0));
                    let frac = if total > 0 {
                        (dl as f32 / total as f32).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let status_left = if en {
                        "Downloading..."
                    } else {
                        "ダウンロードしています..."
                    };
                    let status_right = if total > 0 {
                        format!(
                            "{:.1} / {:.1} MB · {:.0}%",
                            dl as f64 / (1024.0 * 1024.0),
                            total as f64 / (1024.0 * 1024.0),
                            frac * 100.0
                        )
                    } else {
                        format!("{:.1} MB", dl as f64 / (1024.0 * 1024.0))
                    };
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(status_left).size(11.5).color(TEXT_PRIMARY));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(status_right)
                                        .monospace()
                                        .size(11.0)
                                        .color(ACCENT_UPDATE_FG),
                                );
                            });
                        });
                        let (bar_rect, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 6.0),
                            Sense::hover(),
                        );
                        let p = ui.painter();
                        p.rect_filled(bar_rect, CornerRadius::same(3), BG_SURFACE);
                        if frac > 0.005 {
                            let fill_w = (bar_rect.width() * frac).max(6.0);
                            let fill_rect = Rect::from_min_size(
                                bar_rect.min,
                                Vec2::new(fill_w, bar_rect.height()),
                            );
                            p.rect_filled(fill_rect, CornerRadius::same(3), ACCENT_UPDATE_FG);
                        }
                    });
                }

                // --- Error Banner (if any) ---
                if let Some(err) = self.update_error.as_ref() {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(48, 22, 24))
                        .corner_radius(CornerRadius::same(6))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(127, 45, 48)))
                        .inner_margin(Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.add(
                                egui::Label::new(
                                    RichText::new(err.message(en)).size(11.5).color(ACCENT_ERR),
                                )
                                .wrap(),
                            );
                        });
                }

                // --- Unified Footer Action Bar (matched 34px rounded buttons) ---
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    let btn_h = 34.0;
                    let rel_btn_w = if en { 118.0 } else { 126.0 };
                    if rounded_action_button(
                        ui,
                        Vec2::new(rel_btn_w, btn_h),
                        if en {
                            "Release page ↗"
                        } else {
                            "リリースページ ↗"
                        },
                        12.0,
                        false,
                        BG_SURFACE,
                        BG_HOVER,
                        TEXT_SECONDARY,
                        Stroke::new(1.0_f32, BORDER_SUBTLE),
                        true,
                    )
                    .clicked()
                    {
                        updater::open_url(&rel.html_url);
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;

                        if rel.exe_download_url.is_some() {
                            let cta_label = if downloading {
                                if en {
                                    "Installing..."
                                } else {
                                    "更新しています..."
                                }
                            } else if en {
                                "Update and restart"
                            } else {
                                "更新して再起動"
                            };
                            let cta_w = if en { 142.0 } else { 164.0 };
                            if rounded_action_button(
                                ui,
                                Vec2::new(cta_w, btn_h),
                                cta_label,
                                12.5,
                                true,
                                if downloading {
                                    BG_SURFACE
                                } else {
                                    ACCENT_UPDATE_FG
                                },
                                if downloading {
                                    BG_SURFACE
                                } else {
                                    ACCENT_UPDATE_FG_HOVER
                                },
                                if downloading {
                                    TEXT_DISABLED
                                } else {
                                    ICON_ON_WHITE
                                },
                                Stroke::NONE,
                                !downloading,
                            )
                            .clicked()
                            {
                                trigger_download = true;
                            }
                        }

                        if !downloading {
                            let later_w = if en { 64.0 } else { 68.0 };
                            if rounded_action_button(
                                ui,
                                Vec2::new(later_w, btn_h),
                                if en { "Later" } else { "あとで" },
                                12.0,
                                false,
                                Color32::TRANSPARENT,
                                BG_HOVER,
                                TEXT_SECONDARY,
                                Stroke::new(1.0_f32, BORDER_SUBTLE),
                                true,
                            )
                            .clicked()
                            {
                                close_clicked = true;
                            }
                        }
                    });
                });

                if rel.exe_download_url.is_none() {
                    ui.label(
                        RichText::new(if en {
                            "Download the ZIP for this version from the release page."
                        } else {
                            "このバージョンはリリースページから ZIP を入手してください。"
                        })
                        .size(11.5)
                        .color(TEXT_SECONDARY),
                    );
                }
            });

        if trigger_download {
            self.start_update_download(ctx.clone());
        }
        if close_clicked && !downloading {
            self.show_update_modal = false;
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum ReleaseNoteLine {
    Heading(String),
    Bullet(String),
    Text(String),
}

/// Convert GitHub Markdown release notes into clean UI lines, hiding raw checksum blocks
/// (which are already verified automatically and shown via the `SHA-256 ✓` badge).
fn clean_release_notes(raw: &str) -> Vec<ReleaseNoteLine> {
    let mut out = Vec::new();
    let mut skip_section = false;

    for raw_line in raw.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(heading) = trimmed.strip_prefix("### ") {
            let h = strip_inline_md(heading.trim());
            let lower = h.to_ascii_lowercase();
            if lower.contains("checksum") || lower.contains("sha-256") || lower.contains("sha256") {
                skip_section = true;
                continue;
            }
            skip_section = false;
            out.push(ReleaseNoteLine::Heading(h));
            continue;
        }
        if skip_section {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.contains("exe-sha-256") || lower.contains("exe-sha256") {
            continue;
        }
        // Skip redundant top banner line like "RustPlayer v0.4.1 (Windows x64 Portable)"
        if out.is_empty() && trimmed.starts_with("RustPlayer v") {
            continue;
        }
        if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            let clean = strip_inline_md(rest.trim());
            if !clean.is_empty() {
                out.push(ReleaseNoteLine::Bullet(clean));
            }
        } else {
            let clean = strip_inline_md(trimmed);
            if !clean.is_empty() {
                out.push(ReleaseNoteLine::Text(clean));
            }
        }
    }
    out
}

fn strip_inline_md(s: &str) -> String {
    s.replace("**", "").replace('`', "")
}

fn format_bytes_human(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn average_video_mbps(file_size: Option<u64>, duration: f64, audio_bps: i64) -> Option<f64> {
    let total = file_size? as f64 * 8.0 / duration;
    let video = total - audio_bps.max(0) as f64;
    (duration > 0.1 && video > 0.0).then_some(video / 1_000_000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_release_notes_strips_markdown_and_checksums() {
        let raw = "\
RustPlayer v0.4.1 (Windows x64 Portable)

### What's New in v0.4.1
- **Built-in Updater**: automatic check in `•••` menu
  - Supports 1-click restart

### Checksums (SHA-256)
- `RustPlayer-v0.4.1-win-x64.zip`: `abcd`
- EXE-SHA-256: `1234`
";
        let lines = clean_release_notes(raw);
        assert_eq!(
            lines,
            vec![
                ReleaseNoteLine::Heading("What's New in v0.4.1".to_string()),
                ReleaseNoteLine::Bullet("Built-in Updater: automatic check in ••• menu".to_string()),
                ReleaseNoteLine::Bullet("Supports 1-click restart".to_string()),
            ]
        );
    }
}
