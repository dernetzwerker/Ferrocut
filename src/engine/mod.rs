// Background job engine: probing, downloading, cutting and tool management

pub mod direct;
pub mod ffmpeg;
pub mod player;
pub mod proc;
pub mod ytdlp;

#[cfg(test)]
mod it;

use crate::detect::{Detection, Method};
use crate::media::MediaInfo;
use crate::settings::{AntiBot, AudioFormat, CookiePolicy, Quality, Settings, VideoContainer, validate_proxy};
use crate::tools::ToolStatus;
use proc::{Line, Proc};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
pub use ytdlp::{ErrorKind, Shield};

#[derive(Clone, Debug)]
pub struct Failure {
    pub kind: ErrorKind,
    pub detail: String,
    pub js_warning: bool,
}

impl Failure {
    fn new(kind: ErrorKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: crate::fmt::clean_display(&detail.into(), 400),
            js_warning: false,
        }
    }
    fn other(detail: impl Into<String>) -> Self {
        Self::new(ErrorKind::Other, detail)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    Starting,
    Downloading,
    Processing(String),
    Cutting,
    Waiting(u32),
}

#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub fraction: Option<f32>,
    pub downloaded: Option<u64>,
    pub total: Option<u64>,
    pub speed: Option<f64>,
    pub eta: Option<u64>,
    pub item: Option<(u32, u32)>,
}

#[derive(Clone, Debug)]
pub enum JobUpdate {
    Stage(Stage),
    Progress(Progress),
    Shield(Shield),
    Done(Vec<PathBuf>),
    Failed(Failure),
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameSlot {
    Start,
    End,
}

pub enum Event {
    Probe {
        req: u64,
        result: Result<(MediaInfo, Shield), Failure>,
    },
    Thumb {
        req: u64,
        image: Option<egui::ColorImage>,
    },
    LocalProbe {
        req: u64,
        result: Result<ffmpeg::ProbeResult, String>,
    },
    Frame {
        req: u64,
        slot: FrameSlot,
        image: Option<egui::ColorImage>,
    },
    Job {
        id: u64,
        update: JobUpdate,
    },
    Tools(Arc<ToolStatus>),
    UpdateDone(Result<String, String>),
    Install {
        component: crate::installer::Component,
        stage: crate::installer::Stage,
    },
    InstallFinished,
    UpdateCheck {
        app: Result<crate::updater::Check, String>,
        tools: Vec<crate::installer::ToolUpdate>,
    },
    SelfUpdate(crate::installer::Stage),
    SelfUpdateFinished(Result<PathBuf, crate::updater::Fail>),
}

// One installed tool to compare against its latest release
pub struct ToolProbe {
    pub component: crate::installer::Component,
    pub path: PathBuf,
    pub version: Option<String>,
    pub allow_external: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrimSpec {
    pub start: f64,
    pub end: f64,
    pub precise: bool,
    pub keep_full: bool,
}

#[derive(Clone, Debug)]
pub enum JobKind {
    Download {
        quality: Quality,
        container: VideoContainer,
        audio: AudioFormat,
        compat: bool,
        trim: Option<TrimSpec>,
        playlist: bool,
    },
    LocalTrim {
        input: PathBuf,
        trim: TrimSpec,
    },
}

#[derive(Clone, Debug)]
pub struct JobSpec {
    pub url: String,
    pub method: Method,
    pub kind: JobKind,
    pub shield: Option<Shield>,
}

#[derive(Default)]
pub struct Task {
    cancel: AtomicBool,
    proc_slot: Mutex<Option<Arc<Proc>>>,
}

impl Task {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        let p = self.proc_slot.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(p) = p {
            thread::spawn(move || p.kill_tree());
        }
    }
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
    // Sleeps in small steps so cancellation stays responsive
    fn sleep(&self, d: Duration) -> bool {
        let until = Instant::now() + d;
        while Instant::now() < until {
            if self.cancelled() {
                return false;
            }
            thread::sleep(Duration::from_millis(100));
        }
        !self.cancelled()
    }
}

#[derive(Clone)]
pub struct RunCfg {
    pub settings: Settings,
    pub tools: Arc<ToolStatus>,
}

impl RunCfg {
    fn proxy(&self) -> Option<String> {
        validate_proxy(&self.settings.antibot.proxy).ok().flatten()
    }

    // The proxy for FFmpeg and ffprobe. They only support http:// proxies and silently connect
    // directly with any other kind, so that is an error instead of a leaked address.
    pub fn ffmpeg_proxy(&self) -> Result<Option<String>, String> {
        match self.proxy() {
            Some(p) if !p.to_ascii_lowercase().starts_with("http://") => Err("FFmpeg only supports http:// proxies".into()),
            p => Ok(p),
        }
    }

