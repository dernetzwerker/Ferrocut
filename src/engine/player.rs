// Clip preview: plays a section of a local file or a remote stream before anything is saved.
//
// FFmpeg decodes picture and sound in two separate processes and sends them over pipes, so no codec
// library is linked in. The sound card is the clock: the position is the number of samples it has
// taken, and the picture follows. Without sound, or when the sound card is lost, wall time takes over.

use super::proc::{self, Proc};
use crate::fmt::seconds_arg;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use egui::ColorImage;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{ChildStderr, ChildStdout, Command};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

pub const WIDTH: usize = 854;
pub const HEIGHT: usize = 480;
const FPS: f64 = 30.0;
// Decoded pictures waiting to be shown; a full queue makes FFmpeg wait
const QUEUE: usize = 12;
// Pictures needed before playback starts, or continues after the decoder fell behind
const REFILL: usize = 6;
// A sound card that takes nothing for this long is treated as lost
const SOUND_LIMIT: Duration = Duration::from_millis(1500);

#[derive(Clone, Debug, PartialEq)]
pub enum Track {
    File(PathBuf),
    // Headers come from yt-dlp metadata and are pre-filtered to contain no control characters
    Url { url: String, headers: Vec<(String, String)> },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Media {
    pub video: Option<Track>,
    pub audio: Option<Track>,
}

// Yields the last error message once the process has closed its pipe
type LastLine = thread::JoinHandle<Option<String>>;

#[derive(Default)]
struct Sound {
    // Interleaved stereo
    samples: VecDeque<f32>,
    // Nothing more will be added: end of the track, no sound card, or an error
    over: bool,
}

#[derive(Default)]
struct Shared {
    cancel: AtomicBool,
    paused: AtomicBool,
    // The picture is not ready, so the sound has to wait
    stalled: AtomicBool,
    // f32 bits
    gain: AtomicU32,
    rate: AtomicU32,
    // Stereo frames handed to the sound card
    played: AtomicU64,
    sound: Mutex<Sound>,
    no_device: AtomicBool,
    queued: AtomicUsize,
    video_over: AtomicBool,
    procs: Mutex<Vec<Arc<Proc>>>,
    error: Mutex<Option<String>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl Shared {
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    fn stop(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        for p in lock(&self.procs).drain(..) {
            p.kill();
        }
    }

    // Starts FFmpeg so that `stop` always reaches it, even if it is called right now
    fn spawn(&self, cmd: Command) -> Result<(Arc<Proc>, ChildStdout, LastLine), String> {
        let (p, out, err) = Proc::spawn(cmd).map_err(|e| e.to_string())?;
        lock(&self.procs).push(p.clone());
        if self.cancelled() {
            p.kill();
        }
        let (Some(out), Some(err)) = (out, err) else {
            p.kill();
            return Err("no pipe".into());
        };
        Ok((p, out, thread::spawn(move || last_line(err))))
    }

    fn fail(&self, message: Option<String>) {
        if let Some(m) = message
            && !self.cancelled()
        {
            *lock(&self.error) = Some(crate::fmt::clean_display(&m, 300));
        }
    }
}

// Keeps reading so FFmpeg never blocks on a full error pipe
fn last_line(err: ChildStderr) -> Option<String> {
    let mut last = None;
    let mut reader = BufReader::new(err);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match (&mut reader).take(16 * 1024).read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => return last,
            Ok(_) => {
                let line = String::from_utf8_lossy(&buf).trim().to_string();
                if !line.is_empty() {
                    last = Some(line);
                }
            }
        }
    }
}

const SEEK_FROM: f64 = 1.0;

