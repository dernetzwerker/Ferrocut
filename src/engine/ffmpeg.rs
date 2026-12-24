// ffmpeg/ffprobe argument builders for cutting, frame previews and probing

use crate::fmt::seconds_arg;
use crate::fsx::is_audio_ext;
use std::ffi::{OsStr, OsString};
use std::path::Path;

pub enum Input<'a> {
    Local(&'a Path),
    Remote(&'a str),
}

impl Input<'_> {
    fn whitelist(&self) -> &'static str {
        match self {
            Input::Local(_) => "file",
            Input::Remote(_) => "http,https,tcp,tls,crypto",
        }
    }
    fn arg(&self) -> OsString {
        match self {
            // Forces the file protocol so names like "a:b.mp4" are never parsed as protocols
            Input::Local(p) => {
                let mut s = OsString::from("file:");
                s.push(p.as_os_str());
                s
            }
            Input::Remote(u) => OsString::from(*u),
        }
    }
}

fn file_arg(p: &Path) -> OsString {
    let mut s = OsString::from("file:");
    s.push(p.as_os_str());
    s
}

fn push(a: &mut Vec<OsString>, items: &[&str]) {
    a.extend(items.iter().map(OsString::from));
}

pub fn cut_args(input: &Input, output: &Path, start: f64, end: f64, precise: bool) -> Vec<OsString> {
    let ext = crate::fsx::ext_of(output);
    let audio = is_audio_ext(&ext);
    let duration = (end - start).max(0.05);
    let mut a = Vec::new();
    push(
        &mut a,
        &[
            "-hide_banner",
            "-nostdin",
            "-loglevel",
            "error",
            "-n",
            "-protocol_whitelist",
            input.whitelist(),
        ],
    );
    push(&mut a, &["-ss", &seconds_arg(start), "-i"]);
    a.push(input.arg());
    push(&mut a, &["-t", &seconds_arg(duration)]);
    if audio {
        push(&mut a, &["-map", "0:a:0", "-vn"]);
    } else {
        push(&mut a, &["-map", "0:v:0?", "-map", "0:a?"]);
    }
    // A copied FLAC keeps the length of the original in its header. Encoding it again is lossless.
    if precise || ext == "flac" {
        match (audio, ext.as_str()) {
            (true, "mp3") => push(&mut a, &["-c:a", "libmp3lame", "-q:a", "2"]),
            (true, "opus" | "ogg" | "oga" | "weba") => push(&mut a, &["-c:a", "libopus", "-b:a", "160k"]),
            (true, "flac") => push(&mut a, &["-c:a", "flac"]),
            (true, "wav") => push(&mut a, &["-c:a", "pcm_s16le"]),
            (true, "aiff") => push(&mut a, &["-c:a", "pcm_s16be"]),
            (true, _) => push(&mut a, &["-c:a", "aac", "-b:a", "192k"]),
            (false, "webm") => push(
                &mut a,
                &[
                    "-c:v",
                    "libvpx-vp9",
                    "-crf",
                    "32",
                    "-b:v",
                    "0",
                    "-row-mt",
                    "1",
                    "-deadline",
                    "good",
                    "-cpu-used",
                    "4",
                    "-c:a",
                    "libopus",
                    "-b:a",
                    "160k",
                ],
            ),
            // These containers cannot hold H.264 with AAC
            (false, "mpg" | "mpeg") => push(&mut a, &["-c:v", "mpeg2video", "-q:v", "3", "-c:a", "mp2", "-b:a", "192k"]),
            (false, "ogv") => push(
                &mut a,
                &[
                    "-c:v",
                    "libtheora",
                    "-q:v",
                    "8",
                    "-pix_fmt",
                    "yuv420p",
                    "-c:a",
                    "libopus",
                    "-b:a",
                    "160k",
                ],
            ),
            (false, _) => push(
                &mut a,
                &[
                    "-c:v", "libx264", "-preset", "veryfast", "-crf", "18", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "192k",
                ],
            ),
        }
    } else {
        // MP4 keeps the keyframe pre-roll hidden behind an edit list, so players start at the exact point
        push(&mut a, &["-c", "copy"]);
        if audio {
            // Audio can be cut anywhere: leave out what lies between the seek point and the start
            push(&mut a, &["-copypriorss", "0"]);
        }
    }
    if matches!(ext.as_str(), "mp4" | "m4a" | "mov" | "m4v") {
        push(&mut a, &["-movflags", "+faststart"]);
    }
    if ext == "weba" {
        // FFmpeg does not know this extension
        push(&mut a, &["-f", "webm"]);
    }
    push(&mut a, &["-progress", "pipe:1", "-nostats"]);
    a.push(file_arg(output));
    a
}

pub fn frame_args(input: &Path, at: f64) -> Vec<OsString> {
    let mut a = Vec::new();
    push(
        &mut a,
        &[
            "-hide_banner",
            "-nostdin",
            "-loglevel",
            "error",
            "-protocol_whitelist",
            "file",
            "-ss",
            &seconds_arg(at),
            "-i",
        ],
    );
    a.push(file_arg(input));
    push(
        &mut a,
        // No audio/subtitle/data decoding and the fastest PNG compression: the frame is decoded right away
        &[
            "-an",
            "-sn",
            "-dn",
            "-frames:v",
            "1",
            "-vf",
            "scale=480:-2",
            "-f",
            "image2pipe",
            "-c:v",
            "png",
            "-compression_level",
            "1",
            "pipe:1",
        ],
    );
    a
}

