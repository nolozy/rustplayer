//! Ultra-lightweight self-updater for RustPlayer (Pattern A).
//! - Uses Windows native `winhttp.dll` (zero heavy HTTP/TLS/async crates).
//! - Queries GitHub Releases API (`nolozy/rustplayer`) for newer SemVer tags.
//! - Downloads standalone `RustPlayer.exe` (~4.6 MB), verifies PE header + SHA-256,
//!   and atomically hot-swaps the running binary (`RustPlayer.exe` -> `.old`, `.new` -> `.exe`).

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::Deserialize;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GITHUB_RELEASES_API: &str =
    "https://api.github.com/repos/nolozy/rustplayer/releases/latest";
pub const GITHUB_RELEASES_PAGE: &str = "https://github.com/nolozy/rustplayer/releases/latest";
pub const SOURCE_PAGE: &str = "https://github.com/nolozy/rustplayer";
pub const FEEDBACK_PAGE: &str = "https://rustplayer.nolozy.com/feedback";
pub const HELP_PAGE: &str = "https://rustplayer.nolozy.com/#help-black";

const MIN_EXE_BYTES: u64 = 512 * 1024; // 512 KB sanity floor
const MAX_EXE_BYTES: u64 = 128 * 1024 * 1024; // 128 MB sanity ceiling

/// Everything that can go wrong while checking or installing an update.
/// Kept as data so the UI can show it in the language selected at that moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateError {
    /// Could not reach GitHub at all (WinHTTP error code).
    Network(u32),
    RateLimited,
    NotFound,
    Http(u32),
    /// The connection dropped half way (WinHTTP error code).
    Interrupted(u32),
    BadResponse,
    NoStableRelease,
    NoExeAsset,
    NoChecksum,
    UntrustedUrl,
    FolderNotWritable(String),
    WriteFailed(String),
    Incomplete,
    ChecksumMismatch,
    SwapFailed(String),
    RelaunchFailed(String),
    #[cfg_attr(target_os = "windows", allow(dead_code))]
    Unsupported,
}

