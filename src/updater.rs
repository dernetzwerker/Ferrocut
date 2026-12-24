// Self-updater: finds the latest Ferrocut release on GitHub, downloads the build for this system,
// verifies it against the SHA-256 GitHub publishes for every release asset, checks that it starts,
// and swaps it in for the running executable. The old file is kept as `<exe>.old` until the new
// version has started, so a failed swap can always be rolled back. The program is always called
// ferrocut.exe afterwards, even if it was started as "ferrocut-1.2.0-windows-x64.exe".

use crate::installer::{self, Stage};
use serde::Deserialize;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

pub const REPO: &str = "dernetzwerker/Ferrocut";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const MAX_EXE: u64 = 200 * 1024 * 1024;
const MAX_NOTES: usize = 4000;

// Command-line flags shared by the old and the new process
pub const ARG_VERSION: &str = "--ferrocut-version";
pub const ARG_UPDATED_FROM: &str = "--updated-from";

pub fn releases_page() -> String {
    format!("https://github.com/{REPO}/releases/latest")
}

#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    // From GitHub's own asset digest, or None when a checksum file has to be read instead
    pub sha256: Option<String>,
    pub sums_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub page: String,
    pub notes: String,
    // None when there is no build for this system; the UI then links to the release page
    pub asset: Option<Asset>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Check {
    UpToDate,
    Available(Release),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fail {
    Cancelled,
    NoBuild,
    NoChecksum,
    Checksum,
    NotWritable(PathBuf),
    Other(String),
}

impl Fail {
    fn from_download(e: String) -> Self {
        match e.as_str() {
            "cancelled" => Fail::Cancelled,
            "checksum mismatch" => Fail::Checksum,
            _ => Fail::Other(e),
        }
    }
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

// "v1.2.0", "1.2", "1.2.0-beta" → (1, 2, 0); pre-release suffixes are ignored
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim();
    let s = s.strip_prefix(['v', 'V']).unwrap_or(s);
    let core = s.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let mut next = |required: bool| -> Option<u64> {
        match parts.next() {
            Some(p) if !p.is_empty() && p.len() <= 9 && p.bytes().all(|b| b.is_ascii_digit()) => p.parse().ok(),
            Some(_) => None,
            None if required => None,
            None => Some(0),
        }
    };
    let v = (next(true)?, next(false)?, next(false)?);
    parts.next().is_none().then_some(v)
}

// Suffix of the release asset built for this system, e.g. "-windows-x64.exe"
pub fn platform_suffix() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Some("-windows-x64.exe"),
        ("windows", "aarch64") => Some("-windows-arm64.exe"),
        ("linux", "x86_64") => Some("-linux-x64"),
        ("linux", "aarch64") => Some("-linux-arm64"),
        _ => None,
    }
}

fn download_prefix() -> String {
    format!("https://github.com/{REPO}/releases/download/").to_ascii_lowercase()
}

fn parse_digest(d: &str) -> Option<String> {
    let hex = d.trim().strip_prefix("sha256:")?;
    installer::is_hex64(hex).then(|| hex.to_ascii_lowercase())
}

