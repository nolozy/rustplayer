use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{
    Align, Color32, Context, CornerRadius, Event, FontId, Id, ImeEvent, Key, KeyboardShortcut,
    Layout, Margin, Modifiers, RichText, ScrollArea, Stroke, TextEdit, Vec2,
};

use crate::app::{RustPlayerApp, SidebarTab};
use crate::ui::ime::format_prompt_for_copy;
use crate::ui::theme::*;
use crate::ui::widgets::centered_text_button;

impl RustPlayerApp {
    /// Minimal Right Prompt Sidebar (default CLOSED): Text Input on top, Insert Time + Copy below.
    pub(crate) fn draw_right_sidebar(&mut self, ctx: &Context) {
        let anim = ctx.animate_bool_with_time(
            Id::new("rustplayer_prompt_sidebar"),
            self.sidebar_open,
            0.16,
        );
        if anim <= 0.005 {
            self.ime_composing = false; // No text box, no composition.
            return;
        }

        // Inspect IME events BEFORE rendering TextEdit so Enter used to confirm Japanese IME
        // NEVER inserts an unintended newline.
        let (had_ime_event, shift_held) = ctx.input(|i| {
            let mut saw_ime = false;
            for ev in &i.events {
                if let Event::Ime(ime_ev) = ev {
                    saw_ime = true;
                    match ime_ev {
                        ImeEvent::Enabled => {
                            self.ime_composing = true;
                        }
                        ImeEvent::Preedit(s) => {
                            if s.is_empty() {
                                self.ime_composing = false;
                                self.last_ime_commit = Some(Instant::now());
                            } else {
                                self.ime_composing = true;
                            }
                        }
                        ImeEvent::Commit(_) | ImeEvent::Disabled => {
                            self.ime_composing = false;
                            self.last_ime_commit = Some(Instant::now());
                        }
                    }
                }
            }
            (saw_ime, i.modifiers.shift)
        });

        let recently_committed = self
            .last_ime_commit
            .map(|t| t.elapsed() < Duration::from_millis(300))
            .unwrap_or(false);
        let suppress_plain_enter = self.ime_composing || had_ime_event || recently_committed;

        let return_shortcut = if shift_held {
            Some(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
        } else if suppress_plain_enter {
            None
        } else {
            Some(KeyboardShortcut::new(Modifiers::NONE, Key::Enter))
        };

        let eased = 1.0 - (1.0 - anim).powi(3);
        // The video always keeps at least 320 pt, also in a small window.
        let max_width = (ctx.screen_rect().width() - 320.0).clamp(260.0, 560.0);
        let target_width = self.workspace.sidebar_width.clamp(260.0, max_width);
        let animated_width = (target_width * eased).max(16.0);

        let panel = egui::SidePanel::right("prompt_sidebar").frame(
            egui::Frame::new()
                .fill(BG_DOCK)
                .inner_margin(Margin::same(12))
                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE)),
        );

        let panel = if anim > 0.99 {
            panel
                .resizable(true)
                .default_width(target_width)
                .width_range(260.0..=max_width)
        } else {
            panel.resizable(false).exact_width(animated_width)
        };

