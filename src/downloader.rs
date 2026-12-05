use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::Stdio;

use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;

use crate::models::{
    AudioCodec, AudioQualityOption, BackendEvent, DownloadMode, DownloadProgress, MediaInfo,
    MediaKind, ToolPaths, VideoQualityOption,
};

#[derive(Debug, Deserialize)]
struct YtDlpFormat {
    height: Option<u32>,
    vcodec: Option<String>,
    acodec: Option<String>,
    abr: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct YtDlpMetadata {
    title: Option<String>,
    uploader: Option<String>,
    channel: Option<String>,
    duration: Option<f64>,
    is_live: Option<bool>,
    live_status: Option<String>,
    #[serde(default)]
    formats: Vec<YtDlpFormat>,
}

pub fn downloads_dir() -> PathBuf {
    if let Some(home) = dirs::home_dir() {
        let termux_dl = home.join("storage").join("downloads");
        if termux_dl.is_dir() {
            return termux_dl;
        }
    }
    if let Some(dir) = dirs::download_dir() {
        return dir;
    }
    if let Some(home) = dirs::home_dir() {
        return home.join("Downloads");
    }
    PathBuf::from(".")
}

fn format_duration(seconds: Option<f64>, is_live: bool) -> String {
    if is_live {
        return "LIVE".into();
    }
    let total = match seconds {
        Some(s) if s > 0.0 => s as u64,
        _ => return "Unknown".into(),
    };
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

fn classify_media(url: &str, meta: &YtDlpMetadata) -> MediaKind {
    let is_live = meta.is_live.unwrap_or(false)
        || meta.live_status.as_deref() == Some("is_live")
        || url.contains("/live/");
    if is_live {
        return MediaKind::LiveStream;
    }
    if url.contains("music.youtube.com") {
        return MediaKind::Music;
    }
    if url.contains("/shorts/") {
        return MediaKind::Short;
    }
    MediaKind::Video
}

fn height_tag(h: u32) -> &'static str {
    match h {
        h if h >= 2160 => "4K",
        h if h >= 1440 => "2K",
        h if h >= 1080 => "FHD",
        h if h >= 720 => "HD",
        _ => "SD",
    }
}

/// Fetches real available video & audio qualities using the resolved `yt-dlp` binary.
pub async fn fetch_metadata(tools: ToolPaths, url: String) -> Result<MediaInfo, String> {
    let output = Command::new(&tools.yt_dlp)
        .args(["-J", "--no-playlist", "--no-warnings", &url])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await
        .map_err(|e| format!("Could not launch yt-dlp: {e}"))?;

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        let first_line = err.lines().next().unwrap_or("yt-dlp failed to fetch info");
        return Err(first_line.to_string());
    }

