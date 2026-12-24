use std::time::{Duration, Instant};

use egui::{
    Align, Context, CornerRadius, FontId, Id, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke,
    Vec2,
};

use crate::app::{NoticeKind, RustPlayerApp, SPEEDS};
use crate::timefmt::{format_seekbar_time, PromptMarker};
use crate::ui::theme::*;
use crate::ui::widgets::{
    centered_text_button, close_popup, draw_compact_volume_bar, draw_dots_icon, draw_folder_icon,
    draw_next_track_icon, draw_prev_track_icon, draw_sidebar_toggle_icon, draw_volume_icon,
    elided_galley, format_speed, icon_button, menu_action_row, play_pause_circle_button, skip_button, update_dock_pill,
};

impl RustPlayerApp {
    /// Clean Flat Dark Media Player Bottom Dock — never overlaps the video!
    /// In fullscreen mode, hides cleanly for edge-to-edge video and reveals on bottom-edge hover.
    pub(crate) fn draw_bottom_dock(&mut self, ctx: &Context) {
        if self.is_fullscreen {
            let screen = ctx.screen_rect();
            let near_bottom = ctx.input(|i| {
                i.pointer
                    .hover_pos()
                    .or_else(|| i.pointer.latest_pos())
                    .is_some_and(|p| p.y >= screen.bottom() - 84.0)
            });
            let popup_open = ctx.memory(|m| {
                m.is_popup_open(Id::new("rustplayer_options_popup"))
                    || m.is_popup_open(Id::new("rustplayer_speed_popup"))
            });
            if near_bottom || popup_open || self.scrubbing {
                self.fs_dock_reveal_until = Some(Instant::now() + Duration::from_millis(900));
            }
            let keep_visible = self
                .fs_dock_reveal_until
                .is_some_and(|until| Instant::now() < until);
            if !keep_visible {
                return;
            }
            ctx.request_repaint_after(Duration::from_millis(200));
        }

        egui::TopBottomPanel::bottom("media_dock")
            .frame(
                egui::Frame::new()
                    .fill(BG_DOCK)
                    .inner_margin(Margin::symmetric(16, 10))
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE)),
            )
            .show(ctx, |ui| {
                self.draw_seekbar_row(ui);
                ui.add_space(8.0);

                let row_h = 42.0;
                let (row_rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::hover());

                // Transport controls sit in the middle of the window; when it gets narrow they
                // give way to the right zone instead of overlapping it.
                let pill_w = match self.available_update {
                    Some(_) if row_rect.width() < 860.0 => 44.0,
                    Some(_) => 134.0,
                    None => 0.0,
                };
                let compact_update_pill = pill_w < 100.0;
                let right_w = 226.0 + pill_w;
                let center_w = 256.0;
                let center_left = (row_rect.center().x - center_w * 0.5)
                    .min(row_rect.right() - right_w - 14.0 - center_w)
                    .max(row_rect.left() + 44.0);
                let center_rect = Rect::from_min_size(
                    Pos2::new(center_left, row_rect.top()),
                    Vec2::new(center_w, row_h),
                );
                let right_rect = Rect::from_min_max(
                    Pos2::new(row_rect.right() - right_w, row_rect.top()),
                    row_rect.max,
                );
                let left_rect = Rect::from_min_max(
                    row_rect.min,
                    Pos2::new(center_rect.left() - 14.0, row_rect.bottom()),
                );

                let en = self.is_en();

                // --- LEFT ZONE: Open file + Filename + transient status ---
                ui.allocate_new_ui(
                    egui::UiBuilder::new()
                        .max_rect(left_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;

                        if icon_button(
                            ui,
                            Vec2::splat(32.0),
                            if en {
                                "Open video file (Ctrl+O)"
                            } else {
                                "ファイルを開く (Ctrl+O)"
                            },
                            false,
                            true,
                            draw_folder_icon,
                        )
                        .clicked()
                        {
                            self.open_file_dialog_async();
                        }

                        // A notice takes the place of the file name for a moment, so it is always
                        // readable no matter how long the name is.
                        if self
                            .status_notice
                            .as_ref()
                            .is_some_and(|n| n.created_at.elapsed() >= n.duration)
                        {
                            self.status_notice = None;
                        }
                        if let Some(notice) = self.status_notice.as_ref() {
                            let (dot, col) = match notice.kind {
                                NoticeKind::Info => (TEXT_SECONDARY, TEXT_PRIMARY),
                                NoticeKind::Done => (ACCENT_UPDATE_FG, TEXT_PRIMARY),
                                NoticeKind::Error => (ACCENT_ERR, ACCENT_ERR),
                            };
                            let (rect, resp) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), row_h),
                                Sense::hover(),
                            );
                            let p = ui.painter();
                            p.circle_filled(
                                Pos2::new(rect.left() + 4.0, rect.center().y),
                                3.0,
                                dot,
                            );
                            let g = elided_galley(
                                p,
                                &notice.message,
                                FontId::proportional(12.5),
                                col,
                                rect.width() - 14.0,
                            );
                            let elided = g.elided;
                            p.galley(
                                Pos2::new(rect.left() + 14.0, rect.center().y - g.size().y * 0.5),
                                g,
                                col,
                            );
                            if elided {
                                resp.on_hover_text(&notice.message);
                            }
                            let left = notice.duration.saturating_sub(notice.created_at.elapsed());
                            ctx.request_repaint_after(left + Duration::from_millis(5));
                        } else if let Some(path) = self.current_path.as_ref() {
                            let fname = path.file_name().unwrap_or_default().to_string_lossy();
                            ui.add(
                                egui::Label::new(
                                    RichText::new(fname).size(13.0).color(TEXT_PRIMARY),
                                )
                                .selectable(false)
                                .truncate(),
                            )
                            .on_hover_text(path.to_string_lossy());
                        } else {
                            ui.add(
                                egui::Label::new(
                                    RichText::new("RustPlayer").size(13.0).color(TEXT_SECONDARY),
                                )
                                .selectable(false),
                            );
                        }
                    },
                );

                // --- CENTER ZONE: Prev | Skip Back | PLAY/PAUSE | Skip Fwd | Next ---
                let has_video = self.current_path.is_some() && !self.load_failed;
                let has_siblings = self.sibling_videos.len() > 1;
                let skip_s = self.workspace.skip_seconds;

                ui.allocate_new_ui(
                    egui::UiBuilder::new()
                        .max_rect(center_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                    |ui| {
                        let skip_w = 54.0;
                        ui.spacing_mut().item_spacing.x = 10.0;

                        if icon_button(
                            ui,
                            Vec2::splat(34.0),
                            if has_siblings {
                                if en {
                                    "Previous video (Alt+Left)"
                                } else {
                                    "前の動画 (Alt+←)"
                                }
                            } else if en {
                                "No previous video"
                            } else {
                                "前の動画なし"
                            },
                            false,
                            has_siblings,
                            draw_prev_track_icon,
                        )
                        .clicked()
                        {
                            self.open_sibling_video(ctx, -1);
                        }

                        let back_tip = if en {
                            format!("Skip back {skip_s:.0}s (Left)")
                        } else {
                            format!("{skip_s:.0}秒戻る (←)")
                        };
                        if skip_button(
                            ui,
                            Vec2::new(skip_w, 32.0),
                            skip_s,
                            false,
                            has_video,
                            &back_tip,
                        )
                        .clicked()
                        {
                            self.skip_by(-skip_s);
                        }

                        if play_pause_circle_button(
                            ui,
                            40.0,
                            !self.snap.paused && has_video,
                            has_video,
                        )
                        .on_hover_text(if en {
                            "Play / Pause (Space)"
                        } else {
                            "再生 / 一時停止 (Space)"
                        })
                        .clicked()
                        {
                            self.toggle_play_pause();
                        }

                        let fwd_tip = if en {
                            format!("Skip forward {skip_s:.0}s (Right)")
                        } else {
                            format!("{skip_s:.0}秒進む (→)")
                        };
                        if skip_button(
                            ui,
                            Vec2::new(skip_w, 32.0),
                            skip_s,
                            true,
                            has_video,
                            &fwd_tip,
                        )
                        .clicked()
                        {
                            self.skip_by(skip_s);
                        }

                        if icon_button(
                            ui,
                            Vec2::splat(34.0),
                            if has_siblings {
                                if en {
                                    "Next video (Alt+Right)"
                                } else {
                                    "次の動画 (Alt+→)"
                                }
                            } else if en {
                                "No next video"
                            } else {
                                "次の動画なし"
                            },
                            false,
                            has_siblings,
                            draw_next_track_icon,
                        )
                        .clicked()
                        {
                            self.open_sibling_video(ctx, 1);
                        }
                    },
                );

                // --- RIGHT ZONE: [Update Pill] | Volume | Speed | Options (•••) | Sidebar Toggle ---
                let has_update = self.available_update.is_some();
                ui.allocate_new_ui(
                    egui::UiBuilder::new()
                        .max_rect(right_rect)
                        .layout(Layout::right_to_left(Align::Center)),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;

                        if icon_button(
                            ui,
                            Vec2::splat(32.0),
                            if en {
                                "Prompt panel (Tab / Ctrl+P)"
                            } else {
                                "プロンプト欄を開閉 (Tab / Ctrl+P)"
                            },
                            self.sidebar_open,
                            true,
                            draw_sidebar_toggle_icon,
                        )
                        .clicked()
                        {
                            self.set_sidebar_open(ctx, !self.sidebar_open);
                        }

                        let opts_id = Id::new("rustplayer_options_popup");
                        let opts_resp = icon_button(
                            ui,
                            Vec2::splat(32.0),
                            if en { "Options" } else { "オプション" },
                            ui.memory(|m| m.is_popup_open(opts_id)),
                            true,
                            move |p, c, col| {
                                draw_dots_icon(p, c, col);
                                if has_update {
                                    let dot = Pos2::new(c.x + 10.5, c.y - 9.5);
                                    p.circle_filled(dot, 3.2, ACCENT_UPDATE_FG);
                                    p.circle_stroke(dot, 3.2, Stroke::new(1.2_f32, BG_DOCK));
                                }
                            },
                        );
                        if opts_resp.clicked() {
                            self.menu_section = None;
                            ui.memory_mut(|m| m.toggle_popup(opts_id));
                        }
                        egui::popup_above_or_below_widget(
                            ui,
                            opts_id,
                            &opts_resp,
                            egui::AboveOrBelow::Above,
                            egui::PopupCloseBehavior::CloseOnClickOutside,
                            |ui| {
                                // Never taller than the space above the button.
                                let max_h = (opts_resp.rect.top() - 28.0).max(120.0);
                                ui.set_max_height(max_h); // egui's default stops at 400
                                egui::ScrollArea::vertical()
                                    .max_height(max_h)
                                    .show(ui, |ui| self.draw_options_menu(ui));
                            },
                        );

                        let spd_id = Id::new("rustplayer_speed_popup");
                        let spd_label = format_speed(self.speed);
                        let spd_resp = centered_text_button(
                            ui,
                            Vec2::new(46.0, 28.0),
                            &spd_label,
                            11.5,
                            BG_SURFACE,
                            BG_HOVER,
                            TEXT_PRIMARY,
                            Stroke::new(1.0_f32, BORDER_SUBTLE),
                        )
                        .on_hover_text(if en {
                            "Playback speed ([ / ])"
                        } else {
                            "再生速度 ([ / ])"
                        });
                        if spd_resp.clicked() {
                            ui.memory_mut(|m| m.toggle_popup(spd_id));
                        }
                        egui::popup_above_or_below_widget(
                            ui,
                            spd_id,
                            &spd_resp,
                            egui::AboveOrBelow::Above,
                            egui::PopupCloseBehavior::CloseOnClick,
                            |ui| {
                                ui.set_min_width(96.0);
                                ui.spacing_mut().item_spacing.y = 2.0;
                                for &spd in SPEEDS {
                                    let active = (self.speed - spd).abs() < 0.01;
                                    let hint = if active { Some("●") } else { None };
                                    if menu_action_row(
                                        ui,
                                        &format_speed(spd),
                                        hint,
                                        if active { Some(ACCENT_UPDATE_FG) } else { None },
                                        true,
                                    )
                                    .clicked()
                                    {
                                        self.set_speed(spd);
                                        close_popup(ui);
                                    }
                                }
                            },
                        );

                        let has_audio = self.current_path.is_none() || self.snap.has_audio;
                        let vol_tip = if en { "Volume (Up / Down)" } else { "音量 (↑ / ↓)" };
                        if let Some(v) = draw_compact_volume_bar(
                            ui,
                            self.workspace.volume,
                            has_audio && !self.muted,
                            vol_tip,
                        ) {
                            self.set_volume(v);
                        }

                        let is_muted = !has_audio || self.muted || self.workspace.volume < 0.01;
                        let mute_tip = match (has_audio, self.muted, en) {
                            (false, _, true) => "No audio track",
                            (false, _, false) => "音声なし",
                            (_, true, true) => "Unmute (M)",
                            (_, true, false) => "ミュート解除 (M)",
                            (_, false, true) => "Mute (M)",
                            (_, false, false) => "ミュート (M)",
                        };
                        if icon_button(
                            ui,
                            Vec2::splat(30.0),
                            mute_tip,
                            false,
                            has_audio,
                            move |p, c, col| draw_volume_icon(p, c, col, is_muted),
                        )
                        .clicked()
                        {
                            self.toggle_mute();
                        }

                        if let Some(rel) = self.available_update.as_ref() {
                            ui.add_space(4.0);
                            let tip = if en {
                                format!("RustPlayer {} is available (click to update)", rel.tag_name)
                            } else {
                                format!(
                                    "新しいバージョン {} が利用可能です（クリックして更新）",
                                    rel.tag_name
                                )
                            };
                            if update_dock_pill(ui, &rel.tag_name, compact_update_pill)
                                .on_hover_text(tip)
                                .clicked()
                            {
                                self.show_update_modal = true;
                            }
                        }
                    },
                );
            });
    }

    pub(crate) fn draw_seekbar_row(&mut self, ui: &mut egui::Ui) {
        let duration = self.snap.duration;
        let cur_display = if self.scrubbing {
            self.scrub_target
        } else {
            self.snap.time_pos
        };
        let show_hours = duration >= 3600.0 || cur_display >= 3600.0;
        let left_text = format_seekbar_time(cur_display, show_hours);
        let right_text = format_seekbar_time(duration, show_hours);

        let row_h = 18.0;
        let (row_rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::hover());

        let painter = ui.painter();
        let time_font = FontId::monospace(11.5);
        let left_galley = painter.layout_no_wrap(left_text, time_font.clone(), TEXT_SECONDARY);
        let right_galley = painter.layout_no_wrap(right_text, time_font, TEXT_SECONDARY);

        let time_w = left_galley.size().x.max(right_galley.size().x).ceil() + 4.0;
        let gap = 10.0;

        let left_rect = Rect::from_min_size(row_rect.min, Vec2::new(time_w, row_h));
        let right_rect = Rect::from_min_size(
            Pos2::new(row_rect.right() - time_w, row_rect.top()),
            Vec2::new(time_w, row_h),
        );
        let bar_rect = Rect::from_min_max(
            Pos2::new(left_rect.right() + gap, row_rect.top()),
            Pos2::new(right_rect.left() - gap, row_rect.bottom()),
        );

        let left_pos = Pos2::new(
            left_rect.right() - left_galley.size().x,
            left_rect.center().y - left_galley.size().y * 0.5,
        );
        let right_pos = Pos2::new(
            right_rect.left(),
            right_rect.center().y - right_galley.size().y * 0.5,
        );
        painter.galley(left_pos, left_galley, TEXT_SECONDARY);
        painter.galley(right_pos, right_galley, TEXT_SECONDARY);

        let response = ui.interact(bar_rect, Id::new("main_seekbar"), Sense::click_and_drag());
        let track_h = if response.hovered() || self.scrubbing {
            5.0
        } else {
            3.5
        };
        let track_rect = Rect::from_center_size(
            bar_rect.center(),
            Vec2::new(bar_rect.width(), track_h),
        );

        painter.rect_filled(track_rect, CornerRadius::same(2), ACCENT_TRACK);

        if duration > 0.0 {
            if let (Some(a), Some(b)) = (self.loop_a, self.loop_b) {
                let lo = (a.min(b) / duration).clamp(0.0, 1.0) as f32;
                let hi = (a.max(b) / duration).clamp(0.0, 1.0) as f32;
                let ab_rect = Rect::from_min_max(
                    Pos2::new(track_rect.left() + track_rect.width() * lo, track_rect.top()),
                    Pos2::new(track_rect.left() + track_rect.width() * hi, track_rect.bottom()),
                );
                painter.rect_filled(ab_rect, CornerRadius::same(2), ACCENT_LOOP);
            }

            let frac = (cur_display / duration).clamp(0.0, 1.0) as f32;
            let fill_x = track_rect.left() + track_rect.width() * frac;

            let fill_rect = Rect::from_min_max(track_rect.min, Pos2::new(fill_x, track_rect.max.y));
            painter.rect_filled(fill_rect, CornerRadius::same(2), ACCENT_WHITE);

            let x_of = |t: f64| {
                track_rect.left() + track_rect.width() * (t / duration).clamp(0.0, 1.0) as f32
            };

            // Loop points stay visible even while only one of them is set.
            for t in [self.loop_a, self.loop_b].into_iter().flatten() {
                let tick = Rect::from_center_size(
                    Pos2::new(x_of(t), track_rect.center().y),
                    Vec2::new(2.0, 13.0),
                );
                painter.rect_filled(tick, CornerRadius::same(1), ACCENT_LOOP);
            }

            // Lime micro-markers for the timestamps written in this video's notes.
            let markers = self.prompt_markers();
            let pointer_x = if response.hovered() || self.scrubbing {
                ui.ctx().input(|i| i.pointer.latest_pos().map(|p| p.x))
            } else {
                None
            };
            let near = pointer_x.and_then(|hx| {
                nearest_marker(&markers, duration, hx, MARKER_SNAP_PX, x_of).map(|i| (i, hx))
            });
            let mut last_x = f32::NEG_INFINITY;
            for (i, m) in markers.iter().enumerate() {
                let is_near = near.is_some_and(|(n, _)| n == i);
                let mx = x_of(m.time_sec);
                // Hundreds of notes on a long video would otherwise merge into one solid bar.
                if m.time_sec > duration || (mx - last_x < 3.0 && !is_near) {
                    continue;
                }
                if !is_near {
                    last_x = mx;
                }
                let (size, col) = if is_near {
                    (Vec2::new(3.5, 13.0), ACCENT_UPDATE_FG_HOVER)
                } else {
                    (Vec2::new(2.5, 8.5), ACCENT_UPDATE_FG)
                };
                painter.rect_filled(
                    Rect::from_center_size(Pos2::new(mx, track_rect.center().y), size),
                    CornerRadius::same(1),
                    col,
                );
            }

            let thumb_r = if response.hovered() || self.scrubbing {
                6.5
            } else {
                4.5
            };
            painter.circle_filled(
                Pos2::new(fill_x, track_rect.center().y),
                thumb_r,
                ACCENT_WHITE,
            );

            // Tooltip: the note under the pointer (plus close neighbours), otherwise the time.
            if let Some(hx) = pointer_x {
                let tip = match near {
                    Some((n, _)) => marker_tooltip(&markers, n, duration, x_of),
                    None => {
                        let f = ((hx - track_rect.left()) / track_rect.width()).clamp(0.0, 1.0);
                        format_seekbar_time(f as f64 * duration, show_hours)
                    }
                };
                // Follows the pointer, just below the bar so it never covers the video.
                egui::Area::new(Id::new("rustplayer_seek_tip"))
                    .order(egui::Order::Tooltip)
                    .interactable(false)
                    .constrain(true)
                    .pivot(egui::Align2::CENTER_TOP)
                    .fixed_pos(Pos2::new(hx, track_rect.bottom() + 9.0))
                    .show(ui.ctx(), |ui| {
                        egui::Frame::popup(ui.style())
                            .inner_margin(egui::Margin::symmetric(7, 3))
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Label::new(egui::RichText::new(tip).size(11.5)).extend(),
                                );
                            });
                    });
            }

            let time_at = |x: f32| {
                ((x - track_rect.left()) / track_rect.width()).clamp(0.0, 1.0) as f64 * duration
            };
            let down = response.is_pointer_button_down_on();
            if let (true, Some(pos)) = (down, response.interact_pointer_pos()) {
                if !self.scrubbing {
                    // The thumb jumps on press, not on release: the bar answers immediately.
                    self.scrubbing = true;
                    self.scrub_press_x = Some(pos.x);
                    self.scrub_target = near
                        .map(|(n, _)| markers[n].time_sec)
                        .unwrap_or_else(|| time_at(pos.x));
                } else if self
                    .scrub_press_x
                    .is_none_or(|px| (pos.x - px).abs() > 3.0)
                {
                    self.scrub_press_x = None;
                    let target = time_at(pos.x);
                    if (target - self.scrub_target).abs() > f64::EPSILON {
                        self.scrub_target = target;
                        let is_lazy = self
                            .mpv
                            .as_ref()
                            .and_then(|m| m.lock().ok())
                            .is_some_and(|g| g.is_lazy_mp4());
                        let throttle_ms = if is_lazy { 140 } else { 60 };
                        if self.last_scrub_seek.elapsed() > Duration::from_millis(throttle_ms) {
                            self.last_scrub_seek = Instant::now();
                            // Keyframe-aligned seeks while dragging (~14x faster on 4K60 long-GOP);
                            // one exact seek follows on release.
                            self.seek_absolute_fast(target);
                        }
                    }
                }
            } else if self.scrubbing && !down {
                self.scrubbing = false;
                self.scrub_press_x = None;
                self.seek_absolute(self.scrub_target);
            }
        } else {
            self.scrubbing = false;
        }
    }
}

