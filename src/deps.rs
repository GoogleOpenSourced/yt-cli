use std::path::{Path, PathBuf};
use std::process::Stdio;

use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;

use crate::models::{BackendEvent, ToolPaths};

pub fn managed_bin_dir() -> PathBuf {
    dirs::data_local_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("yt-cli")
        .join("bin")
}

fn exe_name(base: &str) -> String {
    if cfg!(windows) {
        format!("{base}.exe")
    } else {
        base.to_string()
    }
}

async fn command_exists(program: &str, arg: &str) -> bool {
    Command::new(program)
        .arg(arg)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Ensures both `yt-dlp` and `ffmpeg` are ready, downloading standalone binaries
/// into the app's local data directory on first run if they aren't already installed.
pub async fn ensure_tools(tx: &UnboundedSender<BackendEvent>) -> Result<ToolPaths, String> {
    let bin_dir = managed_bin_dir();
    tokio::fs::create_dir_all(&bin_dir)
        .await
        .map_err(|e| format!("Could not create tool directory: {e}"))?;

    let managed_ytdlp = bin_dir.join(exe_name("yt-dlp"));
    let managed_ffmpeg = bin_dir.join(exe_name("ffmpeg"));

    // 1. Resolve or download yt-dlp
    let yt_dlp_path = if managed_ytdlp.exists() {
        managed_ytdlp.clone()
    } else if command_exists("yt-dlp", "--version").await {
        PathBuf::from("yt-dlp")
    } else {
        let _ = tx.send(BackendEvent::SetupStatus(
            "Downloading yt-dlp (first run only)...".into(),
        ));
        download_yt_dlp(&managed_ytdlp).await?;
        managed_ytdlp.clone()
    };

    // 2. Resolve or download ffmpeg
    let ffmpeg_dir = if managed_ffmpeg.exists() {
        Some(bin_dir.clone())
    } else if command_exists("ffmpeg", "-version").await {
        None // yt-dlp will use system PATH ffmpeg
    } else {
        let _ = tx.send(BackendEvent::SetupStatus(
            "Downloading ffmpeg (first run only, ~40-90 MB)...".into(),
        ));
        download_ffmpeg(&bin_dir).await?;
        Some(bin_dir.clone())
    };

    Ok(ToolPaths {
        yt_dlp: yt_dlp_path,
        ffmpeg_dir,
    })
}

async fn curl_download(url: &str, dest: &Path) -> Result<(), String> {
    let curl_bin = if cfg!(windows) { "curl.exe" } else { "curl" };
    let status = Command::new(curl_bin)
        .args([
            "-fsSL",
            "--retry",
            "2",
            url,
            "-o",
            &dest.to_string_lossy(),
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .status()
        .await
        .map_err(|e| format!("Failed to run {curl_bin}: {e}"))?;

    if !status.success() {
        return Err(format!("Download failed from {url}"));
    }
    Ok(())
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = std::fs::metadata(path)
        .map_err(|e| format!("Failed reading permissions: {e}"))?
        .permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(path, perms)
        .map_err(|e| format!("Failed setting executable permission: {e}"))?;
    Ok(())
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> Result<(), String> {
    Ok(())
}

async fn download_yt_dlp(dest: &Path) -> Result<(), String> {
    let url = if cfg!(target_os = "windows") {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe"
    } else if cfg!(target_os = "macos") {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos"
    } else if cfg!(target_arch = "aarch64") {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux_aarch64"
    } else {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux"
    };

    curl_download(url, dest).await?;
    make_executable(dest)?;
    Ok(())
}

async fn download_ffmpeg(bin_dir: &Path) -> Result<(), String> {
    let tmp_dir = bin_dir.join("_tmp_ffmpeg");
    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
    tokio::fs::create_dir_all(&tmp_dir)
        .await
        .map_err(|e| format!("Could not create temp dir for ffmpeg: {e}"))?;

    let result = if cfg!(target_os = "windows") {
        let archive = tmp_dir.join("ffmpeg.zip");
        curl_download(
            "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip",
            &archive,
        )
        .await?;
        extract_archive(&archive, &tmp_dir).await?;
        move_named_binaries(&tmp_dir, bin_dir, &["ffmpeg.exe", "ffprobe.exe"])
    } else if cfg!(target_os = "macos") {
        let ff_zip = tmp_dir.join("ffmpeg.zip");
        curl_download("https://evermeet.cx/ffmpeg/getrelease/zip", &ff_zip).await?;
        extract_archive(&ff_zip, &tmp_dir).await?;

        let fp_zip = tmp_dir.join("ffprobe.zip");
        let _ = curl_download("https://evermeet.cx/ffmpeg/getrelease/ffprobe/zip", &fp_zip).await;
        if fp_zip.exists() {
            let _ = extract_archive(&fp_zip, &tmp_dir).await;
        }
        move_named_binaries(&tmp_dir, bin_dir, &["ffmpeg", "ffprobe"])
    } else {
        let url = if cfg!(target_arch = "aarch64") {
            "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-linuxarm64-gpl.tar.xz"
        } else {
            "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-linux64-gpl.tar.xz"
        };
        let archive = tmp_dir.join("ffmpeg.tar.xz");
        curl_download(url, &archive).await?;
        extract_archive(&archive, &tmp_dir).await?;
        move_named_binaries(&tmp_dir, bin_dir, &["ffmpeg", "ffprobe"])
    };

    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
    result
}

async fn extract_archive(archive: &Path, dest_dir: &Path) -> Result<(), String> {
    let tar_bin = if cfg!(windows) { "tar.exe" } else { "tar" };
    let status = Command::new(tar_bin)
        .args([
            "-xf",
            &archive.to_string_lossy(),
            "-C",
            &dest_dir.to_string_lossy(),
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await;

    if let Ok(s) = status {
        if s.success() {
            return Ok(());
        }
    }

    // Fallback for macOS/Linux zip if tar doesn't support zip
    #[cfg(unix)]
    {
        let unzip_status = Command::new("unzip")
            .args([
                "-qo",
                &archive.to_string_lossy(),
                "-d",
                &dest_dir.to_string_lossy(),
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;
        if let Ok(s) = unzip_status {
            if s.success() {
                return Ok(());
            }
        }
    }

    // Fallback for Windows PowerShell Expand-Archive
    #[cfg(windows)]
    {
        let ps_cmd = format!(
            "Expand-Archive -Force -Path '{}' -DestinationPath '{}'",
            archive.to_string_lossy(),
            dest_dir.to_string_lossy()
        );
        let ps_status = Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps_cmd])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;
        if let Ok(s) = ps_status {
            if s.success() {
                return Ok(());
            }
        }
    }

    Err("Failed to extract ffmpeg archive.".into())
}

fn move_named_binaries(search_root: &Path, bin_dir: &Path, names: &[&str]) -> Result<(), String> {
    let mut found_ffmpeg = false;
    let mut stack = vec![search_root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if let Some(fname) = path.file_name().and_then(|n| n.to_str()) {
                if names.contains(&fname) {
                    let target = bin_dir.join(fname);
                    std::fs::copy(&path, &target)
                        .map_err(|e| format!("Failed copying {fname}: {e}"))?;
                    make_executable(&target)?;
                    if fname.starts_with("ffmpeg") {
                        found_ffmpeg = true;
                    }
                }
            }
        }
    }

    if !found_ffmpeg {
        return Err("Extracted archive did not contain ffmpeg binary.".into());
    }
    Ok(())
}
