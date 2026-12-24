<div align="center">

# ✂ Ferrocut


https://github.com/user-attachments/assets/9a3f5f7f-5b84-4b1f-9a0b-91cd0339584f


**Grab · Trim · Keep**

A fast, native video downloader with a built-in cutter, written in Rust.<br>
Paste a link, cut out the part you want, and keep the file.

![Rust](https://img.shields.io/badge/Rust-2024-orange?logo=rust)
![Platforms](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-informational)
![License](https://img.shields.io/badge/license-MIT-green)
![UI](https://img.shields.io/badge/UI-egui-4d7cfe)

<img src="assets/screenshots/download.png" width="820" alt="Ferrocut download page with section cutting">

[Get Ferrocut](#get-ferrocut) · [Features](#features) · [Window & effects](#window--effects) · [How it works](#how-links-are-handled) · [Building](#building) · [Troubleshooting](#troubleshooting) · [Changelog](CHANGELOG.md)

</div>

---

## Get Ferrocut

**Windows:** download `ferrocut.exe` from the [latest release](../../releases/latest) and run it. Nothing needs to be installed, and Ferrocut can set up yt-dlp, FFmpeg and Deno for you on first start.

**macOS and Linux:** build from source (see [Building](#building)); it takes one `cargo build`.

> [!NOTE]
> The Windows build is not code-signed yet, so SmartScreen may warn on first launch. Click *More info → Run anyway*, or build it yourself.

## Features

**Downloading**

- **Paste any link.** YouTube, TikTok, Vimeo, X, Instagram, Twitch, Reddit, SoundCloud and 1,800+ other sites, plus direct media files and HLS/DASH streams. Ferrocut picks the right download method on its own.
- **Any quality.** Shows the resolutions that actually exist (up to 8K/60) with size estimates. Audio only works too: MP3, M4A, Opus, FLAC, WAV or the original stream.
- **Queue.** Up to 6 parallel downloads with progress, speed and ETA. Playlists and pasting many links at once are supported.

**Cutting**

- **Cut before downloading.** Drag the handles on the timeline and only that section is downloaded.
- **Fast or frame-accurate.** Lossless instant cuts on keyframes, or exact cuts with a re-encode.
- **Preview the clip.** Watch and listen to exactly the section you selected before you save or download it.
- **Built-in editor.** Cut local files with live frame previews at both cut points.

**Staying unblocked**

- **Bot protection.** Requests are paced, and when a site pushes back, Ferrocut escalates on its own (see [Bot protection](#bot-protection)).
- **One-click tools.** yt-dlp, FFmpeg and Deno are installed from their official releases and checked against their SHA-256 checksums.
- **One-click updates.** Ferrocut tells you when a new version of itself or of a tool is out, and updates with one click (see [Updates](#updates)).

**Making it yours**

- **Themes.** Five themes, any accent color, every color editable, roundness, density, interface size and font. Themes can be shared as files.
- **Window & effects.** macOS, Linux or Windows title bars, a custom cursor, cursor light, glow and animated backgrounds (see [Window & effects](#window--effects)).
- **Ten languages with flags:** Deutsch, English, Español, Français, Italiano, Nederlands, Polski, Português (Brasil), Türkçe and Русский. Ferrocut follows your system language until you pick one yourself.

<div align="center">
<img src="assets/screenshots/queue.png" width="49%" alt="Queue with live progress">
<img src="assets/screenshots/editor.png" width="49%" alt="Editor with frame previews">
<br>
<img src="assets/screenshots/appearance.png" width="49%" alt="Appearance editor with the Midnight theme">
<img src="assets/screenshots/light.png" width="49%" alt="Light theme">
</div>

## Window & effects

*Settings → Window & effects* changes how the window itself looks and feels. Every option has a live preview card, and **everything is off by default**, so Ferrocut stays plain until you turn something on.

<div align="center">
<img src="assets/screenshots/effects-threads.png" width="820" alt="Download page with the Threads background, cursor light and threads hanging from the pointer">
</div>

**Animated backgrounds.** Each one reacts to the mouse.

<div align="center">
<img src="assets/screenshots/effects-backgrounds.png" width="820" alt="The four animated backgrounds: Rain, Snow, Grid and Threads">
</div>

| Background | What it does |
|---|---|
| **Rain** | Rain streaks across the window and splashes at the bottom. Your pointer works like an umbrella. |
| **Snow** | Snowflakes drift and sway. They swirl away from the pointer and get swept along when you move it. |
| **Grid** | A grid bends around the pointer like fabric. A click sends a wave across it. |
| **Threads** | A broken grid that falls apart. Single strands and connected pieces tumble down and either **stick to the pointer** and dangle from it, or get **pushed away**. A quick flick of the mouse shakes them loose, and a click scatters them. |

For every background you can set the color, density (or grid spacing / thread length), speed, visibility and how strongly it reacts to the mouse.

**Title bars.** Pick the frame you like. The custom frames can be dragged, maximized by double-click, and resized from every edge.

<div align="center">
<img src="assets/screenshots/effects-titlebars.png" width="820" alt="macOS, Linux and Windows title bars">
</div>

**Everything else**

| Option | Choices |
|---|---|
| Cursor | Dot, ring, ring + dot or crosshair, with color, size and an optional smooth trail. Text fields keep an I-beam, and resize cursors stay native. |
| Cursor light | A soft light that follows the pointer, with color, strength and radius. |
| Glow | Buttons, switches, progress bars and the link field glow softly, with color, strength and size. |
| Panel opacity | How much of the background shows through cards and the sidebar. |

Animations pause when *Reduce motion* is on and slow down while the window is in the background.

<details>
<summary><b>Settings page screenshot</b></summary>
<br>
<img src="assets/screenshots/effects-settings.png" width="820" alt="Window & effects settings">
</details>

## How links are handled

| Link | Method | Engine |
|---|---|---|
| Known platform (`youtube.com`, `youtu.be`, `tiktok.com`, …) | **Site extractor** | yt-dlp with site-specific support, format selection, merging |
| `…/video.mp4`, `.webm`, `.mkv`, `.mp3`, … | **Direct file** | Native Rust HTTP client (no extra tools); ffprobe reads the duration |
| `…/index.m3u8`, `…/manifest.mpd` | **HLS/DASH stream** | yt-dlp (parallel fragments), ffprobe fallback for the duration |
| Anything else (`http/https`) | **Generic extractor** | yt-dlp scans the page for embedded media |

Lookalike domains such as `evil-youtube.com` or `youtube.com.evil.net` are **not** treated as the real platform. Links without a scheme (`youtu.be/abc`) are accepted; `file:`, `javascript:` and similar schemes are rejected.

**Cutting:**

| Source | "Keep the full video" off | "Keep the full video" on |
|---|---|---|
| Site / stream / generic | yt-dlp `--download-sections`: only the section is transferred | Full download, then a local ffmpeg cut |
| Direct file | ffmpeg seeks inside the remote file: only the section is transferred | Full download, then a local ffmpeg cut |

## Usage

1. Paste a link into the input field, or click **Paste**. The source and method show up right away, and media info loads after a short pause.
2. Pick a **quality** and **format**.
3. *(Optional)* Turn on **Cut a section**. Drag the handles or type times such as `1:23`, `01:02:03.5` or `90`.
   Click **Preview clip** to watch and hear the section first.
4. Click **Download**. The job appears in the **Queue**.
5. Open a finished file, show it in its folder, or send it to the **Editor** (✂).

<kbd>Enter</kbd> in the link field fetches immediately. Dropping a media file onto the window opens it in the editor.

## Requirements

Ferrocut drives these tools, and it can install all of them for you (see [Tool installer](#tool-installer)):

| Tool | Needed for | Notes |
|---|---|---|
| [yt-dlp](https://github.com/yt-dlp/yt-dlp/releases/latest) | Site, stream and generic downloads | **Keep it up to date.** Most "it stopped working" problems are fixed by an update (*Settings → Tools*). |
| [FFmpeg + ffprobe](https://ffmpeg.org/download.html) | Merging, cutting, previews, durations | Direct downloads without cutting work without it. |
| [Deno](https://docs.deno.com/runtime/getting_started/installation/) (recommended) or Node.js ≥ 22 | YouTube | yt-dlp needs a JavaScript runtime for YouTube ([EJS wiki](https://github.com/yt-dlp/yt-dlp/wiki/EJS)). Ferrocut finds Deno, Node, QuickJS or Bun automatically. |

<details>
<summary>Where Ferrocut looks for tools</summary>
<br>

In this order: the path set in *Settings → Tools*, Ferrocut's own tool folder (filled by the installer), a `bin/` folder next to the executable, the executable's own folder, then `PATH` (plus Homebrew paths on macOS and `~/.deno/bin`). For a portable setup, put `yt-dlp`, `ffmpeg`, `ffprobe` and `deno` into `bin/` next to Ferrocut.
</details>

## Tool installer

<img src="assets/screenshots/installer.png" width="420" align="right" alt="One-click tool installer">

*Settings → Tools* (or the banner on the download page when something is missing) offers **Install automatically**.

Everything comes from the official projects over HTTPS, is checked against the published SHA-256 checksum, and is installed into a per-user folder. No admin rights are needed, and nothing changes system-wide.

**Check for updates** only downloads tools whose release actually changed. Ferrocut also reports new tool versions by itself (see [Updates](#updates)).

<details>
<summary>What exactly happens</summary>
<br>

1. The latest release is resolved through GitHub's download redirect, so checksum and program come from **the same release**.
2. Downloads come only from [yt-dlp/yt-dlp](https://github.com/yt-dlp/yt-dlp/releases), [BtbN/FFmpeg-Builds](https://github.com/BtbN/FFmpeg-Builds/releases) (the GPL build, so x264 is available for frame-accurate cuts) and [denoland/deno](https://github.com/denoland/deno/releases).
3. SHA-256 is computed while streaming, and the file is **deleted if it does not match**.
4. Only the exact programs needed are extracted, under fixed names. Paths inside the archive are never used (no "zip slip"), and sizes are capped.
5. Each new program is started once with `--version` before it replaces the old one.
6. Install folders: `%LOCALAPPDATA%\Ferrocut\bin`, `~/.local/share/Ferrocut/bin` or `~/Library/Application Support/Ferrocut/bin`. The temporary work folder is always removed.

**Honest limits:** a checksum from the same GitHub release protects against corrupted or tampered transfers, but not against a compromised release. GPG signatures are not checked yet. On macOS, FFmpeg is not installed automatically (there is no official checksummed build); Ferrocut shows `brew install ffmpeg` instead.
</details>

<br clear="right">

## Updates

<img src="assets/screenshots/updates.png" width="340" align="right" alt="Update notice with a new Ferrocut version and a yt-dlp update">

On start, Ferrocut quietly checks GitHub for a newer version of itself and of the tools it manages. If something is found, a small notice appears in the corner:

- **Update & restart** downloads the new Ferrocut, verifies it, swaps it in and restarts. Your settings carry over.
- **Install updates** brings yt-dlp, FFmpeg or Deno up to date right from the notice.

Nothing is installed without your click. The check can be turned off, or run by hand, in *Settings → About*. If downloads are running, the update waits until they are done.

<details>
<summary>How the self-update stays safe</summary>
<br>

1. Only full releases of this repository count; drafts and pre-releases are ignored, and download links must point to this repository's releases.
2. The file is checked against the SHA-256 that GitHub publishes for every release asset (or a `SHA256SUMS` file). Without a checksum, Ferrocut refuses and links to the release page instead.
3. The new program is started once in test mode and must report exactly the promised version.
4. Only then does it replace the running program. The old one is kept as `ferrocut.exe.old` until the new version has started and then deleted, and the swap is rolled back if anything fails. The program is always called `ferrocut.exe` afterwards: a file name with a version in it (`ferrocut-1.2.0-windows-x64.exe`) is replaced, not kept next to the new one.
5. If Ferrocut sits in a folder it can't write to (e.g. *Program Files*), or there is no build for your system, the notice links to the release page instead.

FFmpeg is only reported when a new release line is out (e.g. 7.1 → 7.2), not for the daily rebuilds. FFmpeg and Deno are only checked when Ferrocut installed them.
</details>

<details>
<summary>Publishing a release (for maintainers)</summary>
<br>

1. Raise the version in `Cargo.toml` and `assets/windows/ferrocut.rc`, run `cargo build` so `Cargo.lock` follows, and add a section `## X.Y.Z - <date>` to `CHANGELOG.md`.
2. Commit to `main`, then start the release: either open *Actions → Release → Run workflow* on `main` (the version is read from `Cargo.toml` and the tag is created for you), or push a tag `vX.Y.Z` (e.g. `git tag v1.3.0 && git push origin v1.3.0`).
3. The *Release* workflow tests and builds the Windows program, checks that it reports the tagged version, and publishes the release with `ferrocut.exe`, a `SHA256SUMS` file and the changelog section as notes. It stops if tag, `Cargo.toml`, `ferrocut.rc` and changelog don't agree.

GitHub adds the SHA-256 checksum on its own, and every installed Ferrocut with the self-updater offers the update.
</details>

<br clear="right">

## Bot protection

<img src="assets/screenshots/settings.png" width="420" align="right" alt="Bot protection settings">

Sites such as YouTube rate-limit or block traffic that looks automated ("Sign in to confirm you're not a bot", HTTP 429/403). Ferrocut handles this in layers.

| Level | What it does |
|---|---|
| **Off** | No pacing |
| **Standard** *(default)* | Short pauses between requests and retries with back-off |
| **Strong** | Longer random pauses, one connection, browser TLS impersonation |

**Automatic escalation** (on by default): after a bot check, rate limit, HTTP 403 or login wall, Ferrocut waits and retries with **Strong**. If you set up cookies, it then tries once more **with your browser cookies**.

<br clear="right">

<details>
<summary>Exact yt-dlp flags, cookies and honest notes</summary>
<br>

| Level | yt-dlp flags |
|---|---|
| Off | 4 parallel fragments |
| Standard | `--sleep-requests 0.5`, exponential back-off for HTTP and fragments, 3 extractor retries, 3 parallel fragments |
| Strong | `--sleep-requests 2`, random 3–8 s pause before each download, back-off up to 60 s, one connection, `--impersonate` (needs yt-dlp with `curl_cffi`, included in the official builds) |

Escalation waits 3 s → 8 s → 15 s. A protection level that worked during the probe is reused for the download, so the check is not triggered twice.

**Cookies** (*Settings → Bot protection*) are read directly from Firefox, Chrome, Edge, Brave, Opera, Vivaldi, Chromium, Safari or Whale (optionally a specific profile), or from a `cookies.txt` file. By default they are only used **after** a bot check.

- No tool can *guarantee* getting past bot detection; YouTube changes its defenses regularly.
- What helps most, in order: an up-to-date yt-dlp, a JS runtime (Deno), no VPN or datacenter IP, cookies from a logged-in account, and a [PO token provider plugin](https://github.com/yt-dlp/yt-dlp/wiki/PO-Token-Guide) such as *bgutil-ytdlp-pot-provider*. Extra arguments (e.g. `youtube:po_token=…`) go into *Extractor arguments*.
- Heavy use of account cookies can get the account **restricted or banned**. A secondary account is safer.
- On Windows, Chromium-based browsers often lock or encrypt their cookie database. Firefox is the most reliable source.
</details>

## Appearance

*Settings → Appearance* changes the look live.

| Option | What it does |
|---|---|
| Theme | Graphite, Paper, Midnight, Sand or High contrast, each in dark or light |
| Accent color | Six presets or any color. Button text switches between dark and light for contrast |
| Customize colors | Override background, sidebar, panels, controls, lines, text and status colors individually |
| Shape & size | Corner roundness (0–200 %), density, interface size (75–175 %) |
| Font | Inter, egui's built-in font, or any `.ttf`/`.otf`/`.ttc` file |
| Reduce motion | Turns off fades, slides and animated backgrounds |
| Theme file | Export your look as JSON or import someone else's. Values are range-checked, and local font paths are never exported |

## Building

```bash
git clone https://github.com/dernetzwerker/ferrocut.git
cd ferrocut
cargo build --release
# binary: target/release/ferrocut (ferrocut.exe on Windows)
```

- **Rust** 1.95 or newer (edition 2024).
- **A C compiler** for `aws-lc-rs` (the TLS crypto backend): MSVC Build Tools on Windows, Xcode Command Line Tools on macOS. If `aws-lc-sys` fails to build, install CMake (and NASM on Windows).
- **Linux:** the ALSA headers for sound output (`libasound2-dev` on Debian/Ubuntu, `alsa-lib-devel` on Fedora). At runtime you need OpenGL (Mesa) and X11 or Wayland.

Release builds use LTO, are stripped and hide the console window on Windows. `build.rs` embeds the icon and version info (`assets/windows/ferrocut.rc`); for cross builds without a resource compiler, point `FERROCUT_RES` at a precompiled `.res` file.

## Settings and files

- Settings are saved automatically: `%APPDATA%\ferrocut\data\` on Windows, `~/.local/share/ferrocut/` on Linux, `~/Library/Application Support/ferrocut/` on macOS.
- Downloads go to `Downloads/Ferrocut` by default.
- Each yt-dlp job runs in a private work folder inside the output folder. Finished files are moved out under collision-free names (`name (1).mp4`), and leftovers from a crash are cleaned up on the next start.

## Security

Ferrocut handles untrusted input (links, remote metadata, file names), so it is written defensively.

<details>
<summary>Details</summary>
<br>

- **No shell, ever.** External tools get argument arrays. The URL always comes after `--`, so a "link" like `--exec …` cannot become an option.
- **`--ignore-config`.** A stray yt-dlp config file cannot change Ferrocut's behavior.
- **Files are never overwritten or deleted by accident.** yt-dlp works in an isolated folder, output names are reserved atomically, ffmpeg runs with `-n`, and partial files are cleaned up. The only deletion is the editor's explicit "delete original" option, after a successful cut.
- **Strict file names.** Names from headers, URLs and metadata are sanitized; direct downloads always get a media extension, never `.exe`.
- **Validated output paths.** Paths reported by yt-dlp are only accepted inside the work folder.
- **ffmpeg protocol whitelist.** `file` for local inputs, `http,https,tcp,tls,crypto` for remote ones.
- **Contained metadata.** Thumbnails are size-capped and decoded with allocation limits, and never fetched from localhost or private networks. Headers are filtered against CR/LF injection.
- **Bounded resources.** Process output is read with limits, every probe has a timeout, and cancelling kills the whole process tree.
- **Opening files on Windows** goes straight through the shell API with the exact path, so a folder can never be mistaken for a program.
- **TLS** uses rustls with aws-lc-rs and the system trust store.
</details>

## Troubleshooting

| Problem | Fix |
|---|---|
| "Bot check triggered" | Keep auto-escalation on, set up cookies (Firefox), install Deno, or try another network. See [Bot protection](#bot-protection). |
| HTTP 403 on YouTube | Update yt-dlp (*Settings → Tools → Update yt-dlp*). |
| Formats missing on YouTube | No JS runtime found: install Deno and click *Re-check*. |
| "FFmpeg not found" | Install FFmpeg or set *Settings → Tools → ffmpeg path*. |
| Fast cut starts a bit early | That's how lossless keyframe cuts work. Turn on *Frame-accurate cut*. |
| Preview has no sound | No audio output was found. The picture still plays, and the saved clip has its sound. |
| Cutting fails with a SOCKS or HTTPS proxy | FFmpeg only supports `http://` proxies. Ferrocut stops instead of bypassing your proxy. |
| Clip of a DRM stream fails | DRM-protected content is not supported, by design. |

## Development

<details>
<summary>Testing</summary>
<br>

```bash
cargo test                                   # unit tests + bot-escalation test with a fake yt-dlp

# end-to-end against real yt-dlp/ffmpeg (serves a local sample file)
ffmpeg -f lavfi -i testsrc2=size=1280x720:rate=30 -f lavfi -i sine -t 20 -pix_fmt yuv420p -movflags +faststart sample.mp4
mkdir hls && ffmpeg -i sample.mp4 -c copy -f hls -hls_time 4 -hls_playlist_type vod hls/index.m3u8
npx http-server -p 8765 &                    # any server with support for range requests
FERROCUT_IT_URL=http://127.0.0.1:8765/sample.mp4 \
FERROCUT_IT_HLS=http://127.0.0.1:8765/hls/index.m3u8 cargo test end_to_end
```

The end-to-end test covers probing, full and section downloads, lossless and frame-accurate cuts, remote seeking, audio extraction, local cutting with deletion of the original, frame previews, cancellation, error classification and HLS.
</details>

<details>
<summary>Project structure</summary>
<br>

```
src/
├── main.rs              window setup, app icon
├── app.rs               state, event loop, scheduler, sidebar, toasts
├── detect.rs            link normalization, platform + method detection
├── media.rs             yt-dlp metadata parsing, quality options
├── settings.rs          persisted settings, proxy validation
├── i18n.rs, i18n/       language detection and translations
├── tools.rs             tool discovery, versions, yt-dlp updater
├── installer.rs         verified download + install of yt-dlp, FFmpeg, Deno; tool update checks
├── updater.rs           Ferrocut self-update from GitHub releases
├── shell.rs             open / reveal files through the OS shell
├── fmt.rs / fsx.rs      time & size formatting, safe file names
├── engine/
│   ├── mod.rs           jobs, probing, bot-protection escalation, cutting
│   ├── ytdlp.rs         argument builder, progress protocol, error classifier
│   ├── ffmpeg.rs        cut / frame / probe arguments
│   ├── player.rs        clip preview: decoding with ffmpeg, sound output, timing
│   ├── direct.rs        native HTTP downloader, thumbnails
│   ├── proc.rs          process spawning, streaming, tree kill
│   └── it.rs            end-to-end tests
└── ui/
    ├── theme.rs         palettes, accent presets, fonts, global style
    ├── icons.rs         vector line icons
    ├── flags.rs         country flags for the language menus
    ├── widgets.rs       custom widgets (timeline, chips, switches, glow, …)
    ├── appearance.rs    theme presets, color editor, fonts, theme files
    ├── chrome.rs        custom title bars, window dragging and resizing
    ├── fx.rs            animated backgrounds, cursor light, custom cursor
    ├── effects_page.rs  Window & effects settings with live previews
    ├── preview.rs       clip preview panel (editor and download page)
    ├── updates.rs       update notice (Ferrocut and tools)
    └── download.rs / queue.rs / editor.rs / settings_page.rs
```
</details>

## Legal

Ferrocut is a tool. **You** are responsible for how you use it. Only download content you own or have permission to download, and respect the terms of service of the sites you use and the copyright law that applies to you. Ferrocut does not circumvent DRM.

## License

[MIT](LICENSE) © The Ferrocut Authors

Bundled font: [Inter](https://rsms.me/inter/) by Rasmus Andersson, licensed under the [SIL Open Font License 1.1](assets/fonts/OFL.txt).

Built with [egui/eframe](https://github.com/emilk/egui), [yt-dlp](https://github.com/yt-dlp/yt-dlp), [FFmpeg](https://ffmpeg.org), [ureq](https://github.com/algesten/ureq) and [rustls](https://github.com/rustls/rustls).