    // A command that connects to the internet by itself
    fn remote_command(&self, program: &Path) -> Result<std::process::Command, String> {
        let mut cmd = proc::command(program);
        if let Some(p) = self.ffmpeg_proxy()? {
            cmd.env("http_proxy", p);
        }
        Ok(cmd)
    }
}

#[derive(Clone)]
struct Emitter {
    tx: Sender<Event>,
    ctx: egui::Context,
}

impl Emitter {
    fn send(&self, ev: Event) {
        let _ = self.tx.send(ev);
        self.ctx.request_repaint();
    }
    fn job(&self, id: u64, update: JobUpdate) {
        self.send(Event::Job { id, update });
    }
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
enum TaskKey {
    Job(u64),
    Probe(u64),
    Aux(u64),
    Install,
    SelfUpdate,
}

pub struct Engine {
    em: Emitter,
    tasks: Arc<Mutex<HashMap<TaskKey, Arc<Task>>>>,
    aux_seq: AtomicU64,
}

pub fn initial_shield(ab: &AntiBot) -> Shield {
    Shield {
        level: ab.level.rank(),
        cookies: ab.cookie_policy == CookiePolicy::Always && ab.has_cookies(),
    }
}

// Decides the next countermeasure after a bot check, rate limit or login wall
pub fn next_shield(ab: &AntiBot, cur: Shield, kind: ErrorKind, attempt: u32) -> Option<Shield> {
    if !ab.auto_escalate || !kind.escalatable() || attempt >= 3 {
        return None;
    }
    let can_cookie = ab.has_cookies() && !cur.cookies;
    if kind == ErrorKind::LoginRequired {
        return can_cookie.then_some(Shield {
            level: cur.level,
            cookies: true,
        });
    }
    if cur.level < 2 {
        return Some(Shield {
            level: 2,
            cookies: cur.cookies,
        });
    }
    can_cookie.then_some(Shield { level: 2, cookies: true })
}

fn backoff(attempt: u32) -> u32 {
    match attempt {
        0 | 1 => 3,
        2 => 8,
        _ => 15,
    }
}

impl Engine {
    pub fn new(ctx: egui::Context) -> (Self, Receiver<Event>) {
        let (tx, rx) = channel();
        let engine = Engine {
            em: Emitter { tx, ctx },
            tasks: Arc::default(),
            aux_seq: AtomicU64::new(1),
        };
        (engine, rx)
    }

    fn spawn(&self, key: TaskKey, name: &str, f: impl FnOnce(&Task, &Emitter) + Send + 'static) -> Arc<Task> {
        let task = Arc::new(Task::default());
        self.tasks.lock().unwrap_or_else(|e| e.into_inner()).insert(key, task.clone());
        let tasks = self.tasks.clone();
        let em = self.em.clone();
        let t = task.clone();
        let spawned = thread::Builder::new().name(format!("ferrocut-{name}")).spawn(move || {
            f(&t, &em);
            let mut map = tasks.lock().unwrap_or_else(|e| e.into_inner());
            if map.get(&key).is_some_and(|cur| Arc::ptr_eq(cur, &t)) {
                map.remove(&key);
            }
            drop(map);
            em.ctx.request_repaint();
        });
        if spawned.is_err() {
            self.tasks.lock().unwrap_or_else(|e| e.into_inner()).remove(&key);
        }
        task
    }

    fn cancel_key(&self, key: TaskKey) {
        let t = self.tasks.lock().unwrap_or_else(|e| e.into_inner()).get(&key).cloned();
        if let Some(t) = t {
            t.cancel();
        }
    }

    // Cancels everything and gives workers a moment to stop child processes and remove temp folders
    pub fn shutdown(&self, grace: Duration) {
        let all: Vec<Arc<Task>> = self.tasks.lock().unwrap_or_else(|e| e.into_inner()).values().cloned().collect();
        for t in all {
            t.cancel();
        }
        let until = Instant::now() + grace;
        while Instant::now() < until && !self.tasks.lock().unwrap_or_else(|e| e.into_inner()).is_empty() {
            thread::sleep(Duration::from_millis(50));
        }
    }

    // Removes work folders left behind by a crash (only our own naming pattern, older than a day)
    pub fn clean_stale_work_dirs(&self, out_dir: PathBuf) {
        let key = TaskKey::Aux(self.aux_seq.fetch_add(1, Ordering::Relaxed));
        self.spawn(key, "cleanup", move |_, _| {
            let Ok(entries) = fs::read_dir(&out_dir) else { return };
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let Ok(meta) = fs::symlink_metadata(e.path()) else { continue };
                let old = meta
                    .modified()
                    .ok()
                    .and_then(|m| m.elapsed().ok())
                    .is_some_and(|age| age > Duration::from_secs(24 * 3600));
                if !old || meta.file_type().is_symlink() {
                    continue;
                }
                if name.starts_with(".ferrocut-tmp-") && meta.is_dir() {
                    let _ = fs::remove_dir_all(e.path());
                } else if name.starts_with(".ferrocut-cut-") && meta.is_file() {
                    let _ = fs::remove_file(e.path());
                }
            }
        });
    }