        let response = panel.show(ctx, |ui| {
            if ui.available_width() < 180.0 {
                return;
            }

            let path_owned = self.current_path.clone();

            // Collect non-empty prompts saved for OTHER videos in the same folder
            let other_prompts: Vec<(PathBuf, String, String)> = self
                .sibling_videos
                .iter()
                .filter(|p| match path_owned.as_ref() {
                    Some(cur) => {
                        #[cfg(target_os = "windows")]
                        {
                            !p.to_string_lossy()
                                .eq_ignore_ascii_case(&cur.to_string_lossy())
                        }
                        #[cfg(not(target_os = "windows"))]
                        {
                            *p != cur
                        }
                    }
                    None => true,
                })
                .filter_map(|p| {
                    let text = self.workspace.non_empty_prompt_for(p)?;
                    let name = p
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string();
                    Some((p.clone(), name, text.to_string()))
                })
                .collect();

            if other_prompts.is_empty() {
                self.sidebar_tab = SidebarTab::Current;
            }

            // Compact segmented tab bar — ONLY shown when other videos in this folder have prompts
            if !other_prompts.is_empty() {
                let en = self.is_en();
                let tab_h = 28.0;
                let total_w = ui.available_width();
                let seg_gap = 6.0;
                let seg_w = ((total_w - seg_gap) * 0.5).max(80.0);
                let other_label = if en {
                    format!("Folder ({})", other_prompts.len())
                } else {
                    format!("同じフォルダー ({})", other_prompts.len())
                };

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = seg_gap;

                    let cur_active = self.sidebar_tab == SidebarTab::Current;
                    if centered_text_button(
                        ui,
                        Vec2::new(seg_w, tab_h),
                        if en { "Current" } else { "この動画" },
                        12.0,
                        if cur_active { BG_ACTIVE } else { BG_SURFACE },
                        BG_HOVER,
                        if cur_active {
                            TEXT_PRIMARY
                        } else {
                            TEXT_SECONDARY
                        },
                        Stroke::new(
                            1.0_f32,
                            if cur_active {
                                TEXT_SECONDARY
                            } else {
                                BORDER_SUBTLE
                            },
                        ),
                    )
                    .on_hover_text(if en {
                        "Edit prompt for the active video"
                    } else {
                        "この動画のプロンプトを編集"
                    })
                    .clicked()
                    {
                        self.sidebar_tab = SidebarTab::Current;
                    }

                    let oth_active = self.sidebar_tab == SidebarTab::FolderOthers;
                    if centered_text_button(
                        ui,
                        Vec2::new(seg_w, tab_h),
                        &other_label,
                        12.0,
                        if oth_active { BG_ACTIVE } else { BG_SURFACE },
                        BG_HOVER,
                        if oth_active {
                            TEXT_PRIMARY
                        } else {
                            TEXT_SECONDARY
                        },
                        Stroke::new(
                            1.0_f32,
                            if oth_active {
                                TEXT_SECONDARY
                            } else {
                                BORDER_SUBTLE
                            },
                        ),
                    )
                    .on_hover_text(if en {
                        "View & copy prompts from other videos in this folder"
                    } else {
                        "同じフォルダーにある別の動画のプロンプトを見る・コピーする"
                    })
                    .clicked()
                    {
                        self.sidebar_tab = SidebarTab::FolderOthers;
                    }
                });
                ui.add_space(10.0);
            }

