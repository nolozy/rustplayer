use std::collections::HashMap;
use std::ffi::{c_char, c_double, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use egui::Context;
use libloading::{Library, Symbol};

use crate::lazy_mp4::{LazyMkvStream, LazyMp4Index};

// libmpv v2 C ABI constants (stable across libmpv 2.x)
const MPV_FORMAT_STRING: c_int = 1;
const MPV_FORMAT_FLAG: c_int = 3;
const MPV_FORMAT_INT64: c_int = 4;
const MPV_FORMAT_DOUBLE: c_int = 5;
const MPV_FORMAT_NODE_MAP: c_int = 8;
const MPV_FORMAT_BYTE_ARRAY: c_int = 9;

const MPV_EVENT_NONE: c_int = 0;
const MPV_EVENT_COMMAND_REPLY: c_int = 5;
const MPV_EVENT_START_FILE: c_int = 6;
const MPV_EVENT_END_FILE: c_int = 7;
const MPV_EVENT_FILE_LOADED: c_int = 8;
const MPV_EVENT_PLAYBACK_RESTART: c_int = 21;
const MPV_EVENT_PROPERTY_CHANGE: c_int = 22;

const MPV_END_FILE_REASON_ERROR: c_int = 4;
const OBSERVE_AUDIO_DEVICES: u64 = 1;
const OBSERVE_PAUSE: u64 = 2;
const OBSERVE_EOF: u64 = 3;
const OBSERVE_TIME: u64 = 4;
const OBSERVE_DURATION: u64 = 5;
const OBSERVE_CHANNELS: u64 = 6;
const OBSERVE_AO: u64 = 7;

const MPV_ERROR_UNSUPPORTED: i64 = -12;
const MPV_ERROR_LOADING_FAILED: c_int = -13;

const MPV_RENDER_PARAM_INVALID: c_int = 0;
const MPV_RENDER_PARAM_API_TYPE: c_int = 1;
const MPV_RENDER_PARAM_OPENGL_INIT_PARAMS: c_int = 2;
const MPV_RENDER_PARAM_OPENGL_FBO: c_int = 3;
const MPV_RENDER_PARAM_FLIP_Y: c_int = 4;
const MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME: c_int = 14;

const MPV_RENDER_UPDATE_FRAME: u64 = 1;

#[repr(C)]
struct MpvEvent {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

/// Leading fields of `mpv_event_end_file` (client API 2.x).
#[repr(C)]
struct MpvEventEndFile {
    reason: c_int,
    error: c_int,
    playlist_entry_id: i64,
}

#[repr(C)]
struct MpvEventProperty {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}

/// Player state as last reported by libmpv. The UI thread must not ask for it synchronously:
/// while a file opens, the mpv core waits for the UI thread to draw and the UI thread would wait
/// for the core, freezing the window for 0.2-0.6 s on every load and every long-video seek.
#[derive(Default)]
struct LiveState {
    paused: bool,
    eof: bool,
    time_pos: Option<f64>,
    duration: Option<f64>,
    channels: i64,
    ao_is_null: bool,
}

impl LiveState {
    unsafe fn apply(&mut self, id: u64, p: &MpvEventProperty) {
        let has = |format| p.format == format && !p.data.is_null();
        let double = || has(MPV_FORMAT_DOUBLE).then(|| *(p.data as *const f64));
        let flag = || has(MPV_FORMAT_FLAG) && *(p.data as *const c_int) != 0;
        match id {
            OBSERVE_PAUSE => self.paused = flag(),
            OBSERVE_EOF => self.eof = flag(),
            OBSERVE_TIME => self.time_pos = double(),
            OBSERVE_DURATION => self.duration = double(),
            OBSERVE_CHANNELS => {
                self.channels = if has(MPV_FORMAT_INT64) {
                    *(p.data as *const i64)
                } else {
                    0
                }
            }
            OBSERVE_AO => {
                self.ao_is_null = has(MPV_FORMAT_STRING) && {
                    let text = *(p.data as *const *const c_char);
                    !text.is_null() && CStr::from_ptr(text) == c"null"
                }
            }
            _ => {}
        }
    }
}

#[repr(C)]
struct MpvRenderParam {
    param_type: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct MpvOpenGLInitParams {
    get_proc_address: unsafe extern "C" fn(ctx: *mut c_void, name: *const c_char) -> *mut c_void,
    get_proc_address_ctx: *mut c_void,
}

#[repr(C)]
struct MpvOpenGLFbo {
    fbo: c_int,
    w: c_int,
    h: c_int,
    internal_format: c_int,
}

type MpvStreamCbReadFn = unsafe extern "C" fn(*mut c_void, *mut c_char, u64) -> i64;
type MpvStreamCbSeekFn = unsafe extern "C" fn(*mut c_void, i64) -> i64;
type MpvStreamCbSizeFn = unsafe extern "C" fn(*mut c_void) -> i64;
type MpvStreamCbCloseFn = unsafe extern "C" fn(*mut c_void);
type MpvStreamCbCancelFn = unsafe extern "C" fn(*mut c_void);
type MpvStreamCbOpenRoFn =
    unsafe extern "C" fn(*mut c_void, *mut c_char, *mut MpvStreamCbInfo) -> c_int;

#[repr(C)]
struct MpvStreamCbInfo {
    cookie: *mut c_void,
    read_fn: Option<MpvStreamCbReadFn>,
    seek_fn: Option<MpvStreamCbSeekFn>,
    size_fn: Option<MpvStreamCbSizeFn>,
    close_fn: Option<MpvStreamCbCloseFn>,
    cancel_fn: Option<MpvStreamCbCancelFn>,
}

#[repr(C)]
struct MpvNode {
    u: u64,
    format: c_int,
}

#[repr(C)]
struct MpvNodeList {
    num: c_int,
    values: *mut MpvNode,
    keys: *mut *mut c_char,
}

#[repr(C)]
struct MpvByteArray {
    data: *mut c_void,
    size: usize,
}

type FnMpvCreate = unsafe extern "C" fn() -> *mut c_void;
type FnMpvInitialize = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnMpvTerminateDestroy = unsafe extern "C" fn(*mut c_void);
type FnMpvSetOptionString = unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> c_int;
type FnMpvCommand = unsafe extern "C" fn(*mut c_void, *const *const c_char) -> c_int;
type FnMpvCommandRet =
    unsafe extern "C" fn(*mut c_void, *const *const c_char, *mut MpvNode) -> c_int;
type FnMpvFreeNodeContents = unsafe extern "C" fn(*mut MpvNode);
type FnMpvCommandAsync =
    unsafe extern "C" fn(*mut c_void, u64, *const *const c_char) -> c_int;
type FnMpvSetPropertyAsync =
    unsafe extern "C" fn(*mut c_void, u64, *const c_char, c_int, *mut c_void) -> c_int;
type FnMpvGetProperty =
    unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut c_void) -> c_int;
type FnMpvGetPropertyString = unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_char;
type FnMpvFree = unsafe extern "C" fn(*mut c_void);
type FnMpvWaitEvent = unsafe extern "C" fn(*mut c_void, c_double) -> *mut MpvEvent;
type FnMpvSetWakeupCallback =
    unsafe extern "C" fn(*mut c_void, unsafe extern "C" fn(*mut c_void), *mut c_void);
type FnMpvObserveProperty =
    unsafe extern "C" fn(*mut c_void, u64, *const c_char, c_int) -> c_int;
type FnMpvStreamCbAddRo =
    unsafe extern "C" fn(*mut c_void, *const c_char, *mut c_void, MpvStreamCbOpenRoFn) -> c_int;

type FnRenderContextCreate =
    unsafe extern "C" fn(*mut *mut c_void, *mut c_void, *mut MpvRenderParam) -> c_int;
type FnRenderContextSetUpdateCallback = unsafe extern "C" fn(
    *mut c_void,
    unsafe extern "C" fn(*mut c_void),
    *mut c_void,
);
type FnRenderContextUpdate = unsafe extern "C" fn(*mut c_void) -> u64;
type FnRenderContextRender = unsafe extern "C" fn(*mut c_void, *mut MpvRenderParam) -> c_int;
type FnRenderContextFree = unsafe extern "C" fn(*mut c_void);

#[cfg(windows)]
mod win_gl {
    use std::ffi::{c_char, c_void};

    #[link(name = "opengl32")]
    extern "system" {
        fn wglGetProcAddress(name: *const c_char) -> *mut c_void;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleA(module_name: *const c_char) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, proc_name: *const c_char) -> *mut c_void;
    }

    pub unsafe extern "C" fn get_proc_address(
        _ctx: *mut c_void,
        name: *const c_char,
    ) -> *mut c_void {
        let p = wglGetProcAddress(name);
        let addr = p as usize;
        if addr != 0 && addr != 1 && addr != 2 && addr != 3 && addr != usize::MAX {
            return p;
        }
        let opengl32 = GetModuleHandleA(c"opengl32.dll".as_ptr());
        if !opengl32.is_null() {
            return GetProcAddress(opengl32, name);
        }
        std::ptr::null_mut()
    }
}

struct UpdateCallbackState {
    needs_render: Arc<AtomicBool>,
    egui_ctx: Context,
}

unsafe extern "C" fn mpv_update_callback(cb_ctx: *mut c_void) {
    if cb_ctx.is_null() {
        return;
    }
    let state = &*(cb_ctx as *const UpdateCallbackState);
    state.needs_render.store(true, Ordering::Release);
    state.egui_ctx.request_repaint();
}

/// Wakes the UI for events that do not come with a new video frame (load errors, end of file,
/// seeks while paused, audio device changes) so nothing has to poll while idle.
unsafe extern "C" fn mpv_wakeup_callback(cb_ctx: *mut c_void) {
    if !cb_ctx.is_null() {
        (*(cb_ctx as *const UpdateCallbackState)).egui_ctx.request_repaint();
    }
}

// ---------------------------------------------------------------------------
// Zero-bloat `rustmp4://` stream callback bridge for giant MP4 files
// ---------------------------------------------------------------------------

struct StreamOpenReq {
    index: Arc<LazyMp4Index>,
    target_sec: f64,
}

struct StreamRegistry {
    pending: Mutex<HashMap<u64, StreamOpenReq>>,
    next_id: AtomicU64,
}

impl StreamRegistry {
    fn new() -> Self {
        Self {
            pending: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(1),
        }
    }

    fn register(&self, index: Arc<LazyMp4Index>, target_sec: f64) -> (u64, String) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut map) = self.pending.lock() {
            // Keep registry bounded if rapid scrubs cancel old streams before open
            if map.len() > 8 {
                let cutoff = id.saturating_sub(4);
                map.retain(|&k, _| k >= cutoff);
            }
            map.insert(id, StreamOpenReq { index, target_sec });
        }
        (id, format!("rustmp4://{id}"))
    }

    fn take(&self, id: u64) -> Option<StreamOpenReq> {
        self.pending.lock().ok().and_then(|mut m| m.remove(&id))
    }
}