impl UpdateError {
    pub fn message(&self, en: bool) -> String {
        use UpdateError::*;
        let pick = |ja: &str, english: &str| if en { english.to_string() } else { ja.to_string() };
        match self {
            Network(code) => pick(
                &format!("GitHub に接続できませんでした。ネット接続を確認してください (コード {code})"),
                &format!("Couldn't reach GitHub. Check your internet connection (code {code})."),
            ),
            RateLimited => pick(
                "GitHub へのアクセスが一時的に制限されています。しばらく待ってからお試しください",
                "GitHub is limiting requests right now. Please try again in a little while.",
            ),
            NotFound => pick(
                "リリース情報が見つかりませんでした",
                "No release information was found.",
            ),
            Http(status) => pick(
                &format!("GitHub からエラーが返されました (HTTP {status})"),
                &format!("GitHub returned an error (HTTP {status})."),
            ),
            Interrupted(code) => pick(
                &format!("通信が途中で切れました。もう一度お試しください (コード {code})"),
                &format!("The connection was interrupted. Please try again (code {code})."),
            ),
            BadResponse => pick(
                "GitHub からの応答を読み取れませんでした",
                "GitHub's response couldn't be read.",
            ),
            NoStableRelease => pick(
                "公開中の安定版が見つかりませんでした",
                "No stable release is available.",
            ),
            NoExeAsset => pick(
                "この更新は自動では適用できません。リリースページから ZIP を入手してください",
                "This update can't be installed automatically. Download the ZIP from the release page.",
            ),
            NoChecksum => pick(
                "検証用の SHA-256 が公開されていないため、自動更新を中止しました。リリースページから入手してください",
                "No SHA-256 checksum was published, so the update was not installed. Download it from the release page.",
            ),
            UntrustedUrl => pick(
                "ダウンロード先が GitHub ではないため、更新を中止しました",
                "The download isn't hosted on GitHub, so the update was cancelled.",
            ),
            FolderNotWritable(e) => pick(
                &format!("RustPlayer のフォルダーに書き込めません。リリースページから手動で更新してください ({e})"),
                &format!("RustPlayer's folder isn't writable. Update manually from the release page ({e})."),
            ),
            WriteFailed(e) => pick(
                &format!("ダウンロードしたファイルを保存できませんでした ({e})"),
                &format!("The download couldn't be saved ({e})."),
            ),
            Incomplete => pick(
                "ダウンロードしたファイルが不完全です。もう一度お試しください",
                "The download is incomplete. Please try again.",
            ),
            ChecksumMismatch => pick(
                "SHA-256 が一致しないため、安全のため更新を中止しました",
                "The SHA-256 checksum didn't match, so the update was cancelled for safety.",
            ),
            SwapFailed(e) => pick(
                &format!("RustPlayer.exe を置き換えられませんでした ({e})"),
                &format!("RustPlayer.exe couldn't be replaced ({e})."),
            ),
            RelaunchFailed(e) => pick(
                &format!("更新は完了しましたが、再起動できませんでした。手動で起動し直してください ({e})"),
                &format!("The update is installed, but RustPlayer couldn't restart. Please reopen it ({e})."),
            ),
            Unsupported => pick(
                "この OS では自動更新に対応していません",
                "Automatic updates aren't supported on this OS.",
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub tag_name: String,
    pub version: String,
    pub html_url: String,
    pub body: String,
    pub exe_download_url: Option<String>,
    pub exe_size: Option<u64>,
    pub exe_sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheckOutcome {
    UpToDate { latest_tag: String },
    UpdateAvailable(ReleaseInfo),
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    /// GitHub computes this itself (`sha256:<hex>`), independent of the release notes.
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SemVer {
    major: u64,
    minor: u64,
    patch: u64,
    is_prerelease: bool,
}

fn parse_semver(raw: &str) -> Option<SemVer> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let without_build = trimmed.split('+').next()?;
    let (core, is_prerelease) = match without_build.split_once('-') {
        Some((c, _)) => (c, true),
        None => (without_build, false),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = match parts.next() {
        Some(p) => p.parse::<u64>().ok()?,
        None => 0,
    };
    Some(SemVer {
        major,
        minor,
        patch,
        is_prerelease,
    })
}

/// Returns `true` if `latest` represents a strictly newer version than `current`.
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    let (Some(cur), Some(lat)) = (parse_semver(current), parse_semver(latest)) else {
        return false;
    };
    let cur_core = (cur.major, cur.minor, cur.patch);
    let lat_core = (lat.major, lat.minor, lat.patch);
    if lat_core != cur_core {
        lat_core > cur_core
    } else {
        // Stable release is newer than a prerelease of the same version.
        cur.is_prerelease && !lat.is_prerelease
    }
}

/// Extract a 64-char hex SHA-256 hash specifically associated with `RustPlayer.exe`
/// from GitHub Release notes (e.g. `EXE-SHA-256: <hex>` or `` `RustPlayer.exe` SHA-256: `<hex>` ``).
pub fn extract_exe_sha256(body: &str) -> Option<String> {
    for line in body.lines() {
        let lower = line.to_ascii_lowercase();
        let is_exe_line = lower.contains("exe-sha-256")
            || lower.contains("exe-sha256")
            || lower.contains("exe_sha256")
            || (lower.contains("rustplayer.exe") && lower.contains("sha"));
        if !is_exe_line {
            continue;
        }
        if let Some(hex) = find_hex64(line) {
            return Some(hex.to_ascii_lowercase());
        }
    }
    None
}

fn find_hex64(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    let mut start: Option<usize> = None;
    for (i, &b) in bytes.iter().enumerate() {
        if b.is_ascii_hexdigit() {
            if start.is_none() {
                start = Some(i);
            }
        } else if let Some(s) = start.take() {
            if i - s == 64 {
                return Some(&text[s..i]);
            }
        }
    }
    if let Some(s) = start {
        if bytes.len() - s == 64 {
            return Some(&text[s..]);
        }
    }
    None
}

fn is_trusted_github_url(url: &str) -> bool {
    let Some((host, _port, _path)) = parse_https_url(url).ok() else {
        return false;
    };
    let h = host.to_ascii_lowercase();
    h == "github.com"
        || h == "api.github.com"
        || h.ends_with(".githubusercontent.com")
        || h.ends_with(".github.com")
}

pub fn parse_release_json(json_str: &str) -> Result<ReleaseInfo, UpdateError> {
    let rel: GitHubRelease =
        serde_json::from_str(json_str).map_err(|_| UpdateError::BadResponse)?;
    if rel.draft || rel.prerelease {
        return Err(UpdateError::NoStableRelease);
    }

    let body = rel.body.unwrap_or_default();
    let exe_asset = rel
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("RustPlayer.exe"))
        .filter(|a| is_trusted_github_url(&a.browser_download_url));

    let html_url = if is_trusted_github_url(&rel.html_url) {
        rel.html_url
    } else {
        GITHUB_RELEASES_PAGE.to_string()
    };

    let version = rel
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();

    Ok(ReleaseInfo {
        tag_name: rel.tag_name,
        version,
        html_url,
        exe_sha256: extract_exe_sha256(&body).or_else(|| {
            exe_asset
                .and_then(|a| a.digest.as_deref())
                .and_then(|d| d.strip_prefix("sha256:"))
                .and_then(find_hex64)
                .map(str::to_ascii_lowercase)
        }),
        exe_download_url: exe_asset.map(|a| a.browser_download_url.clone()),
        exe_size: exe_asset.map(|a| a.size).filter(|&s| s > 0),
        body,
    })
}

/// Check GitHub Releases for a newer version than `current_version`.
pub fn check_latest_release(current_version: &str) -> Result<UpdateCheckOutcome, UpdateError> {
    let json = imp::http_get_text(GITHUB_RELEASES_API)?;
    let info = parse_release_json(&json)?;
    if is_newer_version(current_version, &info.tag_name) {
        Ok(UpdateCheckOutcome::UpdateAvailable(info))
    } else {
        Ok(UpdateCheckOutcome::UpToDate {
            latest_tag: info.tag_name,
        })
    }
}

/// Download standalone `RustPlayer.exe`, verify integrity (PE header + SHA-256),
/// and atomically swap it into place of the currently running executable.
/// Returns the path of the updated executable ready to launch.
pub fn download_and_apply_update<F>(
    release: &ReleaseInfo,
    mut on_progress: F,
) -> Result<PathBuf, UpdateError>
where
    F: FnMut(u64, u64),
{
    let url = release
        .exe_download_url
        .as_deref()
        .ok_or(UpdateError::NoExeAsset)?;
    if !is_trusted_github_url(url) {
        return Err(UpdateError::UntrustedUrl);
    }
    // Never swap in a binary that cannot be verified.
    let expected_sha256 = release
        .exe_sha256
        .as_deref()
        .ok_or(UpdateError::NoChecksum)?;

    let current_exe = std::env::current_exe()
        .map_err(|e| UpdateError::SwapFailed(io_code(&e)))?;
    let exe_dir = current_exe
        .parent()
        .ok_or_else(|| UpdateError::SwapFailed("no parent folder".to_string()))?;

    let new_path = exe_dir.join("RustPlayer.exe.new");
    let old_path = exe_dir.join("RustPlayer.exe.old");

    // Verify write permission in the executable directory up front.
    let mut file = File::create(&new_path)
        .map_err(|e| UpdateError::FolderNotWritable(io_code(&e)))?;

    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut header_bytes = [0u8; 2];
    let mut header_len = 0usize;
    let fallback_total = release.exe_size.unwrap_or(0);

    let dl_result = imp::http_download_stream(url, fallback_total, |chunk, total| {
        if downloaded + chunk.len() as u64 > MAX_EXE_BYTES {
            return Err(UpdateError::Incomplete);
        }
        if header_len < 2 {
            let take = (2 - header_len).min(chunk.len());
            header_bytes[header_len..header_len + take].copy_from_slice(&chunk[..take]);
            header_len += take;
            if header_len == 2 && header_bytes != *b"MZ" {
                return Err(UpdateError::Incomplete);
            }
        }
        file.write_all(chunk)
            .map_err(|e| UpdateError::WriteFailed(io_code(&e)))?;
        hasher.update(chunk);
        downloaded += chunk.len() as u64;
        on_progress(downloaded, total.max(downloaded));
        Ok(())
    });

    if let Err(err) = dl_result {
        drop(file);
        let _ = fs::remove_file(&new_path);
        return Err(err);
    }

    if let Err(e) = file.sync_all() {
        drop(file);
        let _ = fs::remove_file(&new_path);
        return Err(UpdateError::WriteFailed(io_code(&e)));
    }
    drop(file);

    let size_mismatch = release.exe_size.is_some_and(|s| s != downloaded);
    if downloaded < MIN_EXE_BYTES || header_len < 2 || header_bytes != *b"MZ" || size_mismatch {
        let _ = fs::remove_file(&new_path);
        return Err(UpdateError::Incomplete);
    }

    let actual_sha256 = hasher.finalize_hex();
    if !actual_sha256.eq_ignore_ascii_case(expected_sha256) {
        let _ = fs::remove_file(&new_path);
        return Err(UpdateError::ChecksumMismatch);
    }

    swap_exe_files(&current_exe, &new_path, &old_path).map_err(UpdateError::SwapFailed)?;
    Ok(current_exe)
}

/// OS error number only: the text form is localized by Windows, not by our language switch.
pub fn io_code(e: &std::io::Error) -> String {
    match e.raw_os_error() {
        Some(code) => format!("os error {code}"),
        None => format!("{:?}", e.kind()),
    }
}

/// Atomically replace `current_exe` with `new_path`, parking the running binary at `old_path`.
/// Rolls back if the second rename fails so the user is never left without an executable.
fn swap_exe_files(current_exe: &Path, new_path: &Path, old_path: &Path) -> Result<(), String> {
    if old_path.exists() {
        let _ = fs::remove_file(old_path);
    }
    fs::rename(current_exe, old_path).map_err(|e| {
        let _ = fs::remove_file(new_path);
        io_code(&e)
    })?;
    if let Err(e) = fs::rename(new_path, current_exe) {
        let _ = fs::rename(old_path, current_exe);
        let _ = fs::remove_file(new_path);
        return Err(io_code(&e));
    }
    Ok(())
}

/// Remove leftover `.old` / `.new` files from a previous self-update.
/// Zero overhead on normal launches when no leftover files exist.
pub fn cleanup_old_update_files() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(dir) = exe.parent() else {
        return;
    };
    let old_path = dir.join("RustPlayer.exe.old");
    let new_path = dir.join("RustPlayer.exe.new");

    let mut pending = Vec::new();
    for path in [old_path, new_path] {
        if path.exists() && fs::remove_file(&path).is_err() {
            pending.push(path);
        }
    }

    // Immediately after an update restart, the previous process may take ~50-300ms to release
    // its file lock; retry briefly in the background only when a leftover file actually exists.
    if !pending.is_empty() {
        std::thread::spawn(move || {
            for _ in 0..10 {
                std::thread::sleep(std::time::Duration::from_millis(250));
                pending.retain(|p| p.exists() && fs::remove_file(p).is_err());
                if pending.is_empty() {
                    break;
                }
            }
        });
    }
}

/// Open an HTTPS URL in the user's default web browser.
pub fn open_url(url: &str) {
    if !url.starts_with("https://") {
        return;
    }
    imp::open_url_in_browser(url);
}

fn parse_https_url(url: &str) -> Result<(String, u16, String), UpdateError> {
    let rest = url
        .strip_prefix("https://")
        .ok_or(UpdateError::UntrustedUrl)?;
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if authority.is_empty() {
        return Err(UpdateError::UntrustedUrl);
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => {
            let port = p
                .parse::<u16>()
                .map_err(|_| UpdateError::UntrustedUrl)?;
            (h.to_string(), port)
        }
        None => (authority.to_string(), 443),
    };
    Ok((host, port, path.to_string()))
}

// ============================================================================
// Windows Native WinHTTP + ShellExecuteW Implementation (Zero Extra Crates)
// ============================================================================

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    use super::{parse_https_url, UpdateError, CURRENT_VERSION};

    const WINHTTP_ACCESS_TYPE_DEFAULT_PROXY: u32 = 0;
    const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
    const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
    const WINHTTP_FLAG_REFRESH: u32 = 0x0000_0100;
    const WINHTTP_QUERY_CONTENT_LENGTH: u32 = 5;
    const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
    const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;
    const SW_SHOWNORMAL: i32 = 1;

    #[link(name = "winhttp")]
    extern "system" {
        fn WinHttpOpen(
            agent: *const u16,
            access_type: u32,
            proxy: *const u16,
            proxy_bypass: *const u16,
            flags: u32,
        ) -> *mut c_void;
        fn WinHttpSetTimeouts(
            handle: *mut c_void,
            resolve_ms: i32,
            connect_ms: i32,
            send_ms: i32,
            receive_ms: i32,
        ) -> i32;
        fn WinHttpConnect(
            session: *mut c_void,
            server_name: *const u16,
            server_port: u16,
            reserved: u32,
        ) -> *mut c_void;
        fn WinHttpOpenRequest(
            connect: *mut c_void,
            verb: *const u16,
            object_name: *const u16,
            version: *const u16,
            referrer: *const u16,
            accept_types: *const *const u16,
            flags: u32,
        ) -> *mut c_void;
        fn WinHttpSendRequest(
            request: *mut c_void,
            headers: *const u16,
            headers_len: u32,
            optional: *const c_void,
            optional_len: u32,
            total_len: u32,
            context: usize,
        ) -> i32;
        fn WinHttpReceiveResponse(request: *mut c_void, reserved: *mut c_void) -> i32;
        fn WinHttpQueryHeaders(
            request: *mut c_void,
            info_level: u32,
            name: *const u16,
            buffer: *mut c_void,
            buffer_len: *mut u32,
            index: *mut u32,
        ) -> i32;
        fn WinHttpReadData(
            request: *mut c_void,
            buffer: *mut c_void,
            bytes_to_read: u32,
            bytes_read: *mut u32,
        ) -> i32;
        fn WinHttpCloseHandle(handle: *mut c_void) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetLastError() -> u32;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: isize,
            operation: *const u16,
            file: *const u16,
            params: *const u16,
            dir: *const u16,
            show_cmd: i32,
        ) -> isize;
    }