    pub fn check_tools(&self, ytdlp_override: String, ffmpeg_override: String) {
        let key = TaskKey::Aux(self.aux_seq.fetch_add(1, Ordering::Relaxed));
        self.spawn(key, "tools", move |_, em| {
            em.send(Event::Tools(Arc::new(crate::tools::check(&ytdlp_override, &ffmpeg_override))));
        });
    }

    pub fn update_ytdlp(&self, path: PathBuf) {
        let key = TaskKey::Aux(self.aux_seq.fetch_add(1, Ordering::Relaxed));
        self.spawn(key, "update", move |_, em| {
            em.send(Event::UpdateDone(crate::tools::update_ytdlp(&path)))
        });
    }

    // Installs components one after another; each reports its own stages
    pub fn install(&self, components: Vec<crate::installer::Component>, proxy: Option<String>) {
        self.spawn(TaskKey::Install, "install", move |task, em| {
            for component in components {
                if task.cancelled() {
                    break;
                }
                let mut report = |stage| em.send(Event::Install { component, stage });
                let result = crate::installer::install(component, proxy.as_deref(), &task.cancel, &mut report);
                em.send(Event::Install { component, stage: result });
            }
            em.send(Event::InstallFinished);
        });
    }

    pub fn cancel_install(&self) {
        self.cancel_key(TaskKey::Install);
    }

    // Looks for a newer Ferrocut and newer tool releases; all requests run in parallel
    pub fn check_updates(&self, tools: Vec<ToolProbe>, proxy: Option<String>) {
        let key = TaskKey::Aux(self.aux_seq.fetch_add(1, Ordering::Relaxed));
        self.spawn(key, "update-check", move |_, em| {
            let proxy = proxy.as_deref();
            let (app, tools) = thread::scope(|s| {
                let app = s.spawn(|| crate::updater::check(proxy));
                let handles: Vec<_> = tools
                    .iter()
                    .map(|t| {
                        s.spawn(move || crate::installer::check_update(t.component, proxy, &t.path, t.version.as_deref(), t.allow_external))
                    })
                    .collect();
                let found: Vec<_> = handles.into_iter().filter_map(|h| h.join().ok().flatten()).collect();
                let app = app.join().unwrap_or_else(|_| Err("update check crashed".into()));
                (app, found)
            });
            em.send(Event::UpdateCheck { app, tools });
        });
    }

    pub fn self_update(&self, release: crate::updater::Release, proxy: Option<String>) {
        self.spawn(TaskKey::SelfUpdate, "self-update", move |task, em| {
            let mut report = |stage| em.send(Event::SelfUpdate(stage));
            let result = crate::updater::install(&release, proxy.as_deref(), &task.cancel, &mut report);
            em.send(Event::SelfUpdateFinished(result));
        });
    }

    pub fn cancel_self_update(&self) {
        self.cancel_key(TaskKey::SelfUpdate);
    }

    pub fn cancel_probe(&self, req: u64) {
        self.cancel_key(TaskKey::Probe(req));
    }

    pub fn probe(&self, req: u64, det: Detection, cfg: RunCfg) {
        self.spawn(TaskKey::Probe(req), "probe", move |task, em| {
            let result = match det.method {
                Method::Direct => probe_direct(det.url.as_str(), &cfg),
                _ => probe_ytdlp(det.url.as_str(), &cfg, task),
            };
            if task.cancelled() {
                return;
            }
            let thumbs: Vec<String> = result
                .as_ref()
                .ok()
                .map(|(i, _)| [i.thumbnail.clone(), i.thumbnail_alt.clone()].into_iter().flatten().collect())
                .unwrap_or_default();
            em.send(Event::Probe { req, result });
            if thumbs.is_empty() {
                return;
            }
            // The UI shows a placeholder until a Thumb event arrives, so one is always sent, even when
            // every candidate is filtered out or fails
            let candidates: Vec<String> = thumbs.into_iter().filter(|u| is_public_http(u)).collect();
            let proxy = cfg.proxy();
            let mut image = None;
            for url in &candidates {
                if task.cancelled() {
                    return;
                }
                image = direct::fetch_thumbnail(url, proxy.as_deref());
                if image.is_some() {
                    break;
                }
            }
            if !task.cancelled() {
                em.send(Event::Thumb { req, image });
            }
        });
    }

    pub fn probe_local(&self, req: u64, path: PathBuf, tools: Arc<ToolStatus>) {
        self.spawn(
            TaskKey::Aux(self.aux_seq.fetch_add(1, Ordering::Relaxed)),
            "local-probe",
            move |_, em| {
                let result = match &tools.ffprobe.path {
                    None => Err("ffprobe not found".to_string()),
                    Some(fp) => proc::run_capture(
                        fp,
                        ffmpeg::probe_args(&ffmpeg::Input::Local(&path)),
                        Duration::from_secs(30),
                        1024 * 1024,
                    )
                    .map_err(|e| e.to_string())
                    .and_then(|c| ffmpeg::parse_probe(&c.stdout).ok_or_else(|| "unreadable media file".to_string())),
                };
                em.send(Event::LocalProbe { req, result });
            },
        );
    }