struct StreamCookie {
    stream: LazyMkvStream,
    cancelled: Arc<AtomicBool>,
}

unsafe extern "C" fn rustmp4_open_ro(
    user_data: *mut c_void,
    uri: *mut c_char,
    info: *mut MpvStreamCbInfo,
) -> c_int {
    if user_data.is_null() || uri.is_null() || info.is_null() {
        return MPV_ERROR_LOADING_FAILED;
    }
    let reg = &*(user_data as *const StreamRegistry);
    let uri_str = CStr::from_ptr(uri).to_string_lossy();
    let Some(id_str) = uri_str.strip_prefix("rustmp4://") else {
        return MPV_ERROR_LOADING_FAILED;
    };
    let Ok(id) = id_str.parse::<u64>() else {
        return MPV_ERROR_LOADING_FAILED;
    };
    let Some(req) = reg.take(id) else {
        return MPV_ERROR_LOADING_FAILED;
    };
    let Ok(stream) = req.index.open_mkv_stream(req.target_sec) else {
        return MPV_ERROR_LOADING_FAILED;
    };
    let cancelled = stream.cancel_flag();
    let cookie = Box::into_raw(Box::new(StreamCookie { stream, cancelled })) as *mut c_void;

    (*info).cookie = cookie;
    (*info).read_fn = Some(rustmp4_read);
    (*info).seek_fn = Some(rustmp4_seek);
    (*info).size_fn = Some(rustmp4_size);
    (*info).close_fn = Some(rustmp4_close);
    (*info).cancel_fn = Some(rustmp4_cancel);
    0
}

unsafe extern "C" fn rustmp4_read(cookie: *mut c_void, buf: *mut c_char, nbytes: u64) -> i64 {
    if cookie.is_null() || buf.is_null() || nbytes == 0 {
        return 0;
    }
    let c = &mut *(cookie as *mut StreamCookie);
    let slice = std::slice::from_raw_parts_mut(buf as *mut u8, nbytes.min(1024 * 1024) as usize);
    c.stream.read_into(slice)
}

unsafe extern "C" fn rustmp4_seek(_cookie: *mut c_void, _offset: i64) -> i64 {
    MPV_ERROR_UNSUPPORTED
}

unsafe extern "C" fn rustmp4_size(_cookie: *mut c_void) -> i64 {
    MPV_ERROR_UNSUPPORTED
}

unsafe extern "C" fn rustmp4_cancel(cookie: *mut c_void) {
    if !cookie.is_null() {
        let c = &*(cookie as *const StreamCookie);
        c.cancelled.store(true, Ordering::Relaxed);
    }
}

unsafe extern "C" fn rustmp4_close(cookie: *mut c_void) {
    if !cookie.is_null() {
        drop(Box::from_raw(cookie as *mut StreamCookie));
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioTrackInfo {
    pub id: i64,
    pub label: String,
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitleTrackInfo {
    pub id: i64,
    pub label: String,
    pub selected: bool,
}

#[derive(Debug, Clone, Default)]
pub struct MediaInfo {
    pub video_codec: String,
    pub width: i64,
    pub height: i64,
    pub fps: f64,
    pub pixel_format: String,
    pub color_primaries: String,
    pub color_gamma: String,
    pub video_bitrate: i64,
    pub hwdec_current: String,
    pub audio_codec: String,
    pub audio_sample_rate: i64,
    pub audio_channels: i64,
    pub audio_bitrate: i64,
    pub is_lazy_mp4: bool,
}

pub struct RawFrame {
    pub width: u32,
    pub height: u32,
    pub stride: usize,
    pub bgr0: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct PlaybackSnapshot {
    pub time_pos: f64,
    pub duration: f64,
    pub paused: bool,
    pub eof_reached: bool,
    pub has_audio: bool,
    pub audio_tracks: Vec<AudioTrackInfo>,
    pub subtitle_tracks: Vec<SubtitleTrackInfo>,
    pub media_info: Option<MediaInfo>,
}

/// Why the video engine could not start. Kept as data so the UI can explain it in the language
/// selected at that moment, together with what to do about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    /// No libmpv-2.dll next to the exe, typically because it was opened from inside the ZIP.
    DllMissing,
    /// This PC has no Vulkan loader and the bundled one could not be used either.
    VulkanMissing,
    /// The DLL is there, but Windows would not load it.
    DllRefused(String),
    /// Loaded, but could not be set up (graphics driver or an incompatible build).
    Init(String),
}

impl From<String> for EngineError {
    fn from(reason: String) -> Self {
        Self::Init(reason)
    }
}

impl From<&str> for EngineError {
    fn from(reason: &str) -> Self {
        Self::Init(reason.to_owned())
    }
}

impl EngineError {
    /// What happened, and what the user can do about it.
    pub fn message(&self, en: bool) -> (String, String) {
        let pick = |ja: &str, english: &str| if en { english.to_string() } else { ja.to_string() };
        match self {
            Self::DllMissing => (
                pick("再生に必要なファイルがありません", "A file needed for playback is missing"),
                pick(
                    "ZIP の中から直接開いていませんか？ ZIP を右クリックして「すべて展開」を選び、展開先の RustPlayer.exe を開いてください。libmpv-2.dll は RustPlayer.exe と同じフォルダーに置きます。",
                    "Did you open it from inside the ZIP? Right-click the ZIP, choose \"Extract All\", then open RustPlayer.exe from the extracted folder. libmpv-2.dll must be in the same folder as RustPlayer.exe.",
                ),
            ),
            Self::VulkanMissing => (
                pick("この PC に Vulkan がありません", "Vulkan is missing on this PC"),
                pick(
                    "ZIP に入っている vulkan フォルダーを、RustPlayer.exe と同じ場所に置いてください。グラフィックドライバーを更新しても直ります。",
                    "Put the \"vulkan\" folder from the ZIP next to RustPlayer.exe. Updating your graphics driver also fixes this.",
                ),
            ),
            Self::DllRefused(reason) => (
                pick("libmpv-2.dll を読み込めませんでした", "libmpv-2.dll couldn't be loaded"),
                pick(
                    &format!("セキュリティソフトに止められたか、ファイルが壊れている可能性があります。ZIP をもう一度ダウンロードして展開してください。\n{reason}"),
                    &format!("Security software may have blocked it, or the file may be damaged. Download the ZIP again and extract it.\n{reason}"),
                ),
            ),
            Self::Init(reason) => (
                pick("動画の再生を準備できませんでした", "Video playback couldn't be set up"),
                pick(
                    &format!("グラフィックドライバーを最新にして、もう一度開いてください。\n{reason}"),
                    &format!("Update your graphics driver, then open RustPlayer again.\n{reason}"),
                ),
            ),
        }
    }
}

/// Pre-initialized libmpv instance created on a background thread while Win32/OpenGL starts up.
/// Call `MpvEngine::attach_gl` on the GL thread to bind the OpenGL render context.
pub struct PreloadedMpv {
    lib: Option<Library>,
    handle: *mut c_void,
    stream_reg_box: *mut StreamRegistry,
    fn_terminate_destroy: FnMpvTerminateDestroy,
    fn_command: FnMpvCommand,
    fn_command_ret: Option<FnMpvCommandRet>,
    fn_free_node_contents: Option<FnMpvFreeNodeContents>,
    fn_get_property: FnMpvGetProperty,
    fn_get_property_string: FnMpvGetPropertyString,
    fn_free: FnMpvFree,
    fn_wait_event: FnMpvWaitEvent,
    fn_set_wakeup_callback: Option<FnMpvSetWakeupCallback>,
    fn_observe_property: Option<FnMpvObserveProperty>,
    fn_render_create: FnRenderContextCreate,
    fn_render_set_cb: FnRenderContextSetUpdateCallback,
    fn_render_update: FnRenderContextUpdate,
    fn_render: FnRenderContextRender,
    fn_render_free: FnRenderContextFree,
}

// Safety: PreloadedMpv owns its mpv handle exclusively before attach_gl transfers it to the GL thread.
unsafe impl Send for PreloadedMpv {}

impl Drop for PreloadedMpv {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                (self.fn_terminate_destroy)(self.handle);
            }
            self.handle = ptr::null_mut();
        }
        if !self.stream_reg_box.is_null() {
            unsafe {
                drop(Box::from_raw(self.stream_reg_box));
            }
            self.stream_reg_box = ptr::null_mut();
        }
        let _ = self.lib.take();
    }
}

