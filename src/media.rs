// Media metadata as reported by yt-dlp, ffprobe or an HTTP HEAD request

use crate::fmt::clean_display;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct QualityOption {
    pub height: u32,
    pub fps: Option<u32>,
    pub size: Option<u64>,
}

#[derive(Clone, Debug, Default)]
pub struct MediaInfo {
    pub title: String,
    pub uploader: Option<String>,
    pub duration: Option<f64>,
    pub thumbnail: Option<String>,
    pub thumbnail_alt: Option<String>,
    pub extractor: String,
    pub is_live: bool,
    pub qualities: Vec<QualityOption>,
    pub has_audio: bool,
    pub playlist_count: Option<u32>,
    pub direct_size: Option<u64>,
    pub audio_only_source: bool,
    pub media_url: Option<String>,
    pub http_headers: Vec<(String, String)>,
}

fn num(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64).filter(|x| x.is_finite() && *x >= 0.0)
}

fn text(v: &Value, key: &str, max: usize) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(|s| clean_display(s, max))
        .filter(|s| !s.is_empty())
}

fn size_of(f: &Value) -> Option<u64> {
    num(f, "filesize").or_else(|| num(f, "filesize_approx")).map(|x| x as u64)
}

fn is_none_codec(f: &Value, key: &str) -> bool {
    f.get(key).and_then(Value::as_str) == Some("none")
}

pub fn parse_ytdlp_json(bytes: &[u8]) -> Result<MediaInfo, String> {
    let v: Value = serde_json::from_slice(bytes).map_err(|e| format!("invalid metadata: {e}"))?;
    if !v.is_object() {
        return Err("invalid metadata".into());
    }
    let (thumbnail, thumbnail_alt) = pick_thumbnails(&v);
    let mut info = MediaInfo {
        title: text(&v, "title", 300)
            .or_else(|| text(&v, "id", 100))
            .unwrap_or_else(|| "Untitled".into()),
        uploader: text(&v, "uploader", 120).or_else(|| text(&v, "channel", 120)),
        duration: num(&v, "duration").filter(|d| *d > 0.0),
        thumbnail,
        thumbnail_alt,
        extractor: text(&v, "extractor_key", 60).unwrap_or_default(),
        is_live: v.get("is_live").and_then(Value::as_bool).unwrap_or(false)
            || v.get("live_status").and_then(Value::as_str) == Some("is_live"),
        ..Default::default()
    };

    if v.get("_type").and_then(Value::as_str) == Some("playlist") {
        let count = v
            .get("playlist_count")
            .and_then(Value::as_u64)
            .or_else(|| v.get("entries").and_then(Value::as_array).map(|a| a.len() as u64))
            .unwrap_or(0);
        info.playlist_count = Some(count.min(u32::MAX as u64) as u32);
        info.duration = None;
        info.has_audio = true;
        return Ok(info);
    }

    info.media_url = v
        .get("url")
        .and_then(Value::as_str)
        .and_then(|u| url::Url::parse(u).ok())
        .filter(|u| matches!(u.scheme(), "http" | "https"))
        .map(|u| u.to_string());
    info.http_headers = v
        .get("http_headers")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .filter_map(|(k, val)| Some((k.clone(), val.as_str()?.to_string())))
                .filter(|(k, val)| {
                    !k.is_empty()
                        && k.len() < 64
                        && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                        && val.len() < 1024
                        && !val.chars().any(|c| c.is_control())
                })
                .take(16)
                .collect()
        })
        .unwrap_or_default();

    // Borrowed, not cloned: YouTube reports hundreds of formats and the JSON can be several MB
    let usable: Vec<&Value> = v
        .get("formats")
        .and_then(Value::as_array)
        .map(|a| a.as_slice())
        .unwrap_or_default()
        .iter()
        .filter(|f| {
            let id = f.get("format_id").and_then(Value::as_str).unwrap_or("");
            let ext = f.get("ext").and_then(Value::as_str).unwrap_or("");
            !id.starts_with("sb") && ext != "mhtml"
        })
        .collect();

    let best_audio = usable
        .iter()
        .filter(|f| is_none_codec(f, "vcodec") && !is_none_codec(f, "acodec"))
        .max_by(|a, b| num(a, "abr").unwrap_or(0.0).total_cmp(&num(b, "abr").unwrap_or(0.0)));
    let audio_size = best_audio.and_then(|f| size_of(f));
    info.has_audio = best_audio.is_some() || usable.iter().any(|f| !is_none_codec(f, "acodec"));

    let mut by_height: Vec<QualityOption> = Vec::new();
    for f in usable.iter().filter(|f| !is_none_codec(f, "vcodec")) {
        let Some(h) = num(f, "height").map(|h| h as u32).filter(|h| (90..=8640).contains(h)) else {
            continue;
        };
        let fps = num(f, "fps").map(|x| x.round() as u32);
        let video_only = is_none_codec(f, "acodec");
        let size = size_of(f).map(|s| if video_only { s + audio_size.unwrap_or(0) } else { s });
        match by_height.iter_mut().find(|q| q.height == h) {
            Some(q) => {
                q.fps = q.fps.max(fps);
                q.size = match (q.size, size) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    (a, b) => a.or(b),
                };
            }
            None => by_height.push(QualityOption { height: h, fps, size }),
        }
    }
    by_height.sort_by_key(|q| std::cmp::Reverse(q.height));
    by_height.truncate(10);
    info.audio_only_source = by_height.is_empty() && info.has_audio && !usable.is_empty();
    info.qualities = by_height;
    Ok(info)
}

