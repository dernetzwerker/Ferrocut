// Installs yt-dlp, FFmpeg and Deno from their official GitHub releases into a per-user folder.
// Every download is verified against the SHA-256 checksum published with the same release.

use crate::engine::direct;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const MAX_ARCHIVE: u64 = 700 * 1024 * 1024;
const MAX_UNPACKED: u64 = 2 * 1024 * 1024 * 1024;
const MAX_ENTRY: u64 = 600 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Component {
    YtDlp,
    Ffmpeg,
    Deno,
}

impl Component {
    pub const ALL: [Self; 3] = [Self::YtDlp, Self::Ffmpeg, Self::Deno];
    pub fn name(self) -> &'static str {
        match self {
            Self::YtDlp => "yt-dlp",
            Self::Ffmpeg => "FFmpeg",
            Self::Deno => "Deno",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::YtDlp => "yt-dlp",
            Self::Ffmpeg => "ffmpeg",
            Self::Deno => "deno",
        }
    }

    // Arguments that make each program print its version and exit
    fn version_args(self) -> &'static [&'static str] {
        match self {
            Self::YtDlp => &["--ignore-config", "--version"],
            Self::Ffmpeg => &["-hide_banner", "-version"],
            Self::Deno => &["--version"],
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    Waiting,
    Resolving,
    Downloading { done: u64, total: Option<u64> },
    Verifying,
    Extracting,
    Done(String),
    UpToDate(String),
    Failed(String),
    Unsupported(&'static str),
}

pub fn managed_bin_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("Ferrocut").join("bin"))
}

fn exe(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_string() }
}

enum Payload {
    Binary(String),
    Zip(Vec<(String, String)>),
    TarXz(Vec<(String, String)>),
}

struct Plan {
    url: String,
    sha256: String,
    payload: Payload,
    label: String,
}

impl Plan {
    fn outputs(&self) -> Vec<String> {
        match &self.payload {
            Payload::Binary(out) => vec![out.clone()],
            Payload::Zip(picks) | Payload::TarXz(picks) => picks.iter().map(|(_, o)| o.clone()).collect(),
        }
    }
}

const MANIFEST: &str = "installed.json";

// Records the checksum of the release asset each component was installed from
fn read_manifest(bin: &Path) -> std::collections::BTreeMap<String, String> {
    let Ok(file) = File::open(bin.join(MANIFEST)) else {
        return Default::default();
    };
    let mut text = String::new();
    if file.take(64 * 1024).read_to_string(&mut text).is_err() {
        return Default::default();
    }
    let map: std::collections::BTreeMap<String, String> = serde_json::from_str(&text).unwrap_or_default();
    map.into_iter().filter(|(_, v)| is_hex64(v)).collect()
}

fn write_manifest(bin: &Path, work: &Path, component: Component, sha256: &str) -> Result<(), String> {
    let mut map = read_manifest(bin);
    map.insert(component.key().to_string(), sha256.to_string());
    let tmp = work.join(MANIFEST);
    let json = serde_json::to_vec_pretty(&map).map_err(|e| e.to_string())?;
    fs::write(&tmp, json).map_err(|e| e.to_string())?;
    replace_file(&tmp, &bin.join(MANIFEST))
}

// Starts the program once so a broken or blocked binary is never reported as installed
fn smoke_test(path: &Path, component: Component) -> Result<(), String> {
    let out = crate::engine::proc::run_capture(path, component.version_args(), Duration::from_secs(120), 64 * 1024)
        .map_err(|e| format!("the downloaded program does not start: {e}"))?;
    if out.status.success() && !out.stdout.is_empty() {
        Ok(())
    } else {
        Err("the downloaded program does not start".into())
    }
}

// Windows can briefly lock a freshly written or just executed file (virus scanners), so renames are retried
pub(crate) fn replace_file(from: &Path, to: &Path) -> Result<(), String> {
    let mut last = String::new();
    for attempt in 0..20 {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) => last = e.to_string(),
        }
        if attempt < 19 {
            std::thread::sleep(Duration::from_millis(250));
        }
    }
    Err(format!("{}: {last}", to.display()))
}

