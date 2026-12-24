use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::timefmt::TimestampFormat;

const CURRENT_CONFIG_VERSION: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppLanguage {
    Ja,
    En,
}

fn default_language() -> AppLanguage {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetUserDefaultUILanguage() -> u16;
        }
        let lang_id = unsafe { GetUserDefaultUILanguage() };
        // Primary language ID 0x11 = LANG_JAPANESE
        if (lang_id & 0x03FF) == 0x11 {
            return AppLanguage::Ja;
        }
    }
    AppLanguage::En
}

/// Restored (non-maximized) window rectangle exactly as reported by `GetWindowPlacement`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowState {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    #[serde(default)]
    pub maximized: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VideoNotes {
    #[serde(default)]
    pub prompt_text: String,
    #[serde(default)]
    pub last_position_sec: f64,
    #[serde(default)]
    pub duration_sec: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceData {
    #[serde(default)]
    pub config_version: u32,
    #[serde(default)]
    pub auto_copy_on_pause: bool,
    #[serde(default)]
    pub auto_resume: bool,
    #[serde(default = "default_single_instance")]
    pub single_instance: bool,
    #[serde(default = "default_auto_check_updates")]
    pub auto_check_updates: bool,
    #[serde(default = "default_language")]
    pub language: AppLanguage,
    #[serde(default)]
    pub timestamp_format: TimestampFormat,
    #[serde(default = "default_skip_seconds")]
    pub skip_seconds: f64,
    #[serde(default = "default_sidebar_width")]
    pub sidebar_width: f32,
    #[serde(default = "default_volume")]
    pub volume: f32,
    #[serde(default)]
    pub window: Option<WindowState>,
    #[serde(default)]
    pub recent_files: Vec<String>,
    #[serde(default)]
    pub notes_by_path: HashMap<String, VideoNotes>,
}

fn default_single_instance() -> bool {
    true
}

fn default_auto_check_updates() -> bool {
    true
}

fn default_skip_seconds() -> f64 {
    5.0
}

fn default_sidebar_width() -> f32 {
    340.0
}

fn default_volume() -> f32 {
    0.85
}

impl Default for WorkspaceData {
    fn default() -> Self {
        Self {
            config_version: CURRENT_CONFIG_VERSION,
            auto_copy_on_pause: false,
            auto_resume: false,
            single_instance: true,
            auto_check_updates: true,
            language: default_language(),
            timestamp_format: TimestampFormat::MmSsCentis,
            skip_seconds: 5.0,
            sidebar_width: 340.0,
            volume: 0.85,
            window: None,
            recent_files: Vec::new(),
            notes_by_path: HashMap::new(),
        }
    }
}

fn same_key(a: &str, b: &str) -> bool {
    if cfg!(target_os = "windows") {
        a.len() == b.len() && a.to_lowercase() == b.to_lowercase()
    } else {
        a == b
    }
}

/// What this process last read from / wrote to `workspace.json`. Saves are three-way merged
/// against it, so several RustPlayer windows never wipe out each other's prompts.
struct SyncState {
    base: Option<Value>,
    disk_mtime: Option<SystemTime>,
    last_written_seq: u64,
}

static SYNC: Mutex<SyncState> = Mutex::new(SyncState {
    base: None,
    disk_mtime: None,
    last_written_seq: 0,
});
static SAVE_SEQ: AtomicU64 = AtomicU64::new(0);

/// Three-way merge of JSON objects, key by key and recursively: whatever we changed since
/// `base` wins; everything else keeps the value another window may have written to disk.
fn merge3(base: Option<&Value>, ours: &Value, disk: Option<&Value>) -> Value {
    let Some(disk) = disk else {
        return ours.clone();
    };
    if let (Value::Object(o), Value::Object(d)) = (ours, disk) {
        let b = base.and_then(Value::as_object);
        let mut out = serde_json::Map::new();
        for (k, ov) in o {
            out.insert(k.clone(), merge3(b.and_then(|m| m.get(k)), ov, d.get(k)));
        }
        for (k, dv) in d {
            // Present in base but gone from ours = we removed it on purpose.
            if !o.contains_key(k) && !b.is_some_and(|m| m.contains_key(k)) {
                out.insert(k.clone(), dv.clone());
            }
        }
        return Value::Object(out);
    }
    if base == Some(ours) {
        disk.clone()
    } else if let (Value::Array(o), Value::Array(d)) = (ours, disk) {
        // Recent videos: ours first, then what other windows added; removals on either side stick.
        let known = |v: &Value| base.and_then(Value::as_array).is_some_and(|b| b.contains(v));
        let mut out: Vec<Value> = o
            .iter()
            .filter(|v| d.contains(v) || !known(v))
            .cloned()
            .collect();
        out.extend(d.iter().filter(|v| !o.contains(v) && !known(v)).cloned());
        Value::Array(out)
    } else {
        ours.clone()
    }
}

/// Deserialize as much as possible: one unreadable setting must never discard every saved prompt.
fn parse_lenient(value: &Value) -> WorkspaceData {
    if let Ok(data) = serde_json::from_value::<WorkspaceData>(value.clone()) {
        return data;
    }
    let mut kept = serde_json::Map::new();
    if let Some(obj) = value.as_object() {
        for (k, v) in obj {
            let mut v = v.clone();
            if k == "notes_by_path" {
                if let Some(notes) = v.as_object_mut() {
                    notes.retain(|_, n| serde_json::from_value::<VideoNotes>(n.clone()).is_ok());
                }
            }
            let mut single = serde_json::Map::new();
            single.insert(k.clone(), v.clone());
            if serde_json::from_value::<WorkspaceData>(Value::Object(single)).is_ok() {
                kept.insert(k.clone(), v);
            }
        }
    }
    serde_json::from_value(Value::Object(kept)).unwrap_or_default()
}

fn file_mtime(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Read `path`, riding out short sharing violations. `Err` = exists but cannot be read.
fn read_with_retry(path: &Path) -> std::io::Result<Option<String>> {
    let mut attempt = 0;
    loop {
        match fs::read(path) {
            Ok(bytes) => return Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) if attempt >= 5 => return Err(e),
            Err(_) => {
                attempt += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
}

/// Parse the JSON; if it is damaged, park a copy next to it first so nothing is ever lost.
fn parse_or_quarantine(path: &Path, content: &str) -> Option<Value> {
    match serde_json::from_str::<Value>(content) {
        Ok(v) if v.is_object() => Some(v),
        _ => {
            if !content.trim_matches(['\0', ' ', '\r', '\n']).is_empty() {
                let stamp = SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let _ = fs::copy(path, path.with_extension(format!("corrupt-{stamp}.json")));
            }
            None
        }
    }
}

impl WorkspaceData {
    /// Per-user data folder. `RUSTPLAYER_DATA_DIR` overrides it for tests and portable setups.
    pub fn data_dir() -> Option<PathBuf> {
        if let Some(dir) = std::env::var_os("RUSTPLAYER_DATA_DIR").filter(|d| !d.is_empty()) {
            return Some(PathBuf::from(dir));
        }
        let proj = directories::ProjectDirs::from("dev", "rustplayer", "RustPlayer")?;
        Some(proj.data_local_dir().to_path_buf())
    }

    pub fn storage_path() -> Option<PathBuf> {
        Some(Self::data_dir()?.join("workspace.json"))
    }

    pub fn load() -> Self {
        match Self::storage_path() {
            Some(path) => Self::load_from(&path, &SYNC),
            None => Self::default(),
        }
    }

    fn load_from(path: &Path, sync: &Mutex<SyncState>) -> Self {
        let mtime = file_mtime(path);
        let parsed = read_with_retry(path)
            .ok()
            .flatten()
            .and_then(|c| parse_or_quarantine(path, &c));
        let mut data = parsed.as_ref().map(parse_lenient).unwrap_or_default();
        if let Ok(mut st) = sync.lock() {
            st.base = parsed.is_some().then(|| data.to_json());
            st.disk_mtime = mtime;
        }
        // Migrate old v1 defaults where auto_copy_on_pause was ON by default
        if data.config_version < CURRENT_CONFIG_VERSION {
            data.auto_copy_on_pause = false;
            data.config_version = CURRENT_CONFIG_VERSION;
        }
        data.volume = if data.volume.is_finite() {
            data.volume.clamp(0.0, 1.0)
        } else {
            default_volume()
        };
        if !(0.1..=600.0).contains(&data.skip_seconds) {
            data.skip_seconds = default_skip_seconds();
        }
        data
    }

    /// JSON form written to disk; videos without any prompt or position are left out.
    fn to_json(&self) -> Value {
        let mut v = serde_json::to_value(self).unwrap_or(Value::Null);
        if let Some(notes) = v.get_mut("notes_by_path").and_then(Value::as_object_mut) {
            notes.retain(|_, n| {
                n["prompt_text"].as_str().is_some_and(|t| !t.is_empty())
                    || n["last_position_sec"].as_f64().unwrap_or(0.0) > 0.0
            });
        }
        v
    }

    pub fn save_async(&self) {
        let Some(path) = Self::storage_path() else {
            return;
        };
        let ours = self.to_json();
        let seq = SAVE_SEQ.fetch_add(1, Ordering::Relaxed) + 1;
        std::thread::spawn(move || Self::write_merged(&path, ours, seq, &SYNC));
    }

    pub fn save_sync(&self) {
        let Some(path) = Self::storage_path() else {
            return;
        };
        let seq = SAVE_SEQ.fetch_add(1, Ordering::Relaxed) + 1;
        Self::write_merged(&path, self.to_json(), seq, &SYNC);
    }

    fn write_merged(path: &Path, ours: Value, seq: u64, sync: &Mutex<SyncState>) {
        let Ok(mut st) = sync.lock() else {
            return;
        };
        if seq <= st.last_written_seq {
            return; // A newer snapshot already reached the disk.
        }
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }

        // Serialize read-merge-write across processes (released when the handle drops).
        let lock_file = fs::File::create(path.with_extension("lock")).ok();
        if let Some(f) = lock_file.as_ref() {
            for _ in 0..50 {
                if f.try_lock().is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        // Unreadable right now: keep the file as it is, the next save retries.
        let Ok(content) = read_with_retry(path) else {
            return;
        };
        let disk = content.and_then(|c| parse_or_quarantine(path, &c));
        let merged = merge3(st.base.as_ref(), &ours, disk.as_ref());
        let Ok(serialized) = serde_json::to_string_pretty(&merged) else {
            return;
        };
        let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
        let written = fs::File::create(&tmp).and_then(|mut f| {
            use std::io::Write;
            f.write_all(serialized.as_bytes())?;
            f.sync_all()
        });
        if written.is_ok() && fs::rename(&tmp, path).is_ok() {
            st.base = Some(ours);
            st.last_written_seq = seq;
            st.disk_mtime = file_mtime(path);
        } else {
            let _ = fs::remove_file(&tmp);
        }
    }

    /// Pick up prompts and recent videos saved by another RustPlayer window since our last sync.
    pub fn refresh_shared_notes(&mut self) {
        if let Some(path) = Self::storage_path() {
            self.refresh_from(&path, &SYNC);
        }
    }

    fn refresh_from(&mut self, path: &Path, sync: &Mutex<SyncState>) {
        let Ok(mut st) = sync.lock() else {
            return;
        };
        let mtime = file_mtime(path);
        if mtime.is_none() || mtime == st.disk_mtime {
            return;
        }
        let Some(disk) = read_with_retry(path)
            .ok()
            .flatten()
            .and_then(|c| serde_json::from_str::<Value>(&c).ok())
        else {
            return;
        };
        let merged = parse_lenient(&merge3(st.base.as_ref(), &self.to_json(), Some(&disk)));
        self.notes_by_path = merged.notes_by_path;
        self.recent_files = merged.recent_files;
        let disk_norm = parse_lenient(&disk).to_json();
        if let Some(base) = st.base.as_mut().and_then(Value::as_object_mut) {
            for key in ["notes_by_path", "recent_files"] {
                base.insert(key.to_string(), disk_norm[key].clone());
            }
        }
        st.disk_mtime = mtime;
    }

    pub fn record_recent(&mut self, video_path: &Path) {
        let key = video_path.to_string_lossy().to_string();
        self.recent_files.retain(|p| !same_key(p, &key));
        self.recent_files.insert(0, key);
        self.recent_files.truncate(15);
    }

    pub fn forget_recent(&mut self, video_path: &Path) {
        let key = video_path.to_string_lossy();
        self.recent_files.retain(|p| !same_key(p, &key));
    }

    /// Existing key for this path, matching case-insensitively on Windows, so opening
    /// `d:\\clip.mp4` finds the prompt written for `D:\\Clip.mp4` (reading AND editing).
    fn existing_key(&self, key: &str) -> Option<String> {
        if self.notes_by_path.contains_key(key) {
            return Some(key.to_owned());
        }
        self.notes_by_path.keys().find(|k| same_key(k, key)).cloned()
    }

    fn key_for(video_path: Option<&Path>) -> String {
        video_path
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "__scratchpad__".to_string())
    }

    pub fn notes_for_mut(&mut self, video_path: Option<&Path>) -> &mut VideoNotes {
        let key = Self::key_for(video_path);
        let key = self.existing_key(&key).unwrap_or(key);
        self.notes_by_path.entry(key).or_default()
    }

    pub fn notes_for(&self, video_path: Option<&Path>) -> Option<&VideoNotes> {
        let key = self.existing_key(&Self::key_for(video_path))?;
        self.notes_by_path.get(&key)
    }

    /// Return non-empty prompt text saved for a specific video path (case-insensitive on Windows).
    pub fn non_empty_prompt_for(&self, video_path: &Path) -> Option<&str> {
        let notes = self.notes_for(Some(video_path))?;
        if notes.prompt_text.trim().is_empty() {
            None
        } else {
            Some(notes.prompt_text.as_str())
        }
    }

    pub fn update_progress(&mut self, video_path: &Path, pos_sec: f64, duration_sec: f64) {
        let notes = self.notes_for_mut(Some(video_path));
        notes.last_position_sec = pos_sec.max(0.0);
        if duration_sec > 0.0 {
            notes.duration_sec = duration_sec;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_videos_of_every_window_survive() {
        let (base, ours, disk) = (json(r#"["a","b"]"#), json(r#"["c","b"]"#), json(r#"["d","a","b"]"#));
        // We opened c and removed a, another window opened d.
        assert_eq!(merge3(Some(&base), &ours, Some(&disk)), json(r#"["c","b","d"]"#));
        // Another window removed b meanwhile.
        assert_eq!(merge3(Some(&base), &json(r#"["c","a","b"]"#), Some(&json(r#"["a"]"#))), json(r#"["c","a"]"#));
    }

    fn json(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn sibling_prompt_lookup_finds_non_empty_notes() {
        let mut ws = WorkspaceData::default();
        let a = PathBuf::from(r"D:\Videos\clip_a.mp4");
        let b = PathBuf::from(r"D:\Videos\clip_b.mp4");
        ws.notes_for_mut(Some(&a)).prompt_text = "[00:10.00] テストメモ".to_string();
        ws.notes_for_mut(Some(&b)).prompt_text = "   \n ".to_string();

        assert_eq!(ws.non_empty_prompt_for(&a), Some("[00:10.00] テストメモ"));
        assert_eq!(ws.non_empty_prompt_for(&b), None);

        #[cfg(target_os = "windows")]
        {
            let a_lower = PathBuf::from(r"d:\videos\clip_a.mp4");
            assert_eq!(
                ws.non_empty_prompt_for(&a_lower),
                Some("[00:10.00] テストメモ")
            );
        }
    }

    #[test]
    fn auto_check_updates_defaults_true_for_legacy_json() {
        let legacy_json = r#"{"config_version":2,"single_instance":false}"#;
        let ws: WorkspaceData = serde_json::from_str(legacy_json).unwrap();
        assert!(!ws.single_instance);
        assert!(ws.auto_check_updates);

        let disabled_json = r#"{"config_version":2,"auto_check_updates":false,"language":"en"}"#;
        let ws2: WorkspaceData = serde_json::from_str(disabled_json).unwrap();
        assert!(!ws2.auto_check_updates);
        assert_eq!(ws2.language, AppLanguage::En);

        let ja_json = r#"{"config_version":2,"language":"ja"}"#;
        let ws3: WorkspaceData = serde_json::from_str(ja_json).unwrap();
        assert_eq!(ws3.language, AppLanguage::Ja);
    }

    fn temp_store(name: &str) -> (PathBuf, Mutex<SyncState>) {
        let dir = std::env::temp_dir().join(format!("rustplayer_ws_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        (dir.join("workspace.json"), new_sync())
    }

    fn new_sync() -> Mutex<SyncState> {
        Mutex::new(SyncState {
            base: None,
            disk_mtime: None,
            last_written_seq: 0,
        })
    }

    #[test]
    fn two_windows_never_overwrite_each_others_prompts() {
        let (path, sync_a) = temp_store("merge");
        let sync_b = new_sync();
        let (va, vb) = (Path::new(r"D:\v\a.mp4"), Path::new(r"D:\v\b.mp4"));

        let mut seed = WorkspaceData::default();
        seed.notes_for_mut(Some(va)).prompt_text = "old".into();
        WorkspaceData::write_merged(&path, seed.to_json(), 1, &new_sync());

        let mut a = WorkspaceData::load_from(&path, &sync_a);
        let mut b = WorkspaceData::load_from(&path, &sync_b);
        a.notes_for_mut(Some(va)).prompt_text = "A の新しいメモ".into();
        WorkspaceData::write_merged(&path, a.to_json(), 1, &sync_a);
        b.notes_for_mut(Some(vb)).prompt_text = "B memo".into();
        b.update_progress(va, 12.0, 60.0);
        b.volume = 0.25;
        WorkspaceData::write_merged(&path, b.to_json(), 1, &sync_b);

        let merged = WorkspaceData::load_from(&path, &new_sync());
        assert_eq!(merged.non_empty_prompt_for(va), Some("A の新しいメモ"));
        assert_eq!(merged.non_empty_prompt_for(vb), Some("B memo"));
        assert_eq!(merged.notes_for(Some(va)).unwrap().last_position_sec, 12.0);
        assert_eq!(merged.volume, 0.25);

        // Window A sees B's memo after a refresh, and its next save keeps everything.
        a.notes_for_mut(None).prompt_text = "unsaved".into();
        a.refresh_from(&path, &sync_a);
        assert_eq!(a.non_empty_prompt_for(vb), Some("B memo"));
        WorkspaceData::write_merged(&path, a.to_json(), 2, &sync_a);
        let last = WorkspaceData::load_from(&path, &new_sync());
        assert_eq!(last.notes_for(None).unwrap().prompt_text, "unsaved");
        assert_eq!(last.non_empty_prompt_for(vb), Some("B memo"));
        assert_eq!(last.volume, 0.25);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn stale_snapshot_never_overwrites_a_newer_save() {
        let (path, sync) = temp_store("seq");
        let mut ws = WorkspaceData::default();
        ws.skip_seconds = 10.0;
        let old = ws.to_json();
        ws.skip_seconds = 3.0;
        WorkspaceData::write_merged(&path, ws.to_json(), 2, &sync);
        WorkspaceData::write_merged(&path, old, 1, &sync);
        assert_eq!(WorkspaceData::load_from(&path, &new_sync()).skip_seconds, 3.0);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn damaged_file_is_kept_and_bad_fields_do_not_drop_prompts() {
        let (path, sync) = temp_store("corrupt");
        // Unknown enum value + broken note: every other prompt survives.
        fs::write(
            &path,
            r#"{"config_version":2,"language":"fr","volume":0.4,"notes_by_path":{"D:\\a.mp4":{"prompt_text":"keep"},"D:\\b.mp4":7}}"#,
        )
        .unwrap();
        let ws = WorkspaceData::load_from(&path, &sync);
        assert_eq!(ws.non_empty_prompt_for(Path::new(r"D:\a.mp4")), Some("keep"));
        assert_eq!(ws.volume, 0.4);

        // Truncated JSON: a copy is parked before anything is written over it.
        fs::write(&path, r#"{"notes_by_path":{"D:\\a.mp4":{"prompt_te"#).unwrap();
        let ws = WorkspaceData::load_from(&path, &new_sync());
        WorkspaceData::write_merged(&path, ws.to_json(), 1, &new_sync());
        let parked = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().contains("corrupt-"));
        assert!(parked);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn differently_cased_path_edits_the_same_prompt() {
        let mut ws = WorkspaceData::default();
        ws.notes_for_mut(Some(Path::new(r"D:\V\Clip.mp4"))).prompt_text = "memo".into();
        ws.notes_for_mut(Some(Path::new(r"d:\v\clip.MP4"))).prompt_text.push_str("+");
        assert_eq!(ws.notes_by_path.len(), 1);
        assert_eq!(ws.non_empty_prompt_for(Path::new(r"D:\v\CLIP.mp4")), Some("memo+"));
        ws.record_recent(Path::new(r"D:\V\Clip.mp4"));
        ws.record_recent(Path::new(r"d:\v\clip.mp4"));
        assert_eq!(ws.recent_files.len(), 1);
    }
}
