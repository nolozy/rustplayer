use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;

use egui::{Align, Layout, RichText, Stroke, Vec2};

use crate::app::{MenuSection, RustPlayerApp, SKIP_PRESETS};
use crate::storage::AppLanguage;
use crate::timefmt::TimestampFormat;
use crate::ui::theme::*;
use crate::ui::widgets::{
    centered_text_button, close_popup, menu_action_row, menu_choice_row, menu_control_row, menu_divider,
    menu_expand_row, menu_section_label,
    menu_segmented_control, menu_toggle_row, menu_update_highlight_row,
};
use crate::updater::{open_url, CURRENT_VERSION, FEEDBACK_PAGE, SOURCE_PAGE};

impl RustPlayerApp {
    /// Header row of an expandable group; returns whether the group is open.
    fn menu_group(
        &mut self,
        ui: &mut egui::Ui,
        section: MenuSection,
        label: &str,
        value: &str,
    ) -> bool {
        let open = self.menu_section == Some(section);
        if menu_expand_row(ui, label, value, open) {
            self.menu_section = if open { None } else { Some(section) };
        }
        open
    }

    pub(crate) fn draw_options_menu(&mut self, ui: &mut egui::Ui) {
        let en = self.is_en();
        ui.set_width(276.0);
        ui.spacing_mut().item_spacing.y = 3.0;

        // --- Header: Brand + Version + Language Segmented Switch (日本語 | EN) ---
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("RustPlayer")
                    .size(12.5)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.label(
                RichText::new(format!("v{CURRENT_VERSION}"))
                    .monospace()
                    .size(11.0)
                    .color(TEXT_DISABLED),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let lang_idx = if en { 1 } else { 0 };
                if let Some(new_idx) =
                    menu_segmented_control(ui, &["日本語", "EN"], lang_idx, 96.0, 22.0)
                {
                    let new_lang = if new_idx == 1 {
                        AppLanguage::En
                    } else {
                        AppLanguage::Ja
                    };
                    if new_lang != self.workspace.language {
                        self.workspace.language = new_lang;
                        self.workspace_dirty = true;
                        self.workspace.save_async();
                    }
                }
            });
        });

        menu_divider(ui);

        // --- Section: Preferences (Modern Pill Toggle Switches) ---
        menu_section_label(ui, if en { "PREFERENCES" } else { "基本設定" });

        if menu_toggle_row(
            ui,
            if en {
                "Copy time when pausing"
            } else {
                "一時停止したら時刻をコピー"
            },
            &mut self.workspace.auto_copy_on_pause,
            if en {
                "Copies the current time to the clipboard every time you pause"
            } else {
                "一時停止するたびに、その時刻をクリップボードへコピーします"
            },
        ) {
            self.workspace_dirty = true;
        }

        if menu_toggle_row(
            ui,
            if en {
                "Resume where I left off"
            } else {
                "前回の続きから再生"
            },
            &mut self.workspace.auto_resume,
            if en {
                "Reopening a video continues from the last position"
            } else {
                "同じ動画をもう一度開くと、前回の位置から再生します"
            },
        ) {
            self.workspace_dirty = true;
        }

        if menu_toggle_row(
            ui,
            if en {
                "Reuse this window"
            } else {
                "同じウィンドウで開く"
            },
            &mut self.workspace.single_instance,
            if en {
                "On: videos opened from Explorer play in this window\nOff: every video gets its own window"
            } else {
                "オン: エクスプローラーから開いた動画をこのウィンドウで再生します\nオフ: 動画ごとに新しいウィンドウを開きます"
            },
        ) {
            self.single_instance_enabled
                .store(self.workspace.single_instance, Ordering::Relaxed);
            self.workspace_dirty = true;
            self.workspace.save_async();
        }

        if menu_toggle_row(
            ui,
            if en {
                "Check for updates at startup"
            } else {
                "起動時に更新を確認"
            },
            &mut self.workspace.auto_check_updates,
            if en {
                "Looks for a new version on GitHub in the background.\nNothing is installed until you say so."
            } else {
                "新しいバージョンがあるか、起動後に GitHub で確認します。\n勝手にインストールすることはありません。"
            },
        ) {
            self.workspace_dirty = true;
            self.workspace.save_async();
        }

        menu_divider(ui);

        // --- Section: Playback & Controls ---
        menu_section_label(ui, if en { "PLAYBACK" } else { "再生" });

        let label = if en { "Skip step" } else { "スキップ秒数" };
        menu_control_row(ui, label, |ui| {
            let cur_idx = SKIP_PRESETS
                .iter()
                .position(|&p| (self.workspace.skip_seconds - p).abs() < 0.1)
                .unwrap_or(2);
            if let Some(next_idx) =
                menu_segmented_control(ui, &["1s", "3s", "5s", "10s"], cur_idx, 136.0, 24.0)
            {
                self.workspace.skip_seconds = SKIP_PRESETS[next_idx];
                self.workspace_dirty = true;
            }
        });

        let current_fmt = self.workspace.timestamp_format;
        let label = if en { "Time format" } else { "時刻の形式" };
        if self.menu_group(ui, MenuSection::TimeFormat, label, current_fmt.label()) {
            for fmt in TimestampFormat::ALL {
                if menu_choice_row(ui, fmt.label(), fmt == current_fmt).clicked() {
                    self.workspace.timestamp_format = fmt;
                    self.workspace_dirty = true;
                    self.menu_section = None;
                }
            }
        }

        if self.current_path.is_some() {
            let label = if en { "Frame step" } else { "コマ送り" };
            menu_control_row(ui, label, |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if centered_text_button(
                    ui,
                    Vec2::new(56.0, 24.0),
                    "+1F (.)",
                    11.0,
                    BG_SURFACE,
                    BG_HOVER,
                    TEXT_PRIMARY,
                    Stroke::new(1.0_f32, BORDER_SUBTLE),
                )
                .clicked()
                {
                    self.step_frame(true);
                }
                if centered_text_button(
                    ui,
                    Vec2::new(56.0, 24.0),
                    "-1F (,)",
                    11.0,
                    BG_SURFACE,
                    BG_HOVER,
                    TEXT_PRIMARY,
                    Stroke::new(1.0_f32, BORDER_SUBTLE),
                )
                .clicked()
                {
                    self.step_frame(false);
                }
            });

            let label = if en { "A-B Loop" } else { "A-Bループ" };
            menu_control_row(ui, label, |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if self.loop_a.is_some() || self.loop_b.is_some() {
                    if centered_text_button(
                        ui,
                        Vec2::new(40.0, 24.0),
                        if en { "Off" } else { "解除" },
                        11.0,
                        BG_SURFACE,
                        BG_HOVER,
                        ACCENT_ERR,
                        Stroke::new(1.0_f32, BORDER_SUBTLE),
                    )
                    .clicked()
                    {
                        self.clear_loop();
                    }
                }
                let b_on = self.loop_b.is_some();
                if centered_text_button(
                    ui,
                    Vec2::new(34.0, 24.0),
                    "B",
                    11.0,
                    if b_on { ACCENT_UPDATE_BG } else { BG_SURFACE },
                    if b_on { ACCENT_UPDATE_HOVER } else { BG_HOVER },
                    if b_on { ACCENT_UPDATE_FG } else { TEXT_PRIMARY },
                    Stroke::new(
                        1.0_f32,
                        if b_on {
                            ACCENT_UPDATE_BORDER
                        } else {
                            BORDER_SUBTLE
                        },
                    ),
                )
                .clicked()
                {
                    self.set_loop_point(false);
                }
                let a_on = self.loop_a.is_some();
                if centered_text_button(
                    ui,
                    Vec2::new(34.0, 24.0),
                    "A",
                    11.0,
                    if a_on { ACCENT_UPDATE_BG } else { BG_SURFACE },
                    if a_on { ACCENT_UPDATE_HOVER } else { BG_HOVER },
                    if a_on { ACCENT_UPDATE_FG } else { TEXT_PRIMARY },
                    Stroke::new(
                        1.0_f32,
                        if a_on {
                            ACCENT_UPDATE_BORDER
                        } else {
                            BORDER_SUBTLE
                        },
                    ),
                )
                .clicked()
                {
                    self.set_loop_point(true);
                }
            });

            if menu_toggle_row(
                ui,
                if en {
                    "Transparency grid"
                } else {
                    "透過部分を市松模様で表示"
                },
                &mut self.alpha_checkerboard,
                if en {
                    "Shows transparent areas as a checkerboard (ProRes 4444, UtVideo RGBA, VP9, ...)"
                } else {
                    "透明な部分を市松模様で表示します（ProRes 4444 / UtVideo RGBA / VP9 など）"
                },
            ) {
                let is_webm = self
                    .current_path
                    .as_deref()
                    .and_then(|p| p.extension())
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("webm"));
                if let Some(mpv) = self.mpv.as_ref() {
                    if let Ok(mut guard) = mpv.lock() {
                        guard.set_alpha_checkerboard(self.alpha_checkerboard, is_webm);
                    }
                }
                ui.ctx().request_repaint();
            }

            if self.snap.audio_tracks.len() >= 2 {
                let tracks = self.snap.audio_tracks.clone();
                let active = tracks.iter().find(|t| t.selected);
                let value = active.map(|t| t.label.as_str()).unwrap_or("");
                let label = if en { "Audio track" } else { "音声トラック" };
                if self.menu_group(ui, MenuSection::Audio, label, value) {
                    for track in &tracks {
                        if menu_choice_row(ui, &track.label, track.selected).clicked() {
                            if let Some(mut guard) = self.mpv.as_ref().and_then(|m| m.lock().ok()) {
                                guard.set_audio_track(track.id);
                            }
                            self.show_notice(if en {
                                format!("Audio: {}", track.label)
                            } else {
                                format!("音声: {}", track.label)
                            });
                        }
                    }
                }
            }

            if !self.snap.subtitle_tracks.is_empty() {
                let subs = self.snap.subtitle_tracks.clone();
                let off = if en { "Off" } else { "オフ" };
                let active = subs.iter().find(|s| s.selected);
                let value = active.map(|s| s.label.as_str()).unwrap_or(off);
                let label = if en { "Subtitles" } else { "字幕" };
                if self.menu_group(ui, MenuSection::Subtitles, label, value) {
                    let mut choice: Option<(Option<i64>, &str)> = None;
                    if menu_choice_row(ui, off, active.is_none()).clicked() {
                        choice = Some((None, off));
                    }
                    for sub in &subs {
                        if menu_choice_row(ui, &sub.label, sub.selected).clicked() {
                            choice = Some((Some(sub.id), &sub.label));
                        }
                    }
                    if let Some((sid, name)) = choice {
                        if let Some(mut guard) = self.mpv.as_ref().and_then(|m| m.lock().ok()) {
                            guard.set_subtitle_track(sid);
                        }
                        self.show_notice(if en {
                            format!("Subtitles: {name}")
                        } else {
                            format!("字幕: {name}")
                        });
                    }
                }
            }

            menu_divider(ui);
            menu_section_label(ui, if en { "VIDEO TOOLS" } else { "フレームと情報" });

            if menu_action_row(
                ui,
                if en {
                    "Save frame as PNG"
                } else {
                    "フレームを PNG で保存"
                },
                Some("Ctrl+S"),
                None,
                true,
            )
            .clicked()
            {
                self.save_screenshot();
                close_popup(ui);
            }

            if menu_action_row(
                ui,
                if en {
                    "Copy frame"
                } else {
                    "フレームをコピー"
                },
                Some("Ctrl+Shift+S"),
                None,
                true,
            )
            .clicked()
            {
                self.copy_frame_to_clipboard();
                close_popup(ui);
            }

            if menu_action_row(
                ui,
                if en { "Media info" } else { "動画の情報" },
                Some("Ctrl+I"),
                None,
                true,
            )
            .clicked()
            {
                self.show_media_info_modal = true;
                close_popup(ui);
            }

            if menu_action_row(
                ui,
                if self.is_fullscreen {
                    if en {
                        "Exit fullscreen"
                    } else {
                        "フルスクリーン解除"
                    }
                } else if en {
                    "Fullscreen"
                } else {
                    "フルスクリーン"
                },
                Some("F11"),
                None,
                true,
            )
            .clicked()
            {
                let ctx = ui.ctx().clone();
                self.toggle_fullscreen(&ctx);
                close_popup(ui);
            }
        }

        if !self.workspace.recent_files.is_empty() {
            menu_divider(ui);
            let label = if en { "Recent videos" } else { "最近開いた動画" };
            if self.menu_group(ui, MenuSection::Recent, label, "") {
                let recents: Vec<String> =
                    self.workspace.recent_files.iter().take(8).cloned().collect();
                for path_str in recents {
                    let p = PathBuf::from(&path_str);
                    let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
                    let playing = self.current_path.as_deref() == Some(p.as_path());
                    if menu_choice_row(ui, &name, playing)
                        .on_hover_text(&path_str)
                        .clicked()
                    {
                        self.open_video(ui.ctx(), p);
                        close_popup(ui);
                    }
                }
            }
        }

        menu_divider(ui);
        menu_section_label(ui, if en { "SYSTEM" } else { "システム" });

        #[cfg(target_os = "windows")]
        {
            let registered = crate::win_assoc::is_registered_for_current_exe();
            if registered {
                if menu_action_row(
                    ui,
                    if en {
                        "Set as default player..."
                    } else {
                        "既定のアプリに設定..."
                    },
                    Some("↗"),
                    None,
                    true,
                )
                .on_hover_text(if en {
                    "Opens Windows Settings, where you can pick RustPlayer for each file type"
                } else {
                    "Windows の設定を開きます。ファイルの種類ごとに RustPlayer を選べます"
                })
                .clicked()
                {
                    let _ = crate::win_assoc::register_current_exe();
                    crate::win_assoc::open_default_apps_settings();
                    close_popup(ui);
                }
                if menu_action_row(
                    ui,
                    if en {
                        "Remove from \"Open with\""
                    } else {
                        "「プログラムから開く」から削除"
                    },
                    None,
                    Some(TEXT_SECONDARY),
                    true,
                )
                .clicked()
                {
                    crate::win_assoc::unregister();
                    let msg = if en {
                        "Removed from \"Open with\""
                    } else {
                        "「プログラムから開く」から削除しました"
                    };
                    self.show_notice(msg);
                    close_popup(ui);
                }
            } else if menu_action_row(
                ui,
                if en {
                    "Add to \"Open with\""
                } else {
                    "「プログラムから開く」に追加"
                },
                Some("+"),
                None,
                true,
            )
            .on_hover_text(if en {
                "Lists RustPlayer in Explorer's \"Open with\" menu and in Windows default apps. No admin rights needed."
            } else {
                "エクスプローラーの「プログラムから開く」と Windows の「既定のアプリ」に表示されるようにします（管理者権限は不要）"
            })
            .clicked()
            {
                match crate::win_assoc::register_current_exe() {
                    Ok(()) => {
                        let msg = if en {
                            "Added to \"Open with\""
                        } else {
                            "「プログラムから開く」に追加しました"
                        };
                        self.show_done(msg);
                        crate::win_assoc::open_default_apps_settings();
                    }
                    Err(err) => {
                        let msg = if en {
                            format!("Couldn't register RustPlayer ({err})")
                        } else {
                            format!("登録できませんでした ({err})")
                        };
                        self.show_error(msg);
                    }
                }
                close_popup(ui);
            }
        }

        if menu_action_row(
            ui,
            if en {
                "New window"
            } else {
                "新しいウィンドウを開く"
            },
            Some("↗"),
            None,
            true,
        )
        .on_hover_text(if en {
            "Opens a second window, e.g. to compare two videos side by side"
        } else {
            "もう1つウィンドウを開きます。2本の動画を並べて見比べたいときに便利です"
        })
        .clicked()
        {
            if let Ok(exe) = std::env::current_exe() {
                let _ = std::process::Command::new(exe).arg("--new-window").spawn();
            }
            close_popup(ui);
        }

        if self.update_checking {
            menu_action_row(
                ui,
                if en {
                    "Checking for updates..."
                } else {
                    "更新を確認しています..."
                },
                None,
                Some(TEXT_DISABLED),
                false,
            );
        } else if let Some(rel) = self.available_update.as_ref() {
            let tag = rel.tag_name.clone();
            if menu_update_highlight_row(
                ui,
                if en {
                    "Update available"
                } else {
                    "新しいバージョン"
                },
                &tag,
            )
            .clicked()
            {
                self.show_update_modal = true;
                close_popup(ui);
            }
        } else if menu_action_row(
            ui,
            if en {
                "Check for updates"
            } else {
                "更新を確認"
            },
            Some(&format!("v{CURRENT_VERSION}")),
            None,
            true,
        )
        .on_hover_text(if en {
            "Looks for a newer version on GitHub"
        } else {
            "GitHub で新しいバージョンを確認します"
        })
        .clicked()
        {
            self.start_update_check(ui.ctx().clone(), true, Duration::ZERO);
            close_popup(ui);
        }

        if menu_action_row(
            ui,
            if en {
                "Keyboard shortcuts"
            } else {
                "ショートカット一覧"
            },
            Some("F1"),
            None,
            true,
        )
        .clicked()
        {
            self.show_shortcuts_modal = true;
            close_popup(ui);
        }

        if menu_action_row(
            ui,
            if en {
                "Send feedback"
            } else {
                "フィードバックを送る"
            },
            Some("↗"),
            None,
            true,
        )
        .on_hover_text(if en {
            "Opens the feedback page in your browser"
        } else {
            "ブラウザーでフィードバックページを開きます"
        })
        .clicked()
        {
            open_url(FEEDBACK_PAGE);
            close_popup(ui);
        }

        if menu_action_row(
            ui,
            if en {
                "Source code & license"
            } else {
                "ソースコードとライセンス"
            },
            Some("↗"),
            None,
            true,
        )
        .on_hover_text(if en {
            "RustPlayer is free software under the GNU GPL v3. Opens GitHub in your browser."
        } else {
            "RustPlayer は GNU GPL v3 のフリーソフトウェアです。ブラウザーで GitHub を開きます"
        })
        .clicked()
        {
            open_url(SOURCE_PAGE);
            close_popup(ui);
        }
    }
}
