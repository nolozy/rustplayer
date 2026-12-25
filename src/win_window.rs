//! Native window integration: remembered position across monitors, dark title bar, and
//! reliable "bring to front" (all direct Win32 FFI, no extra crates).

use crate::storage::WindowState;

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicIsize, Ordering};

    use super::WindowState;

    static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);

    const SW_HIDE: u32 = 0;
    const SW_SHOWMAXIMIZED: u32 = 3;
    const SW_SHOWMINIMIZED: u32 = 2;
    const SW_RESTORE: i32 = 9;
    const WPF_RESTORETOMAXIMIZED: u32 = 2;
    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_CAPTION_COLOR: u32 = 35;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct WindowPlacement {
        length: u32,
        flags: u32,
        show_cmd: u32,
        min_pos: Point,
        max_pos: Point,
        normal: Rect,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetWindowPlacement(hwnd: isize, wp: *mut WindowPlacement) -> i32;
        fn SetWindowPlacement(hwnd: isize, wp: *const WindowPlacement) -> i32;
        fn MonitorFromPoint(pt: Point, flags: u32) -> isize;
        fn IsIconic(hwnd: isize) -> i32;
        fn ShowWindowAsync(hwnd: isize, cmd: i32) -> i32;
        fn SetForegroundWindow(hwnd: isize) -> i32;
        fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(hwnd: isize, attr: u32, value: *const c_void, size: u32) -> i32;
    }

    /// For failures that happen before (or instead of) the window.
    pub fn show_start_error(text: &str) {
        const MB_ICONERROR: u32 = 0x10;
        const MB_SETFOREGROUND: u32 = 0x1_0000;
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (text, caption) = (wide(text), wide("RustPlayer"));
        unsafe { MessageBoxW(0, text.as_ptr(), caption.as_ptr(), MB_ICONERROR | MB_SETFOREGROUND) };
    }

    pub fn main_hwnd() -> isize {
        MAIN_HWND.load(Ordering::Relaxed)
    }

    /// Remember the window handle and match the title bar to the app's own dark surface.
    pub fn attach(hwnd: isize) {
        MAIN_HWND.store(hwnd, Ordering::Relaxed);
        let set = |attr: u32, value: u32| unsafe {
            DwmSetWindowAttribute(hwnd, attr, (&value as *const u32).cast(), 4);
        };
        set(DWMWA_USE_IMMERSIVE_DARK_MODE, 1);
        // Windows 11 only (ignored elsewhere): COLORREF 0x00BBGGRR of the dock color #18181B
        set(DWMWA_CAPTION_COLOR, 0x001B_1818);
    }

    /// A strip of the title bar must be on some connected monitor, otherwise the saved position
    /// belongs to a display that is gone and the default placement is the better choice.
    fn title_bar_reachable(s: &WindowState) -> bool {
        let y = s.top + 16;
        [s.left + 60, (s.left + s.right) / 2, s.right - 60]
            .iter()
            .any(|&x| unsafe { MonitorFromPoint(Point { x, y }, 0) != 0 })
    }

    /// Place the still hidden window where it was last time. Returns `false` if not applicable.
    pub fn restore(state: &WindowState, cascade: i32) -> bool {
        let hwnd = main_hwnd();
        let mut s = *state;
        s.left += cascade;
        s.right += cascade;
        s.top += cascade;
        s.bottom += cascade;
        let (w, h) = (s.right - s.left, s.bottom - s.top);
        if hwnd == 0 || !(320..=16384).contains(&w) || !(240..=16384).contains(&h) {
            return false;
        }
        if !title_bar_reachable(&s) {
            return false;
        }
        let wp = WindowPlacement {
            length: std::mem::size_of::<WindowPlacement>() as u32,
            show_cmd: SW_HIDE,
            normal: Rect {
                left: s.left,
                top: s.top,
                right: s.right,
                bottom: s.bottom,
            },
            ..Default::default()
        };
        unsafe {
            // Crossing to a monitor with another scale resizes the window once (WM_DPICHANGED);
            // the second call then lands on the exact saved size.
            SetWindowPlacement(hwnd, &wp);
            SetWindowPlacement(hwnd, &wp) != 0
        }
    }

    pub fn capture() -> Option<WindowState> {
        let hwnd = main_hwnd();
        let mut wp = WindowPlacement {
            length: std::mem::size_of::<WindowPlacement>() as u32,
            ..Default::default()
        };
        if hwnd == 0 || unsafe { GetWindowPlacement(hwnd, &mut wp) } == 0 {
            return None;
        }
        let maximized = wp.show_cmd == SW_SHOWMAXIMIZED
            || (wp.show_cmd == SW_SHOWMINIMIZED && wp.flags & WPF_RESTORETOMAXIMIZED != 0);
        Some(WindowState {
            left: wp.normal.left,
            top: wp.normal.top,
            right: wp.normal.right,
            bottom: wp.normal.bottom,
            maximized,
        })
    }

    /// Un-minimize and focus. Callable from any thread: a minimized window gets no redraws, so
    /// waiting for the UI loop to do this would leave a forwarded video invisible.
    pub fn bring_to_front() {
        let hwnd = main_hwnd();
        if hwnd == 0 {
            return;
        }
        unsafe {
            if IsIconic(hwnd) != 0 {
                ShowWindowAsync(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use super::WindowState;

    pub fn main_hwnd() -> isize {
        0
    }
    pub fn attach(_hwnd: isize) {}
    pub fn restore(_state: &WindowState, _cascade: i32) -> bool {
        false
    }
    pub fn capture() -> Option<WindowState> {
        None
    }
    pub fn bring_to_front() {}
    pub fn show_start_error(text: &str) {
        eprintln!("{text}");
    }
}

pub use imp::{attach, bring_to_front, capture, main_hwnd, restore, show_start_error};

/// Native window handle of an eframe creation context (0 when unavailable).
pub fn hwnd_of(cc: &eframe::CreationContext<'_>) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}

/// Lets background-thread dialogs be owned by (and stay in front of) the player window.
#[cfg(target_os = "windows")]
pub struct DialogParent(pub isize);

#[cfg(target_os = "windows")]
impl raw_window_handle::HasWindowHandle for DialogParent {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        let hwnd = std::num::NonZeroIsize::new(self.0)
            .ok_or(raw_window_handle::HandleError::Unavailable)?;
        let raw = raw_window_handle::Win32WindowHandle::new(hwnd);
        // Safety: the main window outlives every dialog it owns.
        Ok(unsafe { raw_window_handle::WindowHandle::borrow_raw(raw.into()) })
    }
}

#[cfg(target_os = "windows")]
impl raw_window_handle::HasDisplayHandle for DialogParent {
    fn display_handle(
        &self,
    ) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        Ok(raw_window_handle::DisplayHandle::windows())
    }
}
