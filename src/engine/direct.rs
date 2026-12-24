// Native HTTP(S) downloader for direct media links and thumbnails

use crate::fsx;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::time::{Duration, Instant};
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

const USER_AGENT: &str = concat!("Mozilla/5.0 (compatible; Ferrocut/", env!("CARGO_PKG_VERSION"), ")");
const THUMB_LIMIT: u64 = 8 * 1024 * 1024;

pub fn agent(proxy: Option<&str>, total_timeout: Option<Duration>) -> Agent {
    agent_with(proxy, total_timeout, false, 8)
}

// With max_redirects = 0 the 3xx response itself is returned, so callers can read its Location header
pub fn agent_with(proxy: Option<&str>, total_timeout: Option<Duration>, https_only: bool, max_redirects: u32) -> Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    let mut cfg = Agent::config_builder()
        .tls_config(tls)
        .user_agent(USER_AGENT)
        .max_redirects(max_redirects)
        .max_redirects_will_error(max_redirects > 0)
        .https_only(https_only)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_global(total_timeout);
    if let Some(p) = proxy.and_then(|p| ureq::Proxy::new(p).ok()) {
        cfg = cfg.proxy(Some(p));
    }
    cfg.build().into()
}

#[derive(Clone, Debug, Default)]
pub struct HeadInfo {
    pub size: Option<u64>,
    pub file_name: String,
}

fn header(resp: &ureq::http::Response<ureq::Body>, name: &str) -> Option<String> {
    resp.headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.chars().take(1024).collect())
}

// Extracts a filename from Content-Disposition (filename*=UTF-8'' or filename="...")
// Splits "attachment; filename="a; b.mp4"" at the semicolons outside of quotes
fn disposition_params(value: &str) -> Vec<(String, String)> {
    let mut parts = vec![String::new()];
    let (mut quoted, mut escaped) = (false, false);
    for c in value.chars() {
        let part = parts.last_mut().expect("never empty");
        match c {
            _ if escaped => {
                part.push(c);
                escaped = false;
            }
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            ';' if !quoted => parts.push(String::new()),
            _ => part.push(c),
        }
    }
    parts
        .iter()
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect()
}

fn disposition_name(value: &str) -> Option<String> {
    let params = disposition_params(value);
    let find = |key: &str| params.iter().find(|(k, v)| k == key && !v.is_empty()).map(|(_, v)| v.as_str());
    find("filename*")
        .map(|v| {
            // charset'language'percent-encoded name
            let encoded = v.splitn(3, '\'').nth(2).unwrap_or(v);
            percent_encoding::percent_decode_str(encoded).decode_utf8_lossy().into_owned()
        })
        .filter(|n| !n.is_empty())
        .or_else(|| find("filename").map(str::to_string))
}

fn ext_from_mime(mime: &str) -> Option<&'static str> {
    Some(match mime.split(';').next()?.trim() {
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "video/x-matroska" => "mkv",
        "video/quicktime" => "mov",
        "audio/mpeg" => "mp3",
        "audio/mp4" | "audio/x-m4a" => "m4a",
        "audio/ogg" => "ogg",
        "audio/opus" => "opus",
        "audio/flac" => "flac",
        "audio/wav" | "audio/x-wav" => "wav",
        _ => return None,
    })
}

fn name_from_url(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.path_segments().and_then(|mut s| s.next_back().map(str::to_string)))
        .map(|seg| percent_encoding::percent_decode_str(&seg).decode_utf8_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "download".into())
}

fn build_name(url: &str, disposition: Option<&str>, mime: Option<&str>) -> String {
    let raw = disposition.and_then(disposition_name).unwrap_or_else(|| name_from_url(url));
    let (stem, mut ext) = fsx::split_name(&raw);
    if !fsx::is_media_ext(&ext) {
        ext = mime.and_then(ext_from_mime).unwrap_or("mp4").to_string();
    }
    format!("{stem}.{ext}")
}

pub fn head(url: &str, proxy: Option<&str>) -> Result<HeadInfo, String> {
    let agent = agent(proxy, Some(Duration::from_secs(30)));
    let resp = match agent.head(url).call() {
        Ok(r) => r,
        // Some CDNs reject HEAD; a one-byte ranged GET reveals the same headers
        Err(_) => agent.get(url).header("Range", "bytes=0-0").call().map_err(|e| e.to_string())?,
    };
    let mime = header(&resp, "content-type");
    let size = header(&resp, "content-range")
        .and_then(|r| r.rsplit('/').next().and_then(|n| n.trim().parse().ok()))
        .or_else(|| {
            header(&resp, "content-length")
                .and_then(|v| v.trim().parse().ok())
                .filter(|n| *n > 1)
        });
    let disp = header(&resp, "content-disposition");
    Ok(HeadInfo {
        size,
        file_name: build_name(url, disp.as_deref(), mime.as_deref()),
    })
}