/// How close (in points) the pointer must be to a marker to select it.
const MARKER_SNAP_PX: f32 = 6.0;

/// Index of the marker closest to the pointer — not merely the first one in range, which made
/// every marker but the first unreachable in dense groups.
fn nearest_marker(
    markers: &[PromptMarker],
    duration: f64,
    pointer_x: f32,
    max_dist: f32,
    x_of: impl Fn(f64) -> f32,
) -> Option<usize> {
    markers
        .iter()
        .enumerate()
        .filter(|(_, m)| m.time_sec <= duration)
        .map(|(i, m)| (i, (x_of(m.time_sec) - pointer_x).abs()))
        .filter(|(_, d)| *d <= max_dist)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

fn marker_tooltip(
    markers: &[PromptMarker],
    selected: usize,
    duration: f64,
    x_of: impl Fn(f64) -> f32,
) -> String {
    let line = |m: &PromptMarker| match m.snippet.is_empty() {
        true => format!("[{}]", m.label),
        false => format!("[{}] {}", m.label, m.snippet),
    };
    let sx = x_of(markers[selected].time_sec);
    let crowd: Vec<&PromptMarker> = markers
        .iter()
        .enumerate()
        .filter(|(i, m)| {
            *i != selected && m.time_sec <= duration && (x_of(m.time_sec) - sx).abs() < 3.0
        })
        .map(|(_, m)| m)
        .collect();
    let mut out = line(&markers[selected]);
    for m in crowd.iter().take(4) {
        out.push('\n');
        out.push_str(&line(m));
    }
    if crowd.len() > 4 {
        out.push_str(&format!("\n+{}", crowd.len() - 4));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marker(t: f64) -> PromptMarker {
        PromptMarker {
            time_sec: t,
            label: format!("{t}"),
            snippet: String::new(),
        }
    }

    #[test]
    fn dense_markers_select_the_closest_and_list_the_crowd() {
        let ms: Vec<_> = [10.0, 12.0, 14.0, 60.0, 500.0].map(marker).into();
        let x = |t: f64| t as f32; // 1 px per second
        assert_eq!(nearest_marker(&ms, 100.0, 13.6, 6.0, x), Some(2));
        assert_eq!(nearest_marker(&ms, 100.0, 11.9, 6.0, x), Some(1));
        assert_eq!(nearest_marker(&ms, 100.0, 40.0, 6.0, x), None);
        assert_eq!(nearest_marker(&ms, 100.0, 499.0, 6.0, x), None);
        assert_eq!(marker_tooltip(&ms, 1, 100.0, x), "[12]\n[10]\n[14]");
        assert_eq!(marker_tooltip(&ms, 3, 100.0, x), "[60]");
    }
}
