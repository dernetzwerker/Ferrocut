// Locates external tools (yt-dlp, ffmpeg, ffprobe, JS runtimes) and reads their versions

use crate::engine::proc::run_capture;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Clone, Debug, Default)]
pub struct ToolInfo {
    pub path: Option<PathBuf>,
    pub version: Option<String>,
}

impl ToolInfo {
    pub fn ok(&self) -> bool {
        self.path.is_some()
    }
}

#[derive(Clone, Debug, Default)]
pub struct ToolStatus {
    pub ytdlp: ToolInfo,
    pub ffmpeg: ToolInfo,
    pub ffprobe: ToolInfo,
    pub js_runtime: Option<(String, PathBuf)>,
    pub impersonate: bool,
}

fn exe_name(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_string() }
}

fn is_executable(p: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(p) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    // Tools installed by Ferrocut take precedence over older copies elsewhere
    if let Some(managed) = crate::installer::managed_bin_dir() {
        dirs.push(managed);
    }
    if let Some(exe_dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
        dirs.push(exe_dir.join("bin"));
        dirs.push(exe_dir);
    }
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path).filter(|p| p.is_absolute()));
    }
    // GUI apps on macOS do not inherit the shell PATH
    if cfg!(target_os = "macos") {
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    }
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join(".deno").join("bin"));
        dirs.push(home.join(".local").join("bin"));
    }
    dirs
}

pub fn find_binary(name: &str, override_path: &str) -> Option<PathBuf> {
    let o = override_path.trim();
    if !o.is_empty() {
        let p = PathBuf::from(o);
        if p.is_absolute() && is_executable(&p) {
            return Some(p);
        }
        if p.is_absolute() && p.is_dir() {
            let candidate = p.join(exe_name(name));
            if is_executable(&candidate) {
                return Some(candidate);
            }
        }
    }
    let file = exe_name(name);
    search_dirs().into_iter().map(|d| d.join(&file)).find(|p| is_executable(p))
}

fn first_line(bytes: &[u8]) -> Option<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(|l| l.chars().take(120).collect())
}

fn version_of(path: &Path, args: &[&str]) -> Option<String> {
    let out = run_capture(path, args, Duration::from_secs(20), 64 * 1024).ok()?;
    out.status.success().then(|| first_line(&out.stdout)).flatten()
}

fn ffmpeg_version(path: &Path) -> Option<String> {
    let line = version_of(path, &["-hide_banner", "-version"])?;
    let v = line.split_whitespace().nth(2).unwrap_or(&line);
    Some(v.chars().take(40).collect())
}

// The version probes start four separate processes (yt-dlp twice); they run in parallel because
// link previews wait for this check, and a one-file yt-dlp build needs a second or two per start
pub fn check(ytdlp_override: &str, ffmpeg_override: &str) -> ToolStatus {
    let mut status = ToolStatus::default();
    let ytdlp = find_binary("yt-dlp", ytdlp_override);
    let ffmpeg = find_binary("ffmpeg", ffmpeg_override);
    let ffprobe = ffmpeg.as_ref().and_then(|p| {
        let sibling = p.with_file_name(exe_name("ffprobe"));
        if is_executable(&sibling) {
            Some(sibling)
        } else {
            find_binary("ffprobe", "")
        }
    });

    std::thread::scope(|s| {
        let yt_version = ytdlp
            .as_ref()
            .map(|p| s.spawn(move || version_of(p, &["--ignore-config", "--version"])));
        let yt_impersonate = ytdlp.as_ref().map(|p| {
            s.spawn(move || {
                run_capture(
                    p,
                    ["--ignore-config", "--list-impersonate-targets"],
                    Duration::from_secs(25),
                    64 * 1024,
                )
                .map(|o| {
                    String::from_utf8_lossy(&o.stdout)
                        .lines()
                        .any(|l| l.contains("curl_cffi") && !l.contains("unavailable"))
                })
                .unwrap_or(false)
            })
        });
        let ff_version = ffmpeg.as_ref().map(|p| s.spawn(move || ffmpeg_version(p)));
        let fp_version = ffprobe.as_ref().map(|p| s.spawn(move || ffmpeg_version(p)));

        // Preference order follows yt-dlp's EJS recommendation
        for name in ["deno", "node", "qjs", "bun"] {
            if let Some(p) = find_binary(name, "") {
                status.js_runtime = Some((name.to_string(), p));
                break;
            }
        }

        status.ytdlp.version = yt_version.and_then(|h| h.join().ok()).flatten();
        status.impersonate = yt_impersonate.and_then(|h| h.join().ok()).unwrap_or(false);
        status.ffmpeg.version = ff_version.and_then(|h| h.join().ok()).flatten();
        status.ffprobe.version = fp_version.and_then(|h| h.join().ok()).flatten();
    });

    status.ytdlp.path = ytdlp;
    status.ffmpeg.path = ffmpeg.clone();
    status.ffprobe.path = ffmpeg.and(ffprobe);
    status
}

// Runs yt-dlp's self-updater; only works for the official standalone builds
pub fn update_ytdlp(path: &Path) -> Result<String, String> {
    let out = run_capture(path, ["--ignore-config", "-U"], Duration::from_secs(180), 256 * 1024).map_err(|e| e.to_string())?;
    let text = format!("{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let summary: String = text
        .lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .unwrap_or("")
        .chars()
        .take(300)
        .collect();
    if out.status.success() { Ok(summary) } else { Err(summary) }
}
