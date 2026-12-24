use std::fs;
use std::path::Path;

use egui::{Context, FontData, FontDefinitions, FontFamily};

/// Pre-read font bytes so disk I/O happens in parallel with Win32/OpenGL window startup.
pub struct PreloadedFonts {
    win_ui: Option<Vec<u8>>,
    jp_sans: Option<Vec<u8>>,
    sys_mono: Option<Vec<u8>>,
}

impl PreloadedFonts {
    pub fn load() -> Self {
        #[cfg(target_os = "windows")]
        let win_ui = fs::read(Path::new(r"C:\Windows\Fonts\segoeui.ttf")).ok();
        #[cfg(not(target_os = "windows"))]
        let win_ui = None;

        #[cfg(target_os = "windows")]
        let jp_candidates: &[&str] = &[
            r"C:\Windows\Fonts\BIZ-UDGothicR.ttc",
            r"C:\Windows\Fonts\meiryo.ttc",
            r"C:\Windows\Fonts\msgothic.ttc",
            r"C:\Windows\Fonts\YuGothM.ttc",
        ];
        #[cfg(target_os = "macos")]
        let jp_candidates: &[&str] = &[
            "/System/Library/Fonts/ヒラギノ角ゴシック W4.ttc",
            "/System/Library/Fonts/Hiragino Sans GB.ttc",
            "/Library/Fonts/Arial Unicode.ttf",
        ];
        #[cfg(target_os = "linux")]
        let jp_candidates: &[&str] = &[
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/takao-gothic/TakaoPGothic.ttf",
        ];
        let jp_sans = jp_candidates.iter().find_map(|p| fs::read(Path::new(p)).ok());

        #[cfg(target_os = "windows")]
        let mono_candidates: &[&str] = &[
            r"C:\Windows\Fonts\CascadiaMono.ttf",
            r"C:\Windows\Fonts\consola.ttf",
        ];
        #[cfg(target_os = "macos")]
        let mono_candidates: &[&str] = &[
            "/System/Library/Fonts/SFNSMono.ttf",
            "/System/Library/Fonts/Menlo.ttc",
        ];
        #[cfg(target_os = "linux")]
        let mono_candidates: &[&str] = &["/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"];
        let sys_mono = mono_candidates.iter().find_map(|p| fs::read(Path::new(p)).ok());

        Self {
            win_ui,
            jp_sans,
            sys_mono,
        }
    }
}

/// Configure clean, properly centered UI & Japanese fonts from preloaded bytes.
/// On Windows, Segoe UI + BIZ UDGothic avoids YuGothic's large top-ascent offset inside buttons.
pub fn configure_japanese_fonts_from_preloaded(ctx: &Context, pre: PreloadedFonts) {
    let mut fonts = FontDefinitions::default();

    if let Some(bytes) = pre.win_ui {
        fonts
            .font_data
            .insert("win_ui".to_owned(), FontData::from_owned(bytes).into());
        if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
            family.insert(0, "win_ui".to_owned());
        }
    }

    if let Some(bytes) = pre.jp_sans {
        let font_name = "jp_sans".to_owned();
        fonts
            .font_data
            .insert(font_name.clone(), FontData::from_owned(bytes).into());
        if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
            let idx = if family.first().map(|s| s.as_str()) == Some("win_ui") {
                1
            } else {
                0
            };
            family.insert(idx, font_name.clone());
        }
        if let Some(family) = fonts.families.get_mut(&FontFamily::Monospace) {
            family.push(font_name);
        }
    }

    if let Some(bytes) = pre.sys_mono {
        let font_name = "sys_mono".to_owned();
        fonts
            .font_data
            .insert(font_name.clone(), FontData::from_owned(bytes).into());
        if let Some(family) = fonts.families.get_mut(&FontFamily::Monospace) {
            family.insert(0, font_name);
        }
    }

    ctx.set_fonts(fonts);
}
