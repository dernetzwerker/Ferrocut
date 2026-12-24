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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TitleBar {
    Native,
    MacOs,
    Linux,
    Windows,
}

impl TitleBar {
    pub const ALL: [Self; 4] = [Self::Native, Self::MacOs, Self::Linux, Self::Windows];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CursorStyle {
    System,
    Dot,
    Ring,
    RingDot,
    Crosshair,
}

impl CursorStyle {
    pub const ALL: [Self; 5] = [Self::System, Self::Dot, Self::Ring, Self::RingDot, Self::Crosshair];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Backdrop {
    None,
    Rain,
    Snow,
    Grid,
    Threads,
}

impl Backdrop {
    pub const ALL: [Self; 5] = [Self::None, Self::Rain, Self::Snow, Self::Grid, Self::Threads];
}

// Window chrome, pointer and ambient effects. Colors set to None follow the accent color.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Effects {
    pub title_bar: TitleBar,
    pub cursor: CursorStyle,
    pub cursor_color: Option<Rgb>,
    pub cursor_size: f32,
    pub cursor_trail: bool,
    pub spotlight: bool,
    pub spotlight_color: Option<Rgb>,
    pub spotlight_strength: f32,
    pub spotlight_radius: f32,
    pub glow: bool,
    pub glow_color: Option<Rgb>,
    pub glow_strength: f32,
    pub glow_size: f32,
    pub backdrop: Backdrop,
    pub backdrop_color: Option<Rgb>,
    pub backdrop_density: f32,
    pub backdrop_speed: f32,
    pub backdrop_opacity: f32,
    pub backdrop_interact: f32,
    pub grid_size: f32,
    // Threads backdrop: true = threads cling to the pointer, false = they are pushed away
    pub threads_stick: bool,
    pub surface_opacity: f32,
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            title_bar: TitleBar::Native,
            cursor: CursorStyle::System,
            cursor_color: None,
            cursor_size: 1.0,
            cursor_trail: true,
            spotlight: false,
            spotlight_color: None,
            spotlight_strength: 0.35,
            spotlight_radius: 320.0,
            glow: false,
            glow_color: None,
            glow_strength: 0.5,
            glow_size: 18.0,
            backdrop: Backdrop::None,
            backdrop_color: None,
            backdrop_density: 1.0,
            backdrop_speed: 1.0,
            backdrop_opacity: 0.5,
            backdrop_interact: 0.6,
            grid_size: 40.0,
            threads_stick: true,
            surface_opacity: 0.82,
        }
    }
}

impl Effects {
    pub fn sanitize(&mut self) {
        let c = |v: f32, lo: f32, hi: f32, d: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
        let d = Self::default();
        self.cursor_size = c(self.cursor_size, 0.5, 2.5, d.cursor_size);
        self.spotlight_strength = c(self.spotlight_strength, 0.0, 1.0, d.spotlight_strength);
        self.spotlight_radius = c(self.spotlight_radius, 80.0, 900.0, d.spotlight_radius);
        self.glow_strength = c(self.glow_strength, 0.0, 1.0, d.glow_strength);
        self.glow_size = c(self.glow_size, 4.0, 48.0, d.glow_size);
        self.backdrop_density = c(self.backdrop_density, 0.1, 3.0, d.backdrop_density);
        self.backdrop_speed = c(self.backdrop_speed, 0.1, 3.0, d.backdrop_speed);
        self.backdrop_opacity = c(self.backdrop_opacity, 0.05, 1.0, d.backdrop_opacity);
        self.backdrop_interact = c(self.backdrop_interact, 0.0, 1.0, d.backdrop_interact);
        self.grid_size = c(self.grid_size, 16.0, 120.0, d.grid_size);
        self.surface_opacity = c(self.surface_opacity, 0.3, 1.0, d.surface_opacity);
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
    pub effects: Effects,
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
            effects: Effects::default(),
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
        self.effects.sanitize();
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
    // Follow the system language. None only in settings written before 1.3.0, see `resolve_language`
    pub language_auto: Option<bool>,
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
    // Looks for new Ferrocut and tool versions on start; nothing is installed without a click
    pub auto_update_check: bool,
    // 0.0 to 1.0
    pub preview_volume: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Lang::detect_system(),
            language_auto: None,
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
            auto_update_check: true,
            preview_volume: 0.8,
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
        s.resolve_language(Lang::detect_system());
        s.sanitize();
        s
    }

    // Older versions detected the language once and then stored it like a manual choice. It counts as
    // detected if it is the system language, or English because the system language was missing then.
    fn resolve_language(&mut self, system: Lang) {
        let known_before = matches!(system, Lang::En | Lang::De | Lang::Es | Lang::Fr | Lang::Ru);
        let auto = *self
            .language_auto
            .get_or_insert(self.language == system || (self.language == Lang::En && !known_before));
        if auto {
            self.language = system;
        }
    }

    // None follows the system language
    pub fn set_language(&mut self, choice: Option<Lang>) {
        self.language_auto = Some(choice.is_none());
        self.language = choice.unwrap_or_else(Lang::detect_system);
    }

    pub fn sanitize(&mut self) {
        self.appearance.sanitize();
        self.max_parallel = self.max_parallel.clamp(1, 6);
        self.preview_volume = if self.preview_volume.is_finite() {
            self.preview_volume.clamp(0.0, 1.0)
        } else {
            0.8
        };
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
    // Downloads would otherwise ignore a proxy they cannot parse and connect directly
    if ureq::Proxy::new(s).is_err() {
        return Err(());
    }
    Ok(Some(s.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_follows_the_system_unless_chosen() {
        let resolve = |language, language_auto, system| {
            let mut s = Settings {
                language,
                language_auto,
                ..Default::default()
            };
            s.resolve_language(system);
            (s.language, s.language_auto)
        };
        // Saved by 1.2.0 or older
        assert_eq!(resolve(Lang::De, None, Lang::De), (Lang::De, Some(true)));
        assert_eq!(resolve(Lang::En, None, Lang::Pl), (Lang::Pl, Some(true)));
        assert_eq!(resolve(Lang::En, None, Lang::De), (Lang::En, Some(false)));
        // Saved by this version
        assert_eq!(resolve(Lang::De, Some(true), Lang::Fr), (Lang::Fr, Some(true)));
        assert_eq!(resolve(Lang::Tr, Some(false), Lang::De), (Lang::Tr, Some(false)));
    }

    #[test]
    fn proxy_validation() {
        assert_eq!(validate_proxy(""), Ok(None));
        assert!(validate_proxy("socks5://127.0.0.1:9050").unwrap().is_some());
        assert!(validate_proxy("ftp://x").is_err());
        assert!(validate_proxy("--exec rm").is_err());
    }
}
