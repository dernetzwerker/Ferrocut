# Changelog

All notable changes to Ferrocut are documented here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses [Semantic Versioning](https://semver.org/).


## 1.3.0 - 2026-12-24

### Added

- **Clip preview.** Watch and listen to the selected section before saving it, in the editor and on the download page, with pause, seeking and volume.
- **Five more languages:** Italian, Dutch, Polish, Portuguese (Brazil) and Turkish, ten in total.
- **Automatic language.** Ferrocut follows the system language on every start and checks the whole list of preferred languages, not only the first one. A language picked by hand stays.
- Every language is shown with its country flag.

### Changed

- **An update always ends up as `ferrocut.exe`.** Until now the updated program kept the name of the old file, for example `ferrocut-1.2.0-windows-x64.exe`. Now it replaces the old file and any older `ferrocut.exe` next to it. A copy updated by 1.2.1 or older renames itself on its first start. File names you chose yourself are kept.
- Releases carry the Windows program as `ferrocut.exe` instead of a name with the version in it.
- The old version is removed in the background with more patience, so a virus scanner no longer leaves a `.old` file behind.

### Fixed

- SOCKS proxies were accepted in the settings, but direct downloads and updates failed with them.
- FFmpeg ignored SOCKS and HTTPS proxies and connected directly. It cannot use them, so Ferrocut now stops with a message instead of going around the proxy.
- Cuts of `.weba` files always failed, and fast cuts of FLAC files kept showing the length of the original.
- Fast cuts of audio files could start several seconds too early.
- Music files with a cover image were treated as videos.
- *Delete original* gave up at once when another program held the file for a moment.
- File names from the server were cut off at a semicolon.
- Two equal cuts running at the same time could delete each other's finished clip.
- Cancelling a direct download or an installation did nothing while the server was silent. It now stops at once, and a connection without data for 60 seconds counts as failed.
- Downloads could fail at the very last step when a virus scanner held the new file for a moment.
- Clicking *Download* right after editing the link queued the new link with the title and cut of the old one.
- Pasted text with one link among other words was not recognized.
- If a video had no quality at or below the default quality, the largest one was picked instead of the smallest.
- Frame-accurate cuts of `.mpg`, `.mpeg`, `.ogv` and `.aiff` files always failed.
- Very long file names lost their extension, and shortened names could end in a dot.
- The editor kept showing a file after the cut had deleted it.
- yt-dlp could be updated while a download was using it.
- *Settings → About* said an update was available although it was already installed and only waiting for the restart.
- Tool installs clicked during an update were ignored without a message.
- Thumbnail addresses that hide a local IPv4 address inside an IPv6 one are now blocked.

## 1.2.1 - 2026-12-18

### Changed

- Dependencies updated: egui/eframe 0.38.1, zip 9.9, dirs 7 and smaller patch releases.
- The minimum Rust version is now stated correctly as 1.95 (egui 0.38 already required it).
- Releases are now built and published by GitHub Actions from the version tag. The Windows program is uploaded as `ferrocut-X.Y.Z-windows-x64.exe` together with a `SHA256SUMS` file, and the build checks that the program reports the tagged version.

### Fixed

- The 1.1.0 download reported itself as version 1.2.0 internally, so the updater could not offer a 1.2.0 release to it. This release is numbered 1.2.1 so that every installed version is offered the update.

## 1.1.0 - 2026-12-16

### Added

- **Self-update.** On start, Ferrocut checks this repository's GitHub releases. When a newer version is out, a notice in the corner offers **Update & restart**. With one click Ferrocut downloads the new build, checks it, swaps it in and restarts.
  - Every download is verified against the SHA-256 checksum GitHub publishes for the release (or a `SHA256SUMS` file). There is no install without a checksum.
  - The new program is test-started first and must report the expected version. The previous version is kept until the new one runs, and a failed swap is rolled back.
  - If downloads are running, the update waits. If the program folder is not writable or there is no build for the system, the notice links to the release page.
- **Tool update notices.** The same notice reports new releases of yt-dlp, FFmpeg and Deno. **Install updates** installs them right there, with live progress. A tool with an update also gets a tag in *Settings → Tools*, and the Settings entry in the sidebar shows how many updates are waiting.
  - yt-dlp is checked wherever it came from.
  - FFmpeg and Deno are checked only when Ferrocut installed them.
  - FFmpeg is reported only for a new release line, not for the daily rebuilds.
- *Settings → About* gets a switch for **Check for updates on start** (on by default), a **Check now** button and the current status.
- A toast confirms the new version after an update.
- All new texts are translated into English, German, Spanish, French and Russian.

New **Settings → Window & effects** section. Every option has a live preview card, and detail controls only show while a feature is on.

- **Custom title bar.** Pick from four window frame styles:
  - **System** keeps the native Windows frame.
  - **macOS** has traffic-light buttons and a centered title.
  - **Linux** has GNOME/Adwaita-style round buttons.
  - **Windows** has Fluent-style buttons with a red close hover.

  Custom frames support dragging, double-click to maximize, and resizing from every edge and corner.
- **Custom cursor.** Choose Dot, Ring, Ring + dot or Crosshair. You can set the color, the size and an optional smooth-follow trail. The cursor reacts when hovering links and buttons, and when clicking. Text fields show an I-beam, and resize cursors stay native.
- **Cursor light.** A soft spotlight follows the pointer across the background. Color, strength and radius are adjustable.
- **Glow.** Buttons, selected chips, switches, progress bars, timeline handles and the focused URL bar get a glow. Color, strength and size are adjustable.
- **Animated backgrounds:**
  - **Rain** splashes at the bottom and bends away from the pointer like it's under an umbrella.
  - **Snow** drifts and swirls away from the pointer.
  - **Grid** warps around the pointer and sends out ripples on every click.
  - **Threads** is a broken grid that falls apart. Single strands and connected pieces tumble down and either stick to the pointer and dangle from it, or get pushed away. A quick flick shakes them loose, and a click scatters them.

  All four backgrounds have adjustable color, density or grid spacing, speed, visibility and mouse reaction.
- **Panel opacity** controls how much the background shows through cards and the sidebar.
- All new options are translated into English, German, Spanish, French and Russian.

### Changed

- The README has been reorganized. It now has a download section, grouped features, a *Window & effects* section with new screenshots, and long reference material folded into expandable blocks.

- README: new *Updates* section, including how to publish a release so the updater picks it up.

### Notes

- All effects are off by default, and the app looks exactly like 1.0.1 until you turn them on.
- Animated backgrounds pause when *Reduce motion* is on. While the window is in the background, they redraw at a lower rate.

## 1.0.1 - 2026-12-15

### Fixed

- **"Show in folder" / "Open folder" relaunched Ferrocut instead of opening Explorer (Windows).**
  If `ferrocut.exe` sat next to the output folder (for example `Downloads\ferrocut.exe` and the default `Downloads\Ferrocut`), Windows resolved the folder path through `PATHEXT` and started the program again. Files and folders are now opened through the Windows shell (`SHOpenFolderAndSelectItems` / `ShellExecuteEx` with an item ID list built from the exact path), so this mix-up can't happen.
- "Show in folder" now opens Explorer with the downloaded file **selected** instead of only opening the parent folder.
- Opening files no longer starts a hidden PowerShell process. It's faster and works when PowerShell is restricted by policy.
- Paths with the `\\?\` prefix are converted to normal paths before they're handed to the shell.
- Link preview could get stuck on the loading skeleton (and keep redrawing at 30 fps) when a site reported a thumbnail URL that the safety filter rejects.
- Editor frame previews of portrait videos (Shorts, TikTok, Reels) were stretched to 16:9. They're now shown at their real aspect ratio.
- Thumbnails with a different aspect ratio (for example YouTube's 4:3 images with black bars) were distorted in the preview card. They're now cropped to fill the card.
- Tool processes that finished just before their timeout were reported as "timed out" and their results were discarded. Only a process that the watchdog actually stops counts as a timeout now.
- If waiting on a finished process failed, the cancel slot wasn't cleared.
- Retrying a job showed the countermeasure badge from the previous attempt until the new run reported one.
- The cut timeline could freeze the app when a site reported an absurdly large duration. The ruler now scales its step with the length, draws at most 64 ticks, and computes tick positions by index, so they no longer drift.
- The installer showed "checksum did not match, file deleted" for unrelated errors, such as an asset missing from the checksum list. That message now appears only for a real checksum mismatch.
- The archive size guard counted bytes that the writer hadn't accepted yet, which could stop large FFmpeg archives too early.
- A failed theme export showed the "not a valid theme" import error. It now has its own message in all five languages.

### Performance

- **Link previews load noticeably faster.** Metadata probes on the *Standard* shield no longer wait 0.5 s between requests (`--sleep-requests`), which saved several seconds per YouTube link. Downloads and the *Strong* shield still use full pacing.
- **Faster startup.** The tool check (yt-dlp version, impersonation support, FFmpeg and ffprobe versions) now runs in parallel instead of one process after another. Link previews can start sooner.
- Thumbnails: the smallest sharp image is fetched instead of the site's full-size default (for example YouTube `hqdefault.jpg` instead of `maxresdefault.webp`), with automatic fallback to the full-size image. Images are decoded at 640 px with a faster downscaler.
- Editor frame previews: FFmpeg skips audio, subtitle and data streams and uses the fastest PNG compression, so start and end frames appear faster while you scrub.
- The queue no longer reads file sizes from disk on every frame. They're read once when a job finishes.
- The download page no longer deep-copies all media metadata (formats, headers) on every frame.
- yt-dlp and ffprobe JSON is parsed without copying the formats and streams arrays.
- The stderr tail buffer uses a ring buffer instead of shifting a vector on every line.

### Changed

- The `open` crate is now only used on Linux and macOS. Windows uses the native shell API.
- macOS: "Show in folder" uses `open -R` to select the file in Finder.

## 1.0.0

- Initial release.