pub struct MpvEngine {
    _lib: Library,
    handle: *mut c_void,
    render_ctx: *mut c_void,
    cb_state_box: *mut UpdateCallbackState,
    stream_reg_box: *mut StreamRegistry,
    needs_render: Arc<AtomicBool>,

    // Active lazy MP4 streamer state (only engaged for large MP4 moov >= 2 MiB)
    lazy_mp4: Option<Arc<LazyMp4Index>>,
    lazy_base_sec: f64,
    /// Earliest media time the current lazy stream can show.
    lazy_start_sec: f64,
    live: LiveState,
    /// PNG saves running inside libmpv, and those that ended since the last look.
    pending_shots: Vec<(u64, PathBuf)>,
    finished_shots: Vec<(PathBuf, Result<(), String>)>,
    next_shot_id: u64,
    /// Shown until the first frame of a freshly opened file is up.
    start_pos: f64,
    /// mpv has begun opening the entry we asked for last.
    entry_started: bool,
    /// The first frame of that entry is up, so `live.time_pos` refers to it.
    clock_live: bool,
    lazy_last_time_pos: f64,
    /// Real file behind the lazy stream, for falling back to mpv's own demuxer.
    lazy_source_path: Option<PathBuf>,

    /// Playlist entry of the current `loadfile`, so errors of replaced files are ignored.
    expected_entry_id: Option<i64>,
    file_loaded: bool,
    load_error: Option<c_int>,

    /// Dropped subtitle files. Kept because every lazy MP4 seek reloads the stream.
    external_subs: Vec<PathBuf>,
    selected_external_sub: Option<usize>,

    // Cached multi-track audio/subtitle metadata, media info & transparency checkerboard state
    cached_audio_tracks: Vec<AudioTrackInfo>,
    cached_subtitle_tracks: Vec<SubtitleTrackInfo>,
    cached_media_info: Option<MediaInfo>,
    alpha_checkerboard: bool,

    fn_terminate_destroy: FnMpvTerminateDestroy,
    fn_command: FnMpvCommand,
    fn_command_async: FnMpvCommandAsync,
    fn_set_property_async: FnMpvSetPropertyAsync,
    fn_command_ret: Option<FnMpvCommandRet>,
    fn_free_node_contents: Option<FnMpvFreeNodeContents>,
    fn_get_property: FnMpvGetProperty,
    fn_get_property_string: FnMpvGetPropertyString,
    fn_free: FnMpvFree,
    fn_wait_event: FnMpvWaitEvent,
    fn_render_update: FnRenderContextUpdate,
    fn_render: FnRenderContextRender,
    fn_render_free: FnRenderContextFree,
}

// Safety: All libmpv calls in RustPlayer happen from the main UI/GL thread;
// update callback only touches AtomicBool + egui::Context (both Send + Sync);
// stream callbacks only access thread-safe StreamRegistry and per-stream StreamCookie.
unsafe impl Send for MpvEngine {}

impl MpvEngine {
    /// Load `libmpv-2.dll`, apply options, and run `mpv_initialize()` off the main thread
    /// so it overlaps completely with Win32 window & OpenGL context creation.
    pub fn preload(initial_volume: f32) -> Result<PreloadedMpv, EngineError> {
        let lib = load_mpv_library()?;

        unsafe {
            let fn_create: FnMpvCreate = *load_sym(&lib, b"mpv_create\0")?;
            let fn_initialize: FnMpvInitialize = *load_sym(&lib, b"mpv_initialize\0")?;
            let fn_terminate_destroy: FnMpvTerminateDestroy =
                *load_sym(&lib, b"mpv_terminate_destroy\0")?;
            let fn_set_option_string: FnMpvSetOptionString =
                *load_sym(&lib, b"mpv_set_option_string\0")?;
            let fn_command: FnMpvCommand = *load_sym(&lib, b"mpv_command\0")?;
            let fn_command_ret: Option<FnMpvCommandRet> =
                load_sym(&lib, b"mpv_command_ret\0").ok().map(|s| *s);
            let fn_free_node_contents: Option<FnMpvFreeNodeContents> =
                load_sym(&lib, b"mpv_free_node_contents\0").ok().map(|s| *s);
            let fn_get_property: FnMpvGetProperty = *load_sym(&lib, b"mpv_get_property\0")?;
            let fn_get_property_string: FnMpvGetPropertyString =
                *load_sym(&lib, b"mpv_get_property_string\0")?;
            let fn_free: FnMpvFree = *load_sym(&lib, b"mpv_free\0")?;
            let fn_wait_event: FnMpvWaitEvent = *load_sym(&lib, b"mpv_wait_event\0")?;
            let fn_set_wakeup_callback: Option<FnMpvSetWakeupCallback> =
                load_sym(&lib, b"mpv_set_wakeup_callback\0").ok().map(|s| *s);
            let fn_observe_property: Option<FnMpvObserveProperty> =
                load_sym(&lib, b"mpv_observe_property\0").ok().map(|s| *s);
            let fn_stream_cb_add_ro: Option<FnMpvStreamCbAddRo> =
                load_sym(&lib, b"mpv_stream_cb_add_ro\0").ok().map(|s| *s);

            let fn_render_create: FnRenderContextCreate =
                *load_sym(&lib, b"mpv_render_context_create\0")?;
            let fn_render_set_cb: FnRenderContextSetUpdateCallback =
                *load_sym(&lib, b"mpv_render_context_set_update_callback\0")?;
            let fn_render_update: FnRenderContextUpdate =
                *load_sym(&lib, b"mpv_render_context_update\0")?;
            let fn_render: FnRenderContextRender = *load_sym(&lib, b"mpv_render_context_render\0")?;
            let fn_render_free: FnRenderContextFree =
                *load_sym(&lib, b"mpv_render_context_free\0")?;

            let handle = fn_create();
            if handle.is_null() {
                return Err("mpv_create failed".into());
            }

            let shader_cache_dir = crate::storage::WorkspaceData::data_dir()
                .map(|p| p.join("shaders"))
                .and_then(|dir| {
                    let _ = std::fs::create_dir_all(&dir);
                    dir.to_str().map(|s| s.to_owned())
                });

            let opts = [
                ("vo", "libmpv"),
                // On Windows desktop OpenGL, disable CUDA/DXGI interop probing (saves ~180 MB
                // nvcuda/nvgpucomp64 bloat) and use lean D3D11VA hardware decode (~1-2% CPU).
                #[cfg(target_os = "windows")]
                ("gpu-hwdec-interop", "no"),
                #[cfg(target_os = "windows")]
                ("hwdec", "d3d11va-copy"),
                #[cfg(not(target_os = "windows"))]
                ("hwdec", "auto-safe"),
                ("gpu-api", "opengl"),
                // Crisp high-quality scaling + dithering without 16-bit multi-FBO driver RAM bloat
                ("fbo-format", "rgba8"),
                // Async PBO DMA uploads avoid stalling on 4K60 texture transfers (~746 MB/s)
                ("opengl-pbo", "yes"),
                // Persist compiled GLSL shaders across launches for faster cold/warm first-frame
                ("gpu-shader-cache", "yes"),
                ("icc-profile-auto", "no"),
                ("scale", "spline36"),
                ("cscale", "spline36"),
                ("dscale", "mitchell"),
                ("correct-downscaling", "yes"),
                ("dither-depth", "auto"),
                ("dither", "fruit"),
                ("tone-mapping", "spline"),
                // Clean neutral dark video background + editor checkerboard palette for alpha toggle
                ("background", "color"),
                ("background-color", "#09090b"),
                ("background-tile-color-0", "#303036"),
                ("background-tile-color-1", "#1e1e23"),
                ("background-tile-size", "16"),
                // Disable LuaJIT, all built-in scripts, subtitles/libass, and config scanning
                ("config", "no"),
                ("load-scripts", "no"),
                ("load-stats-overlay", "no"),
                ("load-osd-console", "no"),
                ("load-auto-profiles", "no"),
                ("load-select", "no"),
                ("load-commands", "no"),
                ("load-context-menu", "no"),
                ("load-positioning", "no"),
                ("ytdl", "no"),
                ("osc", "no"),
                ("osd-level", "0"),
                ("sub-auto", "no"),
                ("sid", "no"),
                ("input-default-bindings", "no"),
                ("input-builtin-bindings", "no"),
                ("terminal", "no"),
                // Smooth 4K60 / high-bitrate local buffers (dynamically shrunk to 2MiB for lazy_mp4)
                ("cache", "no"),
                ("demuxer-max-bytes", "12MiB"),
                ("demuxer-max-back-bytes", "4MiB"),
                ("demuxer-readahead-secs", "2"),
                ("vd-lavc-threads", "0"),
                ("hwdec-extra-frames", "3"),
                ("audio-buffer", "0.08"),
                ("audio-pitch-correction", "yes"),
                // No usable output device (unplugged headset etc.): keep playing silently and
                // switch back as soon as a device shows up (see `recover_audio_output`).
                ("audio-fallback-to-null", "yes"),
                // PNG frames: ~3x faster than the default level for a few percent more bytes
                ("screenshot-png-compression", "3"),
                ("keep-open", "yes"),
                ("idle", "yes"),
                ("hr-seek", "yes"),
                ("video-sync", "audio"),
            ];
            for (k, v) in opts {
                let ck = CString::new(k).unwrap();
                let cv = CString::new(v).unwrap();
                fn_set_option_string(handle, ck.as_ptr(), cv.as_ptr());
            }

            if let Some(dir) = shader_cache_dir {
                if let Ok(cv) = CString::new(dir) {
                    let ck = CString::new("gpu-shader-cache-dir").unwrap();
                    fn_set_option_string(handle, ck.as_ptr(), cv.as_ptr());
                }
            }

            let vol_str = format!("{:.0}", (initial_volume.clamp(0.0, 1.0) * 100.0));
            let ck = CString::new("volume").unwrap();
            let cv = CString::new(vol_str).unwrap();
            fn_set_option_string(handle, ck.as_ptr(), cv.as_ptr());

            let init_err = fn_initialize(handle);
            if init_err < 0 {
                fn_terminate_destroy(handle);
                return Err(format!("mpv_initialize failed ({init_err})").into());
            }

            // Register our custom `rustmp4://` zero-bloat lazy MP4 stream protocol
            let mut stream_reg_box = Box::into_raw(Box::new(StreamRegistry::new()));
            let registered = if let Some(add_ro) = fn_stream_cb_add_ro {
                let proto = CString::new("rustmp4").unwrap();
                add_ro(
                    handle,
                    proto.as_ptr(),
                    stream_reg_box as *mut c_void,
                    rustmp4_open_ro,
                ) >= 0
            } else {
                false
            };
            if !registered {
                drop(Box::from_raw(stream_reg_box));
                stream_reg_box = ptr::null_mut();
            }

            Ok(PreloadedMpv {
                lib: Some(lib),
                handle,
                stream_reg_box,
                fn_terminate_destroy,
                fn_command,
                fn_command_ret,
                fn_free_node_contents,
                fn_get_property,
                fn_get_property_string,
                fn_free,
                fn_wait_event,
                fn_set_wakeup_callback,
                fn_observe_property,
                fn_render_create,
                fn_render_set_cb,
                fn_render_update,
                fn_render,
                fn_render_free,
            })
        }
    }