fn input_args(track: &Track, start: f64) -> Vec<OsString> {
    let mut a: Vec<OsString> = ["-hide_banner", "-nostdin", "-loglevel", "error", "-protocol_whitelist"]
        .map(OsString::from)
        .to_vec();
    let input = match track {
        Track::File(p) => {
            a.push("file".into());
            // Forces the file protocol, so names like "a:b.mp4" are never parsed as protocols
            let mut s = OsString::from("file:");
            s.push(p);
            s
        }
        Track::Url { url, headers } => {
            a.push("http,https,tcp,tls,crypto".into());
            a.extend(["-rw_timeout", "20000000"].map(OsString::from));
            if !headers.is_empty() {
                a.push("-headers".into());
                a.push(headers.iter().map(|(k, v)| format!("{k}: {v}\r\n")).collect::<String>().into());
            }
            url.into()
        }
    };
    // Streams whose time does not begin at 0 (HLS) are off by that amount after a normal seek. With
    // the original timestamps, shifted to begin at 0, the filters below find the exact position.
    a.extend(["-copyts", "-start_at_zero"].map(OsString::from));
    // Seeking to the very beginning of an HLS stream can skip its first segment
    if start >= SEEK_FROM {
        a.extend(["-ss".into(), seconds_arg(start).into()]);
    }
    a.extend(["-i".into(), input]);
    a
}

// Every picture arrives in the same size with black bars, at a constant rate counted from `start`
fn video_args(track: &Track, start: f64, length: f64) -> Vec<OsString> {
    let mut a = input_args(track, start);
    let at = seconds_arg(start);
    let filter = format!(
        "trim=start={at},setpts=PTS-{at}/TB,fps={FPS}:start_time=0,scale=w='max(2,trunc(min({WIDTH},{HEIGHT}*dar)/2)*2)':h='max(2,trunc(min({HEIGHT},{WIDTH}/dar)/2)*2)',setsar=1,pad={WIDTH}:{HEIGHT}:(ow-iw)/2:(oh-ih)/2:black"
    );
    a.extend(["-map", "0:v:0", "-an", "-sn", "-dn", "-t"].map(OsString::from));
    a.extend([seconds_arg(length), "-vf".into(), filter].map(OsString::from));
    a.extend(["-pix_fmt", "rgb24", "-f", "rawvideo", "pipe:1"].map(OsString::from));
    a
}

// Gaps are filled with silence and short tracks are padded, so the sample count is a reliable clock
fn audio_args(track: &Track, start: f64, length: f64, rate: u32) -> Vec<OsString> {
    let mut a = input_args(track, start);
    let at = seconds_arg(start);
    let filter = format!("atrim=start={at},asetpts=PTS-{at}/TB,aresample=async=1:first_pts=0,apad");
    a.extend(["-map", "0:a:0", "-vn", "-sn", "-dn", "-af", filter.as_str(), "-t"].map(OsString::from));
    a.extend([seconds_arg(length), "-ar".into(), rate.to_string()].map(OsString::from));
    a.extend(["-ac", "2", "-f", "f32le", "pipe:1"].map(OsString::from));
    a
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Loading,
    Playing,
    Paused,
    Ended,
    Failed(String),
}

pub struct Player {
    shared: Arc<Shared>,
    frames: Option<Receiver<ColorImage>>,
    next: Option<ColorImage>,
    // Number of pictures taken from the queue
    taken: u64,
    length: f64,
    // Seconds played without the sound card as clock
    wall: f64,
    last_tick: Instant,
    // The last time the sound card took samples, or did not have to
    heard: (u64, Instant),
    ended: bool,
}

impl Player {
    // `proxy` has to be an http:// proxy, the only kind FFmpeg supports
    pub fn start(ffmpeg: &Path, media: &Media, proxy: Option<&str>, start: f64, end: f64, volume: f32, ctx: &egui::Context) -> Self {
        let length = (end - start).max(0.05);
        let shared = Arc::new(Shared::default());
        shared.stalled.store(media.video.is_some(), Ordering::SeqCst);
        let build = {
            let (ffmpeg, proxy) = (ffmpeg.to_path_buf(), proxy.map(str::to_string));
            move |args: Vec<OsString>| {
                let mut cmd = proc::command(&ffmpeg);
                cmd.args(args);
                if let Some(p) = &proxy {
                    cmd.env("http_proxy", p);
                }
                cmd
            }
        };
        let frames = media.video.as_ref().map(|track| {
            let (tx, rx) = sync_channel(QUEUE);
            let cmd = build(video_args(track, start, length));
            let (s, ctx) = (shared.clone(), ctx.clone());
            thread::spawn(move || {
                s.fail(video_worker(&s, cmd, &tx, &ctx));
                s.video_over.store(true, Ordering::SeqCst);
                ctx.request_repaint();
            });
            rx
        });
        if frames.is_none() {
            shared.video_over.store(true, Ordering::SeqCst);
        }
        match media.audio.clone() {
            Some(track) => {
                let (s, ctx) = (shared.clone(), ctx.clone());
                thread::spawn(move || {
                    let failure = audio_worker(&s, |rate| build(audio_args(&track, start, length, rate)));
                    s.fail(failure);
                    lock(&s.sound).over = true;
                    ctx.request_repaint();
                });
            }
            None => lock(&shared.sound).over = true,
        }
        let player = Self {
            shared,
            frames,
            next: None,
            taken: 0,
            length,
            wall: 0.0,
            last_tick: Instant::now(),
            heard: (0, Instant::now()),
            ended: false,
        };
        player.set_volume(volume);
        player
    }