// Release tags end up in URLs, so only plain tag characters are accepted
pub(crate) fn valid_tag(tag: &str) -> bool {
    !tag.is_empty() && tag.len() <= 64 && tag.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

pub(crate) fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

// Parses "hash  filename" lines (sha256sum format)
pub fn parse_sums(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            let hash = it.next()?;
            let name = it.next_back()?.trim_start_matches('*');
            is_hex64(hash).then(|| (hash.to_ascii_lowercase(), name.to_string()))
        })
        .collect()
}

// Finds the first SHA-256 in any common format (sha256sum or PowerShell Get-FileHash)
pub fn first_hash(text: &str) -> Option<String> {
    text.split(|c: char| !c.is_ascii_hexdigit())
        .find(|t| is_hex64(t))
        .map(str::to_ascii_lowercase)
}

pub(crate) fn version_key(v: &str) -> Vec<u32> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

// Picks the newest stable GPL build (GPL builds include x264, which frame-accurate cuts need)
pub fn pick_ffmpeg(sums: &[(String, String)], plat: &str, ext: &str) -> Option<(String, String, String)> {
    let mut best: Option<(Vec<u32>, String, String, String)> = None;
    for (hash, name) in sums {
        let Some(rest) = name.strip_prefix("ffmpeg-n") else { continue };
        let Some((ver, tail)) = rest.split_once("-latest-") else { continue };
        if !tail.starts_with(&format!("{plat}-gpl-")) || !tail.ends_with(ext) || tail.contains("shared") {
            continue;
        }
        let key = version_key(ver);
        if best.as_ref().is_none_or(|b| key > b.0) {
            best = Some((key, hash.clone(), name.clone(), ver.to_string()));
        }
    }
    if let Some((_, h, n, v)) = best {
        return Some((h, n, v));
    }
    let fallback = format!("ffmpeg-master-latest-{plat}-gpl{ext}");
    sums.iter()
        .find(|(_, n)| *n == fallback)
        .map(|(h, n)| (h.clone(), n.clone(), "master".into()))
}

// Resolves the tag behind "latest" from the download redirect, so checksum and binary come from the same release
fn latest_tag(proxy: Option<&str>, repo: &str, file: &str) -> Result<String, String> {
    let agent = direct::agent_with(proxy, Some(Duration::from_secs(30)), true, 0);
    let url = format!("https://github.com/{repo}/releases/latest/download/{file}");
    let resp = agent.get(&url).call().map_err(|e| e.to_string())?;
    let location = resp
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .ok_or("no release found")?;
    tag_from_location(location, repo, file).ok_or_else(|| "unexpected release redirect".into())
}

pub fn tag_from_location(location: &str, repo: &str, file: &str) -> Option<String> {
    let prefix = format!("https://github.com/{repo}/releases/download/");
    let rest = location.strip_prefix(&prefix)?;
    let tag = rest.strip_suffix(&format!("/{file}"))?;
    valid_tag(tag).then(|| tag.to_string())
}

fn fetch_text(proxy: Option<&str>, url: &str) -> Result<String, String> {
    let bytes = direct::fetch_bytes_limited_https(url, proxy, 512 * 1024)?;
    String::from_utf8(bytes).map_err(|_| "checksum file is not text".into())
}