// Turns the API answer into a decision. Kept free of I/O so it can be tested.
fn evaluate(rel: ApiRelease, current: &str, suffix: Option<&str>) -> Result<Check, String> {
    if rel.draft || rel.prerelease {
        return Ok(Check::UpToDate);
    }
    let cur = parse_version(current).ok_or("invalid current version")?;
    // A release without a recognizable version (e.g. tag "release") can't be compared, so it is
    // never offered; the version may also sit in the release title, e.g. "Ferrocut 1.2.0"
    let Some(latest) = release_version(&rel) else {
        return Ok(Check::UpToDate);
    };
    if latest <= cur {
        return Ok(Check::UpToDate);
    }
    let prefix = download_prefix();
    let trusted = |u: &str| u.to_ascii_lowercase().starts_with(&prefix);
    let asset = suffix.and_then(|suf| {
        let named = rel.assets.iter().find(|a| {
            let n = a.name.to_ascii_lowercase();
            n.starts_with("ferrocut-") && n.ends_with(suf) && trusted(&a.browser_download_url)
        });
        // Plain "ferrocut.exe" is taken as the Windows x64 build; the smoke test still checks its version
        named.or_else(|| {
            (suf == "-windows-x64.exe")
                .then(|| {
                    rel.assets
                        .iter()
                        .find(|a| a.name.eq_ignore_ascii_case("ferrocut.exe") && trusted(&a.browser_download_url))
                })
                .flatten()
        })
    });
    let asset = asset.map(|a| {
        // Fallback when GitHub sends no digest: a checksum file published with the release
        let sums_url = rel
            .assets
            .iter()
            .find(|s| {
                let n = s.name.to_ascii_lowercase();
                (n == format!("{}.sha256", a.name.to_ascii_lowercase())
                    || n == "sha256sums"
                    || n == "sha256sums.txt"
                    || n == "checksums.txt")
                    && trusted(&s.browser_download_url)
            })
            .map(|s| s.browser_download_url.clone());
        Asset {
            name: a.name.clone(),
            url: a.browser_download_url.clone(),
            size: a.size,
            sha256: a.digest.as_deref().and_then(parse_digest),
            sums_url,
        }
    });
    let page_prefix = format!("https://github.com/{REPO}/").to_ascii_lowercase();
    let page = if rel.html_url.to_ascii_lowercase().starts_with(&page_prefix) {
        rel.html_url
    } else {
        releases_page()
    };
    let notes: String = rel.body.unwrap_or_default().chars().take(MAX_NOTES).collect();
    Ok(Check::Available(Release {
        version: format!("{}.{}.{}", latest.0, latest.1, latest.2),
        page,
        notes,
        asset,
    }))
}

fn release_version(rel: &ApiRelease) -> Option<(u64, u64, u64)> {
    parse_version(&rel.tag_name).or_else(|| {
        rel.name
            .as_deref()?
            .split_whitespace()
            .find_map(|w| parse_version(w.trim_matches(|c: char| !c.is_ascii_alphanumeric())))
    })
}

pub fn check(proxy: Option<&str>) -> Result<Check, String> {
    let agent = crate::engine::direct::agent_with(proxy, Some(Duration::from_secs(30)), true, 8);
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let resp = agent
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .call();
    let resp = match resp {
        Ok(r) => r,
        // No published release yet
        Err(ureq::Error::StatusCode(404)) => return Ok(Check::UpToDate),
        Err(ureq::Error::StatusCode(403 | 429)) => return Err("GitHub rate limit reached, try again later".into()),
        Err(e) => return Err(e.to_string()),
    };
    let mut data = Vec::new();
    resp.into_body()
        .into_reader()
        .take(2 * 1024 * 1024)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    let rel: ApiRelease = serde_json::from_slice(&data).map_err(|_| "unexpected answer from GitHub".to_string())?;
    evaluate(rel, VERSION, platform_suffix())
}

fn resolve_sha(asset: &Asset, proxy: Option<&str>) -> Result<String, Fail> {
    if let Some(h) = &asset.sha256 {
        return Ok(h.clone());
    }
    let url = asset.sums_url.as_deref().ok_or(Fail::NoChecksum)?;
    let bytes = crate::engine::direct::fetch_bytes_limited_https(url, proxy, 256 * 1024).map_err(Fail::Other)?;
    let text = String::from_utf8_lossy(&bytes);
    let from_list = installer::parse_sums(&text)
        .into_iter()
        .find(|(_, n)| n.eq_ignore_ascii_case(&asset.name))
        .map(|(h, _)| h);
    // A per-file ".sha256" may hold just the hash
    let single = || {
        url.to_ascii_lowercase()
            .ends_with(".sha256")
            .then(|| installer::first_hash(&text))
            .flatten()
    };
    from_list.or_else(single).ok_or(Fail::NoChecksum)
}

const PROGRAM_NAME: &str = if cfg!(windows) { "ferrocut.exe" } else { "ferrocut" };

// Windows keeps reporting the name a process was started under, so a rename is remembered here
static RENAMED_TO: OnceLock<PathBuf> = OnceLock::new();

fn program_path() -> std::io::Result<PathBuf> {
    match RENAMED_TO.get() {
        Some(p) => Ok(p.clone()),
        None => std::env::current_exe(),
    }
}

// Where the program lives after an update: release names such as "ferrocut-1.2.0-windows-x64.exe" or
// "ferrocut (1).exe" become ferrocut.exe. A name the user made up is kept.
fn final_path(exe: &Path) -> PathBuf {
    let name = exe
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let ours = name.starts_with("ferrocut") && (!cfg!(windows) || name.ends_with(".exe"));
    let target = exe.with_file_name(PROGRAM_NAME);
    if ours && name != PROGRAM_NAME && !target.is_dir() {
        target
    } else {
        exe.to_path_buf()
    }
}

