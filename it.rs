// End-to-end tests against real yt-dlp/ffmpeg; run with FERROCUT_IT_URL=<http url of a sample mp4>

use super::*;
use crate::detect::Detection;
use crate::settings::Settings;
use std::time::Instant;

fn setup() -> Option<(Engine, Receiver<Event>, RunCfg, String, PathBuf)> {
    let url = std::env::var("FERROCUT_IT_URL").ok()?;
    let ctx = egui::Context::default();
    let (engine, rx) = Engine::new(ctx);
    let tools = Arc::new(crate::tools::check("", ""));
    assert!(
        tools.ytdlp.ok() && tools.ffmpeg.ok() && tools.ffprobe.ok(),
        "tools missing: {tools:?}"
    );
    let out = std::env::temp_dir().join(format!("ferrocut-it-{}", std::process::id()));
    let _ = fs::remove_dir_all(&out);
    fs::create_dir_all(&out).unwrap();
    let settings = Settings {
        output_dir: out.clone(),
        ..Default::default()
    };
    Some((engine, rx, RunCfg { settings, tools }, url, out))
}

fn wait_job(rx: &Receiver<Event>, id: u64) -> (Result<Vec<PathBuf>, String>, Vec<JobUpdate>) {
    let deadline = Instant::now() + Duration::from_secs(120);
    let mut seen = Vec::new();
    while Instant::now() < deadline {
        if let Ok(Event::Job { id: jid, update }) = rx.recv_timeout(Duration::from_millis(200)) {
            if jid != id {
                continue;
            }
            match &update {
                JobUpdate::Done(f) => return (Ok(f.clone()), seen),
                JobUpdate::Failed(f) => return (Err(format!("{:?}: {}", f.kind, f.detail)), seen),
                JobUpdate::Cancelled => return (Err("cancelled".into()), seen),
                _ => seen.push(update),
            }
        }
    }
    panic!("job {id} timed out");
}

fn duration_of(cfg: &RunCfg, p: &Path) -> f64 {
    let out = proc::run_capture(
        cfg.tools.ffprobe.path.as_ref().unwrap(),
        ffmpeg::probe_args(&ffmpeg::Input::Local(p)),
        Duration::from_secs(20),
        1 << 20,
    )
    .unwrap();
    ffmpeg::parse_probe(&out.stdout)
        .unwrap()
        .duration
        .unwrap_or_else(|| panic!("no duration for {} ({})", p.display(), String::from_utf8_lossy(&out.stderr)))
}

fn download(trim: Option<TrimSpec>, quality: Quality) -> JobKind {
    JobKind::Download {
        quality,
        container: VideoContainer::Mp4,
        audio: AudioFormat::Mp3,
        compat: false,
        trim,
        playlist: false,
    }
}