fn plan(component: Component, proxy: Option<&str>) -> Result<Plan, Stage> {
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    let fail = |e: String| Stage::Failed(e);
    match component {
        Component::YtDlp => {
            let asset = match (os, arch) {
                ("windows", "x86_64") => "yt-dlp.exe",
                ("windows", "aarch64") => "yt-dlp_arm64.exe",
                ("linux", "x86_64") => "yt-dlp_linux",
                ("linux", "aarch64") => "yt-dlp_linux_aarch64",
                ("macos", _) => "yt-dlp_macos",
                _ => return Err(Stage::Unsupported("pip install -U \"yt-dlp[default]\"")),
            };
            let tag = latest_tag(proxy, "yt-dlp/yt-dlp", "SHA2-256SUMS").map_err(fail)?;
            let base = format!("https://github.com/yt-dlp/yt-dlp/releases/download/{tag}");
            let sums = parse_sums(&fetch_text(proxy, &format!("{base}/SHA2-256SUMS")).map_err(fail)?);
            let hash = sums
                .iter()
                .find(|(_, n)| n == asset)
                .map(|(h, _)| h.clone())
                .ok_or_else(|| fail("asset missing from checksums".into()))?;
            Ok(Plan {
                url: format!("{base}/{asset}"),
                sha256: hash,
                payload: Payload::Binary(exe("yt-dlp")),
                label: tag,
            })
        }
        Component::Ffmpeg => {
            let (plat, ext) = match (os, arch) {
                ("windows", "x86_64") => ("win64", ".zip"),
                ("windows", "aarch64") => ("winarm64", ".zip"),
                ("linux", "x86_64") => ("linux64", ".tar.xz"),
                ("linux", "aarch64") => ("linuxarm64", ".tar.xz"),
                ("macos", _) => return Err(Stage::Unsupported("brew install ffmpeg")),
                _ => return Err(Stage::Unsupported("https://ffmpeg.org/download.html")),
            };
            let base = "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest";
            let sums = parse_sums(&fetch_text(proxy, &format!("{base}/checksums.sha256")).map_err(fail)?);
            let (hash, name, ver) = pick_ffmpeg(&sums, plat, ext).ok_or_else(|| fail("no matching FFmpeg build".into()))?;
            let picks = vec![
                (format!("bin/{}", exe("ffmpeg")), exe("ffmpeg")),
                (format!("bin/{}", exe("ffprobe")), exe("ffprobe")),
            ];
            let payload = if ext == ".zip" {
                Payload::Zip(picks)
            } else {
                Payload::TarXz(picks)
            };
            Ok(Plan {
                url: format!("{base}/{name}"),
                sha256: hash,
                payload,
                label: ver,
            })
        }
        Component::Deno => {
            let triple = match (os, arch) {
                ("windows", "x86_64") => "x86_64-pc-windows-msvc",
                ("windows", "aarch64") => "aarch64-pc-windows-msvc",
                ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
                ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
                ("macos", "x86_64") => "x86_64-apple-darwin",
                ("macos", "aarch64") => "aarch64-apple-darwin",
                _ => return Err(Stage::Unsupported("https://docs.deno.com/runtime/getting_started/installation/")),
            };
            let asset = format!("deno-{triple}.zip");
            let tag = latest_tag(proxy, "denoland/deno", &format!("{asset}.sha256sum")).map_err(fail)?;
            let base = format!("https://github.com/denoland/deno/releases/download/{tag}");
            let hash = first_hash(&fetch_text(proxy, &format!("{base}/{asset}.sha256sum")).map_err(fail)?)
                .ok_or_else(|| fail("checksum file is empty".into()))?;
            Ok(Plan {
                url: format!("{base}/{asset}"),
                sha256: hash,
                payload: Payload::Zip(vec![(exe("deno"), exe("deno"))]),
                label: tag,
            })
        }
    }
}

fn download_verified(
    plan: &Plan,
    proxy: Option<&str>,
    dest: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Stage),
) -> Result<(), String> {
    download_checked(&plan.url, &plan.sha256, proxy, dest, MAX_ARCHIVE, cancel, progress)
}