fn web_url(raw: &str) -> Option<String> {
    url::Url::parse(raw)
        .ok()
        .filter(|u| matches!(u.scheme(), "http" | "https"))
        .map(|u| u.to_string())
}

// Returns (preferred, fallback). The preferred image is the smallest one that is still sharp in the
// preview card, which is far quicker to fetch and decode than the 1280px+ default many sites report.
fn pick_thumbnails(v: &Value) -> (Option<String>, Option<String>) {
    let list = v.get("thumbnails").and_then(Value::as_array);
    let small = list.and_then(|list| {
        list.iter()
            .filter_map(|t| {
                let w = num(t, "width")?;
                let h = num(t, "height")?;
                let url = t.get("url").and_then(Value::as_str)?;
                ((480.0..=1920.0).contains(&w) && h > 0.0).then_some((w, url))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .and_then(|(_, u)| web_url(u))
    });
    let from_list = list.and_then(|list| {
        list.iter()
            .filter(|t| {
                let w = num(t, "width").unwrap_or(0.0);
                w == 0.0 || (320.0..=1920.0).contains(&w)
            })
            .filter_map(|t| t.get("url").and_then(Value::as_str))
            .next_back()
            .and_then(web_url)
    });
    let main = text(v, "thumbnail", 2048).and_then(|u| web_url(&u)).or(from_list);
    match (small, main) {
        (Some(s), Some(m)) if s == m => (Some(s), None),
        (Some(s), m) => (Some(s), m),
        (None, m) => (m, None),
    }
}

pub fn quality_label(q: &QualityOption) -> String {
    let base = match q.height {
        h if h >= 4320 => "4320p 8K".to_string(),
        h if h >= 2160 => format!("{h}p 4K"),
        h if h >= 1440 => format!("{h}p 2K"),
        h => format!("{h}p"),
    };
    match q.fps {
        Some(f) if f >= 50 => format!("{base} {f}fps"),
        _ => base,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_formats() {
        let json = br#"{
            "title": "Demo\u0007 clip", "duration": 120.5, "extractor_key": "Youtube",
            "thumbnail": "https://i.ytimg.com/vi/x/hq.jpg",
            "formats": [
                {"format_id": "sb0", "ext": "mhtml", "vcodec": "none", "acodec": "none"},
                {"format_id": "140", "vcodec": "none", "acodec": "mp4a", "abr": 128, "filesize": 1000},
                {"format_id": "251", "vcodec": "none", "acodec": "opus", "abr": 160, "filesize": 1200},
                {"format_id": "137", "vcodec": "avc1", "acodec": "none", "height": 1080, "fps": 30, "filesize": 50000},
                {"format_id": "299", "vcodec": "avc1", "acodec": "none", "height": 1080, "fps": 60, "filesize_approx": 80000},
                {"format_id": "18", "vcodec": "avc1", "acodec": "mp4a", "height": 360, "fps": 30, "filesize": 9000}
            ]}"#;
        let info = parse_ytdlp_json(json).unwrap();
        assert_eq!(info.title, "Demo clip");
        assert_eq!(info.qualities.len(), 2);
        assert_eq!(
            info.qualities[0],
            QualityOption {
                height: 1080,
                fps: Some(60),
                size: Some(81200)
            }
        );
        assert_eq!(info.qualities[1].size, Some(9000));
        assert!(info.has_audio);
        assert_eq!(quality_label(&info.qualities[0]), "1080p 60fps");
    }

    #[test]
    fn rejects_garbage_and_bad_thumbnails() {
        assert!(parse_ytdlp_json(b"not json").is_err());
        let info = parse_ytdlp_json(br#"{"title":"x","thumbnail":"file:///etc/passwd"}"#).unwrap();
        assert!(info.thumbnail.is_none());
    }

    #[test]
    fn prefers_small_thumbnails() {
        let info = parse_ytdlp_json(
            br#"{"title":"x","thumbnail":"https://i.ytimg.com/vi/x/maxresdefault.webp","thumbnails":[
                {"url":"https://i.ytimg.com/vi/x/default.jpg","width":120,"height":90},
                {"url":"https://i.ytimg.com/vi/x/hqdefault.jpg","width":480,"height":360},
                {"url":"https://i.ytimg.com/vi/x/maxresdefault.webp","width":1280,"height":720}]}"#,
        )
        .unwrap();
        assert_eq!(info.thumbnail.as_deref(), Some("https://i.ytimg.com/vi/x/hqdefault.jpg"));
        assert_eq!(info.thumbnail_alt.as_deref(), Some("https://i.ytimg.com/vi/x/maxresdefault.webp"));
        let only_main = parse_ytdlp_json(br#"{"title":"x","thumbnail":"https://a.b/t.jpg"}"#).unwrap();
        assert_eq!(only_main.thumbnail.as_deref(), Some("https://a.b/t.jpg"));
        assert!(only_main.thumbnail_alt.is_none());
    }

    #[test]
    fn detects_playlists() {
        let info = parse_ytdlp_json(br#"{"_type":"playlist","title":"List","entries":[{},{},{}]}"#).unwrap();
        assert_eq!(info.playlist_count, Some(3));
    }
}