    /// Attach a preloaded libmpv instance to the active OpenGL context on the UI thread.
    pub fn attach_gl(mut pre: PreloadedMpv, egui_ctx: Context) -> Result<Self, EngineError> {
        let lib = pre.lib.take().ok_or("PreloadedMpv missing library")?;
        let handle = pre.handle;
        let stream_reg_box = pre.stream_reg_box;
        pre.handle = ptr::null_mut();
        pre.stream_reg_box = ptr::null_mut();

        unsafe {
            Self::finish_gl_init(
                lib,
                handle,
                stream_reg_box,
                egui_ctx,
                pre.fn_terminate_destroy,
                pre.fn_command,
                pre.fn_command_ret,
                pre.fn_free_node_contents,
                pre.fn_get_property,
                pre.fn_get_property_string,
                pre.fn_free,
                pre.fn_wait_event,
                pre.fn_set_wakeup_callback,
                pre.fn_observe_property,
                pre.fn_render_create,
                pre.fn_render_set_cb,
                pre.fn_render_update,
                pre.fn_render,
                pre.fn_render_free,
            )
        }
    }

    #[allow(dead_code)]
    pub fn new(egui_ctx: Context, initial_volume: f32) -> Result<Self, EngineError> {
        let pre = Self::preload(initial_volume)?;
        Self::attach_gl(pre, egui_ctx)
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn finish_gl_init(
        lib: Library,
        handle: *mut c_void,
        stream_reg_box: *mut StreamRegistry,
        egui_ctx: Context,
        fn_terminate_destroy: FnMpvTerminateDestroy,
        fn_command: FnMpvCommand,
        fn_command_ret: Option<FnMpvCommandRet>,
        fn_free_node_contents: Option<FnMpvFreeNodeContents>,
        fn_get_property: FnMpvGetProperty,
        fn_get_property_string: FnMpvGetPropertyString,
        fn_free: FnMpvFree,
        fn_wait_event: FnMpvWaitEvent,
        fn_set_wakeup_callback: Option<FnMpvSetWakeupCallback>,
        fn_observe_property: Option<FnMpvObserveProperty>,
        fn_render_create: FnRenderContextCreate,
        fn_render_set_cb: FnRenderContextSetUpdateCallback,
        fn_render_update: FnRenderContextUpdate,
        fn_render: FnRenderContextRender,
        fn_render_free: FnRenderContextFree,
    ) -> Result<Self, EngineError> {
        let api_type = CString::new("opengl").unwrap();
        let mut gl_init = MpvOpenGLInitParams {
            #[cfg(windows)]
            get_proc_address: win_gl::get_proc_address,
            #[cfg(not(windows))]
            get_proc_address: null_get_proc_address,
            get_proc_address_ctx: ptr::null_mut(),
        };
        let mut params = [
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_API_TYPE,
                data: api_type.as_ptr() as *mut c_void,
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_OPENGL_INIT_PARAMS,
                data: (&mut gl_init as *mut MpvOpenGLInitParams) as *mut c_void,
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_INVALID,
                data: ptr::null_mut(),
            },
        ];

        let mut render_ctx: *mut c_void = ptr::null_mut();
        let r_err = fn_render_create(&mut render_ctx, handle, params.as_mut_ptr());
        if r_err < 0 || render_ctx.is_null() {
            fn_terminate_destroy(handle);
            if !stream_reg_box.is_null() {
                drop(Box::from_raw(stream_reg_box));
            }
            return Err(format!("mpv_render_context_create failed ({r_err})").into());
        }

        let needs_render = Arc::new(AtomicBool::new(false));
        let cb_state = Box::new(UpdateCallbackState {
            needs_render: Arc::clone(&needs_render),
            egui_ctx,
        });
        let cb_state_box = Box::into_raw(cb_state);
        fn_render_set_cb(render_ctx, mpv_update_callback, cb_state_box as *mut c_void);
        if let Some(set_wakeup) = fn_set_wakeup_callback {
            set_wakeup(handle, mpv_wakeup_callback, cb_state_box as *mut c_void);
        }
        if let Some(observe) = fn_observe_property {
            // MPV_FORMAT_NONE (0): only tell us *that* the device list changed.
            observe(handle, OBSERVE_AUDIO_DEVICES, c"audio-device-list".as_ptr(), 0);
            for (id, name, format) in [
                (OBSERVE_PAUSE, c"pause", MPV_FORMAT_FLAG),
                (OBSERVE_EOF, c"eof-reached", MPV_FORMAT_FLAG),
                (OBSERVE_TIME, c"time-pos", MPV_FORMAT_DOUBLE),
                (OBSERVE_DURATION, c"duration", MPV_FORMAT_DOUBLE),
                (OBSERVE_CHANNELS, c"audio-params/channel-count", MPV_FORMAT_INT64),
                (OBSERVE_AO, c"current-ao", MPV_FORMAT_STRING),
            ] {
                observe(handle, id, name.as_ptr(), format);
            }
        }

        let fn_command_async = *load_sym(&lib, b"mpv_command_async\0")?;
        let fn_set_property_async = *load_sym(&lib, b"mpv_set_property_async\0")?;

        Ok(Self {
            _lib: lib,
            fn_command_async,
            fn_set_property_async,
            live: LiveState::default(),
            pending_shots: Vec::new(),
            finished_shots: Vec::new(),
            next_shot_id: 1000,
            start_pos: 0.0,
            entry_started: false,
            clock_live: false,
            handle,
            render_ctx,
            cb_state_box,
            stream_reg_box,
            needs_render,
            lazy_mp4: None,
            lazy_base_sec: 0.0,
            lazy_start_sec: 0.0,
            lazy_last_time_pos: 0.0,
            lazy_source_path: None,
            expected_entry_id: None,
            file_loaded: false,
            load_error: None,
            external_subs: Vec::new(),
            selected_external_sub: None,
            cached_audio_tracks: Vec::new(),
            cached_subtitle_tracks: Vec::new(),
            cached_media_info: None,
            alpha_checkerboard: false,
            fn_terminate_destroy,
            fn_command,
            fn_command_ret,
            fn_free_node_contents,
            fn_get_property,
            fn_get_property_string,
            fn_free,
            fn_wait_event,
            fn_render_update,
            fn_render,
            fn_render_free,
        })
    }