    pub fn frame(&self, req: u64, slot: FrameSlot, path: PathBuf, at: f64, tools: Arc<ToolStatus>) {
        self.spawn(TaskKey::Aux(self.aux_seq.fetch_add(1, Ordering::Relaxed)), "frame", move |_, em| {
            let image = tools.ffmpeg.path.as_ref().and_then(|ff| {
                let out = proc::run_capture(ff, ffmpeg::frame_args(&path, at), Duration::from_secs(20), 32 * 1024 * 1024).ok()?;
                if !out.status.success() || out.stdout.is_empty() {
                    return None;
                }
                direct::decode_image(&out.stdout, 480)
            });
            em.send(Event::Frame { req, slot, image });
        });
    }

    pub fn cancel_job(&self, id: u64) {
        self.cancel_key(TaskKey::Job(id));
    }

    pub fn start_job(&self, id: u64, spec: JobSpec, cfg: RunCfg) {
        self.spawn(TaskKey::Job(id), "job", move |task, em| {
            em.job(id, JobUpdate::Stage(Stage::Starting));
            let result = run_job(id, &spec, &cfg, task, em);
            let update = match result {
                _ if task.cancelled() => JobUpdate::Cancelled,
                Ok(files) => JobUpdate::Done(files),
                Err(f) => JobUpdate::Failed(f),
            };
            em.job(id, update);
        });
    }
}

// Thumbnails come from untrusted metadata; never let them point the app at local or private hosts
fn is_public_http(raw: &str) -> bool {
    let Ok(u) = url::Url::parse(raw) else { return false };
    if !matches!(u.scheme(), "http" | "https") {
        return false;
    }
    match u.host() {
        Some(url::Host::Domain(d)) => {
            let d = d.trim_end_matches('.').to_ascii_lowercase();
            d != "localhost" && !d.ends_with(".localhost") && !d.ends_with(".local") && !d.ends_with(".internal")
        }
        Some(url::Host::Ipv4(ip)) => {
            !(ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.is_unspecified() || ip.is_broadcast())
        }
        Some(url::Host::Ipv6(ip)) => {
            // "::ffff:127.0.0.1" is an IPv4 address in disguise
            if let Some(v4) = ip.to_ipv4_mapped() {
                return is_public_http(&format!("http://{v4}/"));
            }
            !(ip.is_loopback() || ip.is_unspecified() || (ip.segments()[0] & 0xfe00) == 0xfc00 || (ip.segments()[0] & 0xffc0) == 0xfe80)
        }
        None => false,
    }
}

fn probe_direct(url: &str, cfg: &RunCfg) -> Result<(MediaInfo, Shield), Failure> {
    let head = direct::head(url, cfg.proxy().as_deref()).map_err(|e| Failure::new(ErrorKind::Network, e))?;
    let mut info = MediaInfo {
        title: head.file_name.clone(),
        extractor: "Direct".into(),
        has_audio: true,
        direct_size: head.size,
        audio_only_source: crate::fsx::is_audio_ext(&crate::fsx::split_name(&head.file_name).1),
        ..Default::default()
    };
    // ffprobe reads only the container header to learn the duration
    if let Some(fp) = &cfg.tools.ffprobe.path
        && let Ok(mut cmd) = cfg.remote_command(fp)
    {
        cmd.args(ffmpeg::probe_args(&ffmpeg::Input::Remote(url)));
        if let Ok(out) = proc::run_capture_cmd(cmd, Duration::from_secs(30), 1024 * 1024, None)
            && let Some(p) = ffmpeg::parse_probe(&out.stdout)
        {
            info.duration = p.duration;
            info.audio_only_source = p.has_audio && !p.has_video;
            info.has_audio = p.has_audio;
        }
    }
    Ok((info, initial_shield(&cfg.settings.antibot)))
}

// Generic pages and HLS/DASH manifests often lack a duration; ffprobe reads it from the media itself
fn remote_duration(url: &str, headers: &[(String, String)], cfg: &RunCfg) -> Option<f64> {
    let fp = cfg.tools.ffprobe.path.as_ref()?;
    let mut cmd = cfg.remote_command(fp).ok()?;
    cmd.args(ffmpeg::probe_args_with_headers(&ffmpeg::Input::Remote(url), headers));
    let out = proc::run_capture_cmd(cmd, Duration::from_secs(30), 1024 * 1024, None).ok()?;
    ffmpeg::parse_probe(&out.stdout)?.duration
}

fn failure_from(lines: &[String]) -> Failure {
    let (kind, detail) = ytdlp::classify(lines);
    Failure {
        kind,
        detail: if detail.is_empty() { "yt-dlp failed".into() } else { detail },
        js_warning: ytdlp::js_runtime_warning(lines),
    }
}

fn probe_ytdlp(url: &str, cfg: &RunCfg, task: &Task) -> Result<(MediaInfo, Shield), Failure> {
    let bin = cfg
        .tools
        .ytdlp
        .path
        .clone()
        .ok_or_else(|| Failure::new(ErrorKind::ToolMissing, "yt-dlp"))?;
    let ab = &cfg.settings.antibot;
    let mut shield = initial_shield(ab);
    let mut attempt = 0;
    loop {
        let mut cmd = proc::command(&bin);
        cmd.args(ytdlp::probe_common_args(&cfg.tools, ab, shield))
            .args(ytdlp::probe_args(url));
        let out = proc::run_capture_cmd(cmd, Duration::from_secs(150), 64 * 1024 * 1024, Some(&task.proc_slot));
        if task.cancelled() {
            return Err(Failure::other("cancelled"));
        }
        let out = out.map_err(|e| Failure::new(ErrorKind::Network, e.to_string()))?;
        if out.status.success() {
            let mut info = crate::media::parse_ytdlp_json(&out.stdout).map_err(Failure::other)?;
            if info.duration.is_none() && info.playlist_count.is_none() && !info.is_live {
                info.duration = remote_duration(info.media_url.as_deref().unwrap_or(url), &info.http_headers, cfg);
            }
            return Ok((info, shield));
        }
        let lines: Vec<String> = String::from_utf8_lossy(&out.stderr).lines().map(str::to_string).collect();
        let failure = failure_from(&lines);
        match next_shield(ab, shield, failure.kind, attempt) {
            Some(next) => {
                attempt += 1;
                shield = next;
                if !task.sleep(Duration::from_secs(backoff(attempt) as u64)) {
                    return Err(Failure::other("cancelled"));
                }
            }
            None => return Err(failure),
        }
    }
}

// Turns per-stream progress into one monotonic job progress value
struct Tracker {
    expected_parts: u32,
    parts_done: u32,
    prev_finished: bool,
    overall: f32,
    last_emit: Instant,
}

impl Tracker {
    fn new(expected_parts: u32) -> Self {
        Self {
            expected_parts,
            parts_done: 0,
            prev_finished: false,
            overall: 0.0,
            last_emit: Instant::now() - Duration::from_secs(1),
        }
    }