// Streams a file to `dest` (which must not exist yet) while hashing it. Fails, and leaves the
// caller to delete the file, unless the SHA-256 matches `sha256` (lowercase hex).
pub fn download_checked(
    url: &str,
    sha256: &str,
    proxy: Option<&str>,
    dest: &Path,
    max_size: u64,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Stage),
) -> Result<(), String> {
    if !is_hex64(sha256) {
        return Err("checksum mismatch".into());
    }
    let agent = direct::agent_with(proxy, None, true, 8);
    let resp = agent.get(url).call().map_err(|e| e.to_string())?;
    let total = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    if total.is_some_and(|t| t > max_size) {
        return Err("download is unexpectedly large".into());
    }
    let mut reader = resp.into_body().into_reader().take(max_size + 1);
    let mut file = BufWriter::new(crate::fsx::create_new(dest).map_err(|e| e.to_string())?);
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut done = 0u64;
    let mut last = std::time::Instant::now();
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err("cancelled".into());
        }
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        done += n as u64;
        if done > max_size {
            return Err("download is unexpectedly large".into());
        }
        if last.elapsed() >= Duration::from_millis(150) {
            last = std::time::Instant::now();
            progress(Stage::Downloading { done, total });
        }
    }
    file.flush().map_err(|e| e.to_string())?;
    progress(Stage::Verifying);
    let got: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if !got.eq_ignore_ascii_case(sha256) {
        return Err("checksum mismatch".into());
    }
    Ok(())
}

fn normalized(name: &str) -> String {
    name.replace('\\', "/")
}

fn matches_pick(entry: &str, pick: &str) -> bool {
    let e = normalized(entry);
    e == pick || e.ends_with(&format!("/{pick}"))
}

// Copies at most `limit` bytes; anything larger is rejected instead of truncated
fn copy_limited(src: &mut dyn Read, dst: &Path, limit: u64) -> Result<(), String> {
    let mut out = BufWriter::new(crate::fsx::create_new(dst).map_err(|e| e.to_string())?);
    let copied = std::io::copy(&mut src.take(limit + 1), &mut out).map_err(|e| e.to_string())?;
    if copied > limit {
        return Err("archive entry is unexpectedly large".into());
    }
    out.flush().map_err(|e| e.to_string())
}

// Extracts only the requested entries to fixed names in `work`; archive paths are never used as output paths
pub fn extract_zip(archive: &Path, picks: &[(String, String)], work: &Path) -> Result<Vec<(PathBuf, String)>, String> {
    let mut zip = zip::ZipArchive::new(BufReader::new(File::open(archive).map_err(|e| e.to_string())?)).map_err(|e| e.to_string())?;
    let mut found = Vec::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if !entry.is_file() {
            continue;
        }
        let name = entry.name().map(|n| n.into_owned()).unwrap_or_default();
        if let Some((_, out)) = picks
            .iter()
            .find(|(p, out)| matches_pick(&name, p) && !found.iter().any(|(_, o): &(PathBuf, String)| o == out))
        {
            let tmp = work.join(format!("{out}.extract"));
            copy_limited(&mut entry, &tmp, MAX_ENTRY)?;
            found.push((tmp, out.clone()));
        }
    }
    if found.len() == picks.len() {
        Ok(found)
    } else {
        Err("archive does not contain the expected programs".into())
    }
}

struct LimitedWriter<W: Write> {
    inner: W,
    written: u64,
    limit: u64,
}

impl<W: Write> Write for LimitedWriter<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        // Refuse before writing past the cap, and count only what the inner writer accepted
        if self.written + buf.len() as u64 > self.limit {
            return Err(std::io::Error::other("archive expands beyond the size limit"));
        }
        let n = self.inner.write(buf)?;
        self.written += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