// Moves a file out of the way. Another running instance may still hold an earlier ".old" file.
fn move_aside(path: &Path) -> Result<PathBuf, String> {
    let base = old_path(path);
    let old = (0..10)
        .map(|n| {
            if n == 0 {
                return base.clone();
            }
            let mut s = base.as_os_str().to_owned();
            s.push(n.to_string());
            PathBuf::from(s)
        })
        .find(|p| !p.exists() || fs::remove_file(p).is_ok())
        .ok_or_else(|| format!("{}: in use", base.display()))?;
    installer::replace_file(path, &old)?;
    Ok(old)
}

// Puts `new` in place of the program at `exe` and returns the final path. Everything that was in the
// way is restored if any step fails.
fn swap_in(new: &Path, exe: &Path) -> Result<PathBuf, String> {
    let target = final_path(exe);
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let result = (|| {
        // A running program can be renamed but not overwritten, so the old one moves aside first
        if new != exe {
            moved.push((exe.to_path_buf(), move_aside(exe)?));
        }
        // An older copy that is already called ferrocut.exe is replaced as well
        if target != exe && target.exists() {
            moved.push((target.clone(), move_aside(&target)?));
        }
        installer::replace_file(new, &target)
    })();
    match result {
        Ok(()) => {
            // Works right away unless the file is running; the next start removes the rest
            for (_, old) in &moved {
                let _ = fs::remove_file(old);
            }
            Ok(target)
        }
        Err(e) => {
            for (path, old) in moved.iter().rev() {
                let _ = installer::replace_file(old, path);
            }
            Err(e)
        }
    }
}

// Updaters up to 1.2.1 keep the versioned file name, so the new version corrects it on its first start
fn adopt_program_name() {
    let Ok(exe) = std::env::current_exe() else { return };
    if final_path(&exe) != exe
        && let Ok(path) = swap_in(&exe, &exe)
    {
        let _ = RENAMED_TO.set(path);
    }
}

fn old_path(exe: &Path) -> PathBuf {
    let mut name = exe.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(".old");
    exe.with_file_name(name)
}

fn staging_name() -> String {
    let ext = if cfg!(windows) { ".exe" } else { "" };
    format!(".ferrocut-update-{}{ext}", std::process::id())
}

// The new build must start and report the version the release promised
fn smoke_test(path: &Path, version: &str) -> Result<(), Fail> {
    let out = crate::engine::proc::run_capture(path, [ARG_VERSION], Duration::from_secs(60), 4096)
        .map_err(|e| Fail::Other(format!("the new version does not start: {e}")))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let reported = text.split_whitespace().nth(1).and_then(parse_version);
    if out.status.success() && reported.is_some() && reported == parse_version(version) {
        Ok(())
    } else {
        Err(Fail::Other("the downloaded file is not the expected Ferrocut version".into()))
    }
}

// Downloads, verifies and swaps in the new build. Returns the executable path to restart.
pub fn install(rel: &Release, proxy: Option<&str>, cancel: &AtomicBool, progress: &mut dyn FnMut(Stage)) -> Result<PathBuf, Fail> {
    let asset = rel.asset.as_ref().ok_or(Fail::NoBuild)?;
    progress(Stage::Resolving);
    let sha = resolve_sha(asset, proxy)?;
    let exe = program_path().map_err(|e| Fail::Other(e.to_string()))?;
    let dir = exe.parent().ok_or_else(|| Fail::Other("no program folder".into()))?.to_path_buf();
    let staged = dir.join(staging_name());
    let _ = fs::remove_file(&staged);
    // The staging file goes next to the program so the final swap is a rename on the same drive
    if let Err(e) = crate::fsx::create_new(&staged) {
        return Err(if e.kind() == std::io::ErrorKind::PermissionDenied {
            Fail::NotWritable(dir)
        } else {
            Fail::Other(e.to_string())
        });
    }
    let _ = fs::remove_file(&staged);

    let result = (|| -> Result<PathBuf, Fail> {
        installer::download_checked(&asset.url, &sha, proxy, &staged, MAX_EXE, cancel, progress).map_err(Fail::from_download)?;
        installer::make_executable(&staged).map_err(Fail::Other)?;
        progress(Stage::Extracting);
        smoke_test(&staged, &rel.version)?;
        if cancel.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(Fail::Cancelled);
        }
        swap_in(&staged, &exe).map_err(Fail::Other)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&staged);
    }
    result
}