    struct WinHttpHandle(*mut c_void);
    impl Drop for WinHttpHandle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    fn to_wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn open_get_request(
        url: &str,
        extra_headers: &str,
        receive_timeout_ms: i32,
    ) -> Result<(WinHttpHandle, WinHttpHandle, WinHttpHandle, u64), UpdateError> {
        let (host, port, path) = parse_https_url(url)?;
        let ua = to_wide(&format!("RustPlayer/{CURRENT_VERSION}"));
        let w_host = to_wide(&host);
        let w_verb = to_wide("GET");
        let w_path = to_wide(&path);
        let w_headers = to_wide(extra_headers);

        unsafe {
            let mut h_session = WinHttpOpen(
                ua.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                ptr::null(),
                ptr::null(),
                0,
            );
            if h_session.is_null() {
                h_session = WinHttpOpen(
                    ua.as_ptr(),
                    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                    ptr::null(),
                    ptr::null(),
                    0,
                );
            }
            if h_session.is_null() {
                return Err(UpdateError::Network(GetLastError()));
            }
            let session = WinHttpHandle(h_session);
            WinHttpSetTimeouts(session.0, 8_000, 8_000, 10_000, receive_timeout_ms);

            let h_conn = WinHttpConnect(session.0, w_host.as_ptr(), port, 0);
            if h_conn.is_null() {
                return Err(UpdateError::Network(GetLastError()));
            }
            let conn = WinHttpHandle(h_conn);

            let h_req = WinHttpOpenRequest(
                conn.0,
                w_verb.as_ptr(),
                w_path.as_ptr(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                WINHTTP_FLAG_SECURE | WINHTTP_FLAG_REFRESH,
            );
            if h_req.is_null() {
                return Err(UpdateError::Network(GetLastError()));
            }
            let req = WinHttpHandle(h_req);

            let headers_ptr = if extra_headers.is_empty() {
                ptr::null()
            } else {
                w_headers.as_ptr()
            };
            let headers_len = if extra_headers.is_empty() {
                0
            } else {
                u32::MAX
            };

            if WinHttpSendRequest(req.0, headers_ptr, headers_len, ptr::null(), 0, 0, 0) == 0 {
                return Err(UpdateError::Network(GetLastError()));
            }
            if WinHttpReceiveResponse(req.0, ptr::null_mut()) == 0 {
                return Err(UpdateError::Network(GetLastError()));
            }

            let mut status_code: u32 = 0;
            let mut status_len: u32 = std::mem::size_of::<u32>() as u32;
            if WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                ptr::null(),
                &mut status_code as *mut u32 as *mut c_void,
                &mut status_len,
                ptr::null_mut(),
            ) == 0
            {
                return Err(UpdateError::BadResponse);
            }

            if status_code != 200 {
                return Err(match status_code {
                    403 | 429 => UpdateError::RateLimited,
                    404 => UpdateError::NotFound,
                    other => UpdateError::Http(other),
                });
            }

            // Optional Content-Length header
            let mut cl_buf = [0u16; 32];
            let mut cl_bytes: u32 = (cl_buf.len() * 2) as u32;
            let content_len = if WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_CONTENT_LENGTH,
                ptr::null(),
                cl_buf.as_mut_ptr() as *mut c_void,
                &mut cl_bytes,
                ptr::null_mut(),
            ) != 0
            {
                let wchar_count = (cl_bytes as usize) / 2;
                String::from_utf16_lossy(&cl_buf[..wchar_count])
                    .trim_matches('\0')
                    .trim()
                    .parse::<u64>()
                    .unwrap_or(0)
            } else {
                0
            };

            Ok((session, conn, req, content_len))
        }
    }

    pub fn http_get_text(url: &str) -> Result<String, UpdateError> {
        let (_session, _conn, req, _len) = open_get_request(
            url,
            "Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n",
            15_000,
        )?;

        let mut body = Vec::with_capacity(8192);
        let mut buf = [0u8; 8192];
        loop {
            let mut read: u32 = 0;
            let ok = unsafe {
                WinHttpReadData(
                    req.0,
                    buf.as_mut_ptr() as *mut c_void,
                    buf.len() as u32,
                    &mut read,
                )
            };
            if ok == 0 {
                return Err(UpdateError::Interrupted(unsafe { GetLastError() }));
            }
            if read == 0 {
                break;
            }
            body.extend_from_slice(&buf[..read as usize]);
            if body.len() > 2 * 1024 * 1024 {
                return Err(UpdateError::BadResponse);
            }
        }

        String::from_utf8(body).map_err(|_| UpdateError::BadResponse)
    }

    pub fn http_download_stream<F>(
        url: &str,
        fallback_total: u64,
        mut on_chunk: F,
    ) -> Result<(), UpdateError>
    where
        F: FnMut(&[u8], u64) -> Result<(), UpdateError>,
    {
        let (_session, _conn, req, content_len) =
            open_get_request(url, "Accept: application/octet-stream\r\n", 60_000)?;
        let total = if content_len > 0 {
            content_len
        } else {
            fallback_total
        };

        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let mut read: u32 = 0;
            let ok = unsafe {
                WinHttpReadData(
                    req.0,
                    buf.as_mut_ptr() as *mut c_void,
                    buf.len() as u32,
                    &mut read,
                )
            };
            if ok == 0 {
                return Err(UpdateError::Interrupted(unsafe { GetLastError() }));
            }
            if read == 0 {
                break;
            }
            on_chunk(&buf[..read as usize], total)?;
        }
        Ok(())
    }

    pub fn open_url_in_browser(url: &str) {
        let w_open = to_wide("open");
        let w_url = to_wide(url);
        unsafe {
            ShellExecuteW(
                0,
                w_open.as_ptr(),
                w_url.as_ptr(),
                ptr::null(),
                ptr::null(),
                SW_SHOWNORMAL,
            );
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use super::UpdateError;

    pub fn http_get_text(_url: &str) -> Result<String, UpdateError> {
        Err(UpdateError::Unsupported)
    }
    pub fn http_download_stream<F>(
        _url: &str,
        _fallback_total: u64,
        _on_chunk: F,
    ) -> Result<(), UpdateError>
    where
        F: FnMut(&[u8], u64) -> Result<(), UpdateError>,
    {
        Err(UpdateError::Unsupported)
    }
    pub fn open_url_in_browser(_url: &str) {}
}

// ============================================================================
// Pure-Rust Streaming SHA-256 (FIPS 180-4, zero external dependencies)
// ============================================================================

struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256 {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c,
                0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len += data.len() as u64;
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let block: [u8; 64] = data[..64].try_into().unwrap();
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(Self::K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        let vals = [a, b, c, d, e, f, g, h];
        for i in 0..8 {
            self.state[i] = self.state[i].wrapping_add(vals[i]);
        }
    }

    fn finalize_hex(mut self) -> String {
        let bit_len = self.total_len * 8;
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            for b in &mut self.buf[self.buf_len..] {
                *b = 0;
            }
            let block = self.buf;
            self.compress(&block);
            self.buf = [0u8; 64];
            self.buf_len = 0;
        } else {
            for b in &mut self.buf[self.buf_len..56] {
                *b = 0;
            }
        }
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buf;
        self.compress(&block);

        let mut out = String::with_capacity(64);
        for word in self.state {
            use std::fmt::Write;
            let _ = write!(&mut out, "{word:08x}");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_tags_and_prereleases() {
        assert!(is_newer_version("0.4.0", "v0.4.1"));
        assert!(is_newer_version("0.4.0", "0.5.0"));
        assert!(is_newer_version("0.4.0", "v1.0.0"));
        assert!(is_newer_version("0.4.1-beta.1", "v0.4.1"));
        assert!(!is_newer_version("0.4.0", "v0.4.0"));
        assert!(!is_newer_version("0.4.1", "v0.4.0"));
        assert!(!is_newer_version("0.4.1", "v0.4.1-rc1"));
        assert!(!is_newer_version("0.4.0", "invalid-tag"));
    }

    #[test]
    fn sha256_matches_nist_vectors() {
        let h_empty = Sha256::new().finalize_hex();
        assert_eq!(
            h_empty,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );

        let mut h_abc = Sha256::new();
        h_abc.update(b"abc");
        assert_eq!(
            h_abc.finalize_hex(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );

        let mut h_multi = Sha256::new();
        h_multi.update(b"abcdbcdecdefdefgefghfghighijhijk");
        h_multi.update(b"ijkljklmklmnlmnomnopnopq");
        assert_eq!(
            h_multi.finalize_hex(),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn release_json_extracts_exe_asset_and_only_exe_sha256() {
        let zip_hash = "b0ed7a1cd711a40336fb412e4f8e9df02d549097d4af31620e4bea90242900b2";
        let exe_hash = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let sample = format!(
            r####"{{
                "tag_name": "v0.4.1",
                "html_url": "https://github.com/nolozy/rustplayer/releases/tag/v0.4.1",
                "body": "### What's New\n- Auto updater!\n\nZIP SHA-256: `{zip_hash}`\nEXE-SHA-256: `{exe_hash}`",
                "draft": false,
                "prerelease": false,
                "assets": [
                    {{
                        "name": "RustPlayer-v0.4.1-win-x64.zip",
                        "browser_download_url": "https://github.com/nolozy/rustplayer/releases/download/v0.4.1/RustPlayer-v0.4.1-win-x64.zip",
                        "size": 50000000
                    }},
                    {{
                        "name": "RustPlayer.exe",
                        "browser_download_url": "https://github.com/nolozy/rustplayer/releases/download/v0.4.1/RustPlayer.exe",
                        "size": 4800000
                    }}
                ]
            }}"####
        );

        let rel = parse_release_json(&sample).unwrap();
        assert_eq!(rel.tag_name, "v0.4.1");
        assert_eq!(rel.version, "0.4.1");
        assert_eq!(rel.exe_size, Some(4_800_000));
        assert_eq!(rel.exe_sha256.as_deref(), Some(exe_hash));
        assert!(rel
            .exe_download_url
            .as_deref()
            .unwrap()
            .ends_with("/RustPlayer.exe"));

        // ZIP-only body must NOT confuse ZIP SHA-256 with EXE SHA-256
        assert_eq!(extract_exe_sha256(&format!("SHA-256: `{zip_hash}`")), None);
    }

    #[test]
    fn swap_exe_files_replaces_atomically() {
        let dir = std::env::temp_dir().join(format!("rustplayer_swap_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let cur = dir.join("RustPlayer.exe");
        let new = dir.join("RustPlayer.exe.new");
        let old = dir.join("RustPlayer.exe.old");
        fs::write(&cur, b"OLD_BINARY").unwrap();
        fs::write(&new, b"NEW_BINARY").unwrap();

        swap_exe_files(&cur, &new, &old).unwrap();
        assert_eq!(fs::read(&cur).unwrap(), b"NEW_BINARY");
        assert_eq!(fs::read(&old).unwrap(), b"OLD_BINARY");
        assert!(!new.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "hits live GitHub Releases API over WinHTTP"]
    fn live_github_release_check_works() {
        let up_to_date = check_latest_release(CURRENT_VERSION).expect("live check should succeed");
        match up_to_date {
            UpdateCheckOutcome::UpToDate { latest_tag } => {
                assert!(latest_tag.starts_with('v'));
            }
            UpdateCheckOutcome::UpdateAvailable(rel) => {
                assert!(!rel.tag_name.is_empty());
            }
        }

        let simulated = check_latest_release("0.3.9").expect("simulated older check should succeed");
        match simulated {
            UpdateCheckOutcome::UpdateAvailable(rel) => {
                assert!(is_newer_version("0.3.9", &rel.tag_name));
                assert!(rel.html_url.starts_with("https://github.com/nolozy/rustplayer/"));
                let url = rel
                    .exe_download_url
                    .as_deref()
                    .expect("release should expose standalone RustPlayer.exe");
                let expected_hash = rel
                    .exe_sha256
                    .as_deref()
                    .expect("release notes should contain EXE-SHA-256");

                // End-to-end WinHTTP redirect + streaming SHA-256 check against live GitHub asset
                let mut hasher = Sha256::new();
                let mut total_bytes: u64 = 0;
                let mut magic = [0u8; 2];
                let mut magic_len = 0usize;
                imp::http_download_stream(url, rel.exe_size.unwrap_or(0), |chunk, _tot| {
                    if magic_len < 2 {
                        let take = (2 - magic_len).min(chunk.len());
                        magic[magic_len..magic_len + take].copy_from_slice(&chunk[..take]);
                        magic_len += take;
                    }
                    hasher.update(chunk);
                    total_bytes += chunk.len() as u64;
                    Ok(())
                })
                .expect("WinHTTP streaming download across GitHub redirect should succeed");

                assert_eq!(&magic, b"MZ");
                assert!(total_bytes >= MIN_EXE_BYTES);
                assert_eq!(hasher.finalize_hex(), expected_hash);
            }
            other => panic!("expected UpdateAvailable for 0.3.9, got {other:?}"),
        }
    }

    #[test]
    fn error_messages_match_the_selected_language() {
        let all = [
            UpdateError::Network(12007),
            UpdateError::RateLimited,
            UpdateError::NotFound,
            UpdateError::Http(500),
            UpdateError::Interrupted(12030),
            UpdateError::BadResponse,
            UpdateError::NoStableRelease,
            UpdateError::NoExeAsset,
            UpdateError::NoChecksum,
            UpdateError::UntrustedUrl,
            UpdateError::FolderNotWritable("os error 5".into()),
            UpdateError::WriteFailed("os error 112".into()),
            UpdateError::Incomplete,
            UpdateError::ChecksumMismatch,
            UpdateError::SwapFailed("os error 5".into()),
            UpdateError::RelaunchFailed("os error 2".into()),
            UpdateError::Unsupported,
        ];
        for e in &all {
            assert!(e.message(true).is_ascii(), "{e:?} leaks Japanese into English");
            assert!(!e.message(false).is_ascii(), "{e:?} has no Japanese text");
        }
    }

    #[test]
    fn github_asset_digest_is_used_when_notes_have_no_hash() {
        let hash = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let json = |digest: &str| {
            format!(
                r#"{{"tag_name":"v9.9.9","body":"notes","assets":[{{"name":"RustPlayer.exe","browser_download_url":"https://github.com/nolozy/rustplayer/releases/download/v9.9.9/RustPlayer.exe","size":4800000{digest}}}]}}"#
            )
        };
        let with = parse_release_json(&json(&format!(r#","digest":"sha256:{hash}""#))).unwrap();
        assert_eq!(with.exe_sha256.as_deref(), Some(hash));
        let without = parse_release_json(&json("")).unwrap();
        assert_eq!(without.exe_sha256, None);
        // Unverifiable binaries are refused before anything is downloaded.
        assert_eq!(
            download_and_apply_update(&without, |_, _| {}),
            Err(UpdateError::NoChecksum)
        );
    }
}
