// Application state, event handling, scheduling and the window shell

use crate::detect::{self, Detection, Method};
use crate::engine::{Engine, Event, Failure, FrameSlot, JobKind, JobSpec, JobUpdate, Progress, RunCfg, Shield, Stage, TrimSpec};
use crate::fmt::format_bytes;
use crate::i18n::Tr;
use crate::media::MediaInfo;
use crate::settings::{AudioFormat, Quality, STORAGE_KEY, Settings, VideoContainer};
use crate::tools::ToolStatus;
use crate::ui::icons::{self, Icon};
use crate::ui::theme::{self, Palette, font, font_bold};
use crate::ui::widgets::{self as w, Skin};
use egui::{Align2, Color32, CornerRadius, Frame, Id, Margin, Rect, Sense, Stroke, TextureHandle, Ui, pos2, vec2};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Receiver;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Download,
    Queue,
    Editor,
    Settings,
}

pub enum ProbeState {
    Idle,
    Loading {
        req: u64,
    },
    Ready {
        req: u64,
        // Shared so the download page can hold it per frame without deep-cloning formats and headers
        info: Arc<MediaInfo>,
        shield: Shield,
        thumb: Option<TextureHandle>,
        thumb_loading: bool,
    },
    Failed {
        failure: Failure,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum JobState {
    Queued,
    Running,
    Done,
    Failed,
    Cancelled,
}

pub struct Job {
    pub id: u64,
    pub title: String,
    pub meta: Vec<String>,
    pub spec: JobSpec,
    pub state: JobState,
    pub stage: Stage,
    pub progress: Progress,
    pub shield: Option<Shield>,
    pub files: Vec<PathBuf>,
    // Formatted sizes, read once when the job finishes instead of on every frame
    pub sizes: Vec<String>,
    pub failure: Option<Failure>,
}

#[derive(Clone, Debug)]
pub struct TrimUi {
    pub enabled: bool,
    pub start: f64,
    pub end: f64,
    pub start_text: String,
    pub end_text: String,
    pub precise: bool,
    pub keep_full: bool,
}

impl TrimUi {
    pub fn reset(&mut self, duration: Option<f64>) {
        self.enabled = false;
        self.start = 0.0;
        self.end = duration.unwrap_or(0.0);
        self.sync_text();
    }
    pub fn sync_text(&mut self) {
        self.start_text = crate::fmt::format_time(self.start, true);
        self.end_text = crate::fmt::format_time(self.end, true);
    }
    pub fn spec(&self) -> TrimSpec {
        TrimSpec {
            start: self.start,
            end: self.end,
            precise: self.precise,
            keep_full: self.keep_full,
        }
    }
}

impl Default for TrimUi {
    fn default() -> Self {
        Self {
            enabled: false,
            start: 0.0,
            end: 0.0,
            start_text: String::new(),
            end_text: String::new(),
            precise: false,
            keep_full: false,
        }
    }
}

pub struct FrameView {
    pub texture: Option<TextureHandle>,
    pub want: Option<f64>,
    pub have: Option<f64>,
    pub inflight: Option<(u64, f64)>,
    pub changed_at: f64,
}

pub struct Editor {
    pub path: PathBuf,
    pub req: u64,
    pub loading: bool,
    pub error: Option<String>,
    pub duration: Option<f64>,
    pub has_video: bool,
    pub has_audio: bool,
    pub trim: TrimUi,
    pub frames: [FrameView; 2],
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub born: f64,
}

pub struct InstallState {
    pub running: bool,
    pub items: Vec<(crate::installer::Component, crate::installer::Stage)>,
}

// Ferrocut and tool updates: what the last check found and how the self-update is going
#[derive(Default)]
pub struct UpdateCenter {
    pub checking: bool,
    // The running check was started from the button, so its result is always reported
    pub manual: bool,
    pub auto_done: bool,
    pub checked: bool,
    pub check_error: Option<String>,
    pub app: Option<crate::updater::Release>,
    pub tools: Vec<crate::installer::ToolUpdate>,
    pub dismissed: bool,
    pub running: bool,
    pub stage: Option<crate::installer::Stage>,
    pub error: Option<crate::updater::Fail>,
    // Set once the new version is in place and only the restart is left
    pub restart: Option<PathBuf>,
}

impl UpdateCenter {
    pub fn count(&self) -> usize {
        usize::from(self.app.is_some()) + self.tools.len()
    }
}

pub struct App {
    pub settings: Settings,
    pub skin: Skin,
    pub engine: Engine,
    rx: Receiver<Event>,
    pub tools: Option<Arc<ToolStatus>>,
    pub tools_busy: bool,
    pub shadow_check: Vec<crate::installer::Component>,
    pub update_busy: bool,
    pub update_msg: Option<Result<String, String>>,
    pub page: Page,
    pub url_input: String,
    pub input_changed_at: f64,
    pub probed_input: String,
    pub detection: Option<Detection>,
    pub multi: Vec<String>,
    pub probe: ProbeState,
    pub seq: u64,
    pub quality: Quality,
    pub container: VideoContainer,
    pub audio: AudioFormat,
    pub compat: bool,
    pub trim: TrimUi,
    pub jobs: Vec<Job>,
    pub editor: Option<Editor>,
    pub preview: Option<crate::ui::preview::Preview>,
    pub toasts: Vec<Toast>,
    clipboard: Option<arboard::Clipboard>,
    last_clip: String,
    next_clip_poll: f64,
    applied_appearance: Option<crate::settings::Appearance>,
    applied_font: Option<crate::settings::FontChoice>,
    pub install: Option<InstallState>,
    pub cookie_file_text: String,
    fx: crate::ui::fx::Fx,
    applied_title_bar: Option<crate::settings::TitleBar>,
    pub updates: UpdateCenter,
    // The updated program to start when this one has closed
    relaunch: Option<PathBuf>,
}

const TOAST_LIFE: f64 = 4.0;

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let settings = Settings::load(cc.storage);
        let skin = Skin::new(&settings.appearance);
        let (engine, rx) = Engine::new(cc.egui_ctx.clone());
        engine.check_tools(settings.ytdlp_path.clone(), settings.ffmpeg_path.clone());
        engine.clean_stale_work_dirs(settings.output_dir.clone());
        let cookie_file_text = match &settings.antibot.cookies {
            crate::settings::CookieSource::File(p) => p.display().to_string(),
            _ => String::new(),
        };
        let mut app = Self {
            quality: settings.default_quality,
            container: settings.video_container,
            audio: settings.audio_format,
            compat: settings.compat_h264,
            settings,
            skin,
            engine,
            rx,
            tools: None,
            tools_busy: true,
            shadow_check: Vec::new(),
            update_busy: false,
            update_msg: None,
            page: Page::Download,
            url_input: String::new(),
            input_changed_at: 0.0,
            probed_input: String::new(),
            detection: None,
            multi: Vec::new(),
            probe: ProbeState::Idle,
            seq: 0,
            trim: TrimUi::default(),
            jobs: Vec::new(),
            editor: None,
            preview: None,
            toasts: Vec::new(),
            clipboard: arboard::Clipboard::new().ok(),
            last_clip: String::new(),
            next_clip_poll: 0.0,
            applied_appearance: None,
            applied_font: None,
            install: None,
            cookie_file_text,
            fx: crate::ui::fx::Fx::default(),
            applied_title_bar: None,
            updates: UpdateCenter::default(),
            relaunch: None,
        };
        app.apply_theme(&cc.egui_ctx);
        // Debug builds only: fills the update notice with sample data for UI work and screenshots
        #[cfg(debug_assertions)]
        if std::env::var_os("FERROCUT_DEMO_UPDATE").is_some() {
            app.updates.auto_done = true;
            app.updates.app = Some(crate::updater::Release {
                version: "1.3.0".into(),
                page: crate::updater::releases_page(),
                notes: String::new(),
                asset: Some(crate::updater::Asset {
                    name: "ferrocut-1.3.0-windows-x64.exe".into(),
                    url: String::new(),
                    size: 14_200_000,
                    sha256: None,
                    sums_url: None,
                }),
            });
            app.updates.tools = vec![crate::installer::ToolUpdate {
                component: crate::installer::Component::YtDlp,
                latest: "2026.12.20".into(),
            }];
        }
        if crate::updater::just_updated() {
            let msg = app.tr().upd_done.replace("{v}", crate::updater::VERSION);
            app.toast(&cc.egui_ctx, ToastKind::Success, msg);
        }
        app
    }