    pub fn set_volume(&self, volume: f32) {
        // Squared, because loudness is not perceived linearly
        self.shared.gain.store((volume * volume).to_bits(), Ordering::Relaxed);
    }

    pub fn set_paused(&self, paused: bool) {
        self.shared.paused.store(paused, Ordering::SeqCst);
    }

    pub fn paused(&self) -> bool {
        self.shared.paused.load(Ordering::SeqCst)
    }

    // The clip has sound, but this computer cannot play it
    pub fn no_device(&self) -> bool {
        self.shared.no_device.load(Ordering::SeqCst)
    }

    // Seconds since `start`
    pub fn position(&self) -> f64 {
        let rate = self.shared.rate.load(Ordering::SeqCst).max(1) as f64;
        let pos = self.shared.played.load(Ordering::SeqCst) as f64 / rate + self.wall;
        pos.min(self.length)
    }

    fn sound_over(&self) -> bool {
        let s = lock(&self.shared.sound);
        s.over && s.samples.is_empty()
    }

    pub fn state(&self) -> State {
        let s = &self.shared;
        if self.ended {
            if self.taken == 0
                && s.played.load(Ordering::SeqCst) == 0
                && let Some(e) = lock(&s.error).clone()
            {
                return State::Failed(e);
            }
            return State::Ended;
        }
        if self.paused() {
            return State::Paused;
        }
        let sound = lock(&s.sound);
        if s.stalled.load(Ordering::SeqCst) || (sound.samples.is_empty() && !sound.over) {
            return State::Loading;
        }
        State::Playing
    }

    // Falls back to wall time when the sound card stops without reporting it
    fn watch_sound(&mut self, now: Instant, running: bool) {
        let played = self.shared.played.load(Ordering::SeqCst);
        let waiting = running && !lock(&self.shared.sound).samples.is_empty();
        if !waiting || played != self.heard.0 {
            self.heard = (played, now);
        } else if now - self.heard.1 > SOUND_LIMIT {
            self.shared.no_device.store(true, Ordering::SeqCst);
        }
    }

    // Advances the clock and returns the picture to show, if it changed. Call once per UI frame.
    pub fn tick(&mut self) -> Option<ColorImage> {
        let now = Instant::now();
        // A window that was hidden for a while continues where it stopped
        let dt = (now - self.last_tick).as_secs_f64().min(0.25);
        self.last_tick = now;
        if self.ended {
            return None;
        }
        // Read before the queue is drained, so no picture can slip in between
        let video_over = self.shared.video_over.load(Ordering::SeqCst);
        let sound_over = self.sound_over();
        let running = !self.paused() && !self.shared.stalled.load(Ordering::SeqCst);
        if running && sound_over {
            self.wall += dt;
        }
        self.watch_sound(now, running);
        let pos = self.position();
        let target = (pos * FPS + 1e-6) as u64;
        let mut show = None;
        let mut empty = false;
        if let Some(rx) = &self.frames {
            loop {
                if self.next.is_none() {
                    self.next = rx.try_recv().ok();
                    if self.next.is_some() {
                        self.shared.queued.fetch_sub(1, Ordering::SeqCst);
                    }
                }
                if self.next.is_none() {
                    empty = true;
                    break;
                }
                if self.taken > target {
                    break;
                }
                show = self.next.take();
                self.taken += 1;
            }
        }
        if self.frames.is_some() {
            let ready = video_over || self.shared.queued.load(Ordering::SeqCst) >= REFILL;
            if ready {
                self.shared.stalled.store(false, Ordering::SeqCst);
            } else if empty && self.taken < target {
                self.shared.stalled.store(true, Ordering::SeqCst);
            }
        }
        let video_done = self.frames.is_none() || (video_over && empty);
        if pos >= self.length - 0.5 / FPS || (video_done && sound_over) {
            self.ended = true;
            // Nothing is needed any more; also frees the file for the cut
            self.shared.stop();
        }
        show
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shared.stop();
    }
}