pub fn extract_tar_xz(archive: &Path, picks: &[(String, String)], work: &Path) -> Result<Vec<(PathBuf, String)>, String> {
    let tar_path = work.join("archive.tar");
    {
        let mut input = BufReader::new(File::open(archive).map_err(|e| e.to_string())?);
        let out = BufWriter::new(crate::fsx::create_new(&tar_path).map_err(|e| e.to_string())?);
        let mut limited = LimitedWriter {
            inner: out,
            written: 0,
            limit: MAX_UNPACKED,
        };
        lzma_rs::xz_decompress(&mut input, &mut limited).map_err(|e| format!("xz: {e:?}"))?;
        limited.flush().map_err(|e| e.to_string())?;
    }
    let mut tar = tar::Archive::new(BufReader::new(File::open(&tar_path).map_err(|e| e.to_string())?));
    let mut found = Vec::new();
    for entry in tar.entries().map_err(|e| e.to_string())? {
        let mut entry = entry.map_err(|e| e.to_string())?;
        if entry.header().entry_type() != tar::EntryType::Regular {
            continue;
        }
        let name = entry.path().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        if let Some((_, out)) = picks
            .iter()
            .find(|(p, out)| matches_pick(&name, p) && !found.iter().any(|(_, o): &(PathBuf, String)| o == out))
        {
            let tmp = work.join(format!("{out}.extract"));
            copy_limited(&mut entry, &tmp, MAX_ENTRY)?;
            found.push((tmp, out.clone()));
        }
    }
    let _ = fs::remove_file(&tar_path);
    if found.len() == picks.len() {
        Ok(found)
    } else {
        Err("archive does not contain the expected programs".into())
    }
}

pub(crate) fn make_executable(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    let _ = path;
    Ok(())
}

// Runs one component end to end inside a private work folder that is always removed afterwards
pub fn install(component: Component, proxy: Option<&str>, cancel: &AtomicBool, progress: &mut dyn FnMut(Stage)) -> Stage {
    progress(Stage::Resolving);
    let plan = match plan(component, proxy) {
        Ok(p) => p,
        Err(stage) => return stage,
    };
    let Some(bin) = managed_bin_dir() else {
        return Stage::Failed("no user data folder".into());
    };
    if let Err(e) = fs::create_dir_all(&bin) {
        return Stage::Failed(e.to_string());
    }
    let outputs = plan.outputs();
    let test_all = |dir: &Path| outputs.iter().try_for_each(|o| smoke_test(&dir.join(o), component));
    // Same release asset already installed and still working: nothing to download
    if read_manifest(&bin).get(component.key()) == Some(&plan.sha256) && test_all(&bin).is_ok() {
        return Stage::UpToDate(plan.label);
    }
    let work = bin.join(format!(".install-{}-{}", component.key(), std::process::id()));
    let _ = fs::remove_dir_all(&work);
    if let Err(e) = fs::create_dir_all(&work) {
        return Stage::Failed(e.to_string());
    }
    let result = (|| -> Result<String, String> {
        let archive = work.join("download");
        download_verified(&plan, proxy, &archive, cancel, progress)?;
        let files = match &plan.payload {
            Payload::Binary(out) => vec![(archive.clone(), out.clone())],
            Payload::Zip(picks) => {
                progress(Stage::Extracting);
                extract_zip(&archive, picks, &work)?
            }
            Payload::TarXz(picks) => {
                progress(Stage::Extracting);
                extract_tar_xz(&archive, picks, &work)?
            }
        };
        // Stage under the final names, test, and only then replace the old versions
        let staged_dir = work.join("staged");
        fs::create_dir_all(&staged_dir).map_err(|e| e.to_string())?;
        let mut staged = Vec::new();
        for (tmp, out) in files {
            let path = staged_dir.join(&out);
            fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
            make_executable(&path)?;
            staged.push((path, out));
        }
        if cancel.load(Ordering::SeqCst) {
            return Err("cancelled".into());
        }
        test_all(&staged_dir)?;
        for (path, out) in &staged {
            replace_file(path, &bin.join(out))?;
        }
        test_all(&bin)?;
        write_manifest(&bin, &work, component, &plan.sha256)?;
        Ok(plan.label.clone())
    })();
    let _ = fs::remove_dir_all(&work);
    match result {
        Ok(label) => Stage::Done(label),
        Err(e) => Stage::Failed(e),
    }
}