    pub fn is_lazy_mp4(&self) -> bool {
        self.lazy_mp4.is_some()
    }

    pub fn load_file(&mut self, path: &Path, start_pos: f64, preloaded_lazy: Option<LazyMp4Index>) {
        self.set_ab_loop(None, None);
        self.lazy_mp4 = None;
        self.lazy_base_sec = 0.0;
        self.lazy_start_sec = 0.0;
        self.lazy_last_time_pos = 0.0;
        self.lazy_source_path = None;
        self.load_error = None;
        self.external_subs.clear();
        self.selected_external_sub = None;
        self.set_property_str("sub-delay", "0");
        self.cached_audio_tracks.clear();
        self.cached_subtitle_tracks.clear();
        self.cached_media_info = None;
        self.set_property_str("aid", "auto");
        self.set_property_str("sid", "no");

        // For WebM (VP9 Alpha), software decode is needed to preserve the alpha plane when
        // checkerboard preview is active; otherwise keep hardware D3D11VA decoding on Windows.
        #[cfg(target_os = "windows")]
        {
            let is_webm = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("webm"));
            if self.alpha_checkerboard && is_webm {
                self.set_property_str("hwdec", "no");
            } else {
                self.set_property_str("hwdec", "d3d11va-copy");
            }
        }

        // For large MP4 files (moov >= 2 MiB, e.g. multi-hour recordings), use our zero-bloat
        // lazy MP4 -> streaming Matroska bridge + lean 2MiB buffer to avoid 50–150+ MB RAM bloat.
        if !self.stream_reg_box.is_null() {
            let lazy_idx = preloaded_lazy.or_else(|| LazyMp4Index::try_open(path).ok().flatten());
            if let Some(idx) = lazy_idx {
                self.set_property_str("demuxer-max-bytes", "2MiB");
                self.set_property_str("demuxer-max-back-bytes", "1MiB");
                self.set_property_str("demuxer-readahead-secs", "1");
                self.set_property_str("video-rotate", &idx.rotation_deg.to_string());
                self.lazy_mp4 = Some(Arc::new(idx));
                self.lazy_source_path = Some(path.to_path_buf());
                self.start_lazy_stream(start_pos, false, true);
                return;
            }
        }

