use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TimestampFormat {
    /// 00:12.45 (minutes:seconds.centiseconds)
    #[default]
    MmSsCentis,
    /// 00:12 (minutes:seconds)
    MmSs,
    /// 00:00:12.45 (hours:minutes:seconds.centiseconds)
    HhMmSsCentis,
    /// 12.45s (raw seconds)
    Seconds,
}

impl TimestampFormat {
    pub const ALL: [TimestampFormat; 4] = [
        TimestampFormat::MmSsCentis,
        TimestampFormat::MmSs,
        TimestampFormat::HhMmSsCentis,
        TimestampFormat::Seconds,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TimestampFormat::MmSsCentis => "00:12.34",
            TimestampFormat::MmSs => "00:12",
            TimestampFormat::HhMmSsCentis => "00:00:12.34",
            TimestampFormat::Seconds => "12.34s",
        }
    }

    pub fn format(self, seconds: f64) -> String {
        let secs = seconds.max(0.0);
        let total_centis = (secs * 100.0).round() as u64;
        let centis = total_centis % 100;
        let total_secs = total_centis / 100;
        let s = total_secs % 60;
        let total_mins = total_secs / 60;
        let m = total_mins % 60;
        let h = total_mins / 60;

        match self {
            TimestampFormat::MmSsCentis => {
                if h > 0 {
                    format!("{h:02}:{m:02}:{s:02}.{centis:02}")
                } else {
                    format!("{total_mins:02}:{s:02}.{centis:02}")
                }
            }
            TimestampFormat::MmSs => {
                if h > 0 {
                    format!("{h:02}:{m:02}:{s:02}")
                } else {
                    format!("{total_mins:02}:{s:02}")
                }
            }
            TimestampFormat::HhMmSsCentis => format!("{h:02}:{m:02}:{s:02}.{centis:02}"),
            TimestampFormat::Seconds => format!("{secs:.2}s"),
        }
    }
}

/// Clean media-player seekbar timestamp (`MM:SS` or `H:MM:SS` when duration >= 1 hour).
/// Passing `show_hours = duration >= 3600.0` keeps left and right labels visually aligned!
pub fn format_seekbar_time(seconds: f64, show_hours: bool) -> String {
    let total_secs = seconds.max(0.0).floor() as u64;
    let s = total_secs % 60;
    let total_mins = total_secs / 60;
    let m = total_mins % 60;
    let h = total_mins / 60;
    if show_hours || h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PromptMarker {
    pub time_sec: f64,
    pub label: String,
    pub snippet: String,
}

/// Parse bracketed timestamps from prompt text into sorted timeline markers.
/// Supports `[MM:SS]`, `[MM:SS.cc]`, `[H:MM:SS]`, `[H:MM:SS.cc]`, and `[12.34s]`.
pub fn parse_prompt_markers(text: &str) -> Vec<PromptMarker> {
    let mut markers = Vec::new();

    for line in text.lines() {
        let mut scan = line;
        while let Some(open) = scan.find('[') {
            let after_open = &scan[open + 1..];
            let Some(close) = after_open.find(']') else {
                break;
            };
            let token = after_open[..close].trim();
            if let Some(sec) = parse_timestamp_token(token) {
                let cleaned_line = strip_timestamp_brackets(line);
                let snippet: String = cleaned_line.chars().take(60).collect();
                markers.push(PromptMarker {
                    time_sec: sec,
                    label: token.to_string(),
                    snippet,
                });
            }
            scan = &after_open[close + 1..];
        }
    }

    markers.sort_by(|a, b| a.time_sec.total_cmp(&b.time_sec));
    let mut deduped: Vec<PromptMarker> = Vec::with_capacity(markers.len());
    for m in markers {
        if let Some(last) = deduped.last() {
            if (m.time_sec - last.time_sec).abs() < 0.05 {
                continue;
            }
        }
        deduped.push(m);
    }
    deduped
}

fn parse_timestamp_token(token: &str) -> Option<f64> {
    if token.is_empty() {
        return None;
    }
    if let Some(secs_str) = token.strip_suffix('s') {
        let v: f64 = secs_str.parse().ok()?;
        if v.is_finite() && v >= 0.0 {
            return Some(v);
        }
        return None;
    }

    let parts: Vec<&str> = token.split(':').collect();
    match parts.as_slice() {
        [m_str, s_str] => {
            if m_str.is_empty() || m_str.len() > 3 || !m_str.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let mins: u64 = m_str.parse().ok()?;
            let secs = parse_seconds_part(s_str)?;
            Some(mins as f64 * 60.0 + secs)
        }
        [h_str, m_str, s_str] => {
            if h_str.is_empty()
                || h_str.len() > 3
                || !h_str.bytes().all(|b| b.is_ascii_digit())
                || m_str.len() != 2
                || !m_str.bytes().all(|b| b.is_ascii_digit())
            {
                return None;
            }
            let hours: u64 = h_str.parse().ok()?;
            let mins: u64 = m_str.parse().ok()?;
            if mins >= 60 {
                return None;
            }
            let secs = parse_seconds_part(s_str)?;
            Some(hours as f64 * 3600.0 + mins as f64 * 60.0 + secs)
        }
        _ => None,
    }
}

fn parse_seconds_part(s: &str) -> Option<f64> {
    let (whole, frac) = match s.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (s, None),
    };
    if whole.len() != 2 || !whole.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let whole_val: u64 = whole.parse().ok()?;
    if whole_val >= 60 {
        return None;
    }
    let frac_val = match frac {
        Some(f) if !f.is_empty() && f.len() <= 3 && f.bytes().all(|b| b.is_ascii_digit()) => {
            let v: f64 = f.parse().ok()?;
            v / 10f64.powi(f.len() as i32)
        }
        Some(_) => return None,
        None => 0.0,
    };
    Some(whole_val as f64 + frac_val)
}