    pub fn tr(&self) -> &'static Tr {
        self.settings.language.tr()
    }

    pub fn now(ctx: &egui::Context) -> f64 {
        ctx.input(|i| i.time)
    }

    // Re-applies colors, shapes, spacing, scale and font whenever the appearance settings change
    fn apply_theme(&mut self, ctx: &egui::Context) {
        if self.applied_appearance.as_ref() == Some(&self.settings.appearance) {
            return;
        }
        let app = self.settings.appearance.clone();
        if self.applied_font.as_ref() != Some(&app.font) {
            if theme::install_fonts(ctx, &app.font).is_err() {
                self.settings.appearance.font = crate::settings::FontChoice::Inter;
                let msg = self.tr().font_invalid;
                self.toast(ctx, ToastKind::Error, msg);
            }
            self.applied_font = Some(self.settings.appearance.font.clone());
        }
        self.skin = Skin::new(&app);
        theme::apply(ctx, &self.skin.pal, &app);
        if (ctx.zoom_factor() - app.ui_scale).abs() > 0.001 {
            ctx.set_zoom_factor(app.ui_scale);
        }
        // The custom title bars replace the system frame
        if self.applied_title_bar != Some(app.effects.title_bar) {
            let native = app.effects.title_bar == crate::settings::TitleBar::Native;
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(native));
            self.applied_title_bar = Some(app.effects.title_bar);
        }
        self.applied_appearance = Some(self.settings.appearance.clone());
    }

    pub fn missing_components(&self) -> Vec<crate::installer::Component> {
        use crate::installer::Component;
        let Some(ts) = &self.tools else { return Vec::new() };
        let mut v = Vec::new();
        if !ts.ytdlp.ok() {
            v.push(Component::YtDlp);
        }
        if !ts.ffmpeg.ok() || !ts.ffprobe.ok() {
            v.push(Component::Ffmpeg);
        }
        if ts.js_runtime.is_none() {
            v.push(Component::Deno);
        }
        v
    }

    // After an install, tell the user when a custom path keeps an older copy in use
    fn warn_shadowed_tools(&mut self, ctx: &egui::Context) {
        use crate::installer::Component;
        let comps = std::mem::take(&mut self.shadow_check);
        let (Some(ts), Some(managed)) = (self.tools.clone(), crate::installer::managed_bin_dir()) else {
            return;
        };
        let t = self.tr();
        for c in comps {
            let active = match c {
                Component::YtDlp => ts.ytdlp.path.clone(),
                Component::Ffmpeg => ts.ffmpeg.path.clone(),
                Component::Deno => ts.js_runtime.as_ref().map(|(_, p)| p.clone()),
            };
            if let Some(path) = active
                && !path.starts_with(&managed)
            {
                let msg = t
                    .inst_shadowed
                    .replace("{tool}", c.name())
                    .replace("{path}", &path.display().to_string());
                self.toast(ctx, ToastKind::Error, msg);
            }
        }
    }

    pub fn start_install(&mut self, ctx: &egui::Context, components: Vec<crate::installer::Component>) {
        if components.is_empty() || self.install.as_ref().is_some_and(|i| i.running) {
            return;
        }
        if self.jobs.iter().any(|j| j.state == JobState::Running) {
            let msg = self.tr().inst_busy;
            self.toast(ctx, ToastKind::Info, msg);
            return;
        }
        if self.updates.running || self.update_busy {
            let msg = self.tr().upd_busy;
            self.toast(ctx, ToastKind::Info, msg);
            return;
        }
        let proxy = self.proxy();
        self.install = Some(InstallState {
            running: true,
            items: components.iter().map(|c| (*c, crate::installer::Stage::Waiting)).collect(),
        });
        self.engine.install(components, proxy);
    }

    fn proxy(&self) -> Option<String> {
        crate::settings::validate_proxy(&self.settings.antibot.proxy).ok().flatten()
    }

    // ---------- updates ----------

    // Looks for a newer Ferrocut and newer releases of the tools Ferrocut manages
    pub fn check_updates(&mut self, ctx: &egui::Context, manual: bool) {
        use crate::engine::ToolProbe;
        use crate::installer::Component;
        if self.updates.checking {
            self.updates.manual |= manual;
            return;
        }
        // A tool install changes the versions being compared; it re-checks tools when it is done
        if self.install.as_ref().is_some_and(|i| i.running) || self.updates.running {
            if manual {
                let msg = self.tr().upd_busy;
                self.toast(ctx, ToastKind::Info, msg);
            }
            return;
        }
        let mut probes = Vec::new();
        if let Some(ts) = &self.tools {
            if ts.ytdlp.ok()
                && let Some(path) = ts.ytdlp.path.clone()
            {
                probes.push(ToolProbe {
                    component: Component::YtDlp,
                    path,
                    version: ts.ytdlp.version.clone(),
                    allow_external: self.settings.ytdlp_path.trim().is_empty(),
                });
            }
            if ts.ffmpeg.ok()
                && ts.ffprobe.ok()
                && let Some(path) = ts.ffmpeg.path.clone()
            {
                probes.push(ToolProbe {
                    component: Component::Ffmpeg,
                    path,
                    version: ts.ffmpeg.version.clone(),
                    allow_external: false,
                });
            }
            if let Some((_, path)) = &ts.js_runtime {
                let is_deno = path.file_stem().is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case("deno"));
                if is_deno {
                    probes.push(ToolProbe {
                        component: Component::Deno,
                        path: path.clone(),
                        version: None,
                        allow_external: false,
                    });
                }
            }
        }
        self.updates.checking = true;
        self.updates.manual = manual;
        self.engine.check_updates(probes, self.proxy());
    }

    // True while something would be interrupted by replacing the program
    fn busy_for_update(&self) -> bool {
        self.jobs.iter().any(|j| matches!(j.state, JobState::Running | JobState::Queued))
            || self.install.as_ref().is_some_and(|i| i.running)
            || self.editor.as_ref().is_some_and(|e| e.loading)
    }

    pub fn start_self_update(&mut self, ctx: &egui::Context) {
        let Some(rel) = self.updates.app.clone() else { return };
        if self.updates.running || self.updates.restart.is_some() {
            return;
        }
        if rel.asset.is_none() {
            ctx.open_url(egui::OpenUrl::new_tab(rel.page));
            return;
        }
        if self.busy_for_update() {
            let msg = self.tr().upd_busy;
            self.toast(ctx, ToastKind::Info, msg);
            return;
        }
        self.updates.running = true;
        self.updates.error = None;
        self.updates.stage = Some(crate::installer::Stage::Waiting);
        self.engine.self_update(rel, self.proxy());
    }

    pub fn cancel_self_update(&mut self) {
        if self.updates.running {
            self.engine.cancel_self_update();
        }
    }

    // Closes the window; the new version is started from `on_exit` once everything is saved
    pub fn restart_into_update(&mut self, ctx: &egui::Context) {
        let Some(exe) = self.updates.restart.clone() else { return };
        if self.busy_for_update() {
            let msg = self.tr().upd_busy;
            self.toast(ctx, ToastKind::Info, msg);
            return;
        }
        self.relaunch = Some(exe);
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    pub fn install_tool_updates(&mut self, ctx: &egui::Context) {
        let comps: Vec<_> = self.updates.tools.iter().map(|u| u.component).collect();
        self.start_install(ctx, comps);
    }

    pub fn run_cfg(&self) -> Option<RunCfg> {
        self.tools.as_ref().map(|t| RunCfg {
            settings: self.settings.clone(),
            tools: t.clone(),
        })
    }

    pub fn toast(&mut self, ctx: &egui::Context, kind: ToastKind, text: impl Into<String>) {
        self.toasts.push(Toast {
            text: text.into(),
            kind,
            born: Self::now(ctx),
        });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    // yt-dlp replaces its own file, which must not happen while a job or an install is using it
    pub fn update_ytdlp(&mut self, ctx: &egui::Context, path: PathBuf) {
        if self.update_busy {
            return;
        }
        if self.jobs.iter().any(|j| j.state == JobState::Running) || self.install.as_ref().is_some_and(|i| i.running) {
            let msg = self.tr().inst_busy;
            self.toast(ctx, ToastKind::Info, msg);
            return;
        }
        self.update_busy = true;
        self.update_msg = None;
        self.engine.update_ytdlp(path);
    }

    pub fn recheck_tools(&mut self) {
        self.tools_busy = true;
        self.engine
            .check_tools(self.settings.ytdlp_path.clone(), self.settings.ffmpeg_path.clone());
    }

    // ---------- link input ----------

    pub fn on_input_changed(&mut self, ctx: &egui::Context) {
        self.input_changed_at = Self::now(ctx);
        let urls = detect::extract_urls(&self.url_input);
        // Shared texts such as "Look at this https://…" contain exactly one link among other words
        self.detection = match urls.first() {
            Some(first) if urls.len() > 1 => detect::detect(first),
            first => detect::detect(&self.url_input).or_else(|| detect::detect(first?)),
        };
        self.multi = if urls.len() > 1 { urls } else { Vec::new() };
        if self.detection.is_none() {
            self.cancel_probe();
            self.probe = ProbeState::Idle;
            self.probed_input.clear();
        }
    }

    fn cancel_probe(&mut self) {
        if let ProbeState::Loading { req } = self.probe {
            self.engine.cancel_probe(req);
        }
    }

    pub fn probe_now(&mut self, ctx: &egui::Context) {
        let (Some(det), Some(cfg)) = (self.detection.clone(), self.run_cfg()) else {
            return;
        };
        self.cancel_probe();
        self.seq += 1;
        let req = self.seq;
        self.probed_input = det.url.to_string();
        self.probe = ProbeState::Loading { req };
        self.quality = self.settings.default_quality;
        self.container = self.settings.video_container;
        self.audio = self.settings.audio_format;
        self.compat = self.settings.compat_h264;
        self.trim = TrimUi::default();
        self.engine.probe(req, det, cfg);
        ctx.request_repaint();
    }

    pub fn paste_from_clipboard(&mut self, ctx: &egui::Context) {
        let text = self.clipboard.as_mut().and_then(|c| c.get_text().ok()).unwrap_or_default();
        if text.trim().is_empty() {
            let msg = self.tr().clipboard_empty;
            self.toast(ctx, ToastKind::Info, msg);
            return;
        }
        self.url_input = text.trim().chars().take(20_000).collect();
        self.last_clip = text;
        self.on_input_changed(ctx);
        self.probe_now(ctx);
    }

    // ---------- jobs ----------

    pub fn enqueue_current(&mut self, ctx: &egui::Context) {
        let ProbeState::Ready { info, shield, .. } = &self.probe else {
            return;
        };
        // Right after the link was edited the preview still shows the previous video
        let Some(det) = self.detection.clone().filter(|d| d.url.as_str() == self.probed_input) else {
            return;
        };
        let playlist = info.playlist_count.is_some();
        let quality = if info.audio_only_source { Quality::Audio } else { self.quality };
        let trim = (self.trim.enabled && !playlist && info.duration.is_some() && self.trim.end > self.trim.start).then(|| self.trim.spec());
        let kind = JobKind::Download {
            quality,
            container: self.container,
            audio: self.audio,
            compat: self.compat,
            trim,
            playlist,
        };
        let spec = JobSpec {
            url: det.url.to_string(),
            method: det.method,
            kind,
            shield: Some(*shield),
        };
        let title = info.title.clone();
        let subtitle = self.describe(&det, quality, trim.as_ref());
        self.push_job(ctx, title, subtitle, spec);
    }

    pub fn enqueue_multi(&mut self, ctx: &egui::Context) {
        let urls = std::mem::take(&mut self.multi);
        let mut added = 0;
        for u in urls {
            let Some(det) = detect::detect(&u) else {
                continue;
            };
            let kind = JobKind::Download {
                quality: self.settings.default_quality,
                container: self.settings.video_container,
                audio: self.settings.audio_format,
                compat: self.settings.compat_h264,
                trim: None,
                playlist: false,
            };
            let subtitle = self.describe(&det, self.settings.default_quality, None);
            let spec = JobSpec {
                url: det.url.to_string(),
                method: det.method,
                kind,
                shield: None,
            };
            self.push_job_silent(crate::fmt::clean_display(&u, 120), subtitle, spec);
            added += 1;
        }
        let msg = self.tr().added_n.replace("{n}", &added.to_string());
        self.toast(ctx, ToastKind::Success, msg);
        self.url_input.clear();
        self.on_input_changed(ctx);
        if self.settings.open_queue_on_add {
            self.page = Page::Queue;
        }
    }

    fn describe(&self, det: &Detection, quality: Quality, trim: Option<&TrimSpec>) -> Vec<String> {
        let t = self.tr();
        let source = det.platform.map(|p| p.name().to_string()).unwrap_or_else(|| det.host.clone());
        let mut meta = vec![source, method_label(t, det.method).to_string()];
        if det.method != Method::Direct {
            meta.push(match quality {
                Quality::Best => t.q_best.to_string(),
                Quality::MaxHeight(h) => format!("≤ {h}p"),
                Quality::Audio => t.q_audio.to_string(),
            });
        }
        if let Some(tr) = trim {
            meta.push(format!(
                "{} – {}",
                crate::fmt::format_time(tr.start, false),
                crate::fmt::format_time(tr.end, false)
            ));
        }
        meta
    }

    fn push_job_silent(&mut self, title: String, meta: Vec<String>, spec: JobSpec) -> u64 {
        self.seq += 1;
        let id = self.seq;
        self.jobs.push(Job {
            id,
            title,
            meta,
            spec,
            state: JobState::Queued,
            stage: Stage::Starting,
            progress: Progress::default(),
            shield: None,
            files: Vec::new(),
            sizes: Vec::new(),
            failure: None,
        });
        id
    }

    pub fn push_job(&mut self, ctx: &egui::Context, title: String, meta: Vec<String>, spec: JobSpec) {
        self.push_job_silent(title, meta, spec);
        let msg = self.tr().added_to_queue;
        self.toast(ctx, ToastKind::Success, msg);
        if self.settings.open_queue_on_add {
            self.page = Page::Queue;
        }
    }

    pub fn retry_job(&mut self, id: u64) {
        if let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) {
            j.state = JobState::Queued;
            j.stage = Stage::Starting;
            j.progress = Progress::default();
            j.failure = None;
            j.files.clear();
            j.sizes.clear();
            // Retry with the countermeasures that were last in effect
            j.spec.shield = j.shield.or(j.spec.shield);
            j.shield = None;
        }
    }

    pub fn cancel_job(&mut self, id: u64) {
        if let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) {
            match j.state {
                JobState::Queued => j.state = JobState::Cancelled,
                JobState::Running => self.engine.cancel_job(id),
                _ => {}
            }
        }
    }

    fn schedule(&mut self) {
        let Some(cfg) = self.run_cfg() else { return };
        let running = self.jobs.iter().filter(|j| j.state == JobState::Running).count();
        let free = (self.settings.max_parallel as usize).saturating_sub(running);
        let ids: Vec<u64> = self
            .jobs
            .iter()
            .filter(|j| j.state == JobState::Queued)
            .take(free)
            .map(|j| j.id)
            .collect();
        for id in ids {
            if let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) {
                j.state = JobState::Running;
                self.engine.start_job(id, j.spec.clone(), cfg.clone());
            }
        }
    }

    // ---------- editor ----------

    pub fn open_in_editor(&mut self, path: PathBuf) {
        let Some(tools) = self.tools.clone() else {
            return;
        };
        self.seq += 1;
        let req = self.seq;
        let blank = || FrameView {
            texture: None,
            want: None,
            have: None,
            inflight: None,
            changed_at: 0.0,
        };
        self.editor = Some(Editor {
            path: path.clone(),
            req,
            loading: true,
            error: None,
            duration: None,
            has_video: true,
            has_audio: true,
            trim: TrimUi {
                enabled: true,
                keep_full: true,
                ..Default::default()
            },
            frames: [blank(), blank()],
        });
        self.engine.probe_local(req, path, tools);
        self.page = Page::Editor;
    }

    pub fn editor_frames_changed(&mut self, now: f64) {
        if let Some(ed) = &mut self.editor {
            let end_at = (ed.trim.end - 0.08).max(ed.trim.start);
            for (slot, at) in [(0usize, ed.trim.start), (1usize, end_at)] {
                let f = &mut ed.frames[slot];
                if f.want.is_none_or(|w| (w - at).abs() > 0.01) {
                    f.want = Some(at);
                    f.changed_at = now;
                }
            }
        }
    }

    fn pump_frames(&mut self, now: f64) {
        let Some(tools) = self.tools.clone() else {
            return;
        };
        let Some(ed) = &mut self.editor else { return };
        if !ed.has_video || ed.duration.is_none() {
            return;
        }
        for (i, slot) in [FrameSlot::Start, FrameSlot::End].into_iter().enumerate() {
            let f = &mut ed.frames[i];
            let Some(want) = f.want else { continue };
            if f.inflight.is_none() && f.have != Some(want) && now - f.changed_at > 0.2 {
                self.seq += 1;
                f.inflight = Some((self.seq, want));
                self.engine.frame(self.seq, slot, ed.path.clone(), want, tools.clone());
            }
        }
    }

    pub fn save_editor_clip(&mut self, ctx: &egui::Context) {
        let Some(ed) = &self.editor else { return };
        if ed.duration.is_none() || ed.trim.end <= ed.trim.start {
            return;
        }
        let name = ed.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let spec = JobSpec {
            url: String::new(),
            method: Method::Direct,
            kind: JobKind::LocalTrim {
                input: ed.path.clone(),
                trim: ed.trim.spec(),
            },
            shield: None,
        };
        let t = self.tr();
        let subtitle = vec![
            t.local_file.to_string(),
            format!(
                "{} – {}",
                crate::fmt::format_time(ed.trim.start, false),
                crate::fmt::format_time(ed.trim.end, false)
            ),
            (if ed.trim.precise { t.mode_precise } else { t.mode_fast }).to_string(),
        ];
        // Windows cannot delete the original while the preview is reading it
        self.preview = None;
        self.push_job(ctx, crate::fmt::clean_display(&name, 160), subtitle, spec);
    }

    // ---------- events ----------

    fn handle_event(&mut self, ctx: &egui::Context, ev: Event) {
        match ev {
            Event::Tools(status) => {
                self.tools = Some(status);
                self.tools_busy = false;
                self.warn_shadowed_tools(ctx);
                // The automatic check needs the installed versions, so it waits for the first tool check
                if !self.updates.auto_done {
                    self.updates.auto_done = true;
                    if self.settings.auto_update_check {
                        self.check_updates(ctx, false);
                    }
                }
            }
            Event::UpdateCheck { app, tools } => {
                let manual = std::mem::take(&mut self.updates.manual);
                self.updates.checking = false;
                self.updates.checked = true;
                let before = self.updates.count();
                let prev_app = self.updates.app.as_ref().map(|r| r.version.clone());
                match app {
                    Ok(crate::updater::Check::Available(rel)) => {
                        // Keep a finished download; a restart into it is all that is left
                        if self.updates.restart.is_none() && !self.updates.running {
                            self.updates.app = Some(rel);
                        }
                        self.updates.check_error = None;
                    }
                    Ok(crate::updater::Check::UpToDate) => {
                        if !self.updates.running && self.updates.restart.is_none() {
                            self.updates.app = None;
                        }
                        self.updates.check_error = None;
                    }
                    Err(e) => self.updates.check_error = Some(e),
                }
                self.updates.tools = tools;
                let new_app = self.updates.app.as_ref().map(|r| r.version.clone());
                // Show the card again when something new turned up or the user asked
                if manual || self.updates.count() > before || new_app != prev_app {
                    self.updates.dismissed = false;
                }
                // A failure from an older release says nothing about a newer one
                if new_app != prev_app {
                    self.updates.error = None;
                }
                let t = self.tr();
                if manual && self.updates.count() == 0 {
                    match self.updates.check_error.clone() {
                        Some(e) => {
                            let msg = t.upd_check_failed.replace("{e}", &crate::fmt::clean_display(&e, 160));
                            self.toast(ctx, ToastKind::Error, msg);
                        }
                        None => self.toast(ctx, ToastKind::Success, t.upd_uptodate),
                    }
                }
            }
            Event::SelfUpdate(stage) => {
                if self.updates.running {
                    self.updates.stage = Some(stage);
                }
            }
            Event::SelfUpdateFinished(result) => {
                self.updates.running = false;
                self.updates.stage = None;
                match result {
                    Ok(exe) => {
                        self.updates.restart = Some(exe);
                        self.updates.dismissed = false;
                        // Restart right away unless that would interrupt something
                        if !self.busy_for_update() {
                            self.restart_into_update(ctx);
                        }
                    }
                    Err(crate::updater::Fail::Cancelled) => {}
                    Err(fail) => {
                        let msg = update_fail_text(self.tr(), &fail);
                        self.updates.error = Some(fail);
                        self.updates.dismissed = false;
                        self.toast(ctx, ToastKind::Error, msg);
                    }
                }
            }
            Event::Install { component, stage } => {
                if let Some(st) = &mut self.install
                    && let Some(item) = st.items.iter_mut().find(|(c, _)| *c == component)
                {
                    item.1 = stage;
                }
            }
            Event::InstallFinished => {
                use crate::installer::Stage;
                let items = self.install.as_ref().map(|st| st.items.clone()).unwrap_or_default();
                let ok = items.iter().all(|(_, s)| matches!(s, Stage::Done(_) | Stage::UpToDate(_)));
                let all_current = items.iter().all(|(_, s)| matches!(s, Stage::UpToDate(_)));
                if let Some(st) = &mut self.install {
                    st.running = false;
                }
                self.shadow_check = items
                    .iter()
                    .filter(|(_, s)| matches!(s, Stage::Done(_) | Stage::UpToDate(_)))
                    .map(|(c, _)| *c)
                    .collect();
                // Updated tools no longer need a notice
                self.updates.tools.retain(|u| {
                    !items
                        .iter()
                        .any(|(c, s)| *c == u.component && matches!(s, Stage::Done(_) | Stage::UpToDate(_)))
                });
                self.recheck_tools();
                let t = self.tr();
                if !ok {
                    self.toast(ctx, ToastKind::Error, t.inst_some_failed);
                } else if all_current {
                    self.toast(ctx, ToastKind::Info, t.inst_all_uptodate);
                } else {
                    self.toast(ctx, ToastKind::Success, t.inst_finished);
                }
            }
            Event::UpdateDone(res) => {
                self.update_busy = false;
                self.update_msg = Some(res);
                self.recheck_tools();
            }
            Event::Probe { req, result } => {
                if !matches!(self.probe, ProbeState::Loading { req: r } if r == req) {
                    return;
                }
                self.probe = match result {
                    Ok((info, shield)) => {
                        self.trim.reset(info.duration);
                        if info.audio_only_source {
                            self.quality = Quality::Audio;
                        } else if let Quality::MaxHeight(h) = self.quality {
                            // Keep the user's cap: pick the best listed height that does not exceed it
                            // or, if even the smallest is larger, that one instead of jumping to the best
                            let heights = || info.qualities.iter().map(|q| q.height);
                            self.quality = heights()
                                .filter(|q| *q <= h)
                                .max()
                                .or_else(|| heights().min())
                                .map_or(self.quality, Quality::MaxHeight);
                        }
                        let thumb_loading = info.thumbnail.is_some();
                        ProbeState::Ready {
                            req,
                            info: Arc::new(info),
                            shield,
                            thumb: None,
                            thumb_loading,
                        }
                    }
                    Err(failure) => ProbeState::Failed { failure },
                };
            }
            Event::Thumb { req, image } => {
                if let ProbeState::Ready {
                    req: r,
                    thumb,
                    thumb_loading,
                    ..
                } = &mut self.probe
                    && *r == req
                {
                    *thumb_loading = false;
                    *thumb = image.map(|img| ctx.load_texture(format!("thumb-{req}"), img, egui::TextureOptions::LINEAR));
                }
            }
            Event::LocalProbe { req, result } => {
                let now = Self::now(ctx);
                if let Some(ed) = &mut self.editor
                    && ed.req == req
                {
                    ed.loading = false;
                    match result {
                        Ok(p) if p.duration.is_some() => {
                            ed.duration = p.duration;
                            ed.has_video = p.has_video;
                            ed.has_audio = p.has_audio;
                            ed.trim.start = 0.0;
                            ed.trim.end = p.duration.unwrap_or(0.0);
                            ed.trim.sync_text();
                        }
                        Ok(_) => ed.error = Some(self.settings.language.tr().err_no_duration.to_string()),
                        Err(e) => ed.error = Some(e),
                    }
                }
                self.editor_frames_changed(now - 1.0);
            }
            Event::Frame { req, slot, image } => {
                if let Some(ed) = &mut self.editor {
                    let f = &mut ed.frames[if slot == FrameSlot::Start { 0 } else { 1 }];
                    if let Some((r, at)) = f.inflight
                        && r == req
                    {
                        f.inflight = None;
                        f.have = Some(at);
                        if let Some(img) = image {
                            f.texture = Some(ctx.load_texture(format!("frame-{req}"), img, egui::TextureOptions::LINEAR));
                        }
                    }
                }
            }
            Event::Job { id, update } => self.on_job_update(ctx, id, update),
        }
    }

    fn on_job_update(&mut self, ctx: &egui::Context, id: u64, update: JobUpdate) {
        let t = self.tr();
        let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) else {
            return;
        };
        let mut toast: Option<(ToastKind, String)> = None;
        let mut deleted: Option<PathBuf> = None;
        match update {
            JobUpdate::Stage(s) => {
                if matches!(s, Stage::Cutting) {
                    job.progress = Progress::default();
                }
                job.stage = s;
            }
            JobUpdate::Progress(p) => job.progress = p,
            JobUpdate::Shield(s) => job.shield = Some(s),
            JobUpdate::Done(files) => {
                job.state = JobState::Done;
                job.progress.fraction = Some(1.0);
                if job.title.starts_with("http")
                    && let Some(name) = files.last().and_then(|f| f.file_name())
                {
                    job.title = name.to_string_lossy().into_owned();
                }
                let name = files
                    .last()
                    .and_then(|f| f.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                job.sizes = files
                    .iter()
                    .map(|f| std::fs::metadata(f).map(|m| format_bytes(m.len())).unwrap_or_default())
                    .collect();
                job.files = files;
                if let JobKind::LocalTrim { input, trim } = &job.spec.kind
                    && !trim.keep_full
                {
                    deleted = Some(input.clone());
                }
                toast = Some((ToastKind::Success, format!("{} {}", t.saved, crate::fmt::clean_display(&name, 60))));
            }
            JobUpdate::Failed(f) => {
                job.state = JobState::Failed;
                toast = Some((
                    ToastKind::Error,
                    format!("{}: {}", crate::fmt::clean_display(&job.title, 40), error_title(t, f.kind)),
                ));
                job.failure = Some(f);
            }
            JobUpdate::Cancelled => job.state = JobState::Cancelled,
        }
        // The editor must not keep offering a file that the cut has just removed
        if deleted.is_some() && self.editor.as_ref().map(|e| &e.path) == deleted.as_ref() {
            self.editor = None;
        }
        if let Some((k, s)) = toast {
            self.toast(ctx, k, s);
        }
    }

    fn poll_clipboard(&mut self, ctx: &egui::Context, now: f64) {
        if !self.settings.watch_clipboard || now < self.next_clip_poll {
            if self.settings.watch_clipboard {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64((self.next_clip_poll - now).max(0.05)));
            }
            return;
        }
        self.next_clip_poll = now + 1.2;
        ctx.request_repaint_after(std::time::Duration::from_millis(1200));
        let Some(text) = self.clipboard.as_mut().and_then(|c| c.get_text().ok()) else {
            return;
        };
        if text == self.last_clip {
            return;
        }
        self.last_clip = text.clone();
        let trimmed = text.trim();
        if trimmed.len() > 4096 || trimmed == self.url_input.trim() {
            return;
        }
        if let Some(det) = detect::detect(trimmed)
            && det.method != Method::Generic
        {
            self.url_input = trimmed.to_string();
            self.on_input_changed(ctx);
            self.probe_now(ctx);
            let msg = self.tr().clipboard_detected;
            self.toast(ctx, ToastKind::Info, msg);
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        });
        if let Some(path) = dropped.into_iter().find(|p| crate::fsx::is_media_ext(&crate::fsx::ext_of(p))) {
            self.open_in_editor(path);
        }
    }

    // ---------- shell ----------

    fn sidebar(&mut self, ui: &mut Ui) {
        let skin = self.skin;
        let pal = skin.pal;
        let t = self.tr();
        ui.add_space(20.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            let (rect, _) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
            ui.painter().rect_filled(rect, skin.r(8), pal.accent);
            icons::paint(ui.painter(), icons::square(rect.center(), 17.0), Icon::Cut, pal.on_accent);
            ui.add_space(4.0);
            ui.label(egui::RichText::new("Ferrocut").font(font_bold(17.0)).color(pal.text));
        });
        ui.add_space(24.0);

        let active_jobs = self
            .jobs
            .iter()
            .filter(|j| matches!(j.state, JobState::Queued | JobState::Running))
            .count();
        let items = [
            (Page::Download, Icon::Download, t.nav_download, 0usize),
            (Page::Queue, Icon::Queue, t.nav_queue, active_jobs),
            (Page::Editor, Icon::Cut, t.nav_editor, 0),
            (Page::Settings, Icon::Sliders, t.nav_settings, self.updates.count()),
        ];
        let item_h = 38.0;
        let gap = 2.0;
        ui.spacing_mut().item_spacing.y = gap;
        let top = ui.cursor().top();
        let width = ui.available_width();
        let sel_index = items.iter().position(|i| i.0 == self.page).unwrap_or(0) as f32;
        let y = ui
            .ctx()
            .animate_value_with_time(Id::unique("nav-pill"), sel_index * (item_h + gap), 0.18);
        let pill = Rect::from_min_size(pos2(ui.cursor().left(), top + y), vec2(width, item_h));
        ui.painter().rect_filled(pill, skin.r(8), pal.elevated);
        let bar = Rect::from_min_size(pos2(pill.left(), pill.top() + 11.0), vec2(3.0, item_h - 22.0));
        skin.glow(ui.painter(), bar, skin.r(2), 0.9);
        ui.painter().rect_filled(bar, skin.r(2), pal.accent);

        for (page, icon, label, count) in items {
            let (rect, resp) = ui.allocate_exact_size(vec2(width, item_h), Sense::click());
            let hover = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
            let selected = self.page == page;
            if hover > 0.0 && !selected {
                ui.painter().rect_filled(rect, skin.r(8), Palette::alpha(pal.elevated, hover * 0.6));
            }
            let col = if selected {
                pal.text
            } else {
                Palette::mix(pal.dim, pal.text, hover)
            };
            let icol = if selected { pal.accent } else { col };
            icons::paint(
                ui.painter(),
                icons::square(pos2(rect.left() + 22.0, rect.center().y), 16.0),
                icon,
                icol,
            );
            ui.painter().text(
                pos2(rect.left() + 42.0, rect.center().y),
                Align2::LEFT_CENTER,
                label,
                font_bold(13.5),
                col,
            );
            if count > 0 {
                let g = ui.painter().layout_no_wrap(count.to_string(), font_bold(11.0), pal.accent);
                let b = Rect::from_center_size(pos2(rect.right() - 20.0, rect.center().y), vec2(g.size().x.max(8.0) + 12.0, 18.0));
                ui.painter().rect_filled(b, skin.r(9), pal.accent_soft());
                ui.painter().galley(b.center() - g.size() / 2.0, g, pal.accent);
            }
            if resp.clicked() {
                self.page = page;
            }
            resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        }

        // Tool status and language switch, anchored to the bottom
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.spacing_mut().interact_size.y = 18.0;
        let tools = self.tools.clone();
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                icons::show(ui, Icon::Globe, 15.0, pal.dim);
                let width = ui.available_width();
                w::language_combo(ui, "lang-quick", width, &mut self.settings);
            });
            ui.add_space(6.0);
            let rows: [(&str, Option<bool>, String); 3] = match &tools {
                None => [
                    ("yt-dlp", None, String::new()),
                    ("FFmpeg", None, String::new()),
                    ("JS", None, String::new()),
                ],
                Some(ts) => [
                    ("yt-dlp", Some(ts.ytdlp.ok()), ts.ytdlp.version.clone().unwrap_or_default()),
                    ("FFmpeg", Some(ts.ffmpeg.ok()), ts.ffmpeg.version.clone().unwrap_or_default()),
                    (
                        "JS",
                        Some(ts.js_runtime.is_some()),
                        ts.js_runtime.as_ref().map(|r| r.0.clone()).unwrap_or_default(),
                    ),
                ],
            };
            // The layout is bottom-up, so rows are added in reverse
            for (name, ok, ver) in rows.into_iter().rev() {
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    let (r, _) = ui.allocate_exact_size(vec2(8.0, 16.0), Sense::hover());
                    let c = match ok {
                        None => pal.faint,
                        Some(true) => pal.success,
                        Some(false) if name == "JS" => pal.warning,
                        Some(false) => pal.danger,
                    };
                    ui.painter().circle_filled(r.center(), 3.0, c);
                    ui.label(egui::RichText::new(name).font(font(12.5)).color(pal.dim));
                    let ver = if ok == Some(false) {
                        t.missing.to_string()
                    } else {
                        crate::fmt::clean_display(&ver, 16)
                    };
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new(ver).font(font(11.5)).color(pal.faint));
                    });
                });
            }
            ui.add_space(4.0);
            let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
            ui.painter().rect_filled(line, CornerRadius::ZERO, pal.border);
        });
    }

    fn toasts_overlay(&mut self, ctx: &egui::Context, lift: f32) {
        let now = Self::now(ctx);
        self.toasts.retain(|t| now - t.born < TOAST_LIFE);
        if self.toasts.is_empty() {
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
        let skin = self.skin;
        let pal = skin.pal;
        let motion = w::motion(ctx);
        let screen = ctx.content_rect();
        let mut y = screen.bottom() - 20.0 - lift;
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::unique("toasts")));
        for toast in self.toasts.iter().rev() {
            let age = (now - toast.born) as f32;
            let enter = if motion { w::ease_out(age / 0.25) } else { 1.0 };
            let exit = 1.0 - ((age - (TOAST_LIFE as f32 - 0.35)) / 0.35).clamp(0.0, 1.0);
            let alpha = enter * exit;
            let (color, icon) = match toast.kind {
                ToastKind::Info => (pal.accent, Icon::Clock),
                ToastKind::Success => (pal.success, Icon::Check),
                ToastKind::Error => (pal.danger, Icon::Alert),
            };
            let galley = painter.layout(toast.text.clone(), font(13.5), Color32::PLACEHOLDER, 320.0);
            let size = vec2(galley.size().x + 52.0, galley.size().y.max(18.0) + 22.0);
            let x = screen.right() - 20.0 - size.x + (1.0 - enter) * 24.0;
            let rect = Rect::from_min_size(pos2(x, y - size.y), size);
            painter.add(
                egui::epaint::RectShape::filled(
                    rect.translate(vec2(0.0, 4.0)),
                    skin.r(10),
                    Color32::from_black_alpha((60.0 * alpha) as u8),
                )
                .with_blur_width(16.0),
            );
            painter.rect_filled(
                rect,
                skin.r(10),
                Palette::alpha(if pal.dark { pal.elevated } else { pal.card }, alpha),
            );
            painter.rect_stroke(
                rect,
                skin.r(10),
                Stroke::new(1.0, Palette::alpha(pal.border, alpha)),
                egui::StrokeKind::Inside,
            );
            icons::paint(
                &painter,
                icons::square(pos2(rect.left() + 20.0, rect.center().y), 15.0),
                icon,
                Palette::alpha(color, alpha),
            );
            painter.galley(
                pos2(rect.left() + 38.0, rect.center().y - galley.size().y / 2.0),
                galley,
                Palette::alpha(pal.text, alpha),
            );
            y -= size.y + 8.0;
        }
    }

    pub fn page_header(&self, ui: &mut Ui, title: &str, sub: &str) {
        let pal = self.skin.pal;
        ui.label(egui::RichText::new(title).font(font_bold(22.0)).color(pal.text));
        ui.add_space(2.0);
        ui.label(egui::RichText::new(sub).font(font(13.5)).color(pal.dim));
        ui.add_space(18.0);
    }
}

