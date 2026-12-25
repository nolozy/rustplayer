use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use arboard::Clipboard;
use crossbeam_channel::{unbounded, Receiver, Sender};
use egui::{Context, Event, Id, ImeEvent, Key, Modifiers};

use crate::fonts::{configure_japanese_fonts_from_preloaded, PreloadedFonts};
use crate::lazy_mp4::LazyMp4Index;
use crate::media::{plan_drop, scan_sibling_videos, videos_in_dir, VIDEO_EXTS};
use crate::mpv_engine::{EngineError, MpvEngine, PlaybackSnapshot, PreloadedMpv};
use crate::mpv_gl::MpvGlPresenter;
use crate::single_instance::{self, SingleInstanceServer};
use crate::storage::{AppLanguage, WorkspaceData};
use crate::timefmt::{parse_prompt_markers, PromptMarker};
use crate::ui::ime::{
    complete_windows_ime_composition, filter_stale_ime_events, insert_timestamp_at_caret,
};
use crate::ui::theme::apply_neutral_dark_theme;
use crate::updater::{self, ReleaseInfo, UpdateCheckOutcome, UpdateError, CURRENT_VERSION};
use crate::win_window;

/// Resources preloaded in a background thread while Win32/OpenGL window startup runs.
pub struct StartupPreload {
    pub workspace: WorkspaceData,
    pub fonts: PreloadedFonts,
    pub mpv: Result<PreloadedMpv, EngineError>,
    pub initial_lazy_mp4: Option<LazyMp4Index>,
}

impl StartupPreload {
    pub fn spawn(initial_file: Option<PathBuf>) -> std::thread::JoinHandle<Self> {
        std::thread::spawn(move || {
            let workspace = WorkspaceData::load();
            let fonts = PreloadedFonts::load();
            let mpv = MpvEngine::preload(workspace.volume);
            let initial_lazy_mp4 = initial_file
                .as_deref()
                .filter(|p| p.exists())
                .and_then(|p| LazyMp4Index::try_open(p).ok().flatten());
            Self {
                workspace,
                fonts,
                mpv,
                initial_lazy_mp4,
            }
        })
    }
}

pub(crate) const SPEEDS: &[f64] = &[0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0];
pub(crate) const SKIP_PRESETS: &[f64] = &[1.0, 3.0, 5.0, 10.0];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoticeKind {
    Info,
    Done,
    Error,
}

/// How this process was launched (command line flags).
#[derive(Debug, Clone, Copy, Default)]
pub struct LaunchOptions {
    pub new_window: bool,
    pub resume: bool,
}

/// Expandable groups inside the options menu (egui allows only one popup at a time, so nested
/// popups would close the menu itself).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MenuSection {
    TimeFormat,
    Audio,
    Subtitles,
    Recent,
}

pub(crate) struct StatusNotice {
    pub(crate) kind: NoticeKind,
    pub(crate) message: String,
    pub(crate) created_at: Instant,
    pub(crate) duration: Duration,
}

pub(crate) enum UiAsyncEvent {
    FilePicked(PathBuf),
    SiblingsScanned {
        for_path: PathBuf,
        files: Vec<PathBuf>,
    },
    ExternalOpen(Option<PathBuf>),
    UpdateCheckFinished {
        result: Result<UpdateCheckOutcome, UpdateError>,
        manual: bool,
    },
    UpdateDownloadProgress {
        downloaded: u64,
        total: u64,
    },
    UpdateReadyToRestart(PathBuf),
    UpdateFailed(UpdateError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SidebarTab {
    Current,
    FolderOthers,
}

pub struct RustPlayerApp {
    // Zero-copy hardware video engine (libmpv) & minimal GL FBO presenter
    pub(crate) mpv: Option<Arc<Mutex<MpvEngine>>>,
    pub(crate) presenter: Option<Arc<Mutex<MpvGlPresenter>>>,
    /// Set when nothing can be played at all; the stage explains it instead of staying black.
    pub(crate) init_error: Option<EngineError>,

    pub(crate) ui_event_tx: Sender<UiAsyncEvent>,
    pub(crate) ui_event_rx: Receiver<UiAsyncEvent>,

    pub(crate) single_instance_enabled: Arc<AtomicBool>,
    pub(crate) _single_instance_server: Option<SingleInstanceServer>,

    // Active video state
    pub(crate) current_path: Option<PathBuf>,
    pub(crate) sibling_videos: Vec<PathBuf>,
    pub(crate) sibling_index: Option<usize>,
    /// Several files dropped at once: prev / next walks through these instead of the folder.
    drop_playlist: Option<Vec<PathBuf>>,
    /// The current file could not be opened or decoded.
    pub(crate) load_failed: bool,
    pub(crate) current_file_size: Option<u64>,
    pub(crate) snap: PlaybackSnapshot,

    // Playback state
    pub(crate) speed: f64,
    pub(crate) muted: bool,
    pub(crate) loop_a: Option<f64>,
    pub(crate) loop_b: Option<f64>,
    pub(crate) alpha_checkerboard: bool,

    // Scrubbing state
    pub(crate) scrubbing: bool,
    pub(crate) scrub_target: f64,
    pub(crate) last_scrub_seek: Instant,
    /// Where the seekbar was pressed; the pointer has to leave this spot to start a free drag.
    pub(crate) scrub_press_x: Option<f32>,
    marker_cache: (String, Arc<Vec<PromptMarker>>),

    // Clipboard & non-intrusive dock status notice
    pub(crate) clipboard: Option<Clipboard>,
    pub(crate) status_notice: Option<StatusNotice>,

    // Optional Prompt Sidebar (default CLOSED)
    pub(crate) sidebar_open: bool,
    pub(crate) sidebar_tab: SidebarTab,
    pub(crate) ime_composing: bool,
    pub(crate) last_ime_commit: Option<Instant>,
    pub(crate) ime_discard_stale_until: Option<Instant>,
    pub(crate) prompt_cursor_range: Option<(usize, usize)>,
    pub(crate) pending_prompt_caret: Option<usize>,
    pub(crate) workspace: WorkspaceData,
    pub(crate) workspace_dirty: bool,
    pub(crate) last_save: Instant,
    pub(crate) last_progress_record: Instant,
    pub(crate) show_shortcuts_modal: bool,
    pub(crate) show_media_info_modal: bool,

    // Fullscreen mode (0px UI over video; bottom dock peeks on bottom-edge hover)
    pub(crate) is_fullscreen: bool,
    pub(crate) fs_dock_reveal_until: Option<Instant>,
    sidebar_before_fullscreen: bool,

    pub(crate) menu_section: Option<MenuSection>,
    /// A menu was open when this frame began: the click that closes it must not also pause.
    pub(crate) popup_was_open: bool,
    pub(crate) media_info_refreshed: Option<Instant>,
    file_dialog_open: Arc<AtomicBool>,
    tab_pressed: bool,
    last_window_capture: Instant,
    #[cfg(feature = "uitest")]
    uitest: Option<crate::uitest::Driver>,

    // Pattern A self-updater state
    pub(crate) update_checking: bool,
    pub(crate) available_update: Option<ReleaseInfo>,
    pub(crate) show_update_modal: bool,
    pub(crate) update_downloading: bool,
    pub(crate) update_progress: Option<(u64, u64)>,
    pub(crate) update_error: Option<UpdateError>,
}

impl RustPlayerApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        initial_file: Option<PathBuf>,
        preload_handle: std::thread::JoinHandle<StartupPreload>,
        launch: LaunchOptions,
    ) -> Self {
        win_window::attach(win_window::hwnd_of(cc));
        apply_neutral_dark_theme(&cc.egui_ctx);

        let pre = preload_handle.join().unwrap_or_else(|_| {
            let workspace = WorkspaceData::load();
            let fonts = PreloadedFonts::load();
            let mpv = MpvEngine::preload(workspace.volume);
            StartupPreload {
                workspace,
                fonts,
                mpv,
                initial_lazy_mp4: None,
            }
        });

        configure_japanese_fonts_from_preloaded(&cc.egui_ctx, pre.fonts);

        let workspace = pre.workspace;
        if let Some(saved) = workspace.window.as_ref().filter(|_| !cfg!(feature = "uitest")) {
            // A second window opens slightly offset instead of exactly covering the first one.
            let cascade = if launch.new_window { 32 } else { 0 };
            if win_window::restore(saved, cascade) && saved.maximized && !launch.new_window {
                cc.egui_ctx
                    .send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            }
        }
        let initial_lazy_mp4 = pre.initial_lazy_mp4;
        let (ui_event_tx, ui_event_rx) = unbounded();

        let single_instance_enabled = Arc::new(AtomicBool::new(workspace.single_instance));
        let (presenter, presenter_error) = match cc.gl.as_ref().map(|gl| MpvGlPresenter::new(gl)) {
            Some(Ok(presenter)) => (Some(presenter), None),
            Some(Err(err)) => (None, Some(EngineError::Init(err))),
            None => (None, Some(EngineError::Init("OpenGL is not available".to_string()))),
        };

        let (mpv, init_error) = match pre
            .mpv
            .and_then(|p| MpvEngine::attach_gl(p, cc.egui_ctx.clone()))
        {
            Ok(engine) => (Some(Arc::new(Mutex::new(engine))), presenter_error),
            Err(err) => (None, Some(err)),
        };

        let mut app = Self {
            mpv,
            presenter,
            init_error,
            ui_event_tx,
            ui_event_rx,
            single_instance_enabled,
            _single_instance_server: None,
            current_path: None,
            sibling_videos: Vec::new(),
            sibling_index: None,
            drop_playlist: None,
            load_failed: false,
            current_file_size: None,
            snap: PlaybackSnapshot::default(),
            speed: 1.0,
            muted: false,
            loop_a: None,
            loop_b: None,
            alpha_checkerboard: false,
            scrubbing: false,
            scrub_target: 0.0,
            last_scrub_seek: Instant::now(),
            scrub_press_x: None,
            marker_cache: (String::new(), Arc::new(Vec::new())),
            clipboard: None, // Lazily initialized on first copy for faster startup
            status_notice: None,
            sidebar_open: false, // Default CLOSED
            sidebar_tab: SidebarTab::Current,
            ime_composing: false,
            last_ime_commit: None,
            ime_discard_stale_until: None,
            prompt_cursor_range: None,
            pending_prompt_caret: None,
            workspace,
            workspace_dirty: false,
            last_save: Instant::now(),
            last_progress_record: Instant::now(),
            show_shortcuts_modal: false,
            show_media_info_modal: false,
            is_fullscreen: false,
            fs_dock_reveal_until: None,
            sidebar_before_fullscreen: false,
            menu_section: None,
            popup_was_open: false,
            media_info_refreshed: None,
            file_dialog_open: Arc::new(AtomicBool::new(false)),
            tab_pressed: false,
            last_window_capture: Instant::now(),
            #[cfg(feature = "uitest")]
            uitest: crate::uitest::Driver::from_env(),
            update_checking: false,
            available_update: None,
            show_update_modal: false,
            update_downloading: false,
            update_progress: None,
            update_error: None,
        };

        app._single_instance_server = app.start_single_instance_server(cc.egui_ctx.clone());

        if let Some(path) = initial_file {
            app.open_video_with_lazy(&cc.egui_ctx, path, initial_lazy_mp4, launch.resume);
        }

        if app.workspace.auto_check_updates {
            app.start_update_check(cc.egui_ctx.clone(), false, Duration::from_millis(1500));
        }

        app
    }