        self.set_pause(false);
        self.load_standard(path, start_pos);
    }

    fn load_standard(&mut self, path: &Path, start_pos: f64) {
        // Standard / 4K high-bitrate files: give mpv enough readahead for smooth 23+ Mbps 4K60
        self.set_property_str("video-rotate", "0");
        self.set_property_str("demuxer-max-bytes", "12MiB");
        self.set_property_str("demuxer-max-back-bytes", "4MiB");
        self.set_property_str("demuxer-readahead-secs", "2");

        let start_val = if start_pos > 1.0 {
            format!("{start_pos:.3}")
        } else {
            "none".to_string()
        };
        self.set_property_str("start", &start_val);
        self.start_pos = if start_pos > 1.0 { start_pos } else { 0.0 };

        let path_str = path.to_string_lossy().to_string();
        self.loadfile(&path_str, None);
    }

    /// `loadfile … replace`, remembering the playlist entry id mpv assigns to it.
    fn loadfile(&mut self, uri: &str, options: Option<&str>) {
        self.file_loaded = false;
        self.entry_started = false;
        self.clock_live = false;
        self.expected_entry_id = None;
        let mut args = vec!["loadfile", uri, "replace"];
        if let Some(o) = options {
            args.extend(["-1", o]);
        }
        let (Some(cmd_ret), Some(free_node)) = (self.fn_command_ret, self.fn_free_node_contents)
        else {
            self.command(&args);
            return;
        };
        let cstrings: Vec<CString> = args.iter().filter_map(|s| CString::new(*s).ok()).collect();
        let mut ptrs: Vec<*const c_char> = cstrings.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(ptr::null());
        let mut node = MpvNode { u: 0, format: 0 };
        unsafe {
            if cmd_ret(self.handle, ptrs.as_ptr(), &mut node) < 0 {
                if options.is_some() {
                    self.loadfile(uri, None);
                }
                return;
            }
            if node.format == MPV_FORMAT_NODE_MAP && node.u != 0 {
                let list = &*(node.u as *const MpvNodeList);
                for i in 0..list.num.max(0) as usize {
                    let key = *list.keys.add(i);
                    let val = &*list.values.add(i);
                    if !key.is_null()
                        && CStr::from_ptr(key) == c"playlist_entry_id"
                        && val.format == MPV_FORMAT_INT64
                    {
                        self.expected_entry_id = Some(val.u as i64);
                    }
                }
            }
            free_node(&mut node);
        }
    }

    /// The current file could not be opened. Returns the mpv error code once.
    pub fn take_load_error(&mut self) -> Option<c_int> {
        self.load_error.take()
    }

    fn on_load_failed(&mut self, code: c_int) {
        if let Some(path) = self.lazy_source_path.take() {
            // Our streaming remuxer could not serve this MP4: let mpv open the file itself.
            let pos = self.lazy_start_sec;
            self.lazy_mp4 = None;
            self.set_property_str("sub-delay", "0");
            self.load_standard(&path, pos);
        } else {
            self.load_error = Some(code);
        }
    }

    /// Re-attach dropped subtitle files after a (re)load.
    fn restore_external_subs(&mut self) {
        for (i, path) in self.external_subs.iter().enumerate() {
            let flag = if self.selected_external_sub == Some(i) {
                "select"
            } else {
                "auto"
            };
            self.command(&["sub-add", &path.to_string_lossy(), flag]);
        }
    }

    /// Playback fell back to the silent null output and the device list changed: try again.
    fn recover_audio_output(&self) {
        if !self.clock_live {
            return;
        }
        let silent = self.live.ao_is_null;
        let has_audio_track = self.cached_audio_tracks.iter().any(|t| t.selected);
        if silent && has_audio_track {
            self.command(&["ao-reload"]);
        }
    }

    /// `exact` shows the very frame at `target_sec`; otherwise the keyframe before it appears
    /// right away (used while dragging the seek bar).
    fn start_lazy_stream(&mut self, target_sec: f64, keep_paused: bool, exact: bool) {
        let Some(ref idx) = self.lazy_mp4 else {
            return;
        };
        if self.stream_reg_box.is_null() {
            return;
        }
        let clamped = target_sec.clamp(0.0, (idx.duration_sec - 0.05).max(0.0));
        let reg = unsafe { &*self.stream_reg_box };
        let (_id, uri) = reg.register(Arc::clone(idx), clamped);

        let plan = idx.plan_seek(clamped);
        self.lazy_base_sec = plan.clock_zero;
        self.lazy_start_sec = clamped.min(plan.first_frame);
        self.lazy_last_time_pos = clamped;

        self.set_property_str("start", "none");
        // The stream clock restarts at zero on every seek; shift subtitles along with it.
        self.set_property_double("sub-delay", -plan.clock_zero);
        self.set_pause(keep_paused);
        // Drop the frames that were only needed to decode the requested one.
        let skip = plan.first_frame - plan.clock_zero;
        let filter = (exact && skip > 0.001).then(|| {
            let vf = format!("lavfi=[select='gte(t,{:.4})']", skip - 0.002);
            format!("vf=%{}%{vf}", vf.len())
        });
        self.loadfile(&uri, filter.as_deref());
    }

    pub fn set_pause(&mut self, paused: bool) {
        self.live.paused = paused;
        let mut flag: c_int = if paused { 1 } else { 0 };
        let name = CString::new("pause").unwrap();
        self.set_property_raw(&name, MPV_FORMAT_FLAG, (&mut flag as *mut c_int).cast());
    }

    pub fn seek_absolute(&mut self, sec: f64) {
        if self.lazy_mp4.is_some() {
            let was_paused = self.live.paused;
            self.start_lazy_stream(sec, was_paused, true);
            return;
        }
        let s = format!("{:.3}", sec.max(0.0));
        self.command(&["seek", &s, "absolute+exact"]);
    }

    /// Fast keyframe-aligned seek for live seekbar scrubbing (~14x faster on 4K60 long-GOP files).
    pub fn seek_absolute_fast(&mut self, sec: f64) {
        if self.lazy_mp4.is_some() {
            let was_paused = self.live.paused;
            self.start_lazy_stream(sec, was_paused, false);
            return;
        }
        let s = format!("{:.3}", sec.max(0.0));
        self.command(&["seek", &s, "absolute+keyframes"]);
    }

    pub fn seek_relative(&mut self, delta_sec: f64) {
        if let Some(ref idx) = self.lazy_mp4 {
            let cur = self.lazy_last_time_pos;
            let target = (cur + delta_sec).clamp(0.0, idx.duration_sec);
            let was_paused = self.live.paused;
            self.start_lazy_stream(target, was_paused, true);
            return;
        }
        let s = format!("{delta_sec:.3}");
        self.command(&["seek", &s, "relative+exact"]);
    }

    pub fn frame_step(&self) {
        self.command(&["frame-step"]);
    }

    pub fn frame_back_step(&mut self) {
        if let Some(idx) = self.lazy_mp4.as_ref() {
            // The lazy stream is forward-only: reopen it one frame earlier instead.
            match idx.previous_frame(self.lazy_last_time_pos) {
                Some(target) => self.start_lazy_stream(target, true, true),
                None => self.set_pause(true),
            }
            return;
        }
        self.command(&["frame-back-step"]);
    }

    pub fn set_speed(&self, speed: f64) {
        let mut val: f64 = speed.clamp(0.25, 4.0);
        let name = CString::new("speed").unwrap();
        self.set_property_raw(&name, MPV_FORMAT_DOUBLE, (&mut val as *mut f64).cast());
    }

    pub fn set_volume(&self, vol_0_to_1: f32) {
        let mut val: f64 = (vol_0_to_1.clamp(0.0, 1.0) * 100.0) as f64;
        let name = CString::new("volume").unwrap();
        self.set_property_raw(&name, MPV_FORMAT_DOUBLE, (&mut val as *mut f64).cast());
    }

    pub fn set_mute(&self, muted: bool) {
        let mut flag: c_int = if muted { 1 } else { 0 };
        let name = CString::new("mute").unwrap();
        self.set_property_raw(&name, MPV_FORMAT_FLAG, (&mut flag as *mut c_int).cast());
    }

    pub fn set_alpha_checkerboard(&mut self, enabled: bool, is_webm: bool) {
        self.alpha_checkerboard = enabled;
        self.set_property_str("background", if enabled { "tiles" } else { "color" });
        #[cfg(target_os = "windows")]
        {
            if is_webm {
                self.set_property_str("hwdec", if enabled { "no" } else { "d3d11va-copy" });
            }
        }
        self.needs_render.store(true, Ordering::Release);
    }

    pub fn set_audio_track(&mut self, aid: i64) {
        self.set_property_str("aid", &aid.to_string());
        for t in &mut self.cached_audio_tracks {
            t.selected = t.id == aid;
        }
    }

    pub fn set_subtitle_track(&mut self, sid: Option<i64>) {
        match sid {
            Some(id) => self.set_property_str("sid", &id.to_string()),
            None => self.set_property_str("sid", "no"),
        }
        for t in &mut self.cached_subtitle_tracks {
            t.selected = sid == Some(t.id);
        }
        // Dropped files are appended after the tracks inside the video, in the order added.
        let embedded = self
            .cached_subtitle_tracks
            .len()
            .saturating_sub(self.external_subs.len());
        self.selected_external_sub = self
            .cached_subtitle_tracks
            .iter()
            .position(|t| t.selected)
            .and_then(|i| i.checked_sub(embedded));
        self.needs_render.store(true, Ordering::Release);
    }

    pub fn add_subtitle_file(&mut self, path: &Path) -> Result<(), String> {
        // Still opening (e.g. video and subtitle dropped together): attach once it is loaded.
        if self.file_loaded {
            let path_str = path.to_string_lossy().to_string();
            let rc = self.command_status(&["sub-add", &path_str, "select"]);
            if rc < 0 {
                return Err(format!("mpv {rc}"));
            }
        }
        if let Some(i) = self.external_subs.iter().position(|p| p == path) {
            self.selected_external_sub = Some(i);
        } else {
            self.external_subs.push(path.to_path_buf());
            self.selected_external_sub = Some(self.external_subs.len() - 1);
        }
        self.refresh_tracks_and_media_info();
        self.needs_render.store(true, Ordering::Release);
        Ok(())
    }

    /// Save the current frame in the background: encoding a 4K PNG takes a third of a second.
    /// The outcome shows up in `take_finished_screenshots`.
    pub fn start_screenshot_png(&mut self, dest: &Path) {
        self.set_property_str("screenshot-format", "png");
        self.next_shot_id += 1;
        let id = self.next_shot_id;
        let rc = self.command_async(id, &["screenshot-to-file", &dest.to_string_lossy(), "video"]);
        self.pending_shots.push((id, dest.to_path_buf()));
        if rc < 0 {
            self.finish_screenshot(id, rc);
        }
    }

    fn finish_screenshot(&mut self, id: u64, rc: c_int) {
        let Some(i) = self.pending_shots.iter().position(|(p, _)| *p == id) else {
            return;
        };
        let (_, path) = self.pending_shots.remove(i);
        let ok = rc >= 0 && std::fs::metadata(&path).is_ok_and(|m| m.len() > 0);
        let res = if ok { Ok(()) } else { Err(format!("mpv {rc}")) };
        self.finished_shots.push((path, res));
    }

    pub fn take_finished_screenshots(&mut self) -> Vec<(PathBuf, Result<(), String>)> {
        std::mem::take(&mut self.finished_shots)
    }

    /// Closing the window right after Ctrl+S must not leave half a picture behind.
    pub fn wait_for_screenshots(&mut self, limit: std::time::Duration) {
        let end = std::time::Instant::now() + limit;
        while !self.pending_shots.is_empty() && std::time::Instant::now() < end {
            let ev = unsafe { &*(self.fn_wait_event)(self.handle, 0.05) };
            if ev.event_id == MPV_EVENT_COMMAND_REPLY {
                self.finish_screenshot(ev.reply_userdata, ev.error);
            }
        }
    }

    pub fn capture_raw_frame(&self) -> Result<RawFrame, String> {
        let (Some(cmd_ret), Some(free_node)) = (self.fn_command_ret, self.fn_free_node_contents)
        else {
            return Err("libmpv: no mpv_command_ret".to_string());
        };
        let cstrings: Vec<CString> = ["screenshot-raw", "video"]
            .iter()
            .filter_map(|s| CString::new(*s).ok())
            .collect();
        let mut ptrs: Vec<*const c_char> = cstrings.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(ptr::null());

        let mut node = MpvNode { u: 0, format: 0 };
        let rc = unsafe { cmd_ret(self.handle, ptrs.as_ptr(), &mut node) };
        if rc < 0 {
            return Err(format!("mpv {rc}"));
        }

        let mut width: u32 = 0;
        let mut height: u32 = 0;
        let mut stride: usize = 0;
        let mut fmt = String::new();
        let mut bytes: Vec<u8> = Vec::new();

        unsafe {
            if node.format == MPV_FORMAT_NODE_MAP && node.u != 0 {
                let list = &*(node.u as *const MpvNodeList);
                let num = list.num.max(0) as usize;
                for i in 0..num {
                    let key_ptr = *list.keys.add(i);
                    if key_ptr.is_null() {
                        continue;
                    }
                    let key = CStr::from_ptr(key_ptr).to_string_lossy();
                    let val = &*list.values.add(i);
                    match (key.as_ref(), val.format) {
                        ("w", MPV_FORMAT_INT64) => width = (val.u as i64).max(0) as u32,
                        ("h", MPV_FORMAT_INT64) => height = (val.u as i64).max(0) as u32,
                        ("stride", MPV_FORMAT_INT64) => stride = (val.u as i64).max(0) as usize,
                        ("format", MPV_FORMAT_STRING) if val.u != 0 => {
                            fmt = CStr::from_ptr(val.u as *const c_char)
                                .to_string_lossy()
                                .into_owned();
                        }
                        ("data", MPV_FORMAT_BYTE_ARRAY) if val.u != 0 => {
                            let ba = &*(val.u as *const MpvByteArray);
                            if !ba.data.is_null() && ba.size > 0 {
                                let slice =
                                    std::slice::from_raw_parts(ba.data as *const u8, ba.size);
                                bytes.extend_from_slice(slice);
                            }
                        }
                        _ => {}
                    }
                }
            }
            free_node(&mut node);
        }

        if width == 0 || height == 0 || stride < (width as usize * 4) || bytes.len() < stride * height as usize {
            return Err(format!("invalid raw frame ({width}x{height}, fmt={fmt})"));
        }
        Ok(RawFrame {
            width,
            height,
            stride,
            bgr0: bytes,
        })
    }

    /// Bitrates and the active decoder are only known after some playback, so the media info
    /// panel asks for fresh values while it is open.
    pub fn refresh_media_info(&mut self) {
        if self.file_loaded {
            self.refresh_tracks_and_media_info();
        }
    }

    fn refresh_tracks_and_media_info(&mut self) {
        let mut audio_tracks = Vec::new();
        let mut subtitle_tracks = Vec::new();
        let count = self
            .get_string_c(c"track-list/count")
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(0);
        for i in 0..count {
            let t_key = format!("track-list/{i}/type");
            let track_type = self.get_string_dyn(&t_key);
            if !matches!(track_type.as_deref(), Some("audio" | "sub")) {
                continue;
            }
            let id = self
                .get_string_dyn(&format!("track-list/{i}/id"))
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(1);
            let selected = self
                .get_string_dyn(&format!("track-list/{i}/selected"))
                .as_deref()
                == Some("yes");
            let title = self
                .get_string_dyn(&format!("track-list/{i}/title"))
                .filter(|s| !s.trim().is_empty());
            let lang = self
                .get_string_dyn(&format!("track-list/{i}/lang"))
                .filter(|s| !s.trim().is_empty());
            let codec = self
                .get_string_dyn(&format!("track-list/{i}/codec"))
                .filter(|s| !s.trim().is_empty());

            let label = match (title, lang, codec) {
                (Some(t), _, Some(c)) => format!("#{id} {t} ({c})"),
                (Some(t), _, None) => format!("#{id} {t}"),
                (None, Some(l), Some(c)) => format!("#{id} [{l}] ({c})"),
                (None, Some(l), None) => format!("#{id} [{l}]"),
                (None, None, Some(c)) => format!("#{id} ({c})"),
                (None, None, None) => format!("#{id}"),
            };

            if track_type.as_deref() == Some("audio") {
                audio_tracks.push(AudioTrackInfo {
                    id,
                    label,
                    selected,
                });
            } else {
                subtitle_tracks.push(SubtitleTrackInfo {
                    id,
                    label,
                    selected,
                });
            }
        }
        self.cached_audio_tracks = audio_tracks;
        self.cached_subtitle_tracks = subtitle_tracks;

        let width = self.get_i64_c(c"video-params/w").unwrap_or(0);
        let height = self.get_i64_c(c"video-params/h").unwrap_or(0);
        // Phone clips are stored sideways; show the size people actually see.
        let (width, height) = match self.get_i64_c(c"video-params/rotate").unwrap_or(0) % 180 {
            90 => (height, width),
            _ => (width, height),
        };
        let fps = self
            .lazy_mp4
            .as_ref()
            .map(|idx| idx.video_fps())
            .filter(|f| *f > 0.0)
            .or_else(|| self.get_double_c(c"container-fps"))
            .or_else(|| self.get_double_c(c"estimated-vf-fps"))
            .unwrap_or(0.0);
        let video_codec = self
            .get_string_c(c"video-codec")
            .or_else(|| self.get_string_c(c"video-format"))
            .unwrap_or_default();
        let pixel_format = self
            .get_string_c(c"video-params/hw-pixelformat")
            .or_else(|| self.get_string_c(c"video-params/pixelformat"))
            .unwrap_or_default();
        let color_primaries = self.get_string_c(c"video-params/primaries").unwrap_or_default();
        let color_gamma = self.get_string_c(c"video-params/gamma").unwrap_or_default();
        let video_bitrate = self.get_i64_c(c"video-bitrate").unwrap_or(0);
        let hwdec_current = self.get_string_c(c"hwdec-current").unwrap_or_default();

        let audio_codec = self
            .get_string_c(c"audio-codec-name")
            .or_else(|| self.get_string_c(c"audio-codec"))
            .unwrap_or_default();
        let audio_sample_rate = self.get_i64_c(c"audio-params/samplerate").unwrap_or(0);
        let audio_channels = self.get_i64_c(c"audio-params/channel-count").unwrap_or(0);
        let audio_bitrate = self.get_i64_c(c"audio-bitrate").unwrap_or(0);

        if width > 0 || !video_codec.is_empty() {
            self.cached_media_info = Some(MediaInfo {
                video_codec,
                width,
                height,
                fps,
                pixel_format,
                color_primaries,
                color_gamma,
                video_bitrate,
                hwdec_current,
                audio_codec,
                audio_sample_rate,
                audio_channels,
                audio_bitrate,
                is_lazy_mp4: self.lazy_mp4.is_some(),
            });
        }
    }

    fn get_string_dyn(&self, key: &str) -> Option<String> {
        let ckey = CString::new(key).ok()?;
        self.get_string_c(&ckey)
    }

    pub fn set_ab_loop(&self, a: Option<f64>, b: Option<f64>) {
        if self.lazy_mp4.is_some() {
            // A-B loop is enforced cleanly in RustPlayerApp::poll_background_events for lazy streams
            self.set_property_str("ab-loop-a", "no");
            self.set_property_str("ab-loop-b", "no");
            return;
        }
        match a {
            Some(v) => self.set_property_double("ab-loop-a", v),
            None => self.set_property_str("ab-loop-a", "no"),
        }
        match b {
            Some(v) => self.set_property_double("ab-loop-b", v),
            None => self.set_property_str("ab-loop-b", "no"),
        }
    }

    pub fn drain_and_poll(&mut self) -> PlaybackSnapshot {
        let mut failed: Option<c_int> = None;
        let mut devices_changed = false;
        loop {
            let ev = unsafe { &*(self.fn_wait_event)(self.handle, 0.0) };
            match ev.event_id {
                MPV_EVENT_NONE => break,
                MPV_EVENT_COMMAND_REPLY => self.finish_screenshot(ev.reply_userdata, ev.error),
                MPV_EVENT_START_FILE if !ev.data.is_null() => {
                    let id = unsafe { *(ev.data as *const i64) };
                    self.entry_started = self.expected_entry_id.map_or(true, |e| e == id);
                }
                MPV_EVENT_FILE_LOADED if self.entry_started => {
                    self.file_loaded = true;
                    self.restore_external_subs();
                }
                MPV_EVENT_PLAYBACK_RESTART if self.entry_started => self.clock_live = true,
                MPV_EVENT_END_FILE if !ev.data.is_null() => {
                    let end = unsafe { &*(ev.data as *const MpvEventEndFile) };
                    let current = self
                        .expected_entry_id
                        .map_or(true, |id| id == end.playlist_entry_id);
                    if current && end.reason == MPV_END_FILE_REASON_ERROR {
                        self.file_loaded = false;
                        failed = Some(end.error);
                    }
                }
                MPV_EVENT_PROPERTY_CHANGE if ev.reply_userdata == OBSERVE_AUDIO_DEVICES => {
                    devices_changed = true;
                }
                MPV_EVENT_PROPERTY_CHANGE if !ev.data.is_null() => unsafe {
                    self.live
                        .apply(ev.reply_userdata, &*(ev.data as *const MpvEventProperty));
                },
                _ => {}
            }
        }
        if let Some(code) = failed {
            self.on_load_failed(code);
        }
        if devices_changed {
            self.recover_audio_output();
        }
        // Details become available with the first frame; they stay valid across lazy re-opens.
        if self.clock_live && self.cached_media_info.is_none() {
            self.refresh_tracks_and_media_info();
        }

        let (duration, has_audio) = match self.lazy_mp4.as_ref() {
            Some(idx) => (idx.duration_sec, idx.has_audio()),
            None if self.file_loaded => (
                self.live.duration.unwrap_or(0.0).max(0.0),
                self.live.channels > 0,
            ),
            None => (0.0, false),
        };
        let time_pos = match (self.lazy_mp4.is_some(), self.clock_live) {
            (true, true) => {
                let clock = self.lazy_base_sec + self.live.time_pos.unwrap_or(0.0);
                self.lazy_last_time_pos = clock.max(self.lazy_start_sec).min(duration);
                self.lazy_last_time_pos
            }
            (true, false) => self.lazy_last_time_pos,
            (false, true) => self.live.time_pos.unwrap_or(0.0).max(0.0),
            (false, false) => self.start_pos,
        };

        PlaybackSnapshot {
            time_pos,
            duration,
            paused: self.live.paused,
            eof_reached: self.clock_live && self.live.eof,
            has_audio,
            audio_tracks: self.cached_audio_tracks.clone(),
            subtitle_tracks: self.cached_subtitle_tracks.clone(),
            media_info: self.cached_media_info.clone(),
        }
    }

    /// Check if mpv has a new frame ready, and render directly into `fbo_id` on GPU (zero CPU copy!).
    /// Returns `true` if a new video frame was rendered.
    pub fn render_into_fbo_if_needed(&self, fbo_id: i32, w: i32, h: i32, force: bool) -> bool {
        if w <= 0 || h <= 0 || self.render_ctx.is_null() {
            return false;
        }
        let signaled = self.needs_render.swap(false, Ordering::AcqRel);
        let flags = unsafe { (self.fn_render_update)(self.render_ctx) };
        let has_new_frame = (flags & MPV_RENDER_UPDATE_FRAME) != 0;

        if !has_new_frame && !signaled && !force {
            return false;
        }

        let mut fbo = MpvOpenGLFbo {
            fbo: fbo_id,
            w,
            h,
            internal_format: 0,
        };
        // FLIP_Y = 0 renders top-down into the FBO texture, matching our top-down quad UV (0,0) at top-left.
        let mut flip_y: c_int = 0;
        let mut block: c_int = 0;

        let mut params = [
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_OPENGL_FBO,
                data: (&mut fbo as *mut MpvOpenGLFbo) as *mut c_void,
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_FLIP_Y,
                data: (&mut flip_y as *mut c_int) as *mut c_void,
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME,
                data: (&mut block as *mut c_int) as *mut c_void,
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_INVALID,
                data: ptr::null_mut(),
            },
        ];

        unsafe {
            (self.fn_render)(self.render_ctx, params.as_mut_ptr());
        }
        true
    }

    /// `name=value` sets a property, anything else runs as an mpv command.
    #[cfg(feature = "uitest")]
    pub fn debug_raw(&self) -> String {
        format!(
            "aid={:?} loading={} base={:.4} time-pos={:?} fps={:?} est={:?}",
            self.get_string_c(c"aid"),
            !self.clock_live,
            self.lazy_base_sec,
            self.get_double_c(c"time-pos"),
            self.get_double_c(c"container-fps"),
            self.get_double_c(c"estimated-vf-fps")
        )
    }

    #[cfg(feature = "uitest")]
    pub fn debug_set(&self, arg: &str) {
        match arg.split_once('=') {
            Some((k, v)) => self.set_property_str(k, v),
            None if arg == "recover-audio" => self.recover_audio_output(),
            None => self.command(&arg.split(' ').collect::<Vec<_>>()),
        }
    }

    pub fn shutdown_gl(&mut self) {
        if !self.render_ctx.is_null() {
            unsafe {
                (self.fn_render_free)(self.render_ctx);
            }
            self.render_ctx = ptr::null_mut();
        }
    }

    /// Fire and forget; runs in order with every other request but never blocks the UI.
    fn command(&self, args: &[&str]) {
        self.command_async(0, args);
    }

    fn command_async(&self, id: u64, args: &[&str]) -> c_int {
        let cstrings: Vec<CString> = args.iter().filter_map(|s| CString::new(*s).ok()).collect();
        let mut ptrs: Vec<*const c_char> = cstrings.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(ptr::null());
        unsafe { (self.fn_command_async)(self.handle, id, ptrs.as_ptr()) }
    }

    /// Queue a property change (libmpv copies the value before returning).
    fn set_property_raw(&self, name: &CStr, format: c_int, data: *mut c_void) {
        unsafe {
            (self.fn_set_property_async)(self.handle, 0, name.as_ptr(), format, data);
        }
    }

    fn command_status(&self, args: &[&str]) -> c_int {
        let cstrings: Vec<CString> = args
            .iter()
            .filter_map(|s| CString::new(*s).ok())
            .collect();
        let mut ptrs: Vec<*const c_char> = cstrings.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(ptr::null());
        unsafe { (self.fn_command)(self.handle, ptrs.as_ptr()) }
    }

    fn set_property_str(&self, name: &str, value: &str) {
        if let (Ok(cn), Ok(cv)) = (CString::new(name), CString::new(value)) {
            let mut text = cv.as_ptr();
            self.set_property_raw(&cn, MPV_FORMAT_STRING, (&mut text as *mut *const c_char).cast());
        }
    }

    fn set_property_double(&self, name: &str, mut val: f64) {
        if let Ok(cn) = CString::new(name) {
            self.set_property_raw(&cn, MPV_FORMAT_DOUBLE, (&mut val as *mut f64).cast());
        }
    }

    fn get_string_c(&self, cn: &CStr) -> Option<String> {
        let ptr = unsafe { (self.fn_get_property_string)(self.handle, cn.as_ptr()) };
        if ptr.is_null() {
            return None;
        }
        let s = unsafe { CStr::from_ptr(ptr).to_string_lossy().into_owned() };
        unsafe { (self.fn_free)(ptr as *mut c_void) };
        Some(s)
    }

    fn get_double_c(&self, cn: &CStr) -> Option<f64> {
        let mut out: f64 = 0.0;
        let rc = unsafe {
            (self.fn_get_property)(
                self.handle,
                cn.as_ptr(),
                MPV_FORMAT_DOUBLE,
                (&mut out as *mut f64) as *mut c_void,
            )
        };
        if rc >= 0 {
            Some(out)
        } else {
            None
        }
    }

    fn get_i64_c(&self, cn: &CStr) -> Option<i64> {
        let mut out: i64 = 0;
        let rc = unsafe {
            (self.fn_get_property)(
                self.handle,
                cn.as_ptr(),
                MPV_FORMAT_INT64,
                (&mut out as *mut i64) as *mut c_void,
            )
        };
        if rc >= 0 {
            Some(out)
        } else {
            None
        }
    }
}