    let meta: YtDlpMetadata = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("Failed to parse yt-dlp metadata: {e}"))?;

    let kind = classify_media(&url, &meta);
    let is_live = kind == MediaKind::LiveStream;

    let mut heights = BTreeSet::new();
    let mut audio_abrs = BTreeSet::new();

    for f in &meta.formats {
        let has_video = f.vcodec.as_deref().map(|v| v != "none").unwrap_or(false);
        let has_audio = f.acodec.as_deref().map(|a| a != "none").unwrap_or(false);

        if has_video {
            if let Some(h) = f.height {
                if h >= 144 {
                    heights.insert(h);
                }
            }
        }
        if has_audio {
            if let Some(abr) = f.abr {
                let rounded = (abr.round() as u32).max(32);
                audio_abrs.insert(rounded);
            }
        }
    }

    let max_video_height = heights.iter().next_back().copied();
    let max_audio_abr = audio_abrs.iter().next_back().copied();

    let mut video_qualities = Vec::new();
    if let Some(max_h) = max_video_height {
        video_qualities.push(VideoQualityOption {
            label: format!("Max Available ({max_h}p {})", height_tag(max_h)),
            height: None,
        });
    } else {
        video_qualities.push(VideoQualityOption {
            label: "Max Available".into(),
            height: None,
        });
    }

    for &h in heights.iter().rev() {
        if Some(h) == max_video_height {
            continue;
        }
        video_qualities.push(VideoQualityOption {
            label: format!("{h}p ({})", height_tag(h)),
            height: Some(h),
        });
    }

    let mut audio_qualities = Vec::new();
    if let Some(max_a) = max_audio_abr {
        audio_qualities.push(AudioQualityOption {
            label: format!("Best Available (~{max_a} kbps)"),
            abr: None,
        });
    } else {
        audio_qualities.push(AudioQualityOption {
            label: "Best Available".into(),
            abr: None,
        });
    }

    for &abr in audio_abrs.iter().rev() {
        if Some(abr) == max_audio_abr {
            continue;
        }
        if audio_qualities.len() < 6 {
            audio_qualities.push(AudioQualityOption {
                label: format!("Up to ~{abr} kbps"),
                abr: Some(abr),
            });
        }
    }

    Ok(MediaInfo {
        url,
        title: meta.title.unwrap_or_else(|| "Untitled Video".into()),
        channel: meta
            .channel
            .or(meta.uploader)
            .unwrap_or_else(|| "Unknown Channel".into()),
        duration_display: format_duration(meta.duration, is_live),
        kind,
        max_video_height,
        max_audio_abr,
        video_qualities,
        audio_qualities,
    })
}

