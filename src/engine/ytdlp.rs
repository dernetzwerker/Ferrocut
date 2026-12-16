// yt-dlp command construction, progress protocol and error classification

use crate::fmt::{format_compact, seconds_arg};
use crate::settings::{AntiBot, AudioFormat, CookieSource, Quality, VideoContainer, validate_proxy};
use crate::tools::ToolStatus;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub const PROGRESS_TPL: &str = "--progress-template=download:FCP|%(progress.status)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s|%(progress.fragment_index)s|%(progress.fragment_count)s|%(info.playlist_index)s|%(info.n_entries)s";
pub const POSTPROC_TPL: &str = "--progress-template=postprocess:FCPP|%(progress.status)s|%(progress.postprocessor)s";
pub const PRINT_FILE: &str = "--print=after_move:FCFILE|%(filepath)s";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shield {
    pub level: u8,
    pub cookies: bool,
}

fn opt(name: &str, value: impl Into<OsString>) -> OsString {
    let mut s = OsString::from(format!("--{name}="));
    s.push(value.into());
    s
}

// Metadata probes issue only a handful of requests, so the standard shield skips request pacing
// there; it added 0.5 s per request (several seconds on YouTube) before any preview appeared.
// Downloads and the strong shield keep full pacing.
pub fn probe_common_args(tools: &ToolStatus, ab: &AntiBot, shield: Shield) -> Vec<OsString> {
    let mut a = common_args(tools, ab, shield);
    if shield.level <= 1 {
        a.retain(|x| !x.to_string_lossy().starts_with("--sleep-requests=") && !x.to_string_lossy().starts_with("--concurrent-fragments="));
    }
    a
}

pub fn common_args(tools: &ToolStatus, ab: &AntiBot, shield: Shield) -> Vec<OsString> {
    let mut a: Vec<OsString> = ["--ignore-config", "--no-color", "--encoding=utf-8", "--socket-timeout=30"]
        .map(OsString::from)
        .to_vec();
    if let Some((name, path)) = &tools.js_runtime {
        let mut v = OsString::from(format!("{name}:"));
        v.push(path);
        a.push(opt("js-runtimes", v));
    }
    if let Some(ff) = &tools.ffmpeg.path {
        a.push(opt("ffmpeg-location", ff));
    }
    a.extend(["--retries=10", "--fragment-retries=10"].map(OsString::from));
    match shield.level {
        0 => a.push("--concurrent-fragments=4".into()),
        1 => a.extend(
            [
                "--sleep-requests=0.5",
                "--retry-sleep=http:exp=1:30",
                "--retry-sleep=fragment:exp=1:30",
                "--extractor-retries=3",
                "--concurrent-fragments=3",
            ]
            .map(OsString::from),
        ),
        _ => {
            a.extend(
                [
                    "--sleep-requests=2",
                    "--sleep-interval=3",
                    "--max-sleep-interval=8",
                    "--retry-sleep=http:exp=2:60",
                    "--retry-sleep=fragment:exp=2:60",
                    "--extractor-retries=5",
                    "--concurrent-fragments=1",
                ]
                .map(OsString::from),
            );
            if ab.impersonate && tools.impersonate {
                a.push("--impersonate=".into());
            }
        }
    }
    if shield.cookies {
        match &ab.cookies {
            CookieSource::Browser { browser, profile } => {
                let spec = if profile.is_empty() {
                    browser.id().to_string()
                } else {
                    format!("{}:{}", browser.id(), profile)
                };
                a.push(opt("cookies-from-browser", spec));
            }
            CookieSource::File(p) if p.is_file() => a.push(opt("cookies", p)),
            _ => {}
        }
    }
    if let Ok(Some(proxy)) = validate_proxy(&ab.proxy) {
        a.push(opt("proxy", proxy));
    }
    let ea = ab.extractor_args.trim();
    if !ea.is_empty() {
        a.push(opt("extractor-args", ea));
    }
    a
}

pub fn probe_args(url: &str) -> Vec<OsString> {
    let mut a: Vec<OsString> = ["--dump-single-json", "--no-playlist", "--flat-playlist", "--skip-download"]
        .map(OsString::from)
        .to_vec();
    a.push("--".into());
    a.push(url.into());
    a
}