    fn start_single_instance_server(&self, ctx: Context) -> Option<SingleInstanceServer> {
        // Scripted test windows must not catch videos the user opens meanwhile.
        if cfg!(feature = "uitest") {
            return None;
        }
        let tx = self.ui_event_tx.clone();
        single_instance::start_server(Arc::clone(&self.single_instance_enabled), move |path| {
            win_window::bring_to_front();
            let _ = tx.send(UiAsyncEvent::ExternalOpen(path));
            ctx.request_repaint();
        })
    }

    #[inline]
    pub(crate) fn is_en(&self) -> bool {
        self.workspace.language == AppLanguage::En
    }

    #[inline]
    pub(crate) fn tr<'a>(&self, ja: &'a str, en: &'a str) -> &'a str {
        if self.is_en() {
            en
        } else {
            ja
        }
    }

    pub(crate) fn start_update_check(&mut self, ctx: Context, manual: bool, delay: Duration) {
        if self.update_checking || self.update_downloading {
            return;
        }
        self.update_checking = true;
        if manual {
            let msg = self.tr("更新を確認しています...", "Checking for updates...").to_string();
            self.show_notice(msg);
        }
        let tx = self.ui_event_tx.clone();
        std::thread::spawn(move || {
            if !delay.is_zero() {
                std::thread::sleep(delay);
            }
            let result = updater::check_latest_release(CURRENT_VERSION);
            let _ = tx.send(UiAsyncEvent::UpdateCheckFinished { result, manual });
            ctx.request_repaint();
        });
    }

    pub(crate) fn start_update_download(&mut self, ctx: Context) {
        if self.update_downloading {
            return;
        }
        let Some(rel) = self.available_update.clone() else {
            return;
        };
        self.update_downloading = true;
        self.update_error = None;
        self.update_progress = Some((0, rel.exe_size.unwrap_or(0)));

        let tx = self.ui_event_tx.clone();
        std::thread::spawn(move || {
            let mut last_notify = Instant::now();
            let res = updater::download_and_apply_update(&rel, |downloaded, total| {
                if last_notify.elapsed() >= Duration::from_millis(60) || downloaded == total {
                    last_notify = Instant::now();
                    let _ = tx.send(UiAsyncEvent::UpdateDownloadProgress { downloaded, total });
                    ctx.request_repaint();
                }
            });
            match res {
                Ok(new_exe) => {
                    let _ = tx.send(UiAsyncEvent::UpdateReadyToRestart(new_exe));
                }
                Err(err) => {
                    let _ = tx.send(UiAsyncEvent::UpdateFailed(err));
                }
            }
            ctx.request_repaint();
        });
    }

