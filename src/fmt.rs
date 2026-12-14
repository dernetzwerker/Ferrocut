// Formatting and parsing helpers for times, sizes and speeds

const MAX_SECONDS: f64 = 100.0 * 24.0 * 3600.0;

pub fn parse_time(input: &str) -> Option<f64> {
    let s = input.trim().replace(',', ".");
    if s.is_empty() || s.len() > 32 {
        return None;
    }
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    let mut total = 0.0f64;
    for (i, part) in parts.iter().enumerate() {
        let is_last = i == parts.len() - 1;
        if part.is_empty() || !part.chars().all(|c| c.is_ascii_digit() || (is_last && c == '.')) {
            return None;
        }
        let v: f64 = part.parse().ok()?;
        if !is_last && v.fract() != 0.0 {
            return None;
        }
        if i > 0 && v >= 60.0 {
            return None;
        }
        total = total * 60.0 + v;
    }
    (total.is_finite() && total <= MAX_SECONDS).then_some(total)
}

pub fn format_time(secs: f64, millis: bool) -> String {
    let secs = if secs.is_finite() { secs.max(0.0) } else { 0.0 };
    let total_ms = (secs * 1000.0).round() as u64;
    let h = total_ms / 3_600_000;
    let m = (total_ms / 60_000) % 60;
    let s = (total_ms / 1000) % 60;
    let ms = total_ms % 1000;
    match (h > 0, millis) {
        (true, true) => format!("{h}:{m:02}:{s:02}.{ms:03}"),
        (true, false) => format!("{h}:{m:02}:{s:02}"),
        (false, true) => format!("{m:02}:{s:02}.{ms:03}"),
        (false, false) => format!("{m}:{s:02}"),
    }
}

// Filename-safe timestamp, e.g. 1h02m03s or 2m05.5s
pub fn format_compact(secs: f64) -> String {
    let secs = if secs.is_finite() { secs.max(0.0) } else { 0.0 };
    let tenths = (secs * 10.0).round() as u64;
    let h = tenths / 36_000;
    let m = (tenths / 600) % 60;
    let s = (tenths / 10) % 60;
    let t = tenths % 10;
    let sec = if t > 0 { format!("{s:02}.{t}s") } else { format!("{s:02}s") };
    if h > 0 { format!("{h}h{m:02}m{sec}") } else { format!("{m}m{sec}") }
}

// Plain seconds with millisecond precision for ffmpeg and yt-dlp
pub fn seconds_arg(secs: f64) -> String {
    format!("{:.3}", secs.max(0.0))
}

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut unit = 0;
    while v >= 1024.0 && unit < UNITS.len() - 1 {
        v /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else if v >= 100.0 {
        format!("{v:.0} {}", UNITS[unit])
    } else {
        format!("{v:.1} {}", UNITS[unit])
    }
}

pub fn format_speed(bytes_per_sec: f64) -> String {
    if !bytes_per_sec.is_finite() || bytes_per_sec <= 0.0 {
        return "–".into();
    }
    format!("{}/s", format_bytes(bytes_per_sec as u64))
}

pub fn format_eta(secs: u64) -> String {
    format_time(secs as f64, false)
}

// Strips control characters and limits length for display of untrusted text
pub fn clean_display(s: &str, max_chars: usize) -> String {
    let cleaned: String = s.chars().filter(|c| !c.is_control()).collect();
    let trimmed = cleaned.trim();
    if trimmed.chars().count() > max_chars {
        let mut out: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_times() {
        assert_eq!(parse_time("90"), Some(90.0));
        assert_eq!(parse_time("1:30"), Some(90.0));
        assert_eq!(parse_time("01:02:03.5"), Some(3723.5));
        assert_eq!(parse_time("0:05,25"), Some(5.25));
        assert_eq!(parse_time("1:60"), None);
        assert_eq!(parse_time("-5"), None);
        assert_eq!(parse_time("1.5:00"), None);
        assert_eq!(parse_time("1:2:3:4"), None);
        assert_eq!(parse_time("abc"), None);
        assert_eq!(parse_time(""), None);
        assert_eq!(parse_time("NaN"), None);
        assert_eq!(parse_time("99999999999"), None);
    }

    #[test]
    fn formats_times() {
        assert_eq!(format_time(3723.5, true), "1:02:03.500");
        assert_eq!(format_time(65.0, false), "1:05");
        assert_eq!(format_compact(125.5), "2m05.5s");
        assert_eq!(format_compact(3600.0), "1h00m00s");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(seconds_arg(1.23456), "1.235");
    }

    #[test]
    fn cleans_display_text() {
        assert_eq!(clean_display("a\u{0}b\nc", 10), "abc");
        assert_eq!(clean_display("abcdef", 4), "abc…");
    }
}