#[derive(Clone, Debug)]
pub struct DownloadPlan {
    pub url: String,
    pub quality: Quality,
    pub container: VideoContainer,
    pub audio: AudioFormat,
    pub compat: bool,
    pub embed_metadata: bool,
    pub out_dir: PathBuf,
    pub section: Option<(f64, f64, bool)>,
    pub playlist: bool,
    pub with_id: bool,
}

fn video_format(q: Quality, c: VideoContainer) -> String {
    let cap = match q {
        Quality::MaxHeight(h) => format!("[height<={h}]"),
        _ => String::new(),
    };
    match c {
        VideoContainer::Webm => {
            format!("bv*[ext=webm]{cap}+ba[ext=webm]/bv*{cap}+ba/b{cap}/bv*+ba/b")
        }
        _ => format!("bv*{cap}+ba/b{cap}/bv*+ba/b"),
    }
}

pub fn output_template(plan: &DownloadPlan) -> String {
    let id = if plan.with_id { " [%(id)s]" } else { "" };
    let clip = match plan.section {
        Some((s, e, _)) => format!(" [clip {}-{}]", format_compact(s), format_compact(e)),
        None => String::new(),
    };
    let name = format!("%(title).150B{id}{clip}.%(ext)s");
    if plan.playlist {
        format!("%(playlist_title,playlist_id|Playlist).100B/%(playlist_index)03d - {name}")
    } else {
        name
    }
}

