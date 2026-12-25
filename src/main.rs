#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod fonts;
mod lazy_mp4;
mod media;
mod mpv_engine;
mod mpv_gl;
mod single_instance;
mod storage;
mod timefmt;
mod ui;
#[cfg(feature = "uitest")]
mod uitest;
mod updater;
mod win_assoc;
mod win_window;

use std::path::PathBuf;
use std::sync::Arc;

use app::{LaunchOptions, RustPlayerApp, StartupPreload};

const APP_ICON_RGBA: &[u8] = include_bytes!("../assets/icon_64.rgba");

fn main() -> eframe::Result<()> {
    let mut new_window = false;
    // Set when the updater restarts us: continue at the saved position even if the
    // "resume" preference is off.
    let mut resume = false;
    let mut initial_file: Option<PathBuf> = None;

    for arg in std::env::args_os().skip(1) {
        let s = arg.to_string_lossy();
        if s == "--register" {
            let _ = win_assoc::register_current_exe();
            return Ok(());
        } else if s == "--unregister" {
            win_assoc::unregister();
            return Ok(());
        } else if s == "--new-window" {
            new_window = true;
        } else if s == "--resume" {
            resume = true;
        } else if initial_file.is_none() && !s.is_empty() {
            // Relative paths would break prompts, sibling lookup and hand-off to another window.
            let path = PathBuf::from(&arg);
            initial_file = Some(std::path::absolute(&path).unwrap_or(path));
        }
    }

    // Clean up any leftover .old / .new files from a previous self-update (zero cost if absent).
    updater::cleanup_old_update_files();

    // If an existing RustPlayer instance is running with single-instance enabled,
    // hand off the file path / focus request over our Named Pipe in ~1-3ms and exit immediately!
    if !new_window && single_instance::try_forward_to_existing(initial_file.as_deref()) {
        return Ok(());
    }

    // Start loading libmpv, fonts, workspace.json, and (if large MP4) lazy index immediately
    // on a background thread while eframe creates the Win32 window and OpenGL context.
    let preload_handle = StartupPreload::spawn(initial_file.clone());

    let icon = Arc::new(egui::IconData {
        rgba: APP_ICON_RGBA.to_vec(),
        width: 64,
        height: 64,
    });

    let viewport = egui::ViewportBuilder::default();
    // Scripted test windows stay off-screen and never take the keyboard focus.
    #[cfg(feature = "uitest")]
    let viewport = viewport.with_active(false).with_position([6000.0, 100.0]);

    let options = eframe::NativeOptions {
        viewport: viewport
            .with_title("RustPlayer")
            .with_icon(icon)
            .with_inner_size([1280.0, 760.0])
            .with_min_inner_size([720.0, 460.0])
            .with_drag_and_drop(true),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    let result = eframe::run_native(
        "RustPlayer",
        options,
        Box::new(move |cc| {
            #[cfg(feature = "uitest")]
            if std::env::var_os("RUSTPLAYER_UITEST_FAIL_START").is_some() {
                return Err("simulated start failure".into());
            }
            Ok(Box::new(RustPlayerApp::new(
                cc,
                initial_file,
                preload_handle,
                LaunchOptions { new_window, resume },
            )))
        }),
    );
    // There is no console and no window to show this in, so without a message box
    // double-clicking the exe would simply do nothing.
    if let Err(err) = &result {
        let en = storage::WorkspaceData::load().language == storage::AppLanguage::En;
        win_window::show_start_error(&if en {
            format!("RustPlayer couldn't open its window.\nUpdate your graphics driver, then try again.\n\n{err}")
        } else {
            format!("RustPlayer のウィンドウを開けませんでした。\nグラフィックドライバーを最新にして、もう一度開いてください。\n\n{err}")
        });
    }
    result
}
