# yt-cli (Pure Rust · Zero Dependencies)

A tiny (~4 MB), zero-lag terminal UI for downloading YouTube videos, audio, and music. **No `yt-dlp`, no `ffmpeg`, no Python, and no Rust required** — it talks directly to YouTube's stream API in pure Rust and streams straight to your Downloads folder.

## One-Command Run From GitHub

**Windows (PowerShell):**
```powershell
irm https://raw.githubusercontent.com/GoogleOpenSourced/yt-cli/main/install.ps1 | iex
```

**macOS / Linux / Termux:**
```bash
curl -fsSL https://raw.githubusercontent.com/GoogleOpenSourced/yt-cli/main/install.sh | sh
```

## Features

- **Tiny Single Binary (~4 MB):** Instant startup, zero first-run tool downloads, runs smoothly on low-end PCs and Termux.
- **Numbered & Clickable UI:** Click any option or press `1`, `2`, `3` / arrow keys.
- **Currently Playing Detection:** Reads open YouTube browser tabs (`--remote-debugging-port=9222` on Chrome/Edge/Brave, AppleScript on macOS, `playerctl` on Linux).
- **Dynamic Quality Picker:** Fetches real max video quality (4K/1440p/1080p/720p) and audio bitrates directly.
- **Live Progress & ETA:** Real-time percentage gauge, MB/s speed, transferred size, and download estimate — saves directly to your **Downloads** folder.

## Project Structure

```text
yt-cli/
├── .github/workflows/release.yml   # Builds Windows, Linux, macOS, and Termux ARM64 binaries
├── install.ps1                     # One-line Windows PowerShell runner
├── install.sh                      # One-line macOS/Linux/Termux runner
├── termux-push-and-run.sh          # Creates repo, pushes, watches build, and runs yt-cli in Termux
├── Cargo.toml
└── src/
    ├── main.rs        # Terminal init, mouse/paste capture, async event loop
    ├── models.rs      # Shared data structures
    ├── app.rs         # State machine, keyboard & mouse hit-testing
    ├── ui.rs          # Ratatui screens & clickable layout regions
    ├── detector.rs    # Browser tab / currently playing detector
    └── youtube.rs     # Pure-Rust YouTube stream fetcher & direct downloader
```