            if self.sidebar_tab == SidebarTab::FolderOthers && !other_prompts.is_empty() {
                let en = self.is_en();
                let show_copy_all = other_prompts.len() >= 2;
                let btn_row_h = if show_copy_all { 34.0 } else { 0.0 };
                let row_gap = if show_copy_all { 10.0 } else { 0.0 };
                let list_h = (ui.available_height() - btn_row_h - row_gap).max(120.0);

                let mut copy_req: Option<(PathBuf, String, String)> = None;

                ScrollArea::vertical()
                    .id_salt("folder_other_prompts_scroll")
                    .max_height(list_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 10.0;
                        for (idx, (p, name, text)) in other_prompts.iter().enumerate() {
                            egui::Frame::new()
                                .fill(BG_SURFACE)
                                .corner_radius(CornerRadius::same(8))
                                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                .inner_margin(Margin::same(10))
                                .show(ui, |ui| {
                                    // Card header: video filename + 1-click Copy button
                                    ui.horizontal(|ui| {
                                        let copy_w = 58.0;
                                        let name_w =
                                            (ui.available_width() - copy_w - 8.0).max(60.0);
                                        ui.allocate_ui_with_layout(
                                            Vec2::new(name_w, 24.0),
                                            Layout::left_to_right(Align::Center),
                                            |ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(name)
                                                            .size(12.0)
                                                            .strong()
                                                            .color(TEXT_PRIMARY),
                                                    )
                                                    .truncate(),
                                                )
                                                .on_hover_text(p.to_string_lossy().to_string());
                                            },
                                        );

                                        if centered_text_button(
                                            ui,
                                            Vec2::new(copy_w, 24.0),
                                            if en { "Copy" } else { "コピー" },
                                            11.5,
                                            BG_DOCK,
                                            BG_HOVER,
                                            TEXT_PRIMARY,
                                            Stroke::new(1.0_f32, BORDER_SUBTLE),
                                        )
                                        .on_hover_text(if en {
                                            format!("Copy prompt for {name}")
                                        } else {
                                            format!("{name} のプロンプトをコピー")
                                        })
                                        .clicked()
                                        {
                                            copy_req = Some((p.clone(), name.clone(), text.clone()));
                                        }
                                    });

                                    ui.add_space(4.0);
                                    ui.separator();
                                    ui.add_space(4.0);

                                    // Read-only yet drag-selectable multiline text
                                    let mut ro_slice: &str = text.as_str();
                                    let lines = text.lines().count().clamp(1, 14);
                                    TextEdit::multiline(&mut ro_slice)
                                        .id(Id::new(("other_prompt_ro", idx)))
                                        .frame(false)
                                        .font(FontId::proportional(12.5))
                                        .desired_rows(lines)
                                        .desired_width(ui.available_width())
                                        .show(ui);
                                });
                        }
                    });

                if let Some((path, name, text)) = copy_req {
                    let payload = format_prompt_for_copy(Some(&path), &text);
                    if self.copy_to_clipboard(&payload) {
                        let msg = if en {
                            format!("Copied: {name}")
                        } else {
                            format!("コピーしました: {name}")
                        };
                        self.show_done(msg);
                    }
                }

                if show_copy_all {
                    ui.add_space(row_gap);
                    if centered_text_button(
                        ui,
                        Vec2::new(ui.available_width(), btn_row_h),
                        if en {
                            "Copy all prompts in this folder"
                        } else {
                            "このフォルダーのプロンプトをすべてコピー"
                        },
                        12.0,
                        BG_SURFACE,
                        BG_HOVER,
                        TEXT_PRIMARY,
                        Stroke::new(1.0_f32, BORDER_SUBTLE),
                    )
                    .clicked()
                    {
                        let combined = other_prompts
                            .iter()
                            .map(|(p, _, text)| format_prompt_for_copy(Some(p), text))
                            .collect::<Vec<_>>()
                            .join("\n\n");
                        if self.copy_to_clipboard(&combined) {
                            let msg = if en {
                                format!("Copied {} prompts", other_prompts.len())
                            } else {
                                format!("{} 件のプロンプトをコピーしました", other_prompts.len())
                            };
                            self.show_done(msg);
                        }
                    }
                }
                return;
            }

            let btn_row_h = 34.0;
            let row_gap = 10.0;
            let avail = ui.available_size();
            let box_outer_h = (avail.y - btn_row_h - row_gap).max(120.0);
            let inner_h = (box_outer_h - 22.0).max(96.0);

            let prompt_edit_id = Id::new("rustplayer_prompt_text_edit");

            // 1. Clean scrollable Text Area ON TOP
            egui::Frame::new()
                .fill(BG_SURFACE)
                .corner_radius(CornerRadius::same(8))
                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .id_salt("prompt_text_scroll")
                        .min_scrolled_height(inner_h)
                        .max_height(inner_h)
                        .show(ui, |ui| {
                            let en = self.is_en();
                            let notes = self.workspace.notes_for_mut(path_owned.as_deref());
                            let output = TextEdit::multiline(&mut notes.prompt_text)
                                .id(prompt_edit_id)
                                .frame(false)
                                .return_key(return_shortcut)
                                .hint_text(if en {
                                    "Write prompts or notes...\n\nCtrl+T to insert timestamp\nCtrl+Space to play / pause"
                                } else {
                                    "プロンプト・メモを入力...\n\nCtrl+T で現在時刻を挿入\nCtrl+Space で再生 / 一時停止"
                                })
                                .font(FontId::proportional(13.0))
                                .desired_width(ui.available_width())
                                .min_size(Vec2::new(ui.available_width(), inner_h - 4.0))
                                .show(ui);

                            if output.response.changed() {
                                self.workspace_dirty = true;
                            }

                            if self.pending_prompt_caret.is_none() {
                                if let Some(cr) = output.cursor_range {
                                    self.prompt_cursor_range =
                                        Some((cr.primary.ccursor.index, cr.secondary.ccursor.index));
                                }
                            }

                            // Restore focus & place caret right after the inserted timestamp so Japanese IME stays active
                            if let Some(caret_idx) = self.pending_prompt_caret.take() {
                                output.response.request_focus();
                                let clamped = caret_idx.min(notes.prompt_text.chars().count());
                                let mut state = output.state;
                                state.cursor.set_char_range(Some(
                                    egui::text::CCursorRange::one(egui::text::CCursor::new(clamped)),
                                ));
                                state.store(ctx, prompt_edit_id);
                                self.prompt_cursor_range = Some((clamped, clamped));
                            }

                            // CRITICAL Windows IME fix:
                            // egui-winit 0.31 passes `o.ime.rect` (not `cursor_rect`) to Windows
                            // ImmSetCompositionWindow / ImmSetCandidateWindow. Passing the 600px tall
                            // box pushes the Japanese conversion candidate popup off-screen!
                            // Replacing `ime.rect` with `ime.cursor_rect` places the conversion popup
                            // cleanly right below the typing caret.
                            if output.response.has_focus() {
                                let screen = ctx.screen_rect();
                                ctx.output_mut(|o| {
                                    if let Some(ime) = o.ime.as_mut() {
                                        let caret = ime
                                            .cursor_rect
                                            .expand2(Vec2::new(4.0, 2.0))
                                            .intersect(screen);
                                        if caret.width() > 0.0 && caret.height() > 0.0 {
                                            ime.rect = caret;
                                        }
                                    }
                                });
                            }
                        });
                });

            ui.add_space(row_gap);

            // 2. Action Buttons Row BELOW the text area: Insert Timestamp + Copy
            let gap = 8.0;
            let total_w = ui.available_width();
            let copy_w = 88.0;
            let insert_w = (total_w - copy_w - gap).max(100.0);

            let en = self.is_en();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;

                if centered_text_button(
                    ui,
                    Vec2::new(insert_w, btn_row_h),
                    if en { "Insert time" } else { "時刻を挿入" },
                    12.5,
                    ACCENT_WHITE,
                    Color32::WHITE,
                    ICON_ON_WHITE,
                    Stroke::NONE,
                )
                .on_hover_text(if en {
                    "Insert current timestamp at cursor (Ctrl+T / I)"
                } else {
                    "今の再生位置をカーソル位置に挿入 (Ctrl+T / I)"
                })
                .clicked()
                {
                    self.insert_timestamp_into_prompt(ctx);
                }

                if centered_text_button(
                    ui,
                    Vec2::new(copy_w, btn_row_h),
                    if en { "Copy" } else { "コピー" },
                    12.5,
                    BG_SURFACE,
                    BG_HOVER,
                    TEXT_PRIMARY,
                    Stroke::new(1.0_f32, BORDER_SUBTLE),
                )
                .on_hover_text(if en {
                    "Copy full prompt with video file path on line 1"
                } else {
                    "動画のパスを1行目に付けて全文をコピー"
                })
                .clicked()
                {
                    let text = self
                        .workspace
                        .notes_for(path_owned.as_deref())
                        .map(|n| n.prompt_text.clone())
                        .unwrap_or_default();
                    if !text.is_empty() {
                        let payload = format_prompt_for_copy(path_owned.as_deref(), &text);
                        if self.copy_to_clipboard(&payload) {
                            let msg = if en {
                                "Prompt copied"
                            } else {
                                "プロンプトをコピーしました"
                            };
                            self.show_done(msg);
                        } else {
                            self.show_clipboard_error();
                        }
                    } else {
                        self.show_notice(if en {
                            "Nothing to copy yet"
                        } else {
                            "プロンプトがまだ空です"
                        });
                    }
                }
            });
        });

        if anim > 0.99 {
            let actual_w = response.response.rect.width();
            let squeezed = max_width < 560.0 && self.workspace.sidebar_width > max_width;
            if !squeezed && (actual_w - self.workspace.sidebar_width).abs() > 2.0 {
                self.workspace.sidebar_width = actual_w;
                self.workspace_dirty = true;
            }
        }
    }
}
