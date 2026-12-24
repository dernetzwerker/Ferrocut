// Filesystem helpers: safe file names and collision-free output paths

use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4",
    "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

pub fn sanitize_component(input: &str, max_bytes: usize) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        let mapped = match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => continue,
            c => c,
        };
        out.push(mapped);
    }
    let mut out = out.trim().trim_matches('.').trim().to_string();
    if out.is_empty() {
        out = "download".into();
    }
    let upper = out.split('.').next().unwrap_or("").to_ascii_uppercase();
    if RESERVED.contains(&upper.as_str()) {
        out.insert(0, '_');
    }
    truncate_bytes(&out, max_bytes)
}

fn truncate_bytes(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    // Windows silently drops trailing dots and spaces, so a cut name must not end in one
    s[..end].trim_end_matches([' ', '.']).to_string()
}

// Splits a file name into a sanitized stem and a short alphanumeric extension
pub fn split_name(name: &str) -> (String, String) {
    // The stem is shortened below; cutting the whole name first would lose the extension of long names
    let clean = sanitize_component(name, usize::MAX);
    match clean.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && (1..=5).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric()) => {
            (sanitize_component(stem, 180), ext.to_ascii_lowercase())
        }
        _ => (sanitize_component(&clean, 180), String::new()),
    }
}

fn candidate(dir: &Path, stem: &str, ext: &str, n: u32) -> PathBuf {
    let base = if n == 0 { stem.to_string() } else { format!("{stem} ({n})") };
    if ext.is_empty() {
        dir.join(base)
    } else {
        dir.join(format!("{base}.{ext}"))
    }
}

// Returns a path that does not exist yet (used where the writer refuses to overwrite, e.g. ffmpeg -n)
pub fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    for n in 0..10_000 {
        let p = candidate(dir, stem, ext, n);
        if !p.exists() && !part_path(&p).exists() {
            return p;
        }
    }
    candidate(dir, &format!("{stem} {}", std::process::id()), ext, 0)
}

// Atomically reserves a new file; never follows or truncates an existing path
pub fn reserve_unique(dir: &Path, stem: &str, ext: &str) -> io::Result<(PathBuf, File)> {
    for n in 0..10_000 {
        let p = candidate(dir, stem, ext, n);
        if part_path(&p).exists() {
            continue;
        }
        match OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(f) => return Ok((p, f)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists, "no free file name"))
}

pub fn create_new(path: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

pub fn part_path(p: &Path) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

// Builds "<stem> [clip 1m05s-2m10s].<ext>" next to the source file
pub fn clip_target(src: &Path, start: f64, end: f64, ext_override: Option<&str>) -> PathBuf {
    let dir = src.parent().map(Path::to_path_buf).unwrap_or_default();
    let stem = src
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "clip".into());
    let ext = ext_override
        .map(str::to_string)
        .or_else(|| src.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()))
        .unwrap_or_else(|| "mp4".into());
    let label = format!(
        "{} [clip {}-{}]",
        truncate_bytes(&sanitize_component(&stem, 200), 160),
        crate::fmt::format_compact(start),
        crate::fmt::format_compact(end)
    );
    unique_path(&dir, &label, &ext)
}

pub fn is_audio_ext(ext: &str) -> bool {
    matches!(
        ext,
        "mp3" | "m4a" | "aac" | "opus" | "ogg" | "oga" | "flac" | "wav" | "weba" | "mka" | "alac" | "aiff"
    )
}

pub fn is_media_ext(ext: &str) -> bool {
    is_audio_ext(ext)
        || matches!(
            ext,
            "mp4" | "m4v" | "mkv" | "webm" | "mov" | "avi" | "flv" | "wmv" | "mpg" | "mpeg" | "ts" | "m2ts" | "3gp" | "ogv"
        )
}

pub fn ext_of(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_hostile_names() {
        assert_eq!(sanitize_component("../../etc/passwd", 100), "_.._etc_passwd");
        assert_eq!(sanitize_component("..", 100), "download");
        assert_eq!(sanitize_component("CON.txt", 100), "_CON.txt");
        assert_eq!(sanitize_component("a\u{0}b\r\nc", 100), "abc");
        assert_eq!(sanitize_component("C:\\Windows\\x", 100), "C__Windows_x");
        assert!(sanitize_component(&"ä".repeat(200), 51).len() <= 51);
    }

    #[test]
    fn splits_names() {
        assert_eq!(split_name("video.final.MP4"), ("video.final".into(), "mp4".into()));
        assert_eq!(split_name("noext"), ("noext".into(), String::new()));
        assert_eq!(split_name(".hidden"), ("hidden".into(), String::new()));
        let (stem, ext) = split_name(&format!("{}.webm", "a".repeat(400)));
        assert_eq!((stem.len(), ext.as_str()), (180, "webm"));
    }

    #[test]
    fn reserves_without_overwrite() {
        let dir = std::env::temp_dir().join(format!("ferrocut-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, _) = reserve_unique(&dir, "x", "mp4").unwrap();
        let (b, _) = reserve_unique(&dir, "x", "mp4").unwrap();
        assert_ne!(a, b);
        assert!(b.to_string_lossy().ends_with("x (1).mp4"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