#[test]
fn end_to_end() {
    let Some((engine, rx, cfg, url, out)) = setup() else {
        eprintln!("FERROCUT_IT_URL not set, skipping");
        return;
    };

    // Probe via direct method and via yt-dlp's generic extractor
    let det = crate::detect::detect(&url).unwrap();
    assert_eq!(det.method, Method::Direct);
    engine.probe(1, det.clone(), cfg.clone());
    let generic = Detection {
        method: Method::Generic,
        ..det.clone()
    };
    engine.probe(2, generic, cfg.clone());
    let mut got = 0;
    while got < 2 {
        if let Ok(Event::Probe { req, result }) = rx.recv_timeout(Duration::from_secs(60)) {
            let (info, _) = result.unwrap_or_else(|f| panic!("probe {req} failed: {f:?}"));
            let d = info.duration.expect("duration");
            assert!((d - 20.0).abs() < 0.5, "probe {req}: duration {d}");
            got += 1;
        }
    }

    // 1: yt-dlp full download
    let spec = |method, kind| JobSpec {
        url: url.clone(),
        method,
        kind,
        shield: None,
    };
    engine.start_job(10, spec(Method::Generic, download(None, Quality::Best)), cfg.clone());
    let (r, updates) = wait_job(&rx, 10);
    let files = r.unwrap();
    assert_eq!(files.len(), 1);
    assert!(updates.iter().any(|u| matches!(u, JobUpdate::Progress(_))));
    assert!((duration_of(&cfg, &files[0]) - 20.0).abs() < 0.5);
    let full = files[0].clone();

    // 2: yt-dlp section download, frame accurate
    let t = TrimSpec {
        start: 2.5,
        end: 6.0,
        precise: true,
        keep_full: false,
    };
    engine.start_job(11, spec(Method::Generic, download(Some(t), Quality::Best)), cfg.clone());
    let files = wait_job(&rx, 11).0.unwrap();
    let d = duration_of(&cfg, &files[0]);
    assert!((d - 3.5).abs() < 0.3, "section duration {d}");
    assert!(files[0].to_string_lossy().contains("[clip 0m02.5s-0m06s]"));

    // 3: direct download + local cut, keeping both
    let t = TrimSpec {
        start: 5.0,
        end: 9.0,
        precise: false,
        keep_full: true,
    };
    engine.start_job(12, spec(Method::Direct, download(Some(t), Quality::Best)), cfg.clone());
    let files = wait_job(&rx, 12).0.unwrap();
    assert_eq!(files.len(), 2);
    assert!((duration_of(&cfg, &files[0]) - 20.0).abs() < 0.5);
    let d = duration_of(&cfg, &files[1]);
    assert!((d - 4.0).abs() < 0.3, "fast cut duration {d}");

    // 4: direct section only via remote seek
    let t = TrimSpec {
        start: 1.0,
        end: 4.0,
        precise: true,
        keep_full: false,
    };
    engine.start_job(13, spec(Method::Direct, download(Some(t), Quality::Best)), cfg.clone());
    let files = wait_job(&rx, 13).0.unwrap();
    assert_eq!(files.len(), 1);
    assert!((duration_of(&cfg, &files[0]) - 3.0).abs() < 0.3);

    // 5: audio extraction
    engine.start_job(14, spec(Method::Generic, download(None, Quality::Audio)), cfg.clone());
    let files = wait_job(&rx, 14).0.unwrap();
    assert_eq!(crate::fsx::ext_of(&files[0]), "mp3");

    // 6: local trim that deletes the original
    let copy = out.join("copy.mp4");
    fs::copy(&full, &copy).unwrap();
    let t = TrimSpec {
        start: 10.0,
        end: 12.0,
        precise: true,
        keep_full: false,
    };
    let local = JobSpec {
        url: String::new(),
        method: Method::Direct,
        kind: JobKind::LocalTrim {
            input: copy.clone(),
            trim: t,
        },
        shield: None,
    };
    engine.start_job(15, local, cfg.clone());
    let files = wait_job(&rx, 15).0.unwrap();
    assert!(!copy.exists(), "original should be removed");
    assert!((duration_of(&cfg, &files[0]) - 2.0).abs() < 0.2);

    // 7: frame extraction for the editor preview
    engine.frame(20, FrameSlot::Start, files[0].clone(), 0.5, cfg.tools.clone());
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        assert!(Instant::now() < deadline, "no frame");
        if let Ok(Event::Frame { req: 20, image, .. }) = rx.recv_timeout(Duration::from_millis(200)) {
            let img = image.expect("frame image");
            assert_eq!(img.width(), 480);
            break;
        }
    }

    // 8: cancellation of a running job
    engine.start_job(
        16,
        spec(
            Method::Generic,
            download(
                Some(TrimSpec {
                    start: 0.0,
                    end: 19.0,
                    precise: true,
                    keep_full: false,
                }),
                Quality::Best,
            ),
        ),
        cfg.clone(),
    );
    std::thread::sleep(Duration::from_millis(600));
    engine.cancel_job(16);
    let (r, _) = wait_job(&rx, 16);
    assert_eq!(r.unwrap_err(), "cancelled");

    // 9: an unsupported site reports a classified error instead of hanging
    let bad = JobSpec {
        url: "http://127.0.0.1:9/nothing".into(),
        method: Method::Generic,
        kind: download(None, Quality::Best),
        shield: None,
    };
    engine.start_job(17, bad, cfg.clone());
    let (r, _) = wait_job(&rx, 17);
    assert!(r.is_err());

    // 10: HLS stream: probe falls back to ffprobe for the duration, then a section is downloaded
    if let Ok(hls) = std::env::var("FERROCUT_IT_HLS") {
        let det = crate::detect::detect(&hls).unwrap();
        assert_eq!(det.method, Method::Stream);
        engine.probe(30, det, cfg.clone());
        loop {
            if let Ok(Event::Probe { req: 30, result }) = rx.recv_timeout(Duration::from_secs(60)) {
                let d = result.unwrap().0.duration.expect("hls duration");
                assert!((d - 20.0).abs() < 1.5, "hls duration {d}");
                break;
            }
        }
        let t = TrimSpec {
            start: 4.0,
            end: 10.0,
            precise: false,
            keep_full: false,
        };
        let job = JobSpec {
            url: hls,
            method: Method::Stream,
            kind: download(Some(t), Quality::Best),
            shield: None,
        };
        engine.start_job(31, job, cfg.clone());
        let files = wait_job(&rx, 31).0.unwrap();
        let d = duration_of(&cfg, &files[0]);
        assert!(d > 5.0 && d < 8.5, "hls clip {d}");
    }

    let _ = fs::remove_dir_all(&out);
}

// A fake yt-dlp that keeps answering with a bot check until the strong profile plus cookies are used
#[cfg(unix)]
#[test]
fn shield_escalates_until_cookies() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("ferrocut-fake-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let script = dir.join("yt-dlp");
    let log = dir.join("calls.log");
    fs::write(
        &script,
        format!(
            "#!/bin/sh\necho \"$*\" >> '{}'\ncase \"$*\" in\n  *--sleep-requests=2*--cookies-from-browser=firefox*) echo '{{\"title\":\"ok\",\"duration\":12}}'; exit 0;;\nesac\necho \"ERROR: [youtube] abc: Sign in to confirm you’re not a bot.\" >&2\nexit 1\n",
            log.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();

    let mut settings = Settings::default();
    settings.antibot.cookies = crate::settings::CookieSource::Browser {
        browser: crate::settings::Browser::Firefox,
        profile: String::new(),
    };
    let tools = ToolStatus {
        ytdlp: crate::tools::ToolInfo {
            path: Some(script),
            version: None,
        },
        ..Default::default()
    };
    let cfg = RunCfg {
        settings,
        tools: Arc::new(tools),
    };
    let task = Task::default();
    let started = Instant::now();
    let (info, shield) = probe_ytdlp("https://www.youtube.com/watch?v=abc", &cfg, &task).expect("escalation should succeed");
    assert_eq!(info.title, "ok");
    assert_eq!(shield, Shield { level: 2, cookies: true });
    let calls = fs::read_to_string(&log).unwrap();
    assert_eq!(calls.lines().count(), 3, "{calls}");
    assert!(calls.lines().all(|l| l.contains("-- https://www.youtube.com/watch?v=abc")));
    assert!(started.elapsed() >= Duration::from_secs(10), "backoff waits are applied");
    let _ = fs::remove_dir_all(&dir);
}
