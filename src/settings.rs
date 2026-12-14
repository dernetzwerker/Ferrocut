// Persistent user settings

use crate::i18n::Lang;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const STORAGE_KEY: &str = "ferrocut.settings.v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Accent {
    Cobalt,
    Teal,
    Violet,
    Amber,
    Rose,
    Graphite,
}

impl Accent {
    pub const ALL: [Self; 6] = [Self::Cobalt, Self::Teal, Self::Violet, Self::Amber, Self::Rose, Self::Graphite];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Density {
    Compact,
    Comfortable,
    Spacious,
}

impl Density {
    pub fn factor(self) -> f32 {
        match self {
            Self::Compact => 0.78,
            Self::Comfortable => 1.0,
            Self::Spacious => 1.25,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FontChoice {
    Inter,
    Builtin,
    Custom(PathBuf),
}

pub type Rgb = [u8; 3];

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorOverrides {
    pub bg: Option<Rgb>,
    pub sidebar: Option<Rgb>,
    pub surface: Option<Rgb>,
    pub raised: Option<Rgb>,
    pub border: Option<Rgb>,
    pub text: Option<Rgb>,
    pub muted: Option<Rgb>,
    pub success: Option<Rgb>,
    pub warning: Option<Rgb>,
    pub danger: Option<Rgb>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemePreset {
    Graphite,
    Paper,
    Midnight,
    Sand,
    Contrast,
}

impl ThemePreset {
    pub const ALL: [Self; 5] = [Self::Graphite, Self::Paper, Self::Midnight, Self::Sand, Self::Contrast];

    pub fn appearance(self) -> (ThemeMode, Accent, ColorOverrides) {
        let o = |bg, sidebar, surface, raised, border, text, muted| ColorOverrides {
            bg: Some(bg),
            sidebar: Some(sidebar),
            surface: Some(surface),
            raised: Some(raised),
            border: Some(border),
            text: Some(text),
            muted: Some(muted),
            ..Default::default()
        };
        match self {
            Self::Graphite => (ThemeMode::Dark, Accent::Cobalt, ColorOverrides::default()),
            Self::Paper => (ThemeMode::Light, Accent::Cobalt, ColorOverrides::default()),
            Self::Midnight => (
                ThemeMode::Dark,
                Accent::Violet,
                o(
                    [15, 20, 32],
                    [18, 24, 41],
                    [22, 29, 48],
                    [29, 37, 64],
                    [38, 48, 82],
                    [230, 234, 245],
                    [152, 162, 190],
                ),
            ),
            Self::Sand => (
                ThemeMode::Light,
                Accent::Teal,
                o(
                    [243, 240, 234],
                    [248, 246, 242],
                    [255, 253, 249],
                    [239, 235, 227],
                    [226, 220, 208],
                    [42, 38, 32],
                    [110, 102, 90],
                ),
            ),
            Self::Contrast => (
                ThemeMode::Dark,
                Accent::Amber,
                o(
                    [0, 0, 0],
                    [10, 10, 10],
                    [15, 15, 15],
                    [28, 28, 28],
                    [110, 110, 110],
                    [255, 255, 255],
                    [214, 214, 214],
                ),
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub theme: ThemeMode,
    pub accent: Accent,
    pub custom_accent: Option<Rgb>,
    pub colors: ColorOverrides,
    pub radius: f32,
    pub density: Density,
    pub ui_scale: f32,
    pub font: FontChoice,
    pub reduce_motion: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            accent: Accent::Cobalt,
            custom_accent: None,
            colors: ColorOverrides::default(),
            radius: 1.0,
            density: Density::Comfortable,
            ui_scale: 1.0,
            font: FontChoice::Inter,
            reduce_motion: false,
        }
    }
}

impl Appearance {
    pub fn apply_preset(&mut self, preset: ThemePreset) {
        let (theme, accent, colors) = preset.appearance();
        self.theme = theme;
        self.accent = accent;
        self.custom_accent = None;
        self.colors = colors;
    }

    // Presets define the surfaces; the accent can be changed freely on top of them
    pub fn matches_preset(&self, preset: ThemePreset) -> bool {
        let (theme, _, colors) = preset.appearance();
        self.theme == theme && self.colors == colors
    }

    // Keeps imported or hand-edited values inside safe ranges
    pub fn sanitize(&mut self) {
        let finite = |v: f32, d: f32| if v.is_finite() { v } else { d };
        self.radius = finite(self.radius, 1.0).clamp(0.0, 2.0);
        self.ui_scale = finite(self.ui_scale, 1.0).clamp(0.75, 1.75);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Quality {
    Best,
    MaxHeight(u32),
    Audio,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VideoContainer {
    Mp4,
    Mkv,
    Webm,
}

impl VideoContainer {
    pub const ALL: [Self; 3] = [Self::Mp4, Self::Mkv, Self::Webm];
    pub fn ext(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Mkv => "mkv",
            Self::Webm => "webm",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioFormat {
    Original,
    Mp3,
    M4a,
    Opus,
    Flac,
    Wav,
}

impl AudioFormat {
    pub const ALL: [Self; 6] = [Self::Mp3, Self::M4a, Self::Opus, Self::Flac, Self::Wav, Self::Original];
    pub fn ytdlp_name(self) -> Option<&'static str> {
        match self {
            Self::Original => None,
            Self::Mp3 => Some("mp3"),
            Self::M4a => Some("m4a"),
            Self::Opus => Some("opus"),
            Self::Flac => Some("flac"),
            Self::Wav => Some("wav"),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Original => "Original",
            Self::Mp3 => "MP3",
            Self::M4a => "M4A (AAC)",
            Self::Opus => "Opus",
            Self::Flac => "FLAC",
            Self::Wav => "WAV",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShieldLevel {
    Off,
    Standard,
    Strong,
}

impl ShieldLevel {
    pub fn rank(self) -> u8 {
        match self {
            Self::Off => 0,
            Self::Standard => 1,
            Self::Strong => 2,
        }
    }
    pub fn from_rank(r: u8) -> Self {
        match r {
            0 => Self::Off,
            1 => Self::Standard,
            _ => Self::Strong,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Browser {
    Firefox,
    Chrome,
    Edge,
    Brave,
    Opera,
    Vivaldi,
    Chromium,
    Safari,
    Whale,
}

impl Browser {
    pub const ALL: [Self; 9] = [
        Self::Firefox,
        Self::Chrome,
        Self::Edge,
        Self::Brave,
        Self::Opera,
        Self::Vivaldi,
        Self::Chromium,
        Self::Safari,
        Self::Whale,
    ];
    pub fn id(self) -> &'static str {
        match self {
            Self::Firefox => "firefox",
            Self::Chrome => "chrome",
            Self::Edge => "edge",
            Self::Brave => "brave",
            Self::Opera => "opera",
            Self::Vivaldi => "vivaldi",
            Self::Chromium => "chromium",
            Self::Safari => "safari",
            Self::Whale => "whale",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Firefox => "Firefox",
            Self::Chrome => "Chrome",
            Self::Edge => "Edge",
            Self::Brave => "Brave",
            Self::Opera => "Opera",
            Self::Vivaldi => "Vivaldi",
            Self::Chromium => "Chromium",
            Self::Safari => "Safari",
            Self::Whale => "Whale",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CookieSource {
    None,
    Browser { browser: Browser, profile: String },
    File(PathBuf),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CookiePolicy {
    OnBotCheck,
    Always,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AntiBot {
    pub level: ShieldLevel,
    pub auto_escalate: bool,
    pub cookies: CookieSource,
    pub cookie_policy: CookiePolicy,
    pub impersonate: bool,
    pub proxy: String,
    pub extractor_args: String,
}

impl Default for AntiBot {
    fn default() -> Self {
        Self {
            level: ShieldLevel::Standard,
            auto_escalate: true,
            cookies: CookieSource::None,
            cookie_policy: CookiePolicy::OnBotCheck,
            impersonate: true,
            proxy: String::new(),
            extractor_args: String::new(),
        }
    }
}

impl AntiBot {
    pub fn has_cookies(&self) -> bool {
        match &self.cookies {
            CookieSource::None => false,
            CookieSource::Browser { .. } => true,
            CookieSource::File(p) => p.is_file(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: Lang,
    pub appearance: Appearance,
    pub output_dir: PathBuf,
    pub max_parallel: u8,
    pub default_quality: Quality,
    pub video_container: VideoContainer,
    pub audio_format: AudioFormat,
    pub compat_h264: bool,
    pub embed_metadata: bool,
    pub watch_clipboard: bool,
    pub open_queue_on_add: bool,
    pub antibot: AntiBot,
    pub ytdlp_path: String,
    pub ffmpeg_path: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Lang::detect_system(),
            appearance: Appearance::default(),
            output_dir: default_output_dir(),
            max_parallel: 2,
            default_quality: Quality::Best,
            video_container: VideoContainer::Mp4,
            audio_format: AudioFormat::Mp3,
            compat_h264: false,
            embed_metadata: true,
            watch_clipboard: false,
            open_queue_on_add: true,
            antibot: AntiBot::default(),
            ytdlp_path: String::new(),
            ffmpeg_path: String::new(),
        }
    }
}

pub fn default_output_dir() -> PathBuf {
    dirs::download_dir()
        .or_else(dirs::home_dir)
        .map(|d| d.join("Ferrocut"))
        .unwrap_or_else(|| PathBuf::from("Ferrocut"))
}

impl Settings {
    pub fn load(storage: Option<&dyn eframe::Storage>) -> Self {
        let mut s: Settings = storage.and_then(|st| eframe::get_value(st, STORAGE_KEY)).unwrap_or_default();
        s.sanitize();
        s
    }

    pub fn sanitize(&mut self) {
        self.appearance.sanitize();
        self.max_parallel = self.max_parallel.clamp(1, 6);
        if !self.output_dir.is_absolute() {
            self.output_dir = default_output_dir();
        }
        self.antibot.proxy = self.antibot.proxy.trim().chars().take(512).collect();
        self.antibot.extractor_args = self.antibot.extractor_args.trim().chars().take(4096).collect();
        if let CookieSource::Browser { profile, .. } = &mut self.antibot.cookies {
            *profile = profile.trim().chars().filter(|c| !c.is_control()).take(512).collect();
        }
    }
}

// Accepts http, https and socks proxies; returns a normalized URL string
pub fn validate_proxy(input: &str) -> Result<Option<String>, ()> {
    let s = input.trim();
    if s.is_empty() {
        return Ok(None);
    }
    let url = url::Url::parse(s).map_err(|_| ())?;
    if !matches!(url.scheme(), "http" | "https" | "socks4" | "socks4a" | "socks5" | "socks5h") || url.host_str().is_none() {
        return Err(());
    }
    Ok(Some(s.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proxy_validation() {
        assert_eq!(validate_proxy(""), Ok(None));
        assert!(validate_proxy("socks5://127.0.0.1:9050").unwrap().is_some());
        assert!(validate_proxy("ftp://x").is_err());
        assert!(validate_proxy("--exec rm").is_err());
    }
}