    fn update(&mut self, p: &ytdlp::ProgressLine) -> Option<Progress> {
        let frac = p.fraction();
        let overall = if let Some((idx, count)) = p.item {
            frac.map(|f| ((idx.saturating_sub(1)) as f32 + f) / count as f32)
        } else {
            if self.prev_finished && !p.finished {
                self.parts_done += 1;
            }
            let parts = self.expected_parts.max(self.parts_done + 1) as f32;
            frac.map(|f| ((self.parts_done as f32 + f) / parts).min(0.995))
        };
        self.prev_finished = p.finished;
        if let Some(o) = overall {
            self.overall = self.overall.max(o.clamp(0.0, 1.0));
        }
        if !p.finished && self.last_emit.elapsed() < Duration::from_millis(120) {
            return None;
        }
        self.last_emit = Instant::now();
        Some(Progress {
            fraction: overall.map(|_| self.overall),
            downloaded: p.downloaded,
            total: p.total,
            speed: p.speed,
            eta: p.eta,
            item: p.item,
        })
    }
}

// Retried, because a preview or a virus scanner can still hold the file for a moment
fn remove_original(path: &Path) -> std::io::Result<()> {
    for _ in 0..12 {
        if fs::remove_file(path).is_ok() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(250));
    }
    fs::remove_file(path)
}