// Starts the new version once this process is closing. It waits for us to exit first.
pub fn relaunch(exe: &Path) -> std::io::Result<()> {
    std::process::Command::new(exe)
        .arg(ARG_UPDATED_FROM)
        .arg(std::process::id().to_string())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
}

static JUST_UPDATED: OnceLock<bool> = OnceLock::new();

pub fn just_updated() -> bool {
    JUST_UPDATED.get().copied().unwrap_or(false)
}

#[cfg(windows)]
fn wait_for_exit(pid: u32, timeout: Duration) {
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut core::ffi::c_void;
        fn WaitForSingleObject(handle: *mut core::ffi::c_void, ms: u32) -> u32;
        fn CloseHandle(handle: *mut core::ffi::c_void) -> i32;
    }
    const SYNCHRONIZE: u32 = 0x0010_0000;
    // SAFETY: plain Win32 calls; the handle is checked for null and closed exactly once
    unsafe {
        let h = OpenProcess(SYNCHRONIZE, 0, pid);
        if !h.is_null() {
            WaitForSingleObject(h, timeout.as_millis().min(u32::MAX as u128) as u32);
            CloseHandle(h);
        }
    }
}

#[cfg(unix)]
fn wait_for_exit(pid: u32, timeout: Duration) {
    use std::time::Instant;
    let until = Instant::now() + timeout;
    // SAFETY: signal 0 only checks whether the process exists
    while Instant::now() < until && unsafe { libc::kill(pid as libc::pid_t, 0) } == 0 {
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(not(any(windows, unix)))]
fn wait_for_exit(_pid: u32, timeout: Duration) {
    std::thread::sleep(timeout.min(Duration::from_secs(2)));
}

// Handles the updater's command-line flags. Returns false when the process should exit right away.
pub fn handle_startup_args() -> bool {
    let args: Vec<String> = std::env::args().skip(1).take(4).collect();
    if args.first().map(String::as_str) == Some(ARG_VERSION) {
        println!("ferrocut {VERSION}");
        return false;
    }
    let mut updated = false;
    if args.first().map(String::as_str) == Some(ARG_UPDATED_FROM)
        && let Some(pid) = args.get(1).and_then(|p| p.parse::<u32>().ok())
        && pid != std::process::id()
    {
        // Let the old version finish saving its settings before this one reads them
        wait_for_exit(pid, Duration::from_secs(15));
        updated = true;
        adopt_program_name();
    }
    let _ = JUST_UPDATED.set(updated);
    // In the background, because a virus scanner can hold the old file for a while
    let _ = std::thread::Builder::new()
        .name("ferrocut-leftovers".into())
        .spawn(cleanup_leftovers);
    true
}

// Removes the previous version and interrupted downloads; only our own file names are touched
fn cleanup_leftovers() {
    let Ok(exe) = program_path() else { return };
    let own_old = old_path(&exe);
    let mut old_files: Vec<PathBuf> = Vec::new();
    let Some(dir) = exe.parent() else { return };
    let Ok(entries) = fs::read_dir(dir) else { return };
    let own = staging_name();
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let is_file = e.file_type().is_ok_and(|t| t.is_file());
        if is_file && (e.path() == own_old || is_old_program(&name)) {
            old_files.push(e.path());
            continue;
        }
        // Another running instance may be mid-download, so only stale files are removed
        let stale = e
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|m| m.elapsed().ok())
            .is_some_and(|age| age > Duration::from_secs(3600));
        if is_file && stale && name.starts_with(".ferrocut-update-") && name != own {
            let _ = fs::remove_file(e.path());
        }
    }
    for attempt in 0..60 {
        old_files.retain(|p| p.exists() && fs::remove_file(p).is_err());
        if old_files.is_empty() {
            break;
        }
        if attempt < 59 {
            std::thread::sleep(Duration::from_millis(500));
        }
    }
}