    fn restart_into_updated_exe(&mut self, ctx: &Context, new_exe: PathBuf) {
        self.save_current_progress();
        self.workspace.save_sync();
        self.workspace_dirty = false;

        // Release the single-instance Named Pipe BEFORE spawning the updated process so the
        // new process binds cleanly instead of handing back to this exiting instance.
        self._single_instance_server = None;

        // `--new-window`: never hand the video to another (still old) window and quit.
        // `--resume`: continue where the user was, whatever the resume preference says.
        let mut cmd = std::process::Command::new(&new_exe);
        cmd.args(["--new-window", "--resume"]);
        if let Some(video_path) = self.current_path.as_ref() {
            cmd.arg(video_path);
        }
        if let Err(err) = cmd.spawn() {
            self.update_error = Some(UpdateError::RelaunchFailed(updater::io_code(&err)));
            self._single_instance_server =
                self.start_single_instance_server(ctx.clone());
            return;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    pub(crate) fn show_notice(&mut self, msg: impl Into<String>) {
        self.set_notice(NoticeKind::Info, msg.into(), 2000);
    }

    /// Confirmation of something the user cannot see otherwise (saved, copied, loaded).
    pub(crate) fn show_done(&mut self, msg: impl Into<String>) {
        self.set_notice(NoticeKind::Done, msg.into(), 2600);
    }

    pub(crate) fn show_error(&mut self, msg: impl Into<String>) {
        self.set_notice(NoticeKind::Error, msg.into(), 6000);
    }

    fn set_notice(&mut self, kind: NoticeKind, message: String, ms: u64) {
        // In fullscreen the dock is hidden, so results and errors bring it up briefly.
        if self.is_fullscreen && kind != NoticeKind::Info {
            let until = Instant::now() + Duration::from_millis(ms.min(3000));
            self.fs_dock_reveal_until = self.fs_dock_reveal_until.max(Some(until));
        }
        self.status_notice = Some(StatusNotice {
            kind,
            message,
            created_at: Instant::now(),
            duration: Duration::from_millis(ms),
        });
    }

    pub(crate) fn set_sidebar_open(&mut self, ctx: &Context, open: bool) {
        if !open {
            // Keep a half-typed Japanese word instead of dropping it with the text box.
            self.finalize_active_ime(ctx);
        }
        self.sidebar_open = open;
    }

    /// Timeline markers of the current prompt, parsed again only when the text changes.
    pub(crate) fn prompt_markers(&mut self) -> Arc<Vec<PromptMarker>> {
        let text = self
            .workspace
            .notes_for(self.current_path.as_deref())
            .map(|n| n.prompt_text.as_str())
            .unwrap_or("");
        if self.marker_cache.0 != text {
            self.marker_cache = (text.to_owned(), Arc::new(parse_prompt_markers(text)));
        }
        Arc::clone(&self.marker_cache.1)
    }

    pub(crate) fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        if let Some(guard) = self.mpv.as_ref().and_then(|m| m.lock().ok()) {
            guard.set_mute(self.muted);
        }
        let msg = if self.muted {
            self.tr("ミュート", "Muted").to_string()
        } else {
            let pct = (self.workspace.volume * 100.0).round();
            if self.is_en() {
                format!("Volume: {pct:.0}%")
            } else {
                format!("音量: {pct:.0}%")
            }
        };
        self.show_notice(msg);
    }

    /// Set the volume (0–1); raising it also ends mute, like every other player.
    pub(crate) fn set_volume(&mut self, volume: f32) {
        self.workspace.volume = volume.clamp(0.0, 1.0);
        if self.workspace.volume > 0.0 {
            self.muted = false;
        }
        if let Some(guard) = self.mpv.as_ref().and_then(|m| m.lock().ok()) {
            guard.set_volume(self.workspace.volume);
            guard.set_mute(self.muted);
        }
        self.workspace_dirty = true;
    }

    pub(crate) fn nudge_volume(&mut self, delta: f32) {
        let v = ((self.workspace.volume + delta) * 100.0).round() / 100.0;
        self.set_volume(v);
        let pct = (self.workspace.volume * 100.0).round();
        let msg = if self.is_en() {
            format!("Volume: {pct:.0}%")
        } else {
            format!("音量: {pct:.0}%")
        };
        self.show_notice(msg);
    }

    pub(crate) fn set_loop_point(&mut self, is_a: bool) {
        if self.current_path.is_none() || self.load_failed {
            return;
        }
        let t = self.snap.time_pos;
        if is_a {
            self.loop_a = Some(t);
        } else {
            self.loop_b = Some(t);
        }
        self.sync_ab_loop();
        let ts = self.workspace.timestamp_format.format(t);
        let name = if is_a { "A" } else { "B" };
        let msg = if self.is_en() {
            format!("Loop {name}: {ts}")
        } else {
            format!("ループ {name}: {ts}")
        };
        self.show_notice(msg);
    }

    pub(crate) fn clear_loop(&mut self) {
        self.loop_a = None;
        self.loop_b = None;
        self.sync_ab_loop();
        let msg = self.tr("A-Bループを解除", "A-B loop cleared").to_string();
        self.show_notice(msg);
    }

    pub(crate) fn copy_to_clipboard(&mut self, text: &str) -> bool {
        if self.clipboard.is_none() {
            self.clipboard = Clipboard::new().ok();
        }
        if let Some(cb) = self.clipboard.as_mut() {
            if cb.set_text(text.to_owned()).is_ok() {
                return true;
            }
        }
        false
    }

    pub(crate) fn show_clipboard_error(&mut self) {
        let msg = self
            .tr(
                "コピーできませんでした（他のアプリがクリップボードを使用中です）",
                "Couldn't copy (another app is using the clipboard)",
            )
            .to_string();
        self.show_error(msg);
    }

    fn copy_current_timestamp(&mut self, label: &str) {
        let formatted = self.workspace.timestamp_format.format(self.snap.time_pos);
        if self.copy_to_clipboard(&formatted) {
            self.show_done(format!("{label}: {formatted}"));
        } else {
            self.show_clipboard_error();
        }
    }

    fn finalize_active_ime(&mut self, ctx: &Context) {
        if !self.ime_composing {
            return;
        }
        complete_windows_ime_composition();
        self.ime_composing = false;
        self.last_ime_commit = Some(Instant::now());
        self.ime_discard_stale_until = Some(Instant::now());
        // Tell egui::TextEdit immediately on this frame that IME composition has ended,
        // while dropping any stale Preedit/Commit events queued on the same frame.
        ctx.input_mut(|i| {
            i.events.retain(|ev| !matches!(ev, Event::Ime(_)));
            i.events.push(Event::Ime(ImeEvent::Disabled));
        });
    }

    /// Reconcile Japanese IME state BEFORE widgets process pointer/keyboard events:
    /// 1. Drop stale Preedit("") / Commit(...) emitted asynchronously after our forced
    ///    ImmNotifyIME(CPS_COMPLETE), so they never overwrite or delete the user's new selection.
    /// 2. If the user clicks elsewhere or jumps selection while composing, finalize the active
    ///    Windows IME composition first so the composing string stays at its original position
    ///    instead of carrying over to the new cursor/selection location.
    fn reconcile_ime_before_input(&mut self, ctx: &Context) {
        if let Some(started) = self.ime_discard_stale_until {
            if started.elapsed() > Duration::from_millis(400) {
                self.ime_discard_stale_until = None;
            } else {
                let mut discarding = true;
                ctx.input_mut(|i| {
                    filter_stale_ime_events(&mut i.events, &mut discarding);
                });
                if !discarding {
                    self.ime_discard_stale_until = None;
                }
            }
        }

        if self.ime_composing {
            let should_finalize = ctx.input(|i| {
                let pointer_clicked = i.pointer.any_pressed();
                let ctrl_select_all = i.modifiers.command && i.key_pressed(Key::A);
                let jump_key = i.key_pressed(Key::Home)
                    || i.key_pressed(Key::End)
                    || i.key_pressed(Key::PageUp)
                    || i.key_pressed(Key::PageDown);
                pointer_clicked || ctrl_select_all || jump_key
            });
            if should_finalize {
                self.finalize_active_ime(ctx);
            }
        }
    }

    pub(crate) fn insert_timestamp_into_prompt(&mut self, ctx: &Context) {
        if self.current_path.is_none() {
            return;
        }
        let was_composing = self.ime_composing;
        if was_composing {
            self.finalize_active_ime(ctx);
        }

        let formatted = self.workspace.timestamp_format.format(self.snap.time_pos);
        let prompt_edit_id = Id::new("rustplayer_prompt_text_edit");
        let live_range = egui::TextEdit::load_state(ctx, prompt_edit_id)
            .and_then(|s| s.cursor.char_range())
            .map(|r| (r.primary.index, r.secondary.index));
        let target_range = live_range.or(self.prompt_cursor_range).map(|(p, s)| {
            if was_composing {
                // Keep the just-finalized IME preedit text intact and insert right after it.
                let end = p.max(s);
                (end, end)
            } else {
                (p, s)
            }
        });

        let path_owned = self.current_path.clone();
        let notes = self.workspace.notes_for_mut(path_owned.as_deref());
        let new_caret = insert_timestamp_at_caret(&mut notes.prompt_text, target_range, &formatted);

        self.workspace_dirty = true;
        self.sidebar_open = true;
        self.sidebar_tab = SidebarTab::Current;
        self.prompt_cursor_range = Some((new_caret, new_caret));
        self.pending_prompt_caret = Some(new_caret);
        ctx.request_repaint();
        let notice = if self.is_en() {
            format!("Inserted [{formatted}]")
        } else {
            format!("[{formatted}] を挿入")
        };
        self.show_notice(notice);
    }

    pub(crate) fn open_file_dialog_async(&self) {
        if self.file_dialog_open.swap(true, Ordering::AcqRel) {
            return; // Already open: a second Ctrl+O must not stack another dialog.
        }
        let open_flag = Arc::clone(&self.file_dialog_open);
        let tx = self.ui_event_tx.clone();
        let en = self.is_en();
        let start_dir = self
            .current_path
            .as_deref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf());
        std::thread::spawn(move || {
            let mut dialog = rfd::FileDialog::new();
            #[cfg(target_os = "windows")]
            {
                dialog = dialog.set_parent(&win_window::DialogParent(win_window::main_hwnd()));
            }
            if let Some(dir) = start_dir {
                dialog = dialog.set_directory(dir);
            }
            let picked = dialog
                .set_title(if en {
                    "Open Video — RustPlayer"
                } else {
                    "動画ファイルを開く — RustPlayer"
                })
                .add_filter(
                    if en { "Video Files" } else { "動画ファイル" },
                    VIDEO_EXTS,
                )
                .add_filter(if en { "All Files" } else { "すべてのファイル" }, &["*"])
                .pick_file();
            open_flag.store(false, Ordering::Release);
            if let Some(path) = picked {
                let _ = tx.send(UiAsyncEvent::FilePicked(path));
            }
        });
    }

