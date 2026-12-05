# yt-cli (Rust)

An ultra-lightweight, zero-lag terminal UI for downloading YouTube videos, audio, and music. **Users do not need Rust, `yt-dlp`, or `ffmpeg` installed** — GitHub Actions builds the native binaries, and `yt-cli` automatically downloads standalone `yt-dlp` and `ffmpeg` into its own local folder on first launch.

## Run From a GitHub Link (Zero Installs)

Once you publish a release on your GitHub repo and update `YOUR_USER/YOUR_REPO` inside `install.ps1` and `install.sh`:

**Windows (PowerShell):**
```powershell
irm https://raw.githubusercontent.com/YOUR_USER/YOUR_REPO/main/install.ps1 | iex
```

**macOS / Linux:**
```bash
curl -fsSL https://raw.githubusercontent.com/YOUR_USER/YOUR_REPO/main/install.sh | sh
```

The script downloads the pre-built native `yt-cli` binary and starts it immediately. On first run, `yt-cli` automatically fetches standalone `yt-dlp` and `ffmpeg` into `%LOCALAPPDATA%\yt-cli\bin` (Windows) or `~/.local/share/yt-cli/bin` (Linux/macOS), so every future launch is instant.

## Publishing Your Own GitHub Release

1. Push this folder to a GitHub repository.
2. Replace `YOUR_USER/YOUR_REPO` in `install.ps1` and `install.sh`.
3. Tag and push a release (or trigger **Actions → Release yt-cli → Run workflow**):
   ```bash
   git tag v0.1.0
   git push origin v0.1.0
   ```
   GitHub Actions automatically compiles Windows, Linux, and macOS binaries and attaches them to the release.

## Enabling "Currently Playing" Browser Detection

- **macOS**: Works automatically with Google Chrome (AppleScript).
- **Linux**: Works automatically with `playerctl`, or via Chrome Remote Debugging below.
- **Windows (and Chrome/Edge/Brave)**: Launch your browser with remote debugging enabled so `yt-cli` can read open YouTube tabs locally:
  ```powershell
  chrome.exe --remote-debugging-port=9222
  ```

## Project Structure

```text
yt-cli/
├── .github/workflows/release.yml   # Auto-builds Windows/Linux/macOS binaries on GitHub
├── install.ps1                     # One-line Windows runner
├── install.sh                      # One-line macOS/Linux runner
├── Cargo.toml
├── README.md
└── src/
    ├── main.rs        # Terminal setup, mouse/paste capture, async event loop
    ├── deps.rs        # Auto-downloads standalone yt-dlp & ffmpeg on first launch
    ├── models.rs      # Shared data structures & state enums
    ├── app.rs         # Screen state machine, keyboard & mouse hit-testing
    ├── ui.rs          # Ratatui screens & clickable layout regions
    ├── detector.rs    # Browser tab / currently playing detector
    └── downloader.rs  # yt-dlp metadata fetcher & streaming progress parser
```