pub fn update_fail_text(t: &Tr, fail: &crate::updater::Fail) -> String {
    use crate::updater::Fail;
    match fail {
        Fail::Cancelled => String::new(),
        Fail::NoBuild => t.upd_unsupported.to_string(),
        Fail::NoChecksum => t.upd_no_checksum.to_string(),
        Fail::Checksum => t.inst_checksum.to_string(),
        Fail::NotWritable(dir) => t.upd_not_writable.replace("{dir}", &dir.display().to_string()),
        Fail::Other(e) => t.upd_failed.replace("{e}", &crate::fmt::clean_display(e, 200)),
    }
}

pub fn method_label(t: &Tr, m: Method) -> &'static str {
    match m {
        Method::Extractor => t.method_extractor,
        Method::Direct => t.method_direct,
        Method::Stream => t.method_stream,
        Method::Generic => t.method_generic,
    }
}

pub fn error_title(t: &Tr, kind: crate::engine::ErrorKind) -> &'static str {
    use crate::engine::ErrorKind as K;
    match kind {
        K::BotCheck => t.err_bot,
        K::RateLimited => t.err_rate,
        K::Forbidden => t.err_forbidden,
        K::LoginRequired => t.err_login,
        K::GeoBlocked => t.err_geo,
        K::Drm => t.err_drm,
        K::Unsupported => t.err_unsupported,
        K::Unavailable => t.err_unavailable,
        K::Network => t.err_network,
        K::ToolMissing => t.err_tool,
        K::FfmpegMissing => t.err_ffmpeg,
        K::NoSpace => t.err_space,
        K::Other => t.err_other,
    }
}