const STALL_LIMIT: Duration = Duration::from_secs(60);

// Reads a response on a helper thread. A blocking read cannot be interrupted, so without this a
// silent server would keep a job running forever and make "Cancel" do nothing.
pub struct BodyStream {
    rx: Receiver<std::io::Result<Vec<u8>>>,
}

impl BodyStream {
    pub fn new(mut reader: impl Read + Send + 'static) -> Self {
        let (tx, rx) = sync_channel(4);
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 256 * 1024];
            loop {
                let msg = match reader.read(&mut buf) {
                    Ok(0) => return,
                    Ok(n) => Ok(buf[..n].to_vec()),
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(e) => Err(e),
                };
                let failed = msg.is_err();
                if tx.send(msg).is_err() || failed {
                    return;
                }
            }
        });
        Self { rx }
    }

    // The next chunk, or None at the end of the body
    pub fn next(&self, cancel: &AtomicBool) -> Result<Option<Vec<u8>>, String> {
        self.next_within(cancel, STALL_LIMIT)
    }

    fn next_within(&self, cancel: &AtomicBool, limit: Duration) -> Result<Option<Vec<u8>>, String> {
        let since = Instant::now();
        loop {
            if cancel.load(Ordering::SeqCst) {
                return Err("cancelled".into());
            }
            match self.rx.recv_timeout(Duration::from_millis(100)) {
                Ok(chunk) => return chunk.map(Some).map_err(|e| e.to_string()),
                Err(RecvTimeoutError::Disconnected) => return Ok(None),
                Err(RecvTimeoutError::Timeout) if since.elapsed() >= limit => {
                    return Err("connection timed out: the server stopped sending data".into());
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }
}

pub struct DirectProgress {
    pub downloaded: u64,
    pub total: Option<u64>,
    pub speed: f64,
}

// Streams the body into "<name>.part" and renames it onto a reserved, collision-free path
pub fn download(
    url: &str,
    dir: &Path,
    proxy: Option<&str>,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(DirectProgress),
) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let agent = agent(proxy, None);
    let resp = agent.get(url).call().map_err(|e| e.to_string())?;
    let mime = header(&resp, "content-type");
    let disp = header(&resp, "content-disposition");
    let total = header(&resp, "content-length").and_then(|v| v.trim().parse::<u64>().ok());
    let name = build_name(url, disp.as_deref(), mime.as_deref());
    let (stem, ext) = fsx::split_name(&name);
    let (final_path, placeholder) = fsx::reserve_unique(dir, &stem, &ext).map_err(|e| e.to_string())?;
    drop(placeholder);
    let part = fsx::part_path(&final_path);
    let result = (|| -> Result<(), String> {
        let mut file = fsx::create_new(&part).map_err(|e| e.to_string())?;
        let body = BodyStream::new(resp.into_body().into_reader());
        let mut downloaded = 0u64;
        let started = Instant::now();
        let mut last_report = Instant::now() - Duration::from_secs(1);
        while let Some(chunk) = body.next(cancel)? {
            file.write_all(&chunk).map_err(|e| e.to_string())?;
            downloaded += chunk.len() as u64;
            if last_report.elapsed() >= Duration::from_millis(150) {
                last_report = Instant::now();
                let secs = started.elapsed().as_secs_f64().max(0.001);
                on_progress(DirectProgress {
                    downloaded,
                    total,
                    speed: downloaded as f64 / secs,
                });
            }
        }
        file.flush().map_err(|e| e.to_string())?;
        if let Some(t) = total
            && downloaded < t
        {
            return Err(format!("connection closed early ({downloaded} of {t} bytes)"));
        }
        on_progress(DirectProgress {
            downloaded,
            total: Some(downloaded),
            speed: 0.0,
        });
        Ok(())
    })()
    // Retried, because virus scanners often hold a freshly written file for a moment
    .and_then(|()| crate::installer::replace_file(&part, &final_path));
    match result {
        Ok(()) => Ok(final_path),
        Err(e) => {
            let _ = fs::remove_file(&part);
            let _ = fs::remove_file(&final_path);
            Err(e)
        }
    }
}

// Fetches a small resource with a hard size cap
pub fn fetch_bytes_limited(url: &str, proxy: Option<&str>, limit: u64) -> Result<Vec<u8>, String> {
    fetch_with(agent(proxy, Some(Duration::from_secs(20))), url, limit)
}

pub fn fetch_bytes_limited_https(url: &str, proxy: Option<&str>, limit: u64) -> Result<Vec<u8>, String> {
    fetch_with(agent_with(proxy, Some(Duration::from_secs(30)), true, 8), url, limit)
}

fn fetch_with(agent: Agent, url: &str, limit: u64) -> Result<Vec<u8>, String> {
    let resp = agent.get(url).call().map_err(|e| e.to_string())?;
    let mut data = Vec::new();
    resp.into_body()
        .into_reader()
        .take(limit + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() as u64 > limit {
        return Err("response too large".into());
    }
    Ok(data)
}

pub fn fetch_thumbnail(url: &str, proxy: Option<&str>) -> Option<egui::ColorImage> {
    let bytes = fetch_bytes_limited(url, proxy, THUMB_LIMIT).ok()?;
    // The card is 224 px wide; 640 px stays sharp up to the largest UI scale on HiDPI screens
    decode_image(&bytes, 640)
}

// Decodes with allocation limits (guards against decompression bombs) and downsizes
pub fn decode_image(bytes: &[u8], max_width: u32) -> Option<egui::ColorImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().ok()?;
    let img = if img.width() > max_width {
        // thumbnail() is a fast integer box filter, well suited to downscaling previews
        img.thumbnail(max_width, max_width.saturating_mul(4))
    } else {
        img
    };
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;

    // A server that sends a little and then goes silent
    struct Silent(bool);
    impl Read for Silent {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if std::mem::replace(&mut self.0, true) {
                std::thread::sleep(Duration::from_secs(5));
                return Ok(0);
            }
            buf[0] = 7;
            Ok(1)
        }
    }

    #[test]
    fn reads_names_from_headers() {
        let name = |v| disposition_name(v);
        assert_eq!(name(r#"attachment; filename="a; b.mp4""#).as_deref(), Some("a; b.mp4"));
        assert_eq!(name(r#"attachment; FileName="say \"hi\".mp4""#).as_deref(), Some("say \"hi\".mp4"));
        assert_eq!(
            name("attachment; filename=x.mp4; filename*=UTF-8'de'%C3%BC.mp4").as_deref(),
            Some("ü.mp4")
        );
        assert_eq!(name("attachment; filename*=UTF-8''; filename = y.mp4").as_deref(), Some("y.mp4"));
        assert_eq!(name("inline"), None);
        assert_eq!(name(r#"attachment; filename="""#), None);
    }

    #[test]
    fn stalled_bodies_can_be_cancelled_and_time_out() {
        let started = Instant::now();
        let cancel = AtomicBool::new(false);
        let body = BodyStream::new(Silent(false));
        assert_eq!(body.next(&cancel), Ok(Some(vec![7])));
        assert!(
            body.next_within(&cancel, Duration::from_millis(200))
                .unwrap_err()
                .contains("timed out")
        );
        cancel.store(true, Ordering::SeqCst);
        assert_eq!(body.next(&cancel), Err("cancelled".into()));
        assert!(started.elapsed() < Duration::from_secs(4));
        let body = BodyStream::new(std::io::Cursor::new(vec![1u8, 2]));
        let cancel = AtomicBool::new(false);
        assert_eq!(body.next(&cancel), Ok(Some(vec![1, 2])));
        assert_eq!(body.next(&cancel), Ok(None));
    }

    #[test]
    fn builds_safe_names() {
        assert_eq!(build_name("https://a.com/x/My%20Clip.MP4?x=1", None, None), "My Clip.mp4");
        assert_eq!(build_name("https://a.com/x/..%2F..%2Fevil.mp4", None, None), "_.._evil.mp4");
        assert_eq!(
            build_name("https://a.com/", Some("attachment; filename=\"../a.webm\""), None),
            "_a.webm"
        );
        assert_eq!(
            build_name("https://a.com/x", Some("inline; filename*=UTF-8''%C3%A4%2Fb.mkv"), None),
            "ä_b.mkv"
        );
        assert_eq!(build_name("https://a.com/video", None, Some("video/webm")), "video.webm");
        assert_eq!(build_name("https://a.com/run.exe", None, None), "run.mp4");
    }
}