fn exit_error(p: &Proc, err: LastLine) -> Option<String> {
    let status = p.wait_polling();
    let line = err.join().ok().flatten();
    match status {
        Ok(s) if s.success() => None,
        _ => Some(line.unwrap_or_else(|| "ffmpeg failed".into())),
    }
}

fn video_worker(s: &Shared, cmd: Command, tx: &SyncSender<ColorImage>, ctx: &egui::Context) -> Option<String> {
    let (p, mut out, err) = match s.spawn(cmd) {
        Ok(v) => v,
        Err(e) => return Some(e),
    };
    let mut buf = vec![0u8; WIDTH * HEIGHT * 3];
    while !s.cancelled() && out.read_exact(&mut buf).is_ok() {
        // Counted first, so the reader can never see a picture that is not counted yet
        s.queued.fetch_add(1, Ordering::SeqCst);
        if tx.send(ColorImage::from_rgb([WIDTH, HEIGHT], &buf)).is_err() {
            break;
        }
        ctx.request_repaint();
    }
    // Closing the pipe ends FFmpeg if it is still writing
    drop(out);
    exit_error(&p, err)
}

fn audio_worker(s: &Arc<Shared>, build: impl Fn(u32) -> Command) -> Option<String> {
    let opened = cpal::default_host()
        .default_output_device()
        .and_then(|d| d.default_output_config().ok().map(|c| (d, c)));
    let Some((device, config)) = opened else {
        s.no_device.store(true, Ordering::SeqCst);
        return None;
    };
    let format = config.sample_format();
    let config: cpal::StreamConfig = config.into();
    s.rate.store(config.sample_rate, Ordering::SeqCst);
    let limit = config.sample_rate as usize * 2;
    let stream = match format {
        SampleFormat::F32 => open_stream::<f32>(&device, config, s),
        SampleFormat::F64 => open_stream::<f64>(&device, config, s),
        SampleFormat::I16 => open_stream::<i16>(&device, config, s),
        SampleFormat::I24 => open_stream::<cpal::I24>(&device, config, s),
        SampleFormat::I32 => open_stream::<i32>(&device, config, s),
        SampleFormat::U8 => open_stream::<u8>(&device, config, s),
        SampleFormat::U16 => open_stream::<u16>(&device, config, s),
        _ => None,
    };
    let Some(stream) = stream.filter(|st| st.play().is_ok()) else {
        s.no_device.store(true, Ordering::SeqCst);
        return None;
    };
    let rate = s.rate.load(Ordering::SeqCst);
    let (p, mut out, err) = match s.spawn(build(rate)) {
        Ok(v) => v,
        Err(e) => return Some(e),
    };
    let lost = || s.cancelled() || s.no_device.load(Ordering::SeqCst);
    let mut buf = vec![0u8; 16 * 1024];
    let mut held = 0;
    while !lost() {
        let n = match out.read(&mut buf[held..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => held + n,
        };
        // Whole stereo frames only, so the channels can never swap
        let whole = n - n % 8;
        let samples = buf[..whole].chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        lock(&s.sound).samples.extend(samples);
        buf.copy_within(whole..n, 0);
        held = n - whole;
        // About one second is kept ready
        while !lost() && lock(&s.sound).samples.len() > limit {
            thread::sleep(Duration::from_millis(10));
        }
    }
    drop(out);
    s.fail(exit_error(&p, err));
    lock(&s.sound).over = true;
    // The stream plays on until everything was heard or the player is closed
    while !lost() && !lock(&s.sound).samples.is_empty() {
        thread::sleep(Duration::from_millis(20));
    }
    if s.no_device.load(Ordering::SeqCst) {
        lock(&s.sound).samples.clear();
    }
    // The sound card still holds the last few milliseconds
    if !s.cancelled() {
        thread::sleep(Duration::from_millis(100));
    }
    drop(stream);
    None
}

fn open_stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    s: &Arc<Shared>,
) -> Option<cpal::Stream> {
    let channels = usize::from(config.channels.max(1));
    let (source, on_error) = (s.clone(), s.clone());
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| fill(data, channels, &source),
            move |e: cpal::Error| {
                use cpal::ErrorKind as K;
                // Other errors are often temporary; `tick` notices when the sound really stops
                if matches!(e.kind(), K::DeviceNotAvailable | K::StreamInvalidated) {
                    on_error.no_device.store(true, Ordering::SeqCst);
                }
            },
            None,
        )
        .ok()
}

