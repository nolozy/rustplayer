use std::path::{Path, PathBuf};

/// Formats we register for, scan in folders, and list first in the file dialog.
pub const VIDEO_EXTS: &[&str] = &[
    "mp4", "mov", "mkv", "webm", "avi", "m4v", "gif", "ts", "flv", "mxf", "m2ts", "mts",
];

/// Older video and audio-only formats that libmpv plays fine when opened explicitly.
const EXTRA_EXTS: &[&str] = &[
    "wmv", "asf", "mpg", "mpeg", "m2v", "vob", "3gp", "3g2", "ogv", "f4v", "divx", "mka", "mp3",
    "m4a", "aac", "wav", "flac", "ogg", "opus",
];

const SUBTITLE_EXTS: &[&str] = &["srt", "ass", "ssa", "vtt", "sub"];

fn has_ext(path: &Path, list: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| list.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

pub fn is_supported_video_ext(path: &Path) -> bool {
    has_ext(path, VIDEO_EXTS)
}

pub fn is_openable_media(path: &Path) -> bool {
    has_ext(path, VIDEO_EXTS) || has_ext(path, EXTRA_EXTS)
}

pub fn is_subtitle_file(path: &Path) -> bool {
    has_ext(path, SUBTITLE_EXTS)
}

/// Same order as Explorer: `clip2` comes before `clip10`.
#[cfg(target_os = "windows")]
fn natural_cmp(a: &Path, b: &Path) -> std::cmp::Ordering {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "shlwapi")]
    extern "system" {
        fn StrCmpLogicalW(a: *const u16, b: *const u16) -> i32;
    }
    let wide = |p: &Path| -> Vec<u16> {
        p.file_name()
            .unwrap_or_default()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    };
    let (wa, wb) = (wide(a), wide(b));
    unsafe { StrCmpLogicalW(wa.as_ptr(), wb.as_ptr()) }.cmp(&0)
}

#[cfg(not(target_os = "windows"))]
fn natural_cmp(a: &Path, b: &Path) -> std::cmp::Ordering {
    let key = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    key(a).cmp(&key(b))
}

/// Every supported video directly inside `dir`, in Explorer order.
pub fn videos_in_dir(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| is_supported_video_ext(p) && p.is_file())
        .collect();
    files.sort_by(|a, b| natural_cmp(a, b));
    files
}

/// Scan sibling video files in the same directory for instant prev/next navigation.
pub fn scan_sibling_videos(path: &Path) -> Vec<PathBuf> {
    let mut files = path.parent().map(videos_in_dir).unwrap_or_default();
    if files.is_empty() {
        files.push(path.to_path_buf());
    }
    files
}

/// What a drag & drop (one or many files / folders) should do.
#[derive(Debug, Default, PartialEq)]
pub struct DropPlan {
    pub videos: Vec<PathBuf>,
    pub subtitles: Vec<PathBuf>,
    pub rejected: Vec<PathBuf>,
}

pub fn plan_drop(paths: Vec<PathBuf>) -> DropPlan {
    let mut plan = DropPlan::default();
    for p in paths {
        if p.is_dir() {
            let inside = videos_in_dir(&p);
            if inside.is_empty() {
                plan.rejected.push(p);
            } else {
                plan.videos.extend(inside);
            }
        } else if is_subtitle_file(&p) {
            plan.subtitles.push(p);
        } else if is_openable_media(&p) {
            plan.videos.push(p);
        } else {
            plan.rejected.push(p);
        }
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supports_pro_editor_and_camera_extensions() {
        for ext in ["mp4", "mov", "mkv", "webm", "avi", "mxf", "m2ts", "mts", "MXF", "M2TS"] {
            let p = PathBuf::from(format!("clip.{ext}"));
            assert!(is_supported_video_ext(&p), "expected {ext} to be supported");
        }
        assert!(!is_supported_video_ext(Path::new("project.aup")));
        assert!(!is_supported_video_ext(Path::new("notes.txt")));
    }

    #[test]
    fn drop_plan_sorts_files_folders_subtitles_and_unsupported() {
        let dir = std::env::temp_dir().join(format!("rustplayer_drop_{}", std::process::id()));
        let sub = dir.join("folder");
        std::fs::create_dir_all(&sub).unwrap();
        for f in ["clip10.mp4", "clip2.mp4", "memo.txt"] {
            std::fs::write(sub.join(f), b"x").unwrap();
        }
        let plan = plan_drop(vec![
            PathBuf::from("a.srt"),
            sub.clone(),
            PathBuf::from("old.WMV"),
            PathBuf::from("doc.pdf"),
        ]);
        assert_eq!(
            plan.videos,
            vec![sub.join("clip2.mp4"), sub.join("clip10.mp4"), PathBuf::from("old.WMV")]
        );
        assert_eq!(plan.subtitles, vec![PathBuf::from("a.srt")]);
        assert_eq!(plan.rejected, vec![PathBuf::from("doc.pdf")]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