// A newer release of a tool that is already installed
#[derive(Clone, Debug, PartialEq)]
pub struct ToolUpdate {
    pub component: Component,
    pub latest: String,
}

fn is_numeric_version(v: &str) -> bool {
    !v.is_empty()
        && v.split('.')
            .all(|p| !p.is_empty() && p.len() <= 9 && p.bytes().all(|b| b.is_ascii_digit()))
}

// The leading "9.1" of FFmpeg version strings such as "n9.1-36-g6a9927" or "7.1.1-full_build"
fn ffmpeg_release_line(v: &str) -> Option<&str> {
    let v = v.trim().strip_prefix('n').unwrap_or(v.trim());
    let end = v.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(v.len());
    let core = v[..end].trim_end_matches('.');
    is_numeric_version(core).then_some(core)
}

// Compares the version a program reports with a release label. Only formats that map onto each
// other reliably are compared; anything else counts as "not newer" so users are never nagged wrongly.
pub fn version_newer(component: Component, latest: &str, installed: &str) -> bool {
    let (latest, installed) = (latest.trim(), installed.trim());
    match component {
        // yt-dlp prints exactly its release tag, e.g. 2026.12.12 (nightlies add a fourth part)
        Component::YtDlp => is_numeric_version(latest) && is_numeric_version(installed) && version_key(latest) > version_key(installed),
        // BtbN rebuilds "latest" daily, so only a new release line (9.1 → 9.2) counts as an update
        Component::Ffmpeg => match ffmpeg_release_line(installed) {
            Some(cur) => is_numeric_version(latest) && version_key(latest) > version_key(cur),
            None => false,
        },
        // Deno is compared through the install manifest instead
        Component::Deno => false,
    }
}