    fn save_current_progress(&mut self) {
        if let Some(path) = self.current_path.as_ref() {
            if self.snap.duration > 0.0 {
                self.workspace
                    .update_progress(path, self.snap.time_pos, self.snap.duration);
                self.workspace_dirty = true;
            }
        }
    }

    pub(crate) fn open_video(&mut self, ctx: &Context, path: PathBuf) {
        self.open_video_with_lazy(ctx, path, None, false);
    }

    fn open_video_with_lazy(
        &mut self,
        ctx: &Context,
        path: PathBuf,
        preloaded_lazy: Option<LazyMp4Index>,
        force_resume: bool,
    ) {
        let mut path = path;
        if path.is_dir() {
            match videos_in_dir(&path).into_iter().next() {
                Some(first) => path = first,
                None => {
                    let msg = self
                        .tr("フォルダーに動画がありません", "No videos in that folder")
                        .to_string();
                    self.show_error(msg);
                    return;
                }
            }
        }
        if !path.exists() {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let msg = if self.is_en() {
                format!("File not found: {name}")
            } else {
                format!("ファイルが見つかりません: {name}")
            };
            self.show_error(msg);
            return;
        }
        self.save_current_progress();
        // Another window may have added prompts since; show the current state of this file.
        self.workspace.refresh_shared_notes();

        let saved_pos = self
            .workspace
            .notes_for(Some(&path))
            .map(|n| (n.last_position_sec, n.duration_sec))
            .unwrap_or((0.0, 0.0));
        let resume_pos = if (self.workspace.auto_resume || force_resume)
            && saved_pos.0 > 1.5
            && saved_pos.1 > 4.0
            && saved_pos.0 < saved_pos.1 - 1.5
        {
            saved_pos.0
        } else {
            0.0
        };

        self.workspace.record_recent(&path);
        self.workspace_dirty = true;
        let in_playlist = self
            .drop_playlist
            .as_ref()
            .and_then(|list| list.iter().position(|p| p == &path));
        match (in_playlist, self.drop_playlist.as_ref()) {
            (Some(i), Some(list)) => {
                self.sibling_videos = list.clone();
                self.sibling_index = Some(i);
            }
            _ => {
                self.drop_playlist = None;
                self.sibling_videos = vec![path.clone()];
                self.sibling_index = Some(0);
            }
        }
        self.current_path = Some(path.clone());
        self.current_file_size = std::fs::metadata(&path).ok().map(|m| m.len());
        self.load_failed = false;
        self.scrubbing = false;
        self.scrub_press_x = None;
        self.media_info_refreshed = None;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!("{name} — RustPlayer")));
        if self.ime_composing {
            complete_windows_ime_composition();
            self.ime_composing = false;
            self.ime_discard_stale_until = Some(Instant::now());
        }
        self.prompt_cursor_range = None;
        self.pending_prompt_caret = None;
        self.loop_a = None;
        self.loop_b = None;
        self.snap = PlaybackSnapshot::default();

        if let Some(p) = self.presenter.as_ref() {
            if let Ok(mut guard) = p.lock() {
                guard.clear_video();
            }
        }

        if let Some(mpv) = self.mpv.as_ref() {
            if let Ok(mut guard) = mpv.lock() {
                guard.load_file(&path, resume_pos, preloaded_lazy);
                guard.set_speed(self.speed);
                guard.set_volume(self.workspace.volume);
                guard.set_mute(self.muted);
            }
        }

        if in_playlist.is_some() {
            return;
        }
        // Scan sibling videos off the main thread so huge folders never stall playback startup
        let tx = self.ui_event_tx.clone();
        let scan_path = path;
        std::thread::spawn(move || {
            let files = scan_sibling_videos(&scan_path);
            let _ = tx.send(UiAsyncEvent::SiblingsScanned {
                for_path: scan_path,
                files,
            });
        });
    }

    pub(crate) fn open_sibling_video(&mut self, ctx: &Context, delta: isize) {
        if self.sibling_videos.len() <= 1 {
            return;
        }
        let cur = self.sibling_index.unwrap_or(0) as isize;
        let len = self.sibling_videos.len() as isize;
        let next = (cur + delta).rem_euclid(len) as usize;
        if let Some(target) = self.sibling_videos.get(next).cloned() {
            self.open_video(ctx, target);
        }
    }

    pub(crate) fn toggle_play_pause(&mut self) {
        if self.current_path.is_none() || self.load_failed {
            return;
        }
        let was_playing = !self.snap.paused;
        if let Some(mpv) = self.mpv.as_ref() {
            if let Ok(mut guard) = mpv.lock() {
                if was_playing {
                    guard.set_pause(true);
                } else {
                    if self.snap.eof_reached
                        || (self.snap.duration > 0.1
                            && self.snap.time_pos >= self.snap.duration - 0.1)
                    {
                        guard.seek_absolute(0.0);
                    }
                    guard.set_pause(false);
                }
            }
        }
        if was_playing {
            self.snap.paused = true;
            self.save_current_progress();
            if self.workspace.auto_copy_on_pause {
                let lbl = self.tr("コピー", "Copied").to_string();
                self.copy_current_timestamp(&lbl);
            }
        } else {
            self.snap.paused = false;
        }
    }

    pub(crate) fn seek_absolute(&mut self, sec: f64) {
        if self.current_path.is_none() {
            return;
        }
        let clamped = sec.clamp(0.0, self.snap.duration.max(0.0));
        self.snap.time_pos = clamped;
        if let Some(mpv) = self.mpv.as_ref() {
            if let Ok(mut guard) = mpv.lock() {
                guard.seek_absolute(clamped);
            }
        }
    }

    pub(crate) fn seek_absolute_fast(&mut self, sec: f64) {
        if self.current_path.is_none() {
            return;
        }
        let clamped = sec.clamp(0.0, self.snap.duration.max(0.0));
        self.snap.time_pos = clamped;
        if let Some(mpv) = self.mpv.as_ref() {
            if let Ok(mut guard) = mpv.lock() {
                guard.seek_absolute_fast(clamped);
            }
        }
    }

    pub(crate) fn skip_by(&mut self, delta_sec: f64) {
        if self.current_path.is_none() {
            return;
        }
        if let Some(mpv) = self.mpv.as_ref() {
            if let Ok(mut guard) = mpv.lock() {
                guard.seek_relative(delta_sec);
            }
        }
    }

    pub(crate) fn step_frame(&mut self, forward: bool) {
        if self.current_path.is_none() {
            return;
        }
        if let Some(mpv) = self.mpv.as_ref() {
            if let Ok(mut guard) = mpv.lock() {
                if forward {
                    guard.frame_step();
                } else {
                    guard.frame_back_step();
                }
            }
        }
    }

    pub(crate) fn set_speed(&mut self, new_speed: f64) {
        let clamped = new_speed.clamp(0.25, 4.0);
        self.speed = clamped;
        if let Some(mpv) = self.mpv.as_ref() {
            if let Ok(guard) = mpv.lock() {
                guard.set_speed(clamped);
            }
        }
        let msg = if self.is_en() {
            format!("Speed: {clamped:.2}x")
        } else {
            format!("速度: {clamped:.2}x")
        };
        self.show_notice(msg);
    }

    fn step_speed(&mut self, faster: bool) {
        if faster {
            if let Some(&next) = SPEEDS.iter().find(|&&s| s > self.speed + 0.01) {
                self.set_speed(next);
            }
        } else if let Some(&prev) = SPEEDS.iter().rev().find(|&&s| s < self.speed - 0.01) {
            self.set_speed(prev);
        }
    }

    pub(crate) fn set_fullscreen(&mut self, ctx: &Context, enabled: bool) {
        if enabled == self.is_fullscreen {
            return;
        }
        self.is_fullscreen = enabled;
        self.fs_dock_reveal_until = if enabled {
            Some(Instant::now() + Duration::from_millis(800))
        } else {
            None
        };
        // Fullscreen means the whole screen is video: tuck the prompt panel away and bring it
        // back afterwards. (Tab still opens it on demand while in fullscreen.)
        if enabled {
            self.sidebar_before_fullscreen = self.sidebar_open;
            self.set_sidebar_open(ctx, false);
        } else if self.sidebar_before_fullscreen {
            self.set_sidebar_open(ctx, true);
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(enabled));
    }

    pub(crate) fn toggle_fullscreen(&mut self, ctx: &Context) {
        self.set_fullscreen(ctx, !self.is_fullscreen);
    }

    pub(crate) fn jump_prompt_marker(&mut self, forward: bool) {
        if self.current_path.is_none() || self.snap.duration <= 0.0 {
            return;
        }
        let all = self.prompt_markers();
        let duration = self.snap.duration;
        let markers: Vec<&PromptMarker> = all.iter().filter(|m| m.time_sec <= duration).collect();
        if markers.is_empty() {
            let msg = self
                .tr("この動画のメモに時刻がありません", "No timestamps in this video's notes")
                .to_string();
            self.show_notice(msg);
            return;
        }

        let cur = self.snap.time_pos;
        let target = if forward {
            markers
                .iter()
                .find(|m| m.time_sec > cur + 0.35)
                .or_else(|| markers.first())
        } else {
            markers
                .iter()
                .rev()
                .find(|m| m.time_sec < cur - 0.35)
                .or_else(|| markers.last())
        };

        if let Some(m) = target.copied() {
            self.seek_absolute(m.time_sec);
            let notice = if m.snippet.is_empty() {
                format!("[{}]", m.label)
            } else {
                format!("[{}] {}", m.label, m.snippet)
            };
            self.show_notice(notice);
        }
    }

    pub(crate) fn save_screenshot(&mut self) {
        let Some(video_path) = self.current_path.clone() else {
            return;
        };
        if self.load_failed {
            return;
        }
        // Keep the whole path well below the classic 260 character limit.
        let stem: String = video_path
            .file_stem()
            .map(|s| s.to_string_lossy().chars().take(80).collect())
            .unwrap_or_else(|| "frame".to_string());
        let ts = crate::timefmt::TimestampFormat::HhMmSsCentis
            .format(self.snap.time_pos)
            .replace([':', '.'], "-");
        let base = format!("{stem}_{ts}");

        // Next to the video when possible; read-only discs, network shares and protected folders
        // fall back to Pictures\RustPlayer.
        let video_dir = video_path.parent().map(|p| p.to_path_buf());
        let pictures = directories::UserDirs::new()
            .and_then(|u| u.picture_dir().map(|p| p.join("RustPlayer")));
        let mut last_err = String::from("no folder");
        for (is_fallback, dir) in [
            (false, video_dir),
            (true, pictures),
            (true, Some(std::env::temp_dir())),
        ] {
            let Some(dir) = dir else { continue };
            if is_fallback {
                let _ = std::fs::create_dir_all(&dir);
            }
            let dest = match reserve_new_file(&dir, &base, "png") {
                Ok(p) => p,
                Err(e) => {
                    last_err = updater::io_code(&e);
                    continue;
                }
            };
            let Some(mut guard) = self.mpv.as_ref().and_then(|m| m.lock().ok()) else {
                let _ = std::fs::remove_file(&dest);
                return;
            };
            guard.start_screenshot_png(&dest);
            return;
        }
        self.screenshot_failed(&last_err);
    }

    fn screenshot_failed(&mut self, reason: &str) {
        self.show_error(if self.is_en() {
            format!("Couldn't save the frame ({reason})")
        } else {
            format!("フレームを保存できませんでした ({reason})")
        });
    }

    /// Tell the user how a background PNG save went.
    fn report_screenshot(&mut self, dest: PathBuf, res: Result<(), String>) {
        if let Err(e) = res {
            let _ = std::fs::remove_file(&dest);
            return self.screenshot_failed(&e);
        }
        let beside_video = self.current_path.as_deref().and_then(|p| p.parent()) == dest.parent();
        // Spell out the folder when it is not the obvious one.
        let shown = match dest.file_name() {
            Some(name) if beside_video => name.to_string_lossy().into_owned(),
            _ => dest.display().to_string(),
        };
        self.show_done(if self.is_en() {
            format!("Saved {shown}")
        } else {
            format!("保存しました: {shown}")
        });
    }

    pub(crate) fn copy_frame_to_clipboard(&mut self) {
        if self.current_path.is_none() || self.load_failed {
            return;
        }
        let en = self.is_en();
        let frame_res = if let Some(mpv) = self.mpv.as_ref() {
            match mpv.lock() {
                Ok(guard) => guard.capture_raw_frame(),
                Err(_) => Err("mpv lock error".to_string()),
            }
        } else {
            Err("mpv not ready".to_string())
        };

        match frame_res.and_then(|f| copy_bgr0_frame_to_clipboard(&f)) {
            Ok((w, h)) => {
                let msg = if en {
                    format!("Copied frame ({w}×{h})")
                } else {
                    format!("フレームをコピーしました ({w}×{h})")
                };
                self.show_done(msg);
            }
            Err(err) => {
                let msg = if en {
                    format!("Couldn't copy the frame ({err})")
                } else {
                    format!("フレームをコピーできませんでした ({err})")
                };
                self.show_error(msg);
            }
        }
    }

    pub(crate) fn sync_ab_loop(&self) {
        if let Some(mpv) = self.mpv.as_ref() {
            if let Ok(guard) = mpv.lock() {
                let (a, b) = match (self.loop_a, self.loop_b) {
                    (Some(x), Some(y)) if x > y => (Some(y), Some(x)),
                    pair => pair,
                };
                guard.set_ab_loop(a, b);
            }
        }
    }

    fn poll_background_events(&mut self, ctx: &Context) {
        while let Ok(ev) = self.ui_event_rx.try_recv() {
            match ev {
                UiAsyncEvent::FilePicked(path) => self.open_video(ctx, path),
                UiAsyncEvent::SiblingsScanned { for_path, files } => {
                    if self.current_path.as_ref() == Some(&for_path) {
                        // The path may differ in upper / lower case from what the folder lists.
                        let key = for_path.to_string_lossy().to_lowercase();
                        self.sibling_index = files
                            .iter()
                            .position(|p| p == &for_path)
                            .or_else(|| {
                                files
                                    .iter()
                                    .position(|p| p.to_string_lossy().to_lowercase() == key)
                            });
                        self.sibling_videos = files;
                    }
                }
                UiAsyncEvent::ExternalOpen(path_opt) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    if let Some(path) = path_opt {
                        self.open_video(ctx, path);
                    }
                }
                UiAsyncEvent::UpdateCheckFinished { result, manual } => {
                    self.update_checking = false;
                    match result {
                        Ok(UpdateCheckOutcome::UpdateAvailable(info)) => {
                            let tag = info.tag_name.clone();
                            self.available_update = Some(info);
                            self.update_error = None;
                            if manual {
                                self.show_update_modal = true;
                            } else {
                                let msg = if self.is_en() {
                                    format!("Update available: {tag}")
                                } else {
                                    format!("新バージョン {tag} が利用可能です")
                                };
                                self.show_notice(msg);
                            }
                        }
                        Ok(UpdateCheckOutcome::UpToDate { .. }) => {
                            self.available_update = None;
                            if manual {
                                let msg = if self.is_en() {
                                    format!("You're up to date (v{CURRENT_VERSION})")
                                } else {
                                    format!("最新バージョンです (v{CURRENT_VERSION})")
                                };
                                self.show_done(msg);
                            }
                        }
                        Err(err) => {
                            if manual {
                                self.show_error(err.message(self.is_en()));
                            }
                        }
                    }
                }
                UiAsyncEvent::UpdateDownloadProgress { downloaded, total } => {
                    self.update_progress = Some((downloaded, total));
                }
                UiAsyncEvent::UpdateReadyToRestart(new_exe) => {
                    self.update_downloading = false;
                    self.restart_into_updated_exe(ctx, new_exe);
                }
                UiAsyncEvent::UpdateFailed(err) => {
                    self.update_downloading = false;
                    self.update_error = Some(err);
                }
            }
        }

        let mut is_lazy = false;
        let mut load_error = None;
        let mut saved = Vec::new();
        if let Some(mpv) = self.mpv.as_ref() {
            if let Ok(mut guard) = mpv.lock() {
                self.snap = guard.drain_and_poll();
                is_lazy = guard.is_lazy_mp4();
                load_error = guard.take_load_error();
                saved = guard.take_finished_screenshots();
                // Bitrates settle and the decoder shows up a moment after opening.
                if self.show_media_info_modal
                    && self
                        .media_info_refreshed
                        .map_or(true, |t| t.elapsed() > Duration::from_secs(1))
                {
                    self.media_info_refreshed = Some(Instant::now());
                    guard.refresh_media_info();
                }
            }
        }
        for (dest, res) in saved {
            self.report_screenshot(dest, res);
        }
        if let (Some(_code), Some(path)) = (load_error, self.current_path.clone()) {
            self.load_failed = true;
            self.snap = PlaybackSnapshot {
                paused: true,
                ..Default::default()
            };
            self.workspace.forget_recent(&path);
            self.workspace_dirty = true;
            let msg = self
                .tr("この動画は再生できませんでした", "This file couldn't be played")
                .to_string();
            self.show_error(msg);
        }

        // Enforce A-B loop for lazy MP4 streams
        if is_lazy && !self.snap.paused {
            if let (Some(x), Some(y)) = (self.loop_a, self.loop_b) {
                let (a, b) = if x <= y { (x, y) } else { (y, x) };
                if b > a + 0.1 && self.snap.time_pos >= b {
                    self.seek_absolute(a);
                }
            }
        }

        if !self.snap.paused
            && self.current_path.is_some()
            && self.last_progress_record.elapsed() > Duration::from_secs(5)
        {
            self.last_progress_record = Instant::now();
            self.save_current_progress();
        }

        if self.last_window_capture.elapsed() > Duration::from_secs(1) {
            self.last_window_capture = Instant::now();
            self.capture_window_state();
        }

        if self.workspace_dirty {
            if self.last_save.elapsed() > Duration::from_secs(1) {
                self.workspace.save_async();
                self.workspace_dirty = false;
                self.last_save = Instant::now();
            } else {
                // Idle UI gets no further frames: make sure the last edit still reaches disk.
                ctx.request_repaint_after(Duration::from_millis(1050));
            }
        }
    }

    fn capture_window_state(&mut self) {
        if self.is_fullscreen || cfg!(feature = "uitest") {
            return;
        }
        let now = win_window::capture();
        if now.is_some() && now != self.workspace.window {
            self.workspace.window = now;
            self.workspace_dirty = true;
        }
    }

    fn handle_drag_and_drop(&mut self, ctx: &Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if dropped.is_empty() {
            return;
        }
        let en = self.is_en();
        let plan = plan_drop(dropped);
        let video_count = plan.videos.len();
        if let Some(first) = plan.videos.first().cloned() {
            self.drop_playlist = (video_count > 1).then_some(plan.videos);
            self.open_video(ctx, first);
            if video_count > 1 {
                self.show_done(if en {
                    format!("{video_count} videos added (Alt+Left / Right to switch)")
                } else {
                    format!("{video_count} 本を追加しました（Alt+← / → で切り替え）")
                });
            }
        }

        if !plan.subtitles.is_empty() {
            if self.current_path.is_none() || self.load_failed {
                let msg = self
                    .tr(
                        "先に動画を開いてから字幕をドロップしてください",
                        "Open a video first, then drop the subtitles",
                    )
                    .to_string();
                self.show_error(msg);
                return;
            }
            // Attached in reverse so that the first dropped file ends up selected.
            for path in plan.subtitles.iter().rev() {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let res = match self.mpv.as_ref().map(|m| m.lock()) {
                    Some(Ok(mut guard)) => guard.add_subtitle_file(path),
                    _ => Err("mpv not ready".to_string()),
                };
                match res {
                    Ok(()) => self.show_done(if en {
                        format!("Subtitles loaded: {name}")
                    } else {
                        format!("字幕を読み込みました: {name}")
                    }),
                    Err(err) => self.show_error(if en {
                        format!("Couldn't load subtitles: {name} ({err})")
                    } else {
                        format!("字幕を読み込めませんでした: {name} ({err})")
                    }),
                }
            }
        } else if video_count == 0 {
            // Nothing usable: say so and leave the current video alone.
            let name = plan
                .rejected
                .first()
                .and_then(|p| p.file_name())
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let is_dir = plan.rejected.first().is_some_and(|p| p.is_dir());
            self.show_error(match (is_dir, en) {
                (true, true) => format!("No videos in this folder: {name}"),
                (true, false) => format!("フォルダーに動画がありません: {name}"),
                (false, true) => format!("Not a supported file: {name}"),
                (false, false) => format!("対応していないファイルです: {name}"),
            });
        }
    }

    fn handle_keyboard_shortcuts(&mut self, ctx: &Context) {
        let typing = ctx.wants_keyboard_input();
        if std::mem::take(&mut self.tab_pressed) {
            if typing {
                // Leave the text box, so the next Tab closes the panel and Space plays again.
                self.finalize_active_ime(ctx);
                ctx.memory_mut(|m| {
                    if let Some(id) = m.focused() {
                        m.surrender_focus(id);
                    }
                });
            } else {
                self.set_sidebar_open(ctx, !self.sidebar_open);
            }
        }

        // Collect first, act afterwards: mpv commands must never run while egui's context is
        // locked, because mpv's own threads call `request_repaint` and would wait on that lock.
        let pressed: Vec<(Key, Modifiers, bool)> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|ev| match ev {
                    Event::Key {
                        key,
                        pressed: true,
                        repeat,
                        modifiers,
                        ..
                    } => Some((*key, *modifiers, *repeat)),
                    _ => None,
                })
                .collect()
        });
        for (key, mods, repeat) in pressed {
            self.handle_key(ctx, key, mods, repeat, typing);
        }
    }

    fn handle_escape(&mut self, ctx: &Context) {
        if self.ime_composing {
            return; // Esc cancels the Japanese conversion, nothing else.
        }
        if self.show_update_modal {
            self.show_update_modal = self.update_downloading;
        } else if self.show_media_info_modal {
            self.show_media_info_modal = false;
        } else if self.show_shortcuts_modal {
            self.show_shortcuts_modal = false;
        } else if ctx.memory(|m| m.any_popup_open()) {
            // egui closes the open menu itself; do not leave fullscreen with the same key.
        } else if self.is_fullscreen {
            self.set_fullscreen(ctx, false);
        }
    }

    fn handle_key(&mut self, ctx: &Context, key: Key, m: Modifiers, repeat: bool, typing: bool) {
        let has_video = self.current_path.is_some();
        let ctrl = m.ctrl && !m.alt;

        // Work everywhere, including while typing in the prompt panel.
        match key {
            Key::F11 if !repeat => return self.toggle_fullscreen(ctx),
            Key::F1 if !repeat => {
                self.show_shortcuts_modal = !self.show_shortcuts_modal;
                return;
            }
            Key::Escape => return self.handle_escape(ctx),
            Key::Space if ctrl => {
                if !repeat {
                    self.toggle_play_pause();
                }
                return;
            }
            Key::T if ctrl => return self.insert_timestamp_into_prompt(ctx),
            Key::P if ctrl && !repeat => {
                return self.set_sidebar_open(ctx, !self.sidebar_open);
            }
            Key::O if ctrl => return self.open_file_dialog_async(),
            Key::S if ctrl && !repeat && has_video => {
                return if m.shift {
                    self.copy_frame_to_clipboard()
                } else {
                    self.save_screenshot()
                };
            }
            Key::I if ctrl && !repeat && has_video => {
                self.show_media_info_modal = !self.show_media_info_modal;
                self.media_info_refreshed = None;
                return;
            }
            Key::C if ctrl && m.shift && !repeat && has_video => {
                let lbl = self.tr("コピーしました", "Copied").to_string();
                return self.copy_current_timestamp(&lbl);
            }
            Key::ArrowLeft if m.alt && !repeat => return self.open_sibling_video(ctx, -1),
            Key::ArrowRight if m.alt && !repeat => return self.open_sibling_video(ctx, 1),
            _ => {}
        }

        // Plain keys: not while typing, and never as part of Ctrl+A, Ctrl+B, Alt+… chords.
        if typing || m.ctrl || m.alt {
            return;
        }
        let step = if m.shift {
            1.0
        } else {
            self.workspace.skip_seconds
        };
        match key {
            Key::Space | Key::K if !repeat => self.toggle_play_pause(),
            Key::I if !repeat => self.insert_timestamp_into_prompt(ctx),
            Key::ArrowLeft => self.skip_by(-step),
            Key::ArrowRight => self.skip_by(step),
            Key::ArrowUp => self.nudge_volume(0.05),
            Key::ArrowDown => self.nudge_volume(-0.05),
            Key::J => self.skip_by(-10.0),
            Key::L => self.skip_by(10.0),
            Key::Comma => self.step_frame(false),
            Key::Period => self.step_frame(true),
            Key::OpenBracket => self.step_speed(false),
            Key::CloseBracket => self.step_speed(true),
            Key::Num1 | Key::Backspace if !repeat => self.set_speed(1.0),
            Key::M if !repeat => self.toggle_mute(),
            Key::A if !repeat => self.set_loop_point(true),
            Key::B if !repeat => self.set_loop_point(false),
            Key::R if !repeat && (self.loop_a.is_some() || self.loop_b.is_some()) => {
                self.clear_loop()
            }
            Key::N => self.jump_prompt_marker(!m.shift),
            _ => {}
        }
    }

    #[cfg(feature = "uitest")]
    pub(crate) fn debug_state(&self, ctx: &Context) -> String {
        let info = self.snap.media_info.clone().unwrap_or_default();
        serde_json::json!({
            "t": self.snap.time_pos, "dur": self.snap.duration, "paused": self.snap.paused,
            "eof": self.snap.eof_reached, "speed": self.speed, "vol": self.workspace.volume,
            "muted": self.muted, "fs": self.is_fullscreen, "sidebar": self.sidebar_open,
            "typing": ctx.wants_keyboard_input(), "scrub": self.scrubbing,
            "file": self.current_path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()),
            "sib": self.sibling_index, "sibs": self.sibling_videos.len(), "failed": self.load_failed,
            "notice": self.status_notice.as_ref().map(|n| format!("{:?} {}", n.kind, n.message)),
            "loop": [self.loop_a, self.loop_b], "popup": ctx.memory(|m| m.any_popup_open()),
            "modal": [self.show_shortcuts_modal, self.show_media_info_modal, self.show_update_modal],
            "codec": info.video_codec, "size": [info.width, info.height], "vbr": info.video_bitrate, "hw": info.hwdec_current,
            "subs": self.snap.subtitle_tracks.iter().map(|t| format!("{}{}", t.label, if t.selected {"*"} else {""})).collect::<Vec<_>>(),
            "audio": self.snap.audio_tracks.iter().map(|t| format!("{}{}", t.label, if t.selected {"*"} else {""})).collect::<Vec<_>>(),
            "prompt": self.workspace.notes_for(self.current_path.as_deref()).map(|n| n.prompt_text.clone()),
            "raw": self.mpv.as_ref().and_then(|m| m.lock().ok()).map(|m| m.debug_raw()),
            "ppp": ctx.pixels_per_point(), "fbo": self.presenter.as_ref().and_then(|p| p.lock().ok()).map(|p| p.fbo_size()),
        })
        .to_string()
    }

    #[cfg(feature = "uitest")]
    pub(crate) fn debug_command(&mut self, ctx: &Context, cmd: &str, arg: &str) {
        match cmd {
            "open" => self.open_video(ctx, PathBuf::from(arg)),
            "prompt" => {
                let path = self.current_path.clone();
                self.workspace.notes_for_mut(path.as_deref()).prompt_text = arg.replace("\\n", "\n");
            }
            "lang" => {
                self.workspace.language = if arg == "en" { AppLanguage::En } else { AppLanguage::Ja }
            }
            "seek" => self.seek_absolute(arg.parse().unwrap()),
            "seekfast" => self.seek_absolute_fast(arg.parse().unwrap()),
            "pause" => {
                if !self.snap.paused {
                    self.toggle_play_pause()
                }
            }
            "update" => {
                self.available_update = Some(ReleaseInfo {
                    tag_name: "v9.9.9".into(),
                    version: "9.9.9".into(),
                    html_url: updater::GITHUB_RELEASES_PAGE.into(),
                    body: "### What's New\n- **Faster** startup on slow disks\n- Prompts are now merged between windows\n".repeat(4),
                    exe_download_url: Some("https://github.com/x".into()),
                    exe_size: Some(4_800_000),
                    exe_sha256: Some("0".repeat(64)),
                });
                self.show_update_modal = arg == "modal" || arg == "error" || arg == "progress";
                self.update_error = (arg == "error").then_some(UpdateError::Network(12007));
                self.update_downloading = arg == "progress";
                self.update_progress = (arg == "progress").then_some((3_100_000, 4_800_000));
            }
            "mpv" => {
                if let Some(guard) = self.mpv.as_ref().and_then(|m| m.lock().ok()) {
                    guard.debug_set(arg);
                }
            }
            "shot_time" => {
                let t = Instant::now();
                self.save_screenshot();
                let png = t.elapsed();
                let t = Instant::now();
                self.copy_frame_to_clipboard();
                self.show_notice(format!("png {png:?} clip {:?}", t.elapsed()));
            }
            other => panic!("unknown uitest command {other}"),
        }
    }
}

