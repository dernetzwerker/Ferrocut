// Link recognition: normalizes input, identifies the platform and picks a download method

use url::Url;

const MAX_URL_LEN: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    YouTube,
    Vimeo,
    TikTok,
    X,
    Instagram,
    Facebook,
    Twitch,
    Reddit,
    Dailymotion,
    SoundCloud,
    Bilibili,
    Bandcamp,
    Kick,
    Rumble,
    Streamable,
    Niconico,
}

const PLATFORMS: &[(Platform, &str, &[&str])] = &[
    (Platform::YouTube, "YouTube", &["youtube.com", "youtu.be", "youtube-nocookie.com"]),
    (Platform::Vimeo, "Vimeo", &["vimeo.com"]),
    (Platform::TikTok, "TikTok", &["tiktok.com"]),
    (Platform::X, "X / Twitter", &["twitter.com", "x.com"]),
    (Platform::Instagram, "Instagram", &["instagram.com"]),
    (Platform::Facebook, "Facebook", &["facebook.com", "fb.watch"]),
    (Platform::Twitch, "Twitch", &["twitch.tv"]),
    (Platform::Reddit, "Reddit", &["reddit.com", "redd.it"]),
    (Platform::Dailymotion, "Dailymotion", &["dailymotion.com", "dai.ly"]),
    (Platform::SoundCloud, "SoundCloud", &["soundcloud.com"]),
    (Platform::Bilibili, "Bilibili", &["bilibili.com", "b23.tv"]),
    (Platform::Bandcamp, "Bandcamp", &["bandcamp.com"]),
    (Platform::Kick, "Kick", &["kick.com"]),
    (Platform::Rumble, "Rumble", &["rumble.com"]),
    (Platform::Streamable, "Streamable", &["streamable.com"]),
    (Platform::Niconico, "Niconico", &["nicovideo.jp", "nico.ms"]),
];

impl Platform {
    fn entry(self) -> &'static (Platform, &'static str, &'static [&'static str]) {
        PLATFORMS.iter().find(|e| e.0 == self).expect("platform table is complete")
    }
    pub fn name(self) -> &'static str {
        self.entry().1
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Method {
    Extractor,
    Direct,
    Stream,
    Generic,
}

#[derive(Clone, Debug)]
pub struct Detection {
    pub url: Url,
    pub platform: Option<Platform>,
    pub method: Method,
    pub host: String,
}

const DIRECT_EXT: &[&str] = &[
    "mp4", "m4v", "mov", "mkv", "webm", "avi", "flv", "wmv", "mpg", "mpeg", "ts", "3gp", "ogv", "mp3", "m4a", "aac", "ogg", "oga", "opus",
    "flac", "wav", "weba",
];
const STREAM_EXT: &[&str] = &["m3u8", "mpd"];

fn host_matches(host: &str, domain: &str) -> bool {
    host == domain || (host.len() > domain.len() && host.ends_with(domain) && host.as_bytes()[host.len() - domain.len() - 1] == b'.')
}

pub fn platform_for_host(host: &str) -> Option<Platform> {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    PLATFORMS
        .iter()
        .find(|(_, _, domains)| domains.iter().any(|d| host_matches(&host, d)))
        .map(|e| e.0)
}

pub fn normalize_url(input: &str) -> Option<Url> {
    let s = input.trim().trim_matches(|c| matches!(c, '<' | '>' | '"' | '\'' | '`'));
    if s.is_empty() || s.len() > MAX_URL_LEN || s.chars().any(char::is_whitespace) {
        return None;
    }
    let candidate = if s.contains("://") {
        s.to_string()
    } else if looks_like_domain(s) {
        format!("https://{s}")
    } else {
        return None;
    };
    let url = Url::parse(&candidate).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let host = url.host_str()?;
    if host.is_empty() {
        return None;
    }
    Some(url)
}