fn run_job(id: u64, spec: &JobSpec, cfg: &RunCfg, task: &Task, em: &Emitter) -> Result<Vec<PathBuf>, Failure> {
    let out_dir = cfg.settings.output_dir.clone();
    match &spec.kind {
        JobKind::LocalTrim { input, trim } => {
            let target = crate::fsx::clip_target(input, trim.start, trim.end, None);
            let clip = cut(id, &ffmpeg::Input::Local(input), &target, trim, cfg, task, em)?;
            if !trim.keep_full && clip.is_file() && clip != *input {
                remove_original(input).map_err(|e| Failure::other(format!("clip saved, but the original could not be removed: {e}")))?;
            }
            Ok(vec![clip])
        }
        JobKind::Download {
            quality,
            container,
            audio,
            compat,
            trim,
            playlist,
        } => {
            if let Some(t) = trim
                && !(t.start.is_finite() && t.end.is_finite() && t.start >= 0.0 && t.end > t.start)
            {
                return Err(Failure::other("invalid cut range"));
            }
            fs::create_dir_all(&out_dir).map_err(|e| Failure::other(format!("{}: {e}", out_dir.display())))?;
            if spec.method == Method::Direct {
                return run_direct(id, spec, trim.as_ref(), &out_dir, cfg, task, em);
            }
            let section = trim.filter(|t| !t.keep_full).map(|t| (t.start, t.end, t.precise));
            let plan = ytdlp::DownloadPlan {
                url: spec.url.clone(),
                quality: *quality,
                container: *container,
                audio: *audio,
                compat: *compat,
                embed_metadata: cfg.settings.embed_metadata,
                out_dir: out_dir.clone(),
                section,
                playlist: *playlist,
                with_id: spec.method == Method::Extractor,
            };
            let parts = if *quality != Quality::Audio && spec.method == Method::Extractor && section.is_none() {
                2
            } else {
                1
            };
            let mut files = run_ytdlp_download(id, &plan, parts, spec.shield, cfg, task, em)?;
            if let Some(t) = trim.filter(|t| t.keep_full) {
                let full = files.first().cloned().ok_or_else(|| Failure::other("no file produced"))?;
                let target = crate::fsx::clip_target(&full, t.start, t.end, None);
                files.push(cut(id, &ffmpeg::Input::Local(&full), &target, &t, cfg, task, em)?);
            }
            Ok(files)
        }
    }
}

fn run_direct(
    id: u64,
    spec: &JobSpec,
    trim: Option<&TrimSpec>,
    out_dir: &Path,
    cfg: &RunCfg,
    task: &Task,
    em: &Emitter,
) -> Result<Vec<PathBuf>, Failure> {
    let proxy = cfg.proxy();
    if let Some(t) = trim.filter(|t| !t.keep_full) {
        // Section-only: ffmpeg seeks inside the remote file, so only the clip is transferred
        let head = direct::head(&spec.url, proxy.as_deref()).map_err(|e| Failure::new(ErrorKind::Network, e))?;
        let (stem, ext) = crate::fsx::split_name(&head.file_name);
        let base = out_dir.join(format!("{stem}.{ext}"));
        let target = crate::fsx::clip_target(&base, t.start, t.end, Some(&ext));
        return Ok(vec![cut(id, &ffmpeg::Input::Remote(&spec.url), &target, t, cfg, task, em)?]);
    }
    em.job(id, JobUpdate::Stage(Stage::Downloading));
    let full = direct::download(&spec.url, out_dir, proxy.as_deref(), &task.cancel, |p| {
        let fraction = p.total.map(|t| (p.downloaded as f64 / t.max(1) as f64).clamp(0.0, 1.0) as f32);
        let eta = p
            .total
            .filter(|_| p.speed > 0.0)
            .map(|t| (t.saturating_sub(p.downloaded) as f64 / p.speed) as u64);
        em.job(
            id,
            JobUpdate::Progress(Progress {
                fraction,
                downloaded: Some(p.downloaded),
                total: p.total,
                speed: Some(p.speed),
                eta,
                item: None,
            }),
        );
    })
    .map_err(|e| Failure::new(ErrorKind::Network, e))?;
    let mut files = vec![full.clone()];
    if let Some(t) = trim {
        let target = crate::fsx::clip_target(&full, t.start, t.end, None);
        files.push(cut(id, &ffmpeg::Input::Local(&full), &target, t, cfg, task, em)?);
    }
    Ok(files)
}

fn run_ytdlp_download(
    id: u64,
    plan: &ytdlp::DownloadPlan,
    parts: u32,
    start: Option<Shield>,
    cfg: &RunCfg,
    task: &Task,
    em: &Emitter,
) -> Result<Vec<PathBuf>, Failure> {
    // yt-dlp works in a private folder so it can never skip, overwrite or delete the user's existing files
    let work = plan.out_dir.join(format!(".ferrocut-tmp-{}-{id}", std::process::id()));
    fs::create_dir_all(&work).map_err(|e| Failure::other(format!("{}: {e}", work.display())))?;
    let mut isolated = plan.clone();
    isolated.out_dir = work.clone();
    let result = run_ytdlp_in(id, &isolated, parts, start, cfg, task, em).and_then(|files| publish(&files, &work, &plan.out_dir));
    let _ = fs::remove_dir_all(&work);
    result
}