// Matches what `move_aside` leaves behind: "ferrocut….exe.old", optionally with a digit
fn is_old_program(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let suffix = if cfg!(windows) { ".exe.old" } else { ".old" };
    name.starts_with("ferrocut") && name.strip_suffix(|c: char| c.is_ascii_digit()).unwrap_or(&name).ends_with(suffix)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn api(tag: &str, assets: &[(&str, &str, Option<&str>)]) -> ApiRelease {
        ApiRelease {
            tag_name: tag.into(),
            name: None,
            html_url: format!("https://github.com/{REPO}/releases/tag/{tag}"),
            body: Some("notes".into()),
            draft: false,
            prerelease: false,
            assets: assets
                .iter()
                .map(|(name, url, digest)| ApiAsset {
                    name: name.to_string(),
                    browser_download_url: url.to_string(),
                    size: 1,
                    digest: digest.map(str::to_string),
                })
                .collect(),
        }
    }

    #[cfg(windows)]
    #[test]
    fn update_always_ends_up_as_ferrocut_exe() {
        let dir = std::env::temp_dir().join(format!("ferrocut-swap-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let files = || {
            let mut v: Vec<String> = fs::read_dir(&dir)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            v.sort();
            v
        };
        let staged = dir.join(".ferrocut-update-1.exe");
        for start in ["ferrocut.exe", "ferrocut-1.2.0-windows-x64.exe", "ferrocut (1).exe"] {
            // An older ferrocut.exe next to a versioned one must go, too
            fs::write(dir.join("ferrocut.exe"), "older").unwrap();
            fs::write(dir.join(start), "old").unwrap();
            fs::write(&staged, "new").unwrap();
            assert_eq!(swap_in(&staged, &dir.join(start)), Ok(dir.join("ferrocut.exe")));
            assert_eq!(files(), ["ferrocut.exe"], "started as {start}");
            assert_eq!(fs::read_to_string(dir.join("ferrocut.exe")).unwrap(), "new");
        }
        // First start after an update by 1.2.1 or older: the program renames itself
        let versioned = dir.join("ferrocut-1.2.0-windows-x64.exe");
        fs::write(&versioned, "newest").unwrap();
        assert_eq!(swap_in(&versioned, &versioned), Ok(dir.join("ferrocut.exe")));
        assert_eq!(files(), ["ferrocut.exe"]);
        assert_eq!(fs::read_to_string(dir.join("ferrocut.exe")).unwrap(), "newest");
        // A name chosen by the user stays
        assert_eq!(final_path(&dir.join("cutter.exe")), dir.join("cutter.exe"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_own_leftovers_are_removed() {
        let ext = if cfg!(windows) { ".exe" } else { "" };
        assert!(is_old_program(&format!("ferrocut{ext}.old")));
        assert!(is_old_program(&format!("Ferrocut-1.2.0-windows-x64{ext}.old3")));
        assert!(!is_old_program(&format!("ferrocut{ext}")));
        assert!(!is_old_program(&format!("other{ext}.old")));
    }

    fn dl(name: &str) -> String {
        format!("https://github.com/{REPO}/releases/download/v1.2.0/{name}")
    }

    #[test]
    fn repo_matches_cargo_metadata() {
        assert!(
            env!("CARGO_PKG_REPOSITORY")
                .to_ascii_lowercase()
                .ends_with(&REPO.to_ascii_lowercase())
        );
    }

    #[test]
    fn parses_versions() {
        assert_eq!(parse_version("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version("1.2"), Some((1, 2, 0)));
        assert_eq!(parse_version("2.0.0-beta.1"), Some((2, 0, 0)));
        assert_eq!(parse_version(" V10.0.1 "), Some((10, 0, 1)));
        assert_eq!(parse_version("1.2.3.4"), None);
        assert_eq!(parse_version("latest"), None);
        assert_eq!(parse_version(""), None);
        assert_eq!(parse_version("1..2"), None);
        assert!(parse_version("1.10.0") > parse_version("1.9.9"));
    }

    #[test]
    fn picks_verified_asset_for_platform() {
        let hash = "ab".repeat(32);
        let digest = format!("sha256:{}", hash.to_uppercase());
        let a = dl("ferrocut-1.2.0-windows-x64.exe");
        let rel = api(
            "v1.2.0",
            &[
                ("ferrocut-1.2.0-linux-x64", &dl("ferrocut-1.2.0-linux-x64"), None),
                ("ferrocut-1.2.0-windows-x64.exe", &a, Some(&digest)),
            ],
        );
        let Ok(Check::Available(r)) = evaluate(rel, "1.1.0", Some("-windows-x64.exe")) else {
            panic!("expected an update")
        };
        assert_eq!(r.version, "1.2.0");
        let asset = r.asset.unwrap();
        assert_eq!(asset.url, a);
        assert_eq!(asset.sha256.as_deref(), Some(hash.as_str()));
        assert!(r.page.starts_with("https://github.com/"));
    }

    #[test]
    fn same_or_older_is_up_to_date() {
        let rel = api("v1.1.0", &[]);
        assert_eq!(evaluate(rel, "1.1.0", Some("-windows-x64.exe")), Ok(Check::UpToDate));
        let rel = api("v1.0.9", &[]);
        assert_eq!(evaluate(rel, "1.1.0", Some("-windows-x64.exe")), Ok(Check::UpToDate));
        let mut rel = api("v9.0.0", &[]);
        rel.prerelease = true;
        assert_eq!(evaluate(rel, "1.1.0", None), Ok(Check::UpToDate));
    }

    #[test]
    fn rejects_foreign_download_urls() {
        let rel = api(
            "v1.2.0",
            &[(
                "ferrocut-1.2.0-windows-x64.exe",
                "https://evil.example/ferrocut.exe",
                Some(&format!("sha256:{}", "a".repeat(64))),
            )],
        );
        let Ok(Check::Available(r)) = evaluate(rel, "1.1.0", Some("-windows-x64.exe")) else {
            panic!("expected an update")
        };
        assert!(r.asset.is_none(), "untrusted asset must not be offered");
    }

    #[test]
    fn falls_back_to_checksum_file() {
        let rel = api(
            "1.2.0",
            &[
                (
                    "ferrocut-1.2.0-windows-x64.exe",
                    &dl("ferrocut-1.2.0-windows-x64.exe"),
                    Some("sha1:abc"),
                ),
                ("SHA256SUMS", &dl("SHA256SUMS"), None),
            ],
        );
        let Ok(Check::Available(r)) = evaluate(rel, "1.1.0", Some("-windows-x64.exe")) else {
            panic!("expected an update")
        };
        let asset = r.asset.unwrap();
        assert!(asset.sha256.is_none());
        assert_eq!(asset.sums_url.as_deref(), Some(dl("SHA256SUMS").as_str()));
    }

    #[test]
    fn no_build_for_platform_still_reports_release() {
        let rel = api(
            "v1.2.0",
            &[("ferrocut-1.2.0-windows-x64.exe", &dl("ferrocut-1.2.0-windows-x64.exe"), None)],
        );
        let Ok(Check::Available(r)) = evaluate(rel, "1.1.0", None) else {
            panic!("expected an update")
        };
        assert!(r.asset.is_none());
    }

    #[test]
    fn unversioned_release_is_not_an_error() {
        // The repository's first release used the tag "release" and a plain "ferrocut.exe"
        let rel = api(
            "release",
            &[("ferrocut.exe", &dl("ferrocut.exe"), Some(&format!("sha256:{}", "c".repeat(64))))],
        );
        assert_eq!(evaluate(rel, "1.2.0", Some("-windows-x64.exe")), Ok(Check::UpToDate));
    }

    #[test]
    fn version_from_title_and_plain_exe_name() {
        let mut rel = api(
            "release",
            &[("ferrocut.exe", &dl("ferrocut.exe"), Some(&format!("sha256:{}", "c".repeat(64))))],
        );
        rel.name = Some("Ferrocut v1.3.0".into());
        let Ok(Check::Available(r)) = evaluate(rel, "1.2.0", Some("-windows-x64.exe")) else {
            panic!("expected an update")
        };
        assert_eq!(r.version, "1.3.0");
        assert_eq!(r.asset.unwrap().name, "ferrocut.exe");
        let mut rel = api("release", &[("ferrocut.exe", &dl("ferrocut.exe"), None)]);
        rel.name = Some("Ferrocut 1.3.0".into());
        let Ok(Check::Available(r)) = evaluate(rel, "1.2.0", Some("-windows-arm64.exe")) else {
            panic!("expected an update")
        };
        assert!(r.asset.is_none(), "a plain exe is only assumed to be the x64 build");
    }

    #[test]
    fn old_file_sits_next_to_exe() {
        let exe = Path::new("C:/apps/ferrocut.exe");
        assert_eq!(old_path(exe), Path::new("C:/apps/ferrocut.exe.old"));
    }
}