impl eframe::App for RustPlayerApp {
    /// Tab belongs to the player (prompt panel). Left in the stream, egui would move keyboard
    /// focus onto a dock button, after which Space "clicks" it and every shortcut goes dead.
    fn raw_input_hook(&mut self, _ctx: &Context, raw: &mut egui::RawInput) {
        #[cfg(feature = "uitest")]
        if let Some(mut driver) = self.uitest.take() {
            driver.feed(self, _ctx, raw);
            self.uitest = Some(driver);
        }
        let composing = self.ime_composing;
        let mut tab = false;
        raw.events.retain(|ev| match ev {
            Event::Key {
                key: Key::Tab,
                pressed,
                modifiers,
                ..
            } => {
                tab |= *pressed && !composing && !modifiers.ctrl && !modifiers.alt;
                false
            }
            _ => true,
        });
        self.tab_pressed |= tab;
    }

    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        #[cfg(feature = "uitest")]
        if let Some(t) = self.uitest.as_ref().and_then(|d| d.until) {
            ctx.request_repaint_after(t.saturating_duration_since(std::time::Instant::now()));
        }
        self.popup_was_open = ctx.memory(|m| m.any_popup_open());
        self.poll_background_events(ctx);
        self.reconcile_ime_before_input(ctx);
        self.handle_drag_and_drop(ctx);
        self.handle_keyboard_shortcuts(ctx);