// Moves finished files from the work folder into the output folder under collision-free names
fn publish(files: &[PathBuf], work: &Path, out_dir: &Path) -> Result<Vec<PathBuf>, Failure> {
    let base = work.canonicalize().map_err(|e| Failure::other(e.to_string()))?;
    let mut moved = Vec::new();
    for f in files {
        let rel = f.strip_prefix(&base).map_err(|_| Failure::other("unexpected output location"))?;
        let dest_dir = rel.parent().map_or_else(|| out_dir.to_path_buf(), |p| out_dir.join(p));
        fs::create_dir_all(&dest_dir).map_err(|e| Failure::other(e.to_string()))?;
        let name = f
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "download".into());
        let (stem, ext) = crate::fsx::split_name(&name);
        let (dest, placeholder) = crate::fsx::reserve_unique(&dest_dir, &stem, &ext).map_err(|e| Failure::other(e.to_string()))?;
        drop(placeholder);
        // Retried, because virus scanners often hold a freshly written file for a moment
        if let Err(e) = crate::installer::replace_file(f, &dest) {
            let _ = fs::remove_file(&dest);
            return Err(Failure::other(e));
        }
        moved.push(dest);
    }
    Ok(moved)
}

fn run_ytdlp_in(
    id: u64,
    plan: &ytdlp::DownloadPlan,
    parts: u32,
    start: Option<Shield>,
    cfg: &RunCfg,
    task: &Task,
    em: &Emitter,
) -> Result<Vec<PathBuf>, Failure> {
    let bin = cfg
        .tools
        .ytdlp
        .path
        .clone()
        .ok_or_else(|| Failure::new(ErrorKind::ToolMissing, "yt-dlp"))?;
    let ab = &cfg.settings.antibot;
    let base = initial_shield(ab);
    let mut shield = start.map_or(base, |s| Shield {
        level: s.level.max(base.level),
        cookies: s.cookies || base.cookies,
    });
    if shield != base {
        em.job(id, JobUpdate::Shield(shield));
    }
    let mut attempt = 0;
    loop {
        em.job(id, JobUpdate::Stage(Stage::Downloading));
        let mut cmd = proc::command(&bin);
        cmd.args(ytdlp::common_args(&cfg.tools, ab, shield))
            .args(ytdlp::download_args(plan));
        let mut files: Vec<PathBuf> = Vec::new();
        let mut tracker = Tracker::new(parts);
        let result = proc::run_streaming(cmd, &task.cancel, &task.proc_slot, |line| match line {
            Line::Out(s) => {
                if let Some(p) = ytdlp::parse_progress(s) {
                    if let Some(progress) = tracker.update(&p) {
                        em.job(id, JobUpdate::Progress(progress));
                    }
                } else if let Some(f) = ytdlp::parse_file_line(s, &plan.out_dir)
                    && !files.contains(&f)
                {
                    files.push(f);
                }
            }
            Line::Err(s) => {
                if let Some((true, pp)) = ytdlp::parse_postprocess(s)
                    && !matches!(pp.as_str(), "MoveFiles" | "Metadata")
                {
                    em.job(id, JobUpdate::Stage(Stage::Processing(pp)));
                }
            }
        });
        if task.cancelled() {
            return Err(Failure::other("cancelled"));
        }
        let run = result.map_err(|e| Failure::new(ErrorKind::ToolMissing, e.to_string()))?;
        if run.status.success() {
            files.retain(|f| f.is_file());
            return if files.is_empty() {
                Err(Failure::other("yt-dlp reported success but produced no file"))
            } else {
                Ok(files)
            };
        }
        let failure = failure_from(&run.stderr_tail);
        match next_shield(ab, shield, failure.kind, attempt) {
            Some(next) => {
                attempt += 1;
                shield = next;
                em.job(id, JobUpdate::Shield(shield));
                let wait = backoff(attempt);
                em.job(id, JobUpdate::Stage(Stage::Waiting(wait)));
                if !task.sleep(Duration::from_secs(wait as u64)) {
                    return Err(Failure::other("cancelled"));
                }
            }
            None => return Err(failure),
        }
    }
}