impl Drop for MpvEngine {
    fn drop(&mut self) {
        self.shutdown_gl();
        if !self.handle.is_null() {
            unsafe {
                (self.fn_terminate_destroy)(self.handle);
            }
            self.handle = ptr::null_mut();
        }
        if !self.cb_state_box.is_null() {
            unsafe {
                drop(Box::from_raw(self.cb_state_box));
            }
            self.cb_state_box = ptr::null_mut();
        }
        if !self.stream_reg_box.is_null() {
            unsafe {
                drop(Box::from_raw(self.stream_reg_box));
            }
            self.stream_reg_box = ptr::null_mut();
        }
    }
}

#[cfg(not(windows))]
unsafe extern "C" fn null_get_proc_address(
    _ctx: *mut c_void,
    _name: *const c_char,
) -> *mut c_void {
    ptr::null_mut()
}

unsafe fn load_sym<'a, T>(lib: &'a Library, name: &[u8]) -> Result<Symbol<'a, T>, String> {
    lib.get::<T>(name)
        .map_err(|e| format!("Failed to load symbol {:?}: {e}", String::from_utf8_lossy(name)))
}

fn load_mpv_library() -> Result<Library, EngineError> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    let vulkan_ready = ensure_vulkan_loader(exe_dir.as_deref());

    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(dir) = exe_dir.as_deref() {
        candidates.push(dir.join("libmpv-2.dll"));
        candidates.push(dir.join("mpv-2.dll"));
        // Also check project root when running from target/release or target/debug
        if let Some(parent) = dir.parent().and_then(|p| p.parent()) {
            candidates.push(parent.join("libmpv-2.dll"));
        }
    }
    candidates.push(PathBuf::from("libmpv-2.dll"));
    candidates.push(PathBuf::from("mpv-2.dll"));

    // Remember why a file that does exist was refused: "missing" would send people the wrong way.
    let mut refused: Option<String> = None;
    for path in candidates.iter().filter(|p| p.exists()) {
        match unsafe { Library::new(path) } {
            Ok(lib) => return Ok(lib),
            Err(e) => {
                refused.get_or_insert_with(|| describe_load_error(&e));
            }
        }
    }
    // Fallback to system PATH lookup
    if let Ok(lib) =
        unsafe { Library::new("libmpv-2.dll").or_else(|_| Library::new("mpv-2.dll")) }
    {
        return Ok(lib);
    }
    Err(match refused {
        None => EngineError::DllMissing,
        Some(_) if !vulkan_ready => EngineError::VulkanMissing,
        Some(reason) => EngineError::DllRefused(reason),
    })
}