pub fn download_args(plan: &DownloadPlan) -> Vec<OsString> {
    let mut a: Vec<OsString> = [
        "--newline",
        "--progress",
        PROGRESS_TPL,
        POSTPROC_TPL,
        PRINT_FILE,
        "--windows-filenames",
        "--no-mtime",
    ]
    .map(OsString::from)
    .to_vec();
    a.push(opt("paths", &plan.out_dir));
    a.push(opt("output", output_template(plan)));
    a.push(if plan.playlist {
        "--yes-playlist".into()
    } else {
        "--no-playlist".into()
    });
    if plan.embed_metadata {
        a.push("--embed-metadata".into());
    }
    match plan.quality {
        Quality::Audio => {
            a.extend(["--format=ba/b", "--extract-audio", "--audio-quality=0"].map(OsString::from));
            if let Some(f) = plan.audio.ytdlp_name() {
                a.push(opt("audio-format", f));
            }
        }
        q => {
            a.push(opt("format", video_format(q, plan.container)));
            let merge = match plan.container {
                VideoContainer::Webm => "webm/mkv",
                c => c.ext(),
            };
            a.push(opt("merge-output-format", merge));
            if plan.compat {
                a.push("--format-sort=vcodec:h264,res,acodec:m4a".into());
            } else if plan.container == VideoContainer::Mp4 {
                a.push("--format-sort=res,ext:mp4:m4a".into());
            }
        }
    }
    if let Some((s, e, precise)) = plan.section {
        a.push(opt("download-sections", format!("*{}-{}", seconds_arg(s), seconds_arg(e))));
        if precise {
            a.push("--force-keyframes-at-cuts".into());
        }
    }
    a.push("--".into());
    a.push(plan.url.clone().into());
    a
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProgressLine {
    pub finished: bool,
    pub downloaded: Option<u64>,
    pub total: Option<u64>,
    pub speed: Option<f64>,
    pub eta: Option<u64>,
    pub fragments: Option<(u32, u32)>,
    pub item: Option<(u32, u32)>,
}

fn field<T: std::str::FromStr>(s: Option<&str>) -> Option<T> {
    s.filter(|v| *v != "NA" && !v.is_empty()).and_then(|v| v.parse().ok())
}

fn float_u64(s: Option<&str>) -> Option<u64> {
    field::<f64>(s).filter(|v| v.is_finite() && *v >= 0.0).map(|v| v as u64)
}

pub fn parse_progress(line: &str) -> Option<ProgressLine> {
    let rest = line.strip_prefix("FCP|")?;
    let mut it = rest.split('|');
    let status = it.next()?;
    let downloaded = float_u64(it.next());
    let total = float_u64(it.next());
    let estimate = float_u64(it.next());
    let speed = field::<f64>(it.next()).filter(|v| v.is_finite() && *v >= 0.0);
    let eta = float_u64(it.next());
    let fi = float_u64(it.next());
    let fc = float_u64(it.next());
    let pi = float_u64(it.next());
    let pc = float_u64(it.next());
    Some(ProgressLine {
        finished: status == "finished",
        downloaded,
        total: total.or(estimate).filter(|t| *t > 0),
        speed,
        eta,
        fragments: fi.zip(fc).filter(|(_, c)| *c > 0).map(|(i, c)| (i as u32, c as u32)),
        item: pi.zip(pc).filter(|(_, c)| *c > 0).map(|(i, c)| (i as u32, c as u32)),
    })
}

impl ProgressLine {
    pub fn fraction(&self) -> Option<f32> {
        if self.finished {
            return Some(1.0);
        }
        if let (Some(d), Some(t)) = (self.downloaded, self.total) {
            return Some((d as f64 / t as f64).clamp(0.0, 1.0) as f32);
        }
        self.fragments.map(|(i, c)| (i as f32 / c as f32).clamp(0.0, 1.0))
    }
}

pub fn parse_postprocess(line: &str) -> Option<(bool, String)> {
    let rest = line.strip_prefix("FCPP|")?;
    let (status, pp) = rest.split_once('|')?;
    Some((status == "started", pp.chars().take(40).collect()))
}

// Accepts only existing files inside the chosen output folder
pub fn parse_file_line(line: &str, out_dir: &Path) -> Option<PathBuf> {
    let raw = line.strip_prefix("FCFILE|")?;
    let p = PathBuf::from(raw);
    let real = p.canonicalize().ok()?;
    let base = out_dir.canonicalize().ok()?;
    (real.starts_with(&base) && real.is_file()).then_some(real)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    BotCheck,
    RateLimited,
    Forbidden,
    LoginRequired,
    GeoBlocked,
    Drm,
    Unsupported,
    Unavailable,
    Network,
    ToolMissing,
    FfmpegMissing,
    NoSpace,
    Other,
}

impl ErrorKind {
    pub fn escalatable(self) -> bool {
        matches!(self, Self::BotCheck | Self::RateLimited | Self::Forbidden | Self::LoginRequired)
    }
}

pub fn classify(lines: &[String]) -> (ErrorKind, String) {
    let errors: Vec<&String> = lines.iter().filter(|l| l.starts_with("ERROR")).collect();
    let pool: Vec<&String> = if errors.is_empty() { lines.iter().collect() } else { errors };
    let text = pool.iter().map(|l| l.to_lowercase()).collect::<Vec<_>>().join("\n");
    let has = |needles: &[&str]| needles.iter().any(|n| text.contains(n));
    let kind = if has(&["not a bot", "sign in to confirm"]) {
        ErrorKind::BotCheck
    } else if has(&["http error 429", "too many requests", "rate-limit", "rate limit", "try again later"]) {
        ErrorKind::RateLimited
    } else if has(&["drm protected", "is drm", "drm-protected"]) {
        ErrorKind::Drm
    } else if has(&[
        "sign in to view",
        "login required",
        "private video",
        "members-only",
        "requires authentication",
        "join this channel",
        "confirm your age",
        "age-restricted",
        "use --cookies",
    ]) {
        ErrorKind::LoginRequired
    } else if has(&["not available in your country", "geo restrict", "geo-restrict", "geo restricted"]) {
        ErrorKind::GeoBlocked
    } else if has(&["http error 403", "403: forbidden"]) {
        ErrorKind::Forbidden
    } else if has(&["unsupported url"]) {
        ErrorKind::Unsupported
    } else if has(&[
        "video unavailable",
        "has been removed",
        "does not exist",
        "http error 404",
        "not found (404)",
    ]) {
        ErrorKind::Unavailable
    } else if has(&[
        "ffmpeg not found",
        "ffmpeg is not installed",
        "ffprobe and ffmpeg not found",
        "ffmpeg could not be found",
    ]) {
        ErrorKind::FfmpegMissing
    } else if has(&["no space left"]) {
        ErrorKind::NoSpace
    } else if has(&[
        "timed out",
        "getaddrinfo",
        "name or service not known",
        "network is unreachable",
        "temporary failure in name resolution",
        "connection reset",
        "connection refused",
        "connection aborted",
        "remote end closed",
        "unable to connect to proxy",
        "tunnel connection failed",
        "proxyerror",
        "failed to resolve",
        "nodename nor servname",
        "ssl:",
        "unable to download webpage",
        "unable to download api page",
    ]) {
        ErrorKind::Network
    } else {
        ErrorKind::Other
    };
    let detail = pool
        .last()
        .map(|l| l.trim_start_matches("ERROR:").trim())
        .map(|l| crate::fmt::clean_display(l, 400))
        .unwrap_or_default();
    (kind, detail)
}

pub fn js_runtime_warning(lines: &[String]) -> bool {
    lines.iter().any(|l| l.contains("No supported JavaScript runtime"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_progress_protocol() {
        let p = parse_progress("FCP|downloading|1024|4096|NA|2048.5|3|NA|NA|2|5").unwrap();
        assert_eq!(p.downloaded, Some(1024));
        assert_eq!(p.total, Some(4096));
        assert_eq!(p.eta, Some(3));
        assert_eq!(p.item, Some((2, 5)));
        assert_eq!(p.fraction(), Some(0.25));
        assert!(parse_progress("[download] 5%").is_none());
        let p = parse_progress("FCP|downloading|NA|NA|NA|NA|NA|3|12|NA|NA").unwrap();
        assert_eq!(p.fraction(), Some(0.25));
        assert_eq!(parse_postprocess("FCPP|started|Merger"), Some((true, "Merger".into())));
    }

    #[test]
    fn classifies_errors() {
        let l = |s: &str| vec!["WARNING: x".to_string(), s.to_string()];
        assert_eq!(
            classify(&l("ERROR: [youtube] abc: Sign in to confirm you’re not a bot.")).0,
            ErrorKind::BotCheck
        );
        assert_eq!(
            classify(&l("ERROR: unable to download: HTTP Error 429: Too Many Requests")).0,
            ErrorKind::RateLimited
        );
        assert_eq!(
            classify(&l("ERROR: [generic] Unsupported URL: https://a.b")).0,
            ErrorKind::Unsupported
        );
        assert_eq!(
            classify(&l("ERROR: Private video. Sign in if you've been granted access")).0,
            ErrorKind::LoginRequired
        );
        assert_eq!(
            classify(&l("ERROR: [youtube] x: Unable to download API page: ('Unable to connect to proxy', OSError('Tunnel connection failed: 403 Forbidden'))")).0,
            ErrorKind::Network
        );
        assert!(ErrorKind::BotCheck.escalatable());
        assert!(!ErrorKind::Unsupported.escalatable());
    }

    #[test]
    fn probe_pacing_follows_shield() {
        let tools = ToolStatus::default();
        let ab = AntiBot::default();
        let paced = |args: Vec<OsString>| args.iter().any(|a| a.to_string_lossy().starts_with("--sleep-requests="));
        assert!(!paced(probe_common_args(&tools, &ab, Shield { level: 1, cookies: false })));
        assert!(paced(probe_common_args(&tools, &ab, Shield { level: 2, cookies: false })));
        assert!(paced(common_args(&tools, &ab, Shield { level: 1, cookies: false })));
    }

    #[test]
    fn url_is_always_after_separator() {
        let plan = DownloadPlan {
            url: "-o/etc/x".into(),
            quality: Quality::MaxHeight(720),
            container: VideoContainer::Mp4,
            audio: AudioFormat::Mp3,
            compat: false,
            embed_metadata: true,
            out_dir: PathBuf::from("/tmp"),
            section: Some((1.0, 2.5, true)),
            playlist: false,
            with_id: true,
        };
        let args = download_args(&plan);
        let n = args.len();
        assert_eq!(args[n - 2], OsString::from("--"));
        assert_eq!(args[n - 1], OsString::from("-o/etc/x"));
        assert!(args.contains(&OsString::from("--download-sections=*1.000-2.500")));
        assert!(output_template(&plan).contains("[clip 0m01s-0m02.5s]"));
    }
}