fn cut(id: u64, input: &ffmpeg::Input, target: &Path, t: &TrimSpec, cfg: &RunCfg, task: &Task, em: &Emitter) -> Result<PathBuf, Failure> {
    let ff = cfg
        .tools
        .ffmpeg
        .path
        .clone()
        .ok_or_else(|| Failure::new(ErrorKind::FfmpegMissing, "ffmpeg"))?;
    if !(t.end > t.start && t.start >= 0.0) {
        return Err(Failure::other("invalid cut range"));
    }
    let mut cmd = match input {
        ffmpeg::Input::Local(_) => proc::command(&ff),
        ffmpeg::Input::Remote(_) => cfg.remote_command(&ff).map_err(|e| Failure::new(ErrorKind::Network, e))?,
    };
    em.job(id, JobUpdate::Stage(Stage::Cutting));
    // ffmpeg writes to a private name. Two equal cuts running side by side would otherwise pick the
    // same target, and the one that fails would delete the finished clip of the other.
    let dir = target.parent().unwrap_or(Path::new(""));
    let ext = crate::fsx::ext_of(target);
    let work = dir.join(format!(".ferrocut-cut-{}-{id}.{ext}", std::process::id()));
    let _ = fs::remove_file(&work);
    cmd.args(ffmpeg::cut_args(input, &work, t.start, t.end, t.precise));
    let span = (t.end - t.start).max(0.05);
    let mut last = Instant::now() - Duration::from_secs(1);
    let result = proc::run_streaming(cmd, &task.cancel, &task.proc_slot, |line| {
        if let Line::Out(s) = line
            && let Some(time) = ffmpeg::parse_progress_time(s)
            && last.elapsed() >= Duration::from_millis(120)
        {
            last = Instant::now();
            let fraction = Some((time / span).clamp(0.0, 1.0) as f32);
            em.job(
                id,
                JobUpdate::Progress(Progress {
                    fraction,
                    ..Default::default()
                }),
            );
        }
    });
    let ok = matches!(&result, Ok(r) if r.status.success()) && !task.cancelled();
    let produced = fs::metadata(&work).map(|m| m.len() > 0).unwrap_or(false);
    if ok && produced {
        let stem = target
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "clip".into());
        let published = crate::fsx::reserve_unique(dir, &stem, &ext)
            .map_err(|e| e.to_string())
            .and_then(|(dest, placeholder)| {
                drop(placeholder);
                match crate::installer::replace_file(&work, &dest) {
                    Ok(()) => Ok(dest),
                    Err(e) => {
                        let _ = fs::remove_file(&dest);
                        Err(e)
                    }
                }
            });
        if published.is_err() {
            let _ = fs::remove_file(&work);
        }
        return published.map_err(Failure::other);
    }
    let _ = fs::remove_file(&work);
    if task.cancelled() {
        return Err(Failure::other("cancelled"));
    }
    let detail = match result {
        Ok(r) => r.stderr_tail.last().cloned().unwrap_or_else(|| "ffmpeg failed".into()),
        Err(e) => e.to_string(),
    };
    Err(Failure::other(detail))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{CookieSource, ShieldLevel};

    #[test]
    fn escalation_chain() {
        let mut ab = AntiBot {
            level: ShieldLevel::Standard,
            ..Default::default()
        };
        let s0 = initial_shield(&ab);
        assert_eq!(s0, Shield { level: 1, cookies: false });
        let s1 = next_shield(&ab, s0, ErrorKind::BotCheck, 0).unwrap();
        assert_eq!(s1, Shield { level: 2, cookies: false });
        assert!(next_shield(&ab, s1, ErrorKind::BotCheck, 1).is_none());
        ab.cookies = CookieSource::Browser {
            browser: crate::settings::Browser::Firefox,
            profile: String::new(),
        };
        assert_eq!(
            next_shield(&ab, s1, ErrorKind::BotCheck, 1),
            Some(Shield { level: 2, cookies: true })
        );
        assert!(next_shield(&ab, s1, ErrorKind::Unsupported, 1).is_none());
        assert!(next_shield(&ab, s1, ErrorKind::BotCheck, 3).is_none());
        ab.auto_escalate = false;
        assert!(next_shield(&ab, s0, ErrorKind::BotCheck, 0).is_none());
    }

    #[test]
    fn ffmpeg_never_bypasses_the_proxy() {
        let cfg = |proxy: &str| {
            let mut settings = Settings::default();
            settings.antibot.proxy = proxy.into();
            RunCfg {
                settings,
                tools: Arc::default(),
            }
        };
        assert_eq!(cfg("").ffmpeg_proxy(), Ok(None));
        assert_eq!(
            cfg("http://127.0.0.1:8080").ffmpeg_proxy(),
            Ok(Some("http://127.0.0.1:8080".into()))
        );
        for p in ["socks5://127.0.0.1:1080", "https://127.0.0.1:8080"] {
            assert!(cfg(p).remote_command(Path::new("ffmpeg")).is_err(), "{p}");
        }
    }

    #[test]
    fn thumbnail_hosts_are_filtered() {
        assert!(is_public_http("https://i.ytimg.com/vi/x/hq.jpg"));
        assert!(!is_public_http("http://127.0.0.1/x.jpg"));
        assert!(!is_public_http("http://192.168.1.1/reboot"));
        assert!(!is_public_http("http://[::1]/x"));
        assert!(!is_public_http("http://router.local/x"));
        assert!(!is_public_http("file:///etc/passwd"));
    }

    #[test]
    fn tracker_is_monotonic() {
        let mut t = Tracker::new(2);
        let line = |d, f| ytdlp::ProgressLine {
            downloaded: Some(d),
            total: Some(100),
            finished: f,
            ..Default::default()
        };
        t.last_emit = Instant::now() - Duration::from_secs(1);
        let a = t.update(&line(50, false)).unwrap().fraction.unwrap();
        t.update(&line(100, true));
        t.last_emit = Instant::now() - Duration::from_secs(1);
        let b = t.update(&line(10, false)).unwrap().fraction.unwrap();
        assert!((a - 0.25).abs() < 1e-3);
        assert!(b > 0.5 && b < 0.6);
    }
}
