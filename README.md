<div align="center">

# ✂ Ferrocut

**Grab · Trim · Keep**

A fast, native video downloader with a built-in cutter, written in Rust.<br>
Paste a link: Ferrocut figures out what it is, picks the right download method, lets you cut out just the part you want, and keeps your files safe.

![Rust](https://img.shields.io/badge/Rust-2024-orange?logo=rust)
![Platforms](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-informational)
![License](https://img.shields.io/badge/license-MIT-green)
![UI](https://img.shields.io/badge/UI-egui-4d7cfe)

<img src="assets/screenshots/download.png" width="820" alt="Ferrocut download page with section cutting">

</div>

---

## Features

- **Smart link detection.** Recognizes YouTube, TikTok, Vimeo, X/Twitter, Instagram, Facebook, Twitch, Reddit, Dailymotion, SoundCloud, Bilibili, Bandcamp, Kick, Rumble, Streamable and Niconico, as well as direct media files and HLS/DASH manifests. Everything else goes to yt-dlp's generic extractor, which covers 1,800+ sites.
- **Automatic method selection.** Site extractor, native HTTP download, stream downloader or generic extractor, depending on what the link is (see [How links are handled](#how-links-are-handled)).
- **Any quality.** Lists the resolutions that are actually available (up to 8K and 60 fps) with size estimates. You can also pick *Best* or *Audio only* (MP3, M4A, Opus, FLAC, WAV or the original stream). Output as MP4, MKV or WebM, with an optional H.264/AAC compatibility mode.
- **Cut before downloading.** Drag the in/out handles on the timeline and Ferrocut downloads **only that section**. You can also keep the full video and get the clip next to it.
- **Two cut modes.** *Fast* cuts are lossless and instant (stream copy on keyframes; in MP4 an edit list hides the pre-roll). *Frame-accurate* cuts re-encode the clip for exact in/out points.
- **Built-in editor.** Cut any local video or audio file, with live frame previews at both cut points. Open a file, drag it into the window, or click ✂ on a finished download.
- **Bot protection with automatic escalation.** Requests are paced, and on a bot check, HTTP 429 or 403 Ferrocut retries with stronger countermeasures on its own (see [Bot protection](#bot-protection)).
- **Queue.** 1–6 parallel downloads with live progress, speed and ETA. Jobs can be cancelled and retried. Playlists are supported, and pasting text with many links adds them all at once.
- **One-click tool setup.** Missing yt-dlp, FFmpeg or Deno? One button downloads the official builds from GitHub, verifies each file against its published SHA-256 checksum and installs it for your user account only (see [Tool installer](#tool-installer)).
- **Design it your way.** Five themes (Graphite, Paper, Midnight, Sand, High contrast), any accent color, every surface and text color individually, corner roundness, density, interface size (75–175 %), font (Inter, built-in or your own font file) and reduced motion. Themes can be exported and imported as files.
- **Calm, consistent UI.** Neutral graphite (dark) or paper-white (light) surfaces with exactly one accent color, chosen from six presets (Cobalt, Teal, Violet, Amber, Rose, Graphite). Icons are drawn as vectors, so they look the same on every system. Motion is used only where something changes: the timeline markers, switches, navigation and progress. Toast notifications, an optional clipboard watcher and drag & drop are included.
- **Five languages:** English, Deutsch, Español, Français and Русский. The system language is detected automatically, and the compiler rejects a translation with a missing key.

<div align="center">
<img src="assets/screenshots/queue.png" width="49%" alt="Queue with live progress">
<img src="assets/screenshots/editor.png" width="49%" alt="Editor with frame previews">
<br>
<img src="assets/screenshots/light.png" width="49%" alt="Light theme">
<img src="assets/screenshots/settings.png" width="49%" alt="Bot protection settings">
<br>
<img src="assets/screenshots/installer.png" width="49%" alt="One-click tool installer">
<img src="assets/screenshots/appearance.png" width="49%" alt="Appearance editor with the Midnight theme">
</div>

## How links are handled

| Link | Method | Engine |
|---|---|---|
| Known platform (`youtube.com`, `youtu.be`, `tiktok.com`, …) | **Site extractor** | yt-dlp with site-specific support, format selection, merging |
| `…/video.mp4`, `.webm`, `.mkv`, `.mp3`, … | **Direct file** | Native Rust HTTP client (no extra tools); ffprobe reads the duration |
| `…/index.m3u8`, `…/manifest.mpd` | **HLS/DASH stream** | yt-dlp (parallel fragments), ffprobe fallback for the duration |
| Anything else (`http/https`) | **Generic extractor** | yt-dlp scans the page for embedded media |

Lookalike domains such as `evil-youtube.com` or `youtube.com.evil.net` are **not** treated as the real platform. Links without a scheme (`youtu.be/abc`) are accepted. `file:`, `javascript:` and similar schemes are rejected.

**Cutting** works like this:

| Source | "Keep the full video" off | "Keep the full video" on |
|---|---|---|
| Site / stream / generic | yt-dlp `--download-sections`: only the section is transferred | Full download, then a local ffmpeg cut |
| Direct file | ffmpeg seeks inside the remote file: only the section is transferred | Full download, then a local ffmpeg cut |

## Requirements

Ferrocut is a front end and orchestrator. It relies on these external tools, which it can install for you (see [Tool installer](#tool-installer)):

| Tool | Needed for | Notes |
|---|---|---|
| [yt-dlp](https://github.com/yt-dlp/yt-dlp/releases/latest) | Site, stream and generic downloads | **Keep it up to date.** Most "it stopped working" issues are fixed by a yt-dlp update (button in *Settings → Tools*). |
| [FFmpeg + ffprobe](https://ffmpeg.org/download.html) | Merging, cutting, previews, durations | Direct downloads without cutting work without it. |
| [Deno](https://docs.deno.com/runtime/getting_started/installation/) (recommended) or Node.js ≥ 22 | YouTube | Since late 2025, yt-dlp needs a JavaScript runtime to solve YouTube's challenges ([EJS wiki](https://github.com/yt-dlp/yt-dlp/wiki/EJS)). Ferrocut finds Deno, Node, QuickJS or Bun and passes it to yt-dlp. |

Tools are searched in this order: the path set in *Settings → Tools*, then Ferrocut's own tool folder (filled by the installer), then a `bin/` folder next to the Ferrocut executable, then the executable's own folder, then `PATH` (plus Homebrew paths on macOS and `~/.deno/bin`). For a portable setup, drop `yt-dlp`, `ffmpeg`, `ffprobe` and `deno` into `bin/` next to Ferrocut.

## Tool installer

*Settings → Tools* (or the banner on the download page when something is missing) offers **Install automatically**. For each tool Ferrocut:

1. resolves the latest release through GitHub's download redirect, so the checksum and the program come from **the same release**,
2. downloads only over HTTPS from the official projects: [yt-dlp/yt-dlp](https://github.com/yt-dlp/yt-dlp/releases), [BtbN/FFmpeg-Builds](https://github.com/BtbN/FFmpeg-Builds/releases) (the FFmpeg project's recommended Windows/Linux builds, GPL variant so x264 is available for frame-accurate cuts) and [denoland/deno](https://github.com/denoland/deno/releases),
3. computes SHA-256 while streaming and **deletes the file if it does not match** the published checksum,
4. extracts only the exact programs it needs (`ffmpeg`, `ffprobe`, `deno`) under fixed names. Paths stored inside the archive are never used, so a malicious archive cannot write elsewhere (no "zip slip"). Sizes are capped,
5. installs into a per-user folder (`%LOCALAPPDATA%\Ferrocut\bin`, `~/.local/share/Ferrocut/bin`, `~/Library/Application Support/Ferrocut/bin`). It needs no admin rights and changes nothing system-wide; the temporary work folder is always removed.

Honest limits: a checksum published in the same GitHub release protects against corrupted or tampered transfers, but not against a compromised release itself. GPG signatures are not checked yet. On macOS, FFmpeg is not installed automatically (there is no official checksummed macOS build); Ferrocut shows `brew install ffmpeg` instead.

## Appearance

*Settings → Appearance* changes the look live:

| Option | What it does |
|---|---|
| Theme | Graphite, Paper, Midnight, Sand or High contrast |
| Mode | Dark or light base |
| Accent color | Six presets or any color from the picker. Text on buttons switches between dark and light automatically for contrast |
| Customize colors | Override background, sidebar, panels, controls, lines, text, secondary text, success, warning and error individually |
| Corner roundness | 0 % (square) to 200 % |
| Density | Compact, normal or spacious spacing |
| Interface size | 75 – 175 % |
| Font | Inter, egui's built-in font, or any `.ttf`/`.otf`/`.ttc`. Files are validated before use, and built-in fonts stay as fallback for missing glyphs |
| Reduce motion | Turns off fades and slides |
| Theme file | Export your look as JSON or import someone else's. Imported values are range-checked, and local font paths are never exported |

## Building

```bash
git clone https://github.com/dernetzwerker/ferrocut.git
cd ferrocut
cargo build --release
# binary: target/release/ferrocut (ferrocut.exe on Windows)
```

- **Rust** 1.88 or newer (edition 2024).
- **A C compiler**, needed for `aws-lc-rs`, the TLS crypto backend. On Windows that means the MSVC Build Tools, on macOS the Xcode Command Line Tools. If `aws-lc-sys` fails to build, install CMake (and NASM on Windows).
- **Linux:** no `-dev` packages are needed to build. At runtime you need OpenGL (Mesa) and X11 or Wayland.

Release builds use LTO, are stripped and hide the console window on Windows. On Windows, `build.rs` embeds the app icon and version info (`assets/windows/ferrocut.rc`) through `embed-resource`. For cross builds without a resource compiler, point `FERROCUT_RES` at a precompiled `.res` file.

## Usage

1. Paste a link into the input field, or click **Paste**. The source and method appear immediately as badges, and media info loads after a short pause.
2. Pick a **quality** and **format**.
3. *(Optional)* Turn on **Cut a section**. Drag the handles or type times such as `1:23`, `01:02:03.5` or `90`.
4. Click **Download**. The job appears in the **Queue**.
5. Finished files can be opened, revealed in their folder or sent straight to the **Editor** (✂).

Keyboard and mouse shortcuts: <kbd>Enter</kbd> in the link field fetches immediately. Dropping a media file onto the window opens it in the editor.

## Bot protection

Sites such as YouTube rate-limit or block traffic that looks automated ("Sign in to confirm you're not a bot", HTTP 429/403). Ferrocut tackles this in layers:

| Level | What it does (yt-dlp flags) |
|---|---|
| **Off** | No pacing, 4 parallel fragments |
| **Standard** *(default)* | `--sleep-requests 0.5`, exponential retry back-off for HTTP and fragments, 3 extractor retries, 3 parallel fragments |
| **Strong** | `--sleep-requests 2`, random 3–8 s pause before each download, back-off up to 60 s, a single connection, and browser TLS impersonation (`--impersonate`, needs yt-dlp with `curl_cffi`, which the official builds include) |

**Automatic escalation** (on by default): when a probe or download fails with a bot check, a rate limit, HTTP 403 or a login wall, Ferrocut waits (3 s → 8 s → 15 s) and retries with **Strong** protection. If that still fails and you have configured cookies, it retries once more **with your browser cookies**. A protection level that worked during the probe is reused for the download, so the check is not triggered twice.

**Cookies** (*Settings → Bot protection*): read directly from Firefox, Chrome, Edge, Brave, Opera, Vivaldi, Chromium, Safari or Whale (optionally from a specific profile), or from a `cookies.txt` file. By default they are only used **after** a bot check was detected.

**Honest notes:**

- No tool can *guarantee* getting past bot detection. YouTube changes its defenses regularly.
- What helps most, in order: an up-to-date yt-dlp, a JS runtime (Deno), not using VPN or datacenter IPs, cookies from a logged-in account, and a [PO token provider plugin](https://github.com/yt-dlp/yt-dlp/wiki/PO-Token-Guide) such as *bgutil-ytdlp-pot-provider*. Extra arguments (e.g. `youtube:po_token=…`) can be set in *Extractor arguments*.
- Using account cookies can get the account **restricted or banned** if you download a lot. A secondary account is safer.
- On Windows, Chromium-based browsers often lock or app-bound-encrypt their cookie database. Firefox is the most reliable source.
- yt-dlp writes refreshed cookies back to a `cookies.txt` file you point it at.

## Settings and files

- Settings are saved automatically to the per-user data directory: `~/.local/share/ferrocut/` on Linux, `%APPDATA%\ferrocut\data\` on Windows and `~/Library/Application Support/ferrocut/` on macOS.
- Downloads go to `Downloads/Ferrocut` by default (changeable).
- Each yt-dlp job runs in a private work folder (`.ferrocut-tmp-…`) inside the output folder. Finished files are moved out under collision-free names (`name (1).mp4`). Work folders are removed afterwards. Leftovers from a crash are removed on the next start once they are older than 24 h.

## Security

The code is written defensively because it handles untrusted input: links, remote metadata and file names.

- **No shell, ever.** External tools are started with argument arrays. The URL always comes after `--`, so a "link" like `--exec …` cannot become an option. User values are passed as `--option=value`.
- **`--ignore-config`.** A stray yt-dlp config file cannot change Ferrocut's behavior.
- **Your files are never overwritten or deleted by accident.** yt-dlp works in an isolated folder, output names are reserved atomically (`create_new`), ffmpeg runs with `-n`, and partial files are cleaned up on errors and cancellation. The only deletion is the editor's explicit "delete original" option, and it only runs after a successful cut.
- **Strict file names.** Names from `Content-Disposition`, URLs and metadata are sanitized: path separators, control characters and reserved Windows names are neutralized. Direct downloads always get a media extension, never `.exe`.
- **Output paths are validated.** File paths reported by yt-dlp are only accepted if they resolve inside the work folder.
- **ffmpeg protocol whitelist.** `file` for local inputs, `http,https,tcp,tls,crypto` for remote ones. Local paths are prefixed with `file:`, so a name like `a:b.mp4` is never parsed as a protocol.
- **Untrusted metadata stays contained.** Thumbnails are size-capped (8 MB) and decoded with allocation limits, and they are never fetched from localhost or private networks. HTTP headers from metadata are filtered against CR/LF injection.
- **Bounded resources.** Process output is read with line and size limits. Every probe has a timeout, and cancelling kills the whole process tree (no orphaned ffmpeg).
- **TLS** uses rustls with aws-lc-rs and the operating system's trust store.

## Testing

```bash
cargo test                                   # unit tests + bot-escalation test with a fake yt-dlp

# end-to-end against real yt-dlp/ffmpeg (serves a local sample file)
ffmpeg -f lavfi -i testsrc2=size=1280x720:rate=30 -f lavfi -i sine -t 20 -pix_fmt yuv420p sample.mp4
mkdir hls && ffmpeg -i sample.mp4 -c copy -f hls -hls_time 4 -hls_playlist_type vod hls/index.m3u8
python3 -m http.server 8765 &
FERROCUT_IT_URL=http://127.0.0.1:8765/sample.mp4 \
FERROCUT_IT_HLS=http://127.0.0.1:8765/hls/index.m3u8 cargo test end_to_end
```

The end-to-end test covers probing, full and section downloads, lossless and frame-accurate cuts, remote seeking, audio extraction, local cutting with deletion of the original, frame previews, cancellation, error classification and HLS.

## Project structure

```
src/
├── main.rs            window setup, app icon
├── app.rs             state, event loop, scheduler, sidebar, toasts
├── detect.rs          link normalization, platform + method detection
├── media.rs           yt-dlp metadata parsing, quality options
├── settings.rs        persisted settings, proxy validation
├── i18n.rs            translations (EN, DE, ES, FR, RU)
├── tools.rs           tool discovery, versions, yt-dlp updater
├── installer.rs       verified download + install of yt-dlp, FFmpeg, Deno
├── fmt.rs / fsx.rs    time & size formatting, safe file names
├── engine/
│   ├── mod.rs         jobs, probing, bot-protection escalation, cutting
│   ├── ytdlp.rs       argument builder, progress protocol, error classifier
│   ├── ffmpeg.rs      cut / frame / probe arguments
│   ├── direct.rs      native HTTP downloader, thumbnails
│   ├── proc.rs        process spawning, streaming, tree kill
│   └── it.rs          end-to-end tests
└── ui/
    ├── theme.rs       neutral palettes, accent presets, fonts, global style
    ├── icons.rs       vector line icons
    ├── appearance.rs  theme presets, color editor, fonts, theme files
    ├── widgets.rs     custom widgets (timeline, chips, switches, panels, …)
    └── download.rs / queue.rs / editor.rs / settings_page.rs
```

## Troubleshooting

| Problem | Fix |
|---|---|
| "Bot check triggered" | Keep auto-escalation on, set up cookies (Firefox), install Deno, or try another network. Read [Bot protection](#bot-protection). |
| HTTP 403 on YouTube | Update yt-dlp (*Settings → Tools → Update yt-dlp*; package-manager installs need to be updated through the package manager). |
| Formats missing on YouTube | No JS runtime found: install Deno and click *Re-check*. |
| "FFmpeg not found" | Install FFmpeg or point *Settings → Tools → ffmpeg path* to it. |
| Fast cut starts a bit early | That's how lossless keyframe cuts work. Turn on *Frame-accurate cut*. |
| Clip of a DRM stream fails | DRM-protected content is not supported, by design. |

## Legal

Ferrocut is a tool. **You** are responsible for how you use it. Only download content you own or have permission to download, and respect the terms of service of the websites you use and the copyright law that applies to you. Ferrocut does not circumvent DRM.

## License

[MIT](LICENSE) © The Ferrocut Authors

Bundled font: [Inter](https://rsms.me/inter/) by Rasmus Andersson, licensed under the [SIL Open Font License 1.1](assets/fonts/OFL.txt).

Built with [egui/eframe](https://github.com/emilk/egui), [yt-dlp](https://github.com/yt-dlp/yt-dlp), [FFmpeg](https://ffmpeg.org), [ureq](https://github.com/algesten/ureq) and [rustls](https://github.com/rustls/rustls).