fn looks_like_domain(s: &str) -> bool {
    let head = s.split(['/', '?', '#']).next().unwrap_or("");
    let host = head.rsplit_once('@').map_or(head, |(_, h)| h);
    let host = host.split(':').next().unwrap_or("");
    let labels: Vec<&str> = host.split('.').collect();
    labels.len() >= 2
        && labels
            .iter()
            .all(|l| !l.is_empty() && l.chars().all(|c| c.is_alphanumeric() || c == '-'))
        && labels
            .last()
            .is_some_and(|tld| tld.chars().all(char::is_alphabetic) && tld.len() >= 2)
}

pub fn path_extension(url: &Url) -> Option<String> {
    let last = url.path_segments()?.next_back()?;
    let (_, ext) = last.rsplit_once('.')?;
    let ext = ext.to_ascii_lowercase();
    (!ext.is_empty() && ext.len() <= 5 && ext.chars().all(|c| c.is_ascii_alphanumeric())).then_some(ext)
}

pub fn detect(input: &str) -> Option<Detection> {
    let url = normalize_url(input)?;
    let host = url.host_str()?.trim_end_matches('.').to_ascii_lowercase();
    let platform = platform_for_host(&host);
    let ext = path_extension(&url);
    let method = match ext.as_deref() {
        Some(e) if STREAM_EXT.contains(&e) => Method::Stream,
        Some(e) if DIRECT_EXT.contains(&e) => Method::Direct,
        _ if platform.is_some() => Method::Extractor,
        _ => Method::Generic,
    };
    Some(Detection {
        url,
        platform,
        method,
        host,
    })
}

// Pulls every http(s) link out of free text (deduplicated, bounded)
pub fn extract_urls(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for token in text.split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '`')) {
        let start = token.find("https://").or_else(|| token.find("http://"));
        let Some(start) = start else { continue };
        let candidate = token[start..].trim_end_matches([')', ']', '}', ',', '.', ';', '!', '?']);
        if let Some(url) = normalize_url(candidate) {
            let s = url.to_string();
            if !out.contains(&s) {
                out.push(s);
            }
        }
        if out.len() >= 200 {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_platforms_and_methods() {
        let d = detect("https://www.youtube.com/watch?v=dQw4w9WgXcQ").unwrap();
        assert_eq!(d.platform, Some(Platform::YouTube));
        assert_eq!(d.method, Method::Extractor);
        assert_eq!(detect("youtu.be/abc").unwrap().platform, Some(Platform::YouTube));
        assert_eq!(
            detect("https://cdn.example.com/a/b/movie.MP4?sig=1").unwrap().method,
            Method::Direct
        );
        assert_eq!(detect("https://example.com/live/index.m3u8").unwrap().method, Method::Stream);
        assert_eq!(detect("https://example.com/watch/123").unwrap().method, Method::Generic);
        assert_eq!(detect("https://x.com/user/status/1").unwrap().platform, Some(Platform::X));
    }

    #[test]
    fn rejects_lookalikes_and_bad_schemes() {
        assert_eq!(detect("https://evil-youtube.com/watch?v=1").unwrap().platform, None);
        assert_eq!(detect("https://youtube.com.evil.net/").unwrap().platform, None);
        assert!(detect("file:///etc/passwd").is_none());
        assert!(detect("javascript:alert(1)").is_none());
        assert!(detect("--exec=rm").is_none());
        assert!(detect("-o /tmp/x https://a.com").is_none());
        assert!(detect("not a url").is_none());
        assert!(detect(&format!("https://a.com/{}", "a".repeat(5000))).is_none());
    }

    #[test]
    fn extracts_multiple_links() {
        let text = "watch (https://youtu.be/a) and https://vimeo.com/1, also https://youtu.be/a again.";
        let urls = extract_urls(text);
        assert_eq!(urls, vec!["https://youtu.be/a".to_string(), "https://vimeo.com/1".to_string()]);
    }
}