pub fn probe_args(input: &Input) -> Vec<OsString> {
    probe_args_with_headers(input, &[])
}

// Headers come from yt-dlp metadata and are pre-filtered to contain no control characters
pub fn probe_args_with_headers(input: &Input, headers: &[(String, String)]) -> Vec<OsString> {
    let mut a = Vec::new();
    push(
        &mut a,
        &[
            "-v",
            "error",
            "-protocol_whitelist",
            input.whitelist(),
            "-of",
            "json",
            "-show_entries",
            "format=duration:stream=codec_type:stream_disposition=attached_pic",
        ],
    );
    if matches!(input, Input::Remote(_)) && !headers.is_empty() {
        let joined: String = headers.iter().map(|(k, v)| format!("{k}: {v}\r\n")).collect();
        push(&mut a, &["-headers", &joined]);
    }
    a.push(OsStr::new("-i").to_owned());
    a.push(input.arg());
    a
}

#[derive(Clone, Debug, Default)]
pub struct ProbeResult {
    pub duration: Option<f64>,
    pub has_video: bool,
    pub has_audio: bool,
}

pub fn parse_probe(bytes: &[u8]) -> Option<ProbeResult> {
    let v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let duration = v
        .pointer("/format/duration")
        .and_then(|d| d.as_str().and_then(|s| s.parse::<f64>().ok()).or_else(|| d.as_f64()))
        .filter(|d| d.is_finite() && *d > 0.0);
    let streams = v.get("streams").and_then(|s| s.as_array()).map(Vec::as_slice).unwrap_or_default();
    // The cover image of a music file is a video stream, too
    let cover = |s: &serde_json::Value| s.pointer("/disposition/attached_pic").and_then(|a| a.as_u64()) == Some(1);
    let kind = |k: &str| {
        streams
            .iter()
            .any(|s| s.get("codec_type").and_then(|c| c.as_str()) == Some(k) && !cover(s))
    };
    Some(ProbeResult {
        duration,
        has_video: kind("video"),
        has_audio: kind("audio"),
    })
}

// Reads "out_time_us=..." (or the legacy microsecond "out_time_ms") from -progress output
pub fn parse_progress_time(line: &str) -> Option<f64> {
    let v = line.strip_prefix("out_time_us=").or_else(|| line.strip_prefix("out_time_ms="))?;
    v.trim().parse::<i64>().ok().filter(|x| *x >= 0).map(|x| x as f64 / 1_000_000.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn builds_safe_cut_args() {
        let out = PathBuf::from("/tmp/a:b [clip].mp4");
        let input = PathBuf::from("/tmp/-weird:name.mp4");
        let args = cut_args(&Input::Local(&input), &out, 1.0, 3.5, false);
        assert!(args.contains(&OsString::from("file:/tmp/-weird:name.mp4")));
        assert_eq!(args.last().unwrap(), &OsString::from("file:/tmp/a:b [clip].mp4"));
        assert!(args.contains(&OsString::from("-n")));
        let i = args.iter().position(|a| a == "-protocol_whitelist").unwrap();
        assert_eq!(args[i + 1], OsString::from("file"));
    }

    #[test]
    fn fast_audio_cuts_have_the_right_length() {
        use crate::engine::proc;
        let find = |n| crate::tools::find_binary(n, "");
        let (Some(ff), Some(probe)) = (find("ffmpeg"), find("ffprobe")) else {
            eprintln!("ffmpeg not found, skipping");
            return;
        };
        let dir = std::env::temp_dir().join(format!("ferrocut-cut-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (ext, codec) in [("flac", "flac"), ("weba", "libopus"), ("mp3", "libmp3lame")] {
            let source = dir.join(format!("in.{ext}"));
            let format = if ext == "weba" { "webm" } else { ext };
            let made = proc::command(&ff)
                .args([
                    "-v", "error", "-y", "-f", "lavfi", "-i", "sine", "-t", "6", "-c:a", codec, "-f", format,
                ])
                .arg(&source)
                .status()
                .unwrap();
            assert!(made.success());
            let target = dir.join(format!("out.{ext}"));
            let args = cut_args(&Input::Local(&source), &target, 1.0, 3.0, false);
            let done = proc::run_capture(&ff, args, std::time::Duration::from_secs(30), 1 << 20).unwrap();
            let out = proc::run_capture(
                &probe,
                probe_args(&Input::Local(&target)),
                std::time::Duration::from_secs(30),
                1 << 20,
            )
            .unwrap();
            let length = parse_probe(&out.stdout).and_then(|p| p.duration);
            assert!(
                length.is_some_and(|d| (d - 2.0).abs() < 0.1),
                "{ext}: {length:?} {}",
                String::from_utf8_lossy(&done.stderr)
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_probe_output() {
        let p = parse_probe(br#"{"streams":[{"codec_type":"video"},{"codec_type":"audio"}],"format":{"duration":"12.5"}}"#).unwrap();
        assert_eq!(p.duration, Some(12.5));
        assert!(p.has_video && p.has_audio);
        let music = parse_probe(br#"{"streams":[{"codec_type":"audio","disposition":{"attached_pic":0}},{"codec_type":"video","disposition":{"attached_pic":1}}]}"#).unwrap();
        assert!(music.has_audio && !music.has_video, "a cover image is not a video");
        assert_eq!(parse_progress_time("out_time_us=2500000"), Some(2.5));
        assert_eq!(parse_progress_time("out_time_us=N/A"), None);
    }
}