fn fill<T: Sample + FromSample<f32>>(data: &mut [T], channels: usize, s: &Shared) {
    data.fill(T::EQUILIBRIUM);
    if s.paused.load(Ordering::SeqCst) || s.stalled.load(Ordering::SeqCst) || s.cancelled() {
        return;
    }
    let gain = f32::from_bits(s.gain.load(Ordering::Relaxed));
    let mut sound = lock(&s.sound);
    let mut played = 0;
    for out in data.chunks_exact_mut(channels) {
        let (Some(l), Some(r)) = (sound.samples.pop_front(), sound.samples.pop_front()) else {
            break;
        };
        let (l, r) = ((l * gain).clamp(-1.0, 1.0), (r * gain).clamp(-1.0, 1.0));
        match out {
            [mono] => *mono = T::from_sample((l + r) / 2.0),
            [left, right, ..] => {
                *left = T::from_sample(l);
                *right = T::from_sample(r);
            }
            [] => {}
        }
        played += 1;
    }
    s.played.fetch_add(played, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(p: &mut Player, limit: Duration) -> (usize, State) {
        let begin = Instant::now();
        let mut shown = 0;
        while begin.elapsed() < limit {
            shown += usize::from(p.tick().is_some());
            if matches!(p.state(), State::Ended | State::Failed(_)) {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        (shown, p.state())
    }

    #[test]
    fn streams_that_do_not_begin_at_zero_show_the_right_moment() {
        let Some(ff) = crate::tools::find_binary("ffmpeg", "") else {
            eprintln!("ffmpeg not found, skipping");
            return;
        };
        let dir = std::env::temp_dir().join(format!("ferrocut-player-hls-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Two seconds of red, then blue. MPEG-TS segments start at about 1.4 s
        let made = proc::command(&ff)
            .current_dir(&dir)
            .args(
                "-v error -y -f lavfi -i color=red:size=160x90:rate=25:duration=2 -f lavfi -i color=blue:size=160x90:rate=25:duration=4"
                    .split(' '),
            )
            .args("-filter_complex [0][1]concat -c:v mpeg2video -bf 2 -g 25 -f hls -hls_time 2 -hls_playlist_type vod a.m3u8".split(' '))
            .status()
            .unwrap();
        assert!(made.success());
        let ctx = egui::Context::default();
        let media = Media {
            video: Some(Track::File(dir.join("a.m3u8"))),
            audio: None,
        };
        for (start, blue) in [(0.0, false), (0.5, false), (1.5, false), (2.4, true), (3.5, true)] {
            let mut p = Player::start(&ff, &media, None, start, start + 0.4, 0.0, &ctx);
            let begin = Instant::now();
            let image = loop {
                if let Some(image) = p.tick() {
                    break image;
                }
                assert!(begin.elapsed() < Duration::from_secs(15), "no picture at {start}: {:?}", p.state());
                thread::sleep(Duration::from_millis(5));
            };
            let c = image.pixels()[image.pixels().len() / 2 + WIDTH / 2];
            assert_eq!(c.b() > c.r(), blue, "wrong picture at {start}: {c:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn plays_pauses_and_reports_errors() {
        let Some(ff) = crate::tools::find_binary("ffmpeg", "") else {
            eprintln!("ffmpeg not found, skipping");
            return;
        };
        let dir = std::env::temp_dir().join(format!("ferrocut-player-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Portrait picture, and a name FFmpeg would take for a protocol
        let file = dir.join(if cfg!(windows) { "clip.mkv" } else { "a:b.mkv" });
        let mut target = OsString::from("file:");
        target.push(&file);
        let made = proc::command(&ff)
            .args("-v error -y -f lavfi -i color=red:size=90x160:rate=25 -f lavfi -i sine -t 4 -c:v mpeg4 -c:a pcm_s16le".split(' '))
            .arg(&target)
            .status()
            .unwrap();
        assert!(made.success());
        let ctx = egui::Context::default();
        let track = Track::File(file.clone());
        let media = Media {
            video: Some(track.clone()),
            audio: Some(track.clone()),
        };
        let mut p = Player::start(&ff, &media, None, 1.0, 2.5, 0.0, &ctx);
        let begin = Instant::now();
        // The first picture also appears while paused, and time stands still
        p.set_paused(true);
        let first = loop {
            if let Some(img) = p.tick() {
                break img;
            }
            assert!(begin.elapsed() < Duration::from_secs(20), "{:?}", p.state());
            thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(first.resolution(), [WIDTH, HEIGHT]);
        let px = |x: usize| first.pixels()[HEIGHT / 2 * WIDTH + x];
        assert!(px(WIDTH / 2).r() > 200 && px(WIDTH / 2).g() < 60, "picture in the middle");
        assert!(px(10).r() < 30, "black bars at the sides");
        run(&mut p, Duration::from_millis(300));
        assert_eq!((p.position(), p.state()), (0.0, State::Paused));
        p.set_paused(false);
        let begin = Instant::now();
        let (shown, state) = run(&mut p, Duration::from_secs(20));
        assert_eq!(state, State::Ended);
        assert!(begin.elapsed() >= Duration::from_millis(1300), "played in real time");
        assert!(shown > 10, "{shown} pictures");

        // Dropping the player ends the processes, so the file can be deleted at once
        drop(Player::start(&ff, &media, None, 0.0, 4.0, 0.0, &ctx));
        let missing = Track::File(dir.join("missing.mkv"));
        let media = Media {
            video: Some(missing.clone()),
            audio: Some(missing),
        };
        let mut p = Player::start(&ff, &media, None, 0.0, 1.0, 0.0, &ctx);
        assert!(matches!(run(&mut p, Duration::from_secs(20)).1, State::Failed(_)));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sound_waits_for_the_picture_and_keeps_channels_apart() {
        let s = Shared::default();
        s.gain.store(1.0f32.to_bits(), Ordering::Relaxed);
        lock(&s.sound).samples.extend([0.5, -0.5, 0.25, -0.25]);
        let mut out = [9.0f32; 9];
        s.stalled.store(true, Ordering::SeqCst);
        fill(&mut out, 3, &s);
        assert_eq!((out, s.played.load(Ordering::SeqCst)), ([0.0; 9], 0));
        s.stalled.store(false, Ordering::SeqCst);
        fill(&mut out, 3, &s);
        assert_eq!(out, [0.5, -0.5, 0.0, 0.25, -0.25, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(s.played.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn only_expected_protocols_are_open() {
        let url = Track::Url {
            url: "https://a.b/v.m3u8".into(),
            headers: vec![("Referer".into(), "https://a.b/".into())],
        };
        let args = video_args(&url, 1.0, 2.0);
        assert!(!args.iter().any(|a| a.to_string_lossy().split(',').any(|p| p == "file")));
        assert!(args.contains(&"Referer: https://a.b/\r\n".into()));
        let args = audio_args(&Track::File("x.mp4".into()), 0.0, 1.0, 48000);
        let i = args.iter().position(|a| a == "-protocol_whitelist").unwrap();
        assert_eq!(args[i + 1], "file");
    }
}