fn strip_timestamp_brackets(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut scan = line;
    while let Some(open) = scan.find('[') {
        out.push_str(&scan[..open]);
        let after_open = &scan[open + 1..];
        if let Some(close) = after_open.find(']') {
            let token = after_open[..close].trim();
            if parse_timestamp_token(token).is_none() {
                out.push('[');
                out.push_str(&after_open[..=close]);
            }
            scan = &after_open[close + 1..];
        } else {
            out.push('[');
            scan = after_open;
        }
    }
    out.push_str(scan);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_timestamp_formats() {
        assert_eq!(TimestampFormat::MmSsCentis.format(12.456), "00:12.46");
        assert_eq!(TimestampFormat::MmSs.format(75.2), "01:15");
        assert_eq!(TimestampFormat::HhMmSsCentis.format(3661.5), "01:01:01.50");
        assert_eq!(TimestampFormat::Seconds.format(9.5), "9.50s");
    }

    #[test]
    fn test_seekbar_time_over_one_hour() {
        assert_eq!(format_seekbar_time(12.0, false), "00:12");
        assert_eq!(format_seekbar_time(12.0, true), "0:00:12");
        assert_eq!(format_seekbar_time(3661.0, true), "1:01:01");
        assert_eq!(format_seekbar_time(36000.0, true), "10:00:00");
    }

    #[test]
    fn parse_prompt_markers_extracts_all_formats_and_ignores_invalid() {
        let text = "\
[01:24.50] ズーム演出を入れる
ここは[00:10]からカットして[12.50s]でフェード
[01:02:03.25] ボス戦開始
[invalid] [99:99] [01:24.52] 重複はまとめる
";
        let markers = parse_prompt_markers(text);
        assert_eq!(markers.len(), 4);
        assert!((markers[0].time_sec - 10.0).abs() < 0.01);
        assert!((markers[1].time_sec - 12.5).abs() < 0.01);
        assert!((markers[2].time_sec - 84.5).abs() < 0.01);
        assert_eq!(markers[2].snippet, "ズーム演出を入れる");
        assert!((markers[3].time_sec - 3723.25).abs() < 0.01);
        assert_eq!(markers[3].snippet, "ボス戦開始");
    }
}