// Checks one tool against its latest release. `active` is the program in use and `version` what it
// reported. FFmpeg and Deno are only checked when Ferrocut installed them; yt-dlp also when it came
// from elsewhere and `allow_external` is set, because an outdated yt-dlp is the most common failure.
pub fn check_update(
    component: Component,
    proxy: Option<&str>,
    active: &Path,
    version: Option<&str>,
    allow_external: bool,
) -> Option<ToolUpdate> {
    let bin = managed_bin_dir()?;
    let managed = active.starts_with(&bin);
    let external_ok = allow_external && component == Component::YtDlp;
    if !managed && !external_ok {
        return None;
    }
    let plan = plan(component, proxy).ok()?;
    let newer = match (component, version) {
        (Component::Deno, _) => read_manifest(&bin)
            .get(component.key())
            .is_some_and(|sha| !sha.eq_ignore_ascii_case(&plan.sha256)),
        (_, Some(v)) => version_newer(component, &plan.label, v),
        (_, None) => false,
    };
    newer.then_some(ToolUpdate {
        component,
        latest: plan.label,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_versions_compare_safely() {
        use Component::*;
        assert!(version_newer(YtDlp, "2026.12.20", "2026.12.12"));
        assert!(!version_newer(YtDlp, "2026.12.12", "2026.12.12"));
        // A nightly build is newer than the stable tag
        assert!(!version_newer(YtDlp, "2026.12.12", "2026.12.12.231508"));
        assert!(!version_newer(YtDlp, "2026.12.20", "unknown"));
        assert!(!version_newer(YtDlp, "", "2026.12.12"));
        assert!(version_newer(Ffmpeg, "9.2", "n9.1-36-g6a9927"));
        assert!(!version_newer(Ffmpeg, "9.1", "n9.1-36-g6a9927"));
        assert!(!version_newer(Ffmpeg, "9.1", "9.1.1-full_build-www.gyan.dev"));
        assert!(version_newer(Ffmpeg, "9.1", "7.1.1-full_build-www.gyan.dev"));
        assert!(!version_newer(Ffmpeg, "9.1", "N-118000-g1234abcd"));
        assert!(!version_newer(Ffmpeg, "master", "n9.1"));
        assert!(!version_newer(Deno, "v9.9.9", "1.0.0"));
    }

    #[test]
    fn parses_checksum_formats() {
        let sums = parse_sums("aa  x\n64dc23fcd1838b1c085d20b4e60c63add7d8847f93348f58f28dc91ddf9a07cf  yt-dlp.exe\n");
        assert_eq!(
            sums,
            vec![(
                "64dc23fcd1838b1c085d20b4e60c63add7d8847f93348f58f28dc91ddf9a07cf".into(),
                "yt-dlp.exe".into()
            )]
        );
        let ps = "\nAlgorithm : SHA256\nHash      : EFDEB5D780FABA02B4AF2DDDAAAE6B360C188F97F0E43774DF56E0240B7AEADE\n";
        assert_eq!(
            first_hash(ps).unwrap(),
            "efdeb5d780faba02b4af2dddaaae6b360c188f97f0e43774df56e0240b7aeade"
        );
        assert!(first_hash("nothing here").is_none());
    }

    #[test]
    fn picks_newest_stable_gpl_ffmpeg() {
        let h = "0".repeat(64);
        let sums: Vec<(String, String)> = [
            "ffmpeg-master-latest-win64-gpl.zip",
            "ffmpeg-n8.1-latest-win64-gpl-8.1.zip",
            "ffmpeg-n9.1-latest-win64-lgpl-9.1.zip",
            "ffmpeg-n9.1-latest-win64-gpl-shared-9.1.zip",
            "ffmpeg-n9.1-latest-win64-gpl-9.1.zip",
            "ffmpeg-n10.0-latest-linux64-gpl-10.0.tar.xz",
        ]
        .iter()
        .map(|n| (h.clone(), n.to_string()))
        .collect();
        let (_, name, ver) = pick_ffmpeg(&sums, "win64", ".zip").unwrap();
        assert_eq!(name, "ffmpeg-n9.1-latest-win64-gpl-9.1.zip");
        assert_eq!(ver, "9.1");
        let (_, name, _) = pick_ffmpeg(&sums, "linux64", ".tar.xz").unwrap();
        assert_eq!(name, "ffmpeg-n10.0-latest-linux64-gpl-10.0.tar.xz");
        assert!(pick_ffmpeg(&sums, "winarm64", ".zip").is_none());
    }

    #[test]
    fn reads_tags_from_redirects() {
        let loc = "https://github.com/yt-dlp/yt-dlp/releases/download/2026.12.12/SHA2-256SUMS";
        assert_eq!(
            tag_from_location(loc, "yt-dlp/yt-dlp", "SHA2-256SUMS").as_deref(),
            Some("2026.12.12")
        );
        assert!(
            tag_from_location(
                "https://evil.example/yt-dlp/yt-dlp/releases/download/x/SHA2-256SUMS",
                "yt-dlp/yt-dlp",
                "SHA2-256SUMS"
            )
            .is_none()
        );
        assert!(
            tag_from_location(
                "https://github.com/yt-dlp/yt-dlp/releases/download/a/b/SHA2-256SUMS",
                "yt-dlp/yt-dlp",
                "SHA2-256SUMS"
            )
            .is_none()
        );
    }

    #[test]
    fn rejects_bad_tags() {
        assert!(valid_tag("2026.12.12"));
        assert!(valid_tag("v2.6.1"));
        assert!(!valid_tag("../x"));
        assert!(!valid_tag("a?b"));
        assert!(!valid_tag(""));
    }

    #[test]
    fn zip_extraction_ignores_archive_paths() {
        let dir = std::env::temp_dir().join(format!("ferrocut-zip-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("a.zip");
        {
            let mut w = zip::ZipWriter::new(File::create(&archive).unwrap());
            let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            w.start_file("../../evil.txt", opts).unwrap();
            w.write_all(b"evil").unwrap();
            w.start_file("pkg-1.0/bin/ffmpeg", opts).unwrap();
            w.write_all(b"ff").unwrap();
            w.finish().unwrap();
        }
        let picks = vec![("bin/ffmpeg".to_string(), "ffmpeg".to_string())];
        let files = extract_zip(&archive, &picks, &dir).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(fs::read(&files[0].0).unwrap(), b"ff");
        assert!(files[0].0.starts_with(&dir));
        assert!(!dir.parent().unwrap().join("evil.txt").exists());
        let missing = vec![("bin/ffprobe".to_string(), "ffprobe".to_string())];
        assert!(extract_zip(&archive, &missing, &dir.join("x")).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}

// Real network run: FERROCUT_IT_INSTALL=1 XDG_DATA_HOME=/tmp/x cargo test --release real_install -- --nocapture
#[cfg(test)]
mod real {
    use super::*;

    #[test]
    fn real_install() {
        if std::env::var("FERROCUT_IT_INSTALL").is_err() {
            return;
        }
        let cancel = AtomicBool::new(false);
        let manifest = managed_bin_dir().unwrap().join(MANIFEST);
        let _ = fs::remove_file(&manifest);
        for c in Component::ALL {
            let mut last = String::new();
            let stage = install(c, None, &cancel, &mut |s| {
                let name = format!("{s:?}");
                let kind = name.split([' ', '{', '(']).next().unwrap_or("").to_string();
                if kind != last {
                    eprintln!("{}: {kind}", c.name());
                    last = kind;
                }
            });
            eprintln!("{}: {stage:?}", c.name());
            assert!(matches!(stage, Stage::Done(_)), "{} failed: {stage:?}", c.name());
        }
        let bin = managed_bin_dir().unwrap();
        for (tool, arg) in [
            ("yt-dlp", "--version"),
            ("ffmpeg", "-version"),
            ("ffprobe", "-version"),
            ("deno", "--version"),
        ] {
            let out = std::process::Command::new(bin.join(exe(tool))).arg(arg).output().unwrap();
            assert!(out.status.success(), "{tool} does not run");
            eprintln!("{tool}: {}", String::from_utf8_lossy(&out.stdout).lines().next().unwrap_or(""));
        }
        // A second run must recognise the installed release instead of downloading it again
        for c in Component::ALL {
            let stage = install(c, None, &cancel, &mut |s| {
                assert!(!matches!(s, Stage::Downloading { .. }), "downloaded again")
            });
            assert!(matches!(stage, Stage::UpToDate(_)), "{} not recognised: {stage:?}", c.name());
        }
        // A damaged binary with a matching manifest entry must be replaced, not reported as current
        fs::write(bin.join(exe("yt-dlp")), b"broken").unwrap();
        let stage = install(Component::YtDlp, None, &cancel, &mut |_| {});
        assert!(matches!(stage, Stage::Done(_)), "broken yt-dlp not reinstalled: {stage:?}");
        let leftovers: Vec<_> = fs::read_dir(&bin)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name())
            .filter(|n| n.to_string_lossy().starts_with('.'))
            .collect();
        assert!(leftovers.is_empty(), "work folders left behind: {leftovers:?}");
    }
}

#[cfg(test)]
mod manifest_tests {
    use super::*;

    #[test]
    fn manifest_ignores_garbage_and_bad_hashes() {
        let dir = std::env::temp_dir().join(format!("fc-manifest-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(MANIFEST), b"\xff not json").unwrap();
        assert!(read_manifest(&dir).is_empty());
        fs::write(dir.join(MANIFEST), r#"{"yt-dlp":"../../evil","deno":"ABCDEF"}"#).unwrap();
        assert!(read_manifest(&dir).is_empty());
        let good = "a".repeat(64);
        fs::write(dir.join(MANIFEST), format!(r#"{{"ffmpeg":"{good}"}}"#)).unwrap();
        assert_eq!(read_manifest(&dir).get("ffmpeg"), Some(&good));
        fs::remove_dir_all(&dir).unwrap();
    }
}
