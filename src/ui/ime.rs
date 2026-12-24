use std::path::Path;

use egui::{Event, ImeEvent};

/// Finalize (commit & close) any active Windows IME composition on the current window.
#[cfg(target_os = "windows")]
pub fn complete_windows_ime_composition() {
    const NI_COMPOSITIONSTR: u32 = 0x0015;
    const CPS_COMPLETE: u32 = 0x0001;

    #[link(name = "user32")]
    extern "system" {
        fn GetFocus() -> isize;
        fn GetActiveWindow() -> isize;
        fn GetForegroundWindow() -> isize;
    }

    #[link(name = "imm32")]
    extern "system" {
        fn ImmGetContext(hwnd: isize) -> isize;
        fn ImmNotifyIME(himc: isize, dw_action: u32, dw_index: u32, dw_value: u32) -> i32;
        fn ImmReleaseContext(hwnd: isize, himc: isize) -> i32;
    }

    unsafe {
        let mut hwnd = GetFocus();
        if hwnd == 0 {
            hwnd = GetActiveWindow();
        }
        if hwnd == 0 {
            hwnd = GetForegroundWindow();
        }
        if hwnd == 0 {
            return;
        }
        let himc = ImmGetContext(hwnd);
        if himc != 0 {
            ImmNotifyIME(himc, NI_COMPOSITIONSTR, CPS_COMPLETE, 0);
            ImmReleaseContext(hwnd, himc);
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn complete_windows_ime_composition() {}

/// Filter out stale `Preedit` / `Commit` events produced asynchronously right after a forced
/// `ImmNotifyIME(CPS_COMPLETE)` so they cannot overwrite or delete a newly clicked cursor/selection.
/// Ends discarding as soon as `ImeEvent::Disabled` (old session closed) or `ImeEvent::Enabled`
/// (fresh composition started) is observed.
pub fn filter_stale_ime_events(events: &mut Vec<Event>, discarding: &mut bool) {
    let mut kept = Vec::with_capacity(events.len());
    for ev in events.drain(..) {
        if *discarding {
            match &ev {
                Event::Ime(ImeEvent::Enabled) => {
                    *discarding = false;
                    kept.push(ev);
                }
                Event::Ime(ImeEvent::Disabled) => {
                    *discarding = false;
                    kept.push(ev);
                }
                Event::Ime(ImeEvent::Preedit(s)) if !s.is_empty() => {
                    *discarding = false;
                    kept.push(ev);
                }
                Event::Ime(ImeEvent::Preedit(_)) | Event::Ime(ImeEvent::Commit(_)) => {
                    // Drop stale empty-preedit / commit events for the old cursor location
                }
                _ => kept.push(ev),
            }
        } else {
            kept.push(ev);
        }
    }
    *events = kept;
}

fn char_idx_to_byte_idx(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(byte_idx, _)| byte_idx)
        .unwrap_or(s.len())
}

/// Insert `[formatted]` directly at the current caret / selection range without forcing a newline.
/// Adds a trailing space only when inserting at the start of a line (and not already followed by whitespace).
pub fn insert_timestamp_at_caret(
    text: &mut String,
    cursor_range: Option<(usize, usize)>,
    formatted: &str,
) -> usize {
    let total_chars = text.chars().count();
    let (a, b) = match cursor_range {
        Some((p, s)) => {
            let lo = p.min(s).min(total_chars);
            let hi = p.max(s).min(total_chars);
            (lo, hi)
        }
        None => (total_chars, total_chars),
    };

    let byte_a = char_idx_to_byte_idx(text, a);
    let byte_b = char_idx_to_byte_idx(text, b);

    let at_line_start = a == 0 || text[..byte_a].ends_with('\n');
    let next_is_ws = text[byte_b..]
        .chars()
        .next()
        .is_some_and(|c| c == ' ' || c == '\t' || c == '　');

    let snippet = if at_line_start && !next_is_ws {
        format!("[{formatted}] ")
    } else {
        format!("[{formatted}]")
    };

    text.replace_range(byte_a..byte_b, &snippet);
    a + snippet.chars().count()
}

pub fn format_prompt_for_copy(video_path: Option<&Path>, text: &str) -> String {
    match video_path {
        Some(path) => format!("{}\n{text}", path.display()),
        None => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_copy_includes_video_path_on_first_line() {
        let p = Path::new(r"D:\video\sample.mp4");
        assert_eq!(
            format_prompt_for_copy(Some(p), "[00:12.34] カット編集"),
            "D:\\video\\sample.mp4\n[00:12.34] カット編集"
        );
        assert_eq!(format_prompt_for_copy(None, "メモのみ"), "メモのみ");
    }

    #[test]
    fn insert_timestamp_inline_without_forced_newline() {
        // 1. Empty text -> line start gets trailing space
        let mut s = String::new();
        let c = insert_timestamp_at_caret(&mut s, Some((0, 0)), "01:24.50");
        assert_eq!(s, "[01:24.50] ");
        assert_eq!(c, 11);

        // 2. Typing mid-sentence at end of Japanese text -> inserts inline without newline
        let mut s = "ここは".to_string();
        let c = insert_timestamp_at_caret(&mut s, Some((3, 3)), "01:24.50");
        assert_eq!(s, "ここは[01:24.50]");
        assert_eq!(c, 13);

        // 3. Caret in the middle of Japanese text -> inserts right at caret
        let mut s = "前半後半".to_string();
        let c = insert_timestamp_at_caret(&mut s, Some((2, 2)), "00:05.00");
        assert_eq!(s, "前半[00:05.00]後半");
        assert_eq!(c, 12);

        // 4. Selection replacement (reversed range works too)
        let mut s = "ここはXXXからカット".to_string();
        let c = insert_timestamp_at_caret(&mut s, Some((6, 3)), "02:10.00");
        assert_eq!(s, "ここは[02:10.00]からカット");
        assert_eq!(c, 13);

        // 5. After newline -> line start gets trailing space
        let mut s = "1行目\n".to_string();
        let c = insert_timestamp_at_caret(&mut s, Some((4, 4)), "03:00.00");
        assert_eq!(s, "1行目\n[03:00.00] ");
        assert_eq!(c, 15);
    }

    #[test]
    fn stale_ime_events_are_dropped_until_disabled_or_new_enabled() {
        // Case 1: Stale Preedit("") + Commit("テスト") dropped; Disabled ends discard; subsequent new composition kept
        let mut events = vec![
            Event::Ime(ImeEvent::Preedit(String::new())),
            Event::Ime(ImeEvent::Commit("テスト".into())),
            Event::Ime(ImeEvent::Disabled),
            Event::Ime(ImeEvent::Enabled),
            Event::Ime(ImeEvent::Preedit("あ".into())),
        ];
        let mut discarding = true;
        filter_stale_ime_events(&mut events, &mut discarding);
        assert!(!discarding);
        assert_eq!(events.len(), 3);
        assert!(matches!(events[0], Event::Ime(ImeEvent::Disabled)));
        assert!(matches!(events[1], Event::Ime(ImeEvent::Enabled)));
        assert!(matches!(&events[2], Event::Ime(ImeEvent::Preedit(s)) if s == "あ"));

        // Case 2: If fresh Enabled arrives immediately without Disabled, stop discarding & preserve it
        let mut events2 = vec![
            Event::Ime(ImeEvent::Preedit(String::new())),
            Event::Ime(ImeEvent::Enabled),
            Event::Ime(ImeEvent::Preedit("新".into())),
        ];
        let mut discarding2 = true;
        filter_stale_ime_events(&mut events2, &mut discarding2);
        assert!(!discarding2);
        assert_eq!(events2.len(), 2);
        assert!(matches!(events2[0], Event::Ime(ImeEvent::Enabled)));
        assert!(matches!(&events2[1], Event::Ime(ImeEvent::Preedit(s)) if s == "新"));
    }
}