/// Runs `yt-dlp` with the managed `ffmpeg` location and streams progress, speed, size, and ETA.
pub async fn run_download(
    tools: ToolPaths,
    url: String,
    mode: DownloadMode,
    video_height: Option<u32>,
    audio_abr: Option<u32>,
    audio_codec: AudioCodec,
    tx: UnboundedSender<BackendEvent>,
) {
    let dest_dir = downloads_dir();
    if let Err(e) = tokio::fs::create_dir_all(&dest_dir).await {
        let _ = tx.send(BackendEvent::DownloadFinished(Err(format!(
            "Failed to access Downloads folder: {e}"
        ))));
        return;
    }

    let out_template = dest_dir
        .join("%(title)s.%(ext)s")
        .to_string_lossy()
        .to_string();

    let mut args: Vec<String> = vec![
        "--no-playlist".into(),
        "--newline".into(),
        "--progress".into(),
        "--no-warnings".into(),
        "--progress-template".into(),
        "download:YTCLI_PROG|%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s|%(progress._downloaded_bytes_str)s|%(progress._total_bytes_str)s|%(progress._total_bytes_estimate_str)s".into(),
        "--print".into(),
        "after_move:YTCLI_FILE|%(filepath)s".into(),
        "-o".into(),
        out_template,
    ];

    if let Some(ff_dir) = &tools.ffmpeg_dir {
        args.push("--ffmpeg-location".into());
        args.push(ff_dir.to_string_lossy().to_string());
    }

    match mode {
        DownloadMode::Video => {
            let v_sel = match video_height {
                Some(h) => format!("bestvideo[height<={h}]"),
                None => "bestvideo".into(),
            };
            let a_sel = match audio_abr {
                Some(a) => format!("bestaudio[abr<={a}]"),
                None => "bestaudio".into(),
            };
            args.push("-f".into());
            args.push(format!("{v_sel}+{a_sel}/bestvideo+bestaudio/best"));
            args.push("--merge-output-format".into());
            args.push("mp4".into());
        }
        DownloadMode::Audio => {
            let a_sel = match audio_abr {
                Some(a) => format!("bestaudio[abr<={a}]/bestaudio/best"),
                None => "bestaudio/best".into(),
            };
            args.push("-f".into());
            args.push(a_sel);
            args.push("-x".into());
            args.push("--audio-format".into());
            args.push(audio_codec.yt_dlp_arg().into());
            args.push("--audio-quality".into());
            args.push("0".into());
        }
        DownloadMode::Music => {
            let a_sel = match audio_abr {
                Some(a) => format!("bestaudio[abr<={a}]/bestaudio/best"),
                None => "bestaudio/best".into(),
            };
            args.push("-f".into());
            args.push(a_sel);
            args.push("-x".into());
            args.push("--audio-format".into());
            args.push(audio_codec.yt_dlp_arg().into());
            args.push("--audio-quality".into());
            args.push("0".into());
            args.push("--embed-metadata".into());
            args.push("--embed-thumbnail".into());
        }
    }

    args.push(url);

    let mut child = match Command::new(&tools.yt_dlp)
        .args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            let _ = tx.send(BackendEvent::DownloadFinished(Err(format!(
                "Could not start yt-dlp: {e}"
            ))));
            return;
        }
    };

    let stdout = match child.stdout.take() {
        Some(s) => s,
        None => {
            let _ = tx.send(BackendEvent::DownloadFinished(Err(
                "Failed to capture yt-dlp output".into(),
            )));
            return;
        }
    };

    let stderr = child.stderr.take();
    let stderr_handle = tokio::spawn(async move {
        let mut buf = String::new();
        if let Some(se) = stderr {
            let mut reader = BufReader::new(se).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                if buf.is_empty() {
                    buf = line;
                }
            }
        }
        buf
    });

    let mut reader = BufReader::new(stdout).lines();
    let mut final_path: Option<PathBuf> = None;

    while let Ok(Some(line)) = reader.next_line().await {
        if let Some(rest) = line.strip_prefix("YTCLI_PROG|") {
            let parts: Vec<&str> = rest.split('|').collect();
            if parts.len() >= 6 {
                let pct = parts[0]
                    .trim()
                    .trim_end_matches('%')
                    .parse::<f64>()
                    .unwrap_or(0.0)
                    .clamp(0.0, 100.0);

                let speed = clean_field(parts[1], "...");
                let eta = clean_field(parts[2], "...");
                let downloaded = clean_field(parts[3], "0 B");
                let total = if !is_na(parts[4]) {
                    parts[4].trim().to_string()
                } else if !is_na(parts[5]) {
                    format!("~{}", parts[5].trim())
                } else {
                    "...".into()
                };

                let stage = if pct >= 99.9 {
                    "Finalizing & merging in Downloads...".into()
                } else {
                    "Downloading...".into()
                };

                let _ = tx.send(BackendEvent::DownloadTick(DownloadProgress {
                    percent: pct,
                    speed,
                    eta,
                    downloaded,
                    total,
                    stage,
                }));
            }
        } else if let Some(path_str) = line.strip_prefix("YTCLI_FILE|") {
            final_path = Some(PathBuf::from(path_str.trim()));
        } else if line.contains("[Merger]") || line.contains("[ExtractAudio]") {
            let _ = tx.send(BackendEvent::DownloadTick(DownloadProgress {
                percent: 100.0,
                speed: "Done".into(),
                eta: "00:00".into(),
                downloaded: "100%".into(),
                total: "100%".into(),
                stage: "Merging / post-processing with ffmpeg...".into(),
            }));
        }
    }

    let status = child.wait().await;
    let first_err = stderr_handle.await.unwrap_or_default();

    match status {
        Ok(s) if s.success() => {
            let saved = final_path.unwrap_or(dest_dir);
            let _ = tx.send(BackendEvent::DownloadFinished(Ok(saved)));
        }
        Ok(_) => {
            let msg = if first_err.is_empty() {
                "yt-dlp exited with an error.".into()
            } else {
                first_err
            };
            let _ = tx.send(BackendEvent::DownloadFinished(Err(msg)));
        }
        Err(e) => {
            let _ = tx.send(BackendEvent::DownloadFinished(Err(format!(
                "Failed waiting for yt-dlp: {e}"
            ))));
        }
    }
}

fn is_na(s: &str) -> bool {
    let t = s.trim();
    t.is_empty() || t.eq_ignore_ascii_case("na") || t.eq_ignore_ascii_case("n/a") || t == "Unknown"
}

fn clean_field(s: &str, fallback: &str) -> String {
    if is_na(s) {
        fallback.to_string()
    } else {
        s.trim().to_string()
    }
}