fn describe_load_error(err: &libloading::Error) -> String {
    use std::error::Error;
    err.source().map_or_else(|| err.to_string(), |s| s.to_string())
}

/// libmpv-2.dll cannot be loaded at all without `vulkan-1.dll`, which normally comes with the
/// graphics driver. Windows' own copy always wins; the one shipped in `vulkan\` is only used on
/// PCs that have none. Once loaded, Windows resolves libmpv's import to that module by name.
#[cfg(target_os = "windows")]
fn ensure_vulkan_loader(exe_dir: Option<&Path>) -> bool {
    use libloading::os::windows::Library as WinLibrary;
    const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;
    const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x0000_0008;
    const NAME: &str = "vulkan-1.dll";

    let loaded = unsafe { WinLibrary::load_with_flags(NAME, LOAD_LIBRARY_SEARCH_SYSTEM32) }
        .ok()
        .or_else(|| {
            let bundled = exe_dir?.join("vulkan").join(NAME);
            unsafe { WinLibrary::load_with_flags(bundled, LOAD_WITH_ALTERED_SEARCH_PATH) }.ok()
        });
    match loaded {
        Some(lib) => {
            // Must stay loaded for as long as libmpv is.
            std::mem::forget(lib);
            true
        }
        None => false,
    }
}

#[cfg(not(target_os = "windows"))]
fn ensure_vulkan_loader(_exe_dir: Option<&Path>) -> bool {
    true
}