pub fn error_hint(t: &Tr, kind: crate::engine::ErrorKind) -> &'static str {
    use crate::engine::ErrorKind as K;
    match kind {
        K::BotCheck | K::RateLimited => t.hint_bot,
        K::Forbidden => t.hint_forbidden,
        K::LoginRequired => t.hint_login,
        K::GeoBlocked => t.hint_geo,
        K::Drm => t.hint_drm,
        K::Unsupported => t.hint_unsupported,
        K::ToolMissing => t.hint_tool,
        K::FfmpegMissing => t.hint_ffmpeg,
        K::Network => t.hint_network,
        _ => t.hint_other,
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(ev) = self.rx.try_recv() {
            self.handle_event(ctx, ev);
        }
        let now = Self::now(ctx);
        self.schedule();
        let pending = self.detection.as_ref().is_some_and(|d| d.url.as_str() != self.probed_input);
        if pending && self.tools.is_some() {
            let wait = 0.6 - (now - self.input_changed_at);
            if wait <= 0.0 {
                self.probe_now(ctx);
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
            }
        }
        self.pump_frames(now);
        self.check_preview();
        if self
            .editor
            .as_ref()
            .is_some_and(|e| e.frames.iter().any(|f| f.want != f.have && f.inflight.is_none()))
        {
            ctx.request_repaint_after(std::time::Duration::from_millis(220));
        }
        self.poll_clipboard(ctx, now);
        self.handle_dropped_files(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.apply_theme(&ctx);
        let pal = self.skin.pal;
        // Background and ambient scene first; everything after this paints on top of it
        let screen = ctx.content_rect();
        let reduce_motion = self.settings.appearance.reduce_motion;
        self.fx
            .paint_background(&ctx, ui.painter(), screen, &pal, &self.settings.appearance.effects, reduce_motion);
        self.title_bar(ui);
        egui::Panel::left("sidebar")
            .exact_size(220.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(self.skin.surface(pal.sidebar))
                    .inner_margin(Margin::symmetric(12, 0))
                    .stroke(Stroke::new(1.0, pal.border)),
            )
            .show(ui, |ui| self.sidebar(ui));
        egui::CentralPanel::default().frame(Frame::new()).show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .id_salt(("page", self.page as u8))
                .show(ui, |ui| {
                    let max_w = 880.0f32.min(ui.available_width() - 64.0).max(320.0);
                    let side = ((ui.available_width() - max_w) / 2.0).max(32.0);
                    ui.add_space(32.0);
                    ui.horizontal_top(|ui| {
                        ui.add_space(side);
                        ui.vertical(|ui| {
                            ui.set_width(max_w);
                            let page_t = w::appear(&ctx, Id::unique(("page-anim", self.page as u8)), 0.15);
                            ui.scope(|ui| {
                                ui.multiply_opacity(page_t);
                                match self.page {
                                    Page::Download => self.page_download(ui),
                                    Page::Queue => self.page_queue(ui),
                                    Page::Editor => self.page_editor(ui),
                                    Page::Settings => self.page_settings(ui),
                                }
                            });
                            ui.add_space(40.0);
                        });
                    });
                });
        });
        let card_h = self.update_card(&ctx);
        self.toasts_overlay(&ctx, card_h);
        self.resize_edges(&ctx);
        self.fx.paint_cursor(&ctx, &self.settings.appearance.effects, &pal);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.settings.sanitize();
        eframe::set_value(storage, STORAGE_KEY, &self.settings);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.preview = None;
        self.engine.shutdown(std::time::Duration::from_secs(4));
        // The new process waits for this one to exit before it reads the settings
        if let Some(exe) = self.relaunch.take()
            && let Err(e) = crate::updater::relaunch(&exe)
        {
            eprintln!("ferrocut: could not start the updated version: {e}");
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.skin.pal.bg.to_normalized_gamma_f32()
    }
}