        self.draw_bottom_dock(ctx);
        self.draw_right_sidebar(ctx);
        self.draw_video_stage(ctx);
        self.draw_shortcuts_modal(ctx);
        self.draw_media_info_modal(ctx);
        self.draw_update_modal(ctx);

        // Pure event-driven repaints: libmpv wakes us on new frames, 0% idle when paused!
        if self.current_path.is_some() && !self.snap.paused {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        self.save_current_progress();
        self.capture_window_state();
        if let Some(mpv) = self.mpv.as_ref() {
            if let Ok(mut guard) = mpv.lock() {
                guard.wait_for_screenshots(Duration::from_secs(3));
                guard.shutdown_gl();
            }
        }
        if let (Some(gl), Some(pres)) = (gl, self.presenter.as_ref()) {
            if let Ok(mut guard) = pres.lock() {
                guard.destroy(gl);
            }
        }
        if self.workspace_dirty {
            self.workspace.save_sync();
        }
    }
}

/// Atomically claim `<base>.png`, `<base> (2).png`, … so nothing existing is ever overwritten
/// and an unwritable folder is noticed right away.
fn reserve_new_file(dir: &std::path::Path, base: &str, ext: &str) -> std::io::Result<PathBuf> {
    for n in 1..1000 {
        let name = if n == 1 {
            format!("{base}.{ext}")
        } else {
            format!("{base} ({n}).{ext}")
        };
        let path = dir.join(name);
        match std::fs::File::create_new(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

#[cfg(target_os = "windows")]
fn copy_bgr0_frame_to_clipboard(
    frame: &crate::mpv_engine::RawFrame,
) -> Result<(u32, u32), String> {
    use std::ffi::c_void;

    const GMEM_MOVEABLE: u32 = 0x0002;
    const CF_DIB: u32 = 8;

    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
        fn GlobalLock(hmem: *mut c_void) -> *mut u8;
        fn GlobalUnlock(hmem: *mut c_void) -> i32;
        fn GlobalFree(hmem: *mut c_void) -> *mut c_void;
    }

    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(hwnd: isize) -> i32;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(format: u32, hmem: *mut c_void) -> *mut c_void;
        fn CloseClipboard() -> i32;
    }

    let w = frame.width as usize;
    let h = frame.height as usize;
    let row_bytes = w.checked_mul(4).ok_or("overflow")?;
    let pixel_bytes = row_bytes.checked_mul(h).ok_or("overflow")?;
    let total_bytes = 40usize.checked_add(pixel_bytes).ok_or("overflow")?;

    // Build standard 40-byte BITMAPINFOHEADER (bottom-up 32bpp BI_RGB)
    let mut header = [0u8; 40];
    header[0..4].copy_from_slice(&40u32.to_le_bytes()); // biSize
    header[4..8].copy_from_slice(&(frame.width as i32).to_le_bytes()); // biWidth
    header[8..12].copy_from_slice(&(frame.height as i32).to_le_bytes()); // biHeight (bottom-up)
    header[12..14].copy_from_slice(&1u16.to_le_bytes()); // biPlanes
    header[14..16].copy_from_slice(&32u16.to_le_bytes()); // biBitCount
    header[16..20].copy_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    header[20..24].copy_from_slice(&(pixel_bytes as u32).to_le_bytes()); // biSizeImage

    unsafe {
        let hmem = GlobalAlloc(GMEM_MOVEABLE, total_bytes);
        if hmem.is_null() {
            return Err("GlobalAlloc failed".to_string());
        }
        let ptr = GlobalLock(hmem);
        if ptr.is_null() {
            GlobalFree(hmem);
            return Err("GlobalLock failed".to_string());
        }

        std::ptr::copy_nonoverlapping(header.as_ptr(), ptr, 40);
        let dst_pixels = std::slice::from_raw_parts_mut(ptr.add(40), pixel_bytes);
        for y in 0..h {
            let src_y = h - 1 - y; // Flip to standard bottom-up DIB
            let src_row = &frame.bgr0[src_y * frame.stride..src_y * frame.stride + row_bytes];
            let dst_row = &mut dst_pixels[y * row_bytes..(y + 1) * row_bytes];
            dst_row.copy_from_slice(src_row);
            // Set alpha byte to 0xFF so all paste targets render opaque pixels
            for px in dst_row.chunks_exact_mut(4) {
                px[3] = 0xFF;
            }
        }
        GlobalUnlock(hmem);

        // Clipboard history and remote-desktop tools hold the clipboard for a few milliseconds
        // after every change, so one failed attempt means nothing.
        let mut opened = false;
        for _ in 0..10 {
            if OpenClipboard(win_window::main_hwnd()) != 0 {
                opened = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        if !opened {
            GlobalFree(hmem);
            return Err("clipboard busy".to_string());
        }
        EmptyClipboard();
        let placed = SetClipboardData(CF_DIB, hmem);
        CloseClipboard();
        if placed.is_null() {
            GlobalFree(hmem);
            return Err("SetClipboardData failed".to_string());
        }
    }

    Ok((frame.width, frame.height))
}

#[cfg(not(target_os = "windows"))]
fn copy_bgr0_frame_to_clipboard(
    _frame: &crate::mpv_engine::RawFrame,
) -> Result<(u32, u32), String> {
    Err("Image clipboard copy is only supported on Windows".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshots_never_overwrite_and_unwritable_folders_fail_fast() {
        let dir = std::env::temp_dir().join(format!("rustplayer_shot_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = reserve_new_file(&dir, "clip_00-00-01-00", "png").unwrap();
        let b = reserve_new_file(&dir, "clip_00-00-01-00", "png").unwrap();
        assert_eq!(a.file_name().unwrap(), "clip_00-00-01-00.png");
        assert_eq!(b.file_name().unwrap(), "clip_00-00-01-00 (2).png");
        assert!(reserve_new_file(&dir.join("missing"), "x", "png").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
