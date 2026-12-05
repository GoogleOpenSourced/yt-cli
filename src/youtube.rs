use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Instant;

use reqwest::Client;
use serde::Deserialize;
use serde_json::json;
use tokio::fs::File;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;

use crate::models::{
    AudioStreamOption, BackendEvent, DownloadMode, DownloadProgress, MediaInfo, MediaKind,
    VideoStreamOption,
};

#[derive(Debug, Deserialize)]
struct PlayerResponse {
    #[serde(rename = "playabilityStatus")]
    playability_status: Option<PlayabilityStatus>,
    #[serde(rename = "videoDetails")]
    video_details: Option<VideoDetails>,
    #[serde(rename = "streamingData")]
    streaming_data: Option<StreamingData>,
}

#[derive(Debug, Deserialize)]
struct PlayabilityStatus {
    status: Option<String>,
    reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct VideoDetails {
    title: Option<String>,
    author: Option<String>,
    #[serde(rename = "lengthSeconds")]
    length_seconds: Option<String>,
    #[serde(rename = "isLiveContent")]
    is_live_content: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct StreamingData {
    #[serde(default)]
    formats: Vec<RawFormat>,
    #[serde(rename = "adaptiveFormats", default)]
    adaptive_formats: Vec<RawFormat>,
}

#[derive(Debug, Deserialize)]
struct RawFormat {
    url: Option<String>,
    #[serde(rename = "mimeType")]
    mime_type: Option<String>,
    bitrate: Option<u64>,
    width: Option<u32>,
    height: Option<u32>,
    #[serde(rename = "contentLength")]
    content_length: Option<String>,
    #[serde(rename = "audioQuality")]
    audio_quality: Option<String>,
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

pub fn extract_video_id(input: &str) -> Option<String> {
    let trimmed = input.trim();

    // Direct 11-character ID
    if trimmed.len() == 11
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Some(trimmed.to_string());
    }

    // ?v=ID or &v=ID
    if let Some(pos) = trimmed.find("v=") {
        let rest = &trimmed[pos + 2..];
        let id: String = rest
            .chars()
            .take_while(|&c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            .collect();
        if id.len() == 11 {
            return Some(id);
        }
    }

    // /shorts/ID, /live/ID, /embed/ID, youtu.be/ID
    for marker in ["youtu.be/", "/shorts/", "/live/", "/embed/", "/v/"] {
        if let Some(pos) = trimmed.find(marker) {
            let rest = &trimmed[pos + marker.len()..];
            let id: String = rest
                .chars()
                .take_while(|&c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                .collect();
            if id.len() == 11 {
                return Some(id);
            }
        }
    }

    None
}

fn format_duration(seconds_str: Option<&str>, is_live: bool) -> String {
    if is_live {
        return "LIVE".into();
    }
    let total = match seconds_str.and_then(|s| s.parse::<u64>().ok()) {
        Some(s) if s > 0 => s,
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

fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn format_eta(secs: u64) -> String {
    let m = secs / 60;
    let s = secs % 60;
    if m >= 60 {
        format!("{}:{:02}:{:02}", m / 60, m % 60, s)
    } else {
        format!("{m:02}:{s:02}")
    }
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

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "youtube_download".into()
    } else {
        trimmed.chars().take(120).collect()
    }
}

fn build_client() -> Result<Client, String> {
    Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| format!("Failed initializing HTTP client: {e}"))
}

async fn query_innertube(client: &Client, video_id: &str) -> Result<PlayerResponse, String> {
    let clients = [
        (
            "ANDROID_VR",
            "com.google.android.apps.youtube.vr.oculus/1.60.19 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
            json!({
                "client": {
                    "clientName": "ANDROID_VR",
                    "clientVersion": "1.60.19",
                    "deviceMake": "Oculus",
                    "deviceModel": "Quest 3",
                    "osName": "Android",
                    "osVersion": "12L",
                    "androidSdkVersion": 32,
                    "hl": "en",
                    "gl": "US"
                }
            }),
        ),
        (
            "IOS",
            "com.google.ios.youtube/19.29.1 (iPhone16,2; U; CPU iOS 17_5_1 like Mac OS X;)",
            json!({
                "client": {
                    "clientName": "IOS",
                    "clientVersion": "19.29.1",
                    "deviceMake": "Apple",
                    "deviceModel": "iPhone16,2",
                    "osName": "iPhone",
                    "osVersion": "17.5.1.21F90",
                    "hl": "en",
                    "gl": "US"
                }
            }),
        ),
        (
            "ANDROID",
            "com.google.android.youtube/19.29.37 (Linux; U; Android 14) gzip",
            json!({
                "client": {
                    "clientName": "ANDROID",
                    "clientVersion": "19.29.37",
                    "androidSdkVersion": 34,
                    "hl": "en",
                    "gl": "US"
                }
            }),
        ),
    ];

    let mut last_err = "Could not fetch playable streams from YouTube.".to_string();

    for (_name, ua, context) in clients {
        let body = json!({
            "videoId": video_id,
            "context": context,
            "contentCheckOk": true,
            "racyCheckOk": true
        });

        let resp = match client
            .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
            .header("User-Agent", ua)
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                last_err = format!("Network error: {e}");
                continue;
            }
        };

        if !resp.status().is_success() {
            last_err = format!("YouTube returned HTTP {}", resp.status());
            continue;
        }

        let parsed: PlayerResponse = match resp.json().await {
            Ok(p) => p,
            Err(e) => {
                last_err = format!("Failed parsing YouTube response: {e}");
                continue;
            }
        };

        let playable = parsed
            .playability_status
            .as_ref()
            .and_then(|s| s.status.as_deref())
            == Some("OK");

        let has_urls = parsed.streaming_data.as_ref().is_some_and(|sd| {
            sd.formats.iter().any(|f| f.url.is_some())
                || sd.adaptive_formats.iter().any(|f| f.url.is_some())
        });

        if playable && has_urls {
            return Ok(parsed);
        }

        if let Some(reason) = parsed
            .playability_status
            .and_then(|s| s.reason)
        {
            last_err = reason;
        }
    }

    Err(last_err)
}

/// Pure-Rust metadata & direct stream fetcher (zero external binaries required).
pub async fn fetch_metadata(url: String) -> Result<MediaInfo, String> {
    let video_id = extract_video_id(&url)
        .ok_or_else(|| "Could not find a valid YouTube video ID in that link.".to_string())?;

    let client = build_client()?;
    let resp = query_innertube(&client, &video_id).await?;

    let details = resp.video_details.ok_or("Missing video details in response.")?;
    let streaming = resp.streaming_data.ok_or("No downloadable streams found.")?;

    let is_live = details.is_live_content.unwrap_or(false) || url.contains("/live/");
    let kind = if is_live {
        MediaKind::LiveStream
    } else if url.contains("music.youtube.com") {
        MediaKind::Music
    } else if url.contains("/shorts/") {
        MediaKind::Short
    } else {
        MediaKind::Video
    };

    // Map key: (height, is_muxed) -> best VideoStreamOption
    let mut video_map: BTreeMap<(u32, bool), (u64, VideoStreamOption)> = BTreeMap::new();
    // Map key: bitrate_kbps -> best AudioStreamOption
    let mut audio_map: BTreeMap<u32, AudioStreamOption> = BTreeMap::new();

    // 1. Progressive muxed streams (single-file MP4 with video + audio already combined)
    for f in streaming.formats {
        let Some(stream_url) = f.url else { continue };
        let mime = f.mime_type.unwrap_or_default();
        if !mime.starts_with("video/") {
            continue;
        }
        let height = f.height.or(f.width).unwrap_or(360);
        let ext = if mime.contains("webm") { "webm" } else { "mp4" };
        let content_length = f.content_length.and_then(|s| s.parse::<u64>().ok());
        let bitrate = f.bitrate.unwrap_or(0);
        let size_note = content_length
            .map(|b| format!(" · {}", format_bytes(b)))
            .unwrap_or_default();

        let opt = VideoStreamOption {
            label: format!(
                "{height}p ({}) [Single {}]{size_note}",
                height_tag(height),
                ext.to_uppercase()
            ),
            url: stream_url,
            height,
            ext: ext.into(),
            has_audio: true,
            content_length,
        };

        let key = (height, true);
        let replace = video_map
            .get(&key)
            .map(|(old_br, old_opt)| (ext == "mp4" && old_opt.ext != "mp4") || bitrate > *old_br)
            .unwrap_or(true);
        if replace {
            video_map.insert(key, (bitrate, opt));
        }
    }

    // 2. Adaptive streams (high-res video-only + pure audio streams)
    for f in streaming.adaptive_formats {
        let Some(stream_url) = f.url else { continue };
        let mime = f.mime_type.unwrap_or_default();
        let content_length = f.content_length.and_then(|s| s.parse::<u64>().ok());
        let bitrate = f.bitrate.unwrap_or(0);

        if mime.starts_with("video/") {
            let Some(height) = f.height else { continue };
            if height < 144 {
                continue;
            }
            let ext = if mime.contains("mp4") { "mp4" } else { "webm" };
            let size_note = content_length
                .map(|b| format!(" · {}", format_bytes(b)))
                .unwrap_or_default();
            let opt = VideoStreamOption {
                label: format!(
                    "{height}p ({}) [{}]{size_note}",
                    height_tag(height),
                    ext.to_uppercase()
                ),
                url: stream_url,
                height,
                ext: ext.into(),
                has_audio: false,
                content_length,
            };

            let key = (height, false);
            let replace = video_map
                .get(&key)
                .map(|(old_br, old_opt)| (ext == "mp4" && old_opt.ext != "mp4") || bitrate > *old_br)
                .unwrap_or(true);
            if replace {
                video_map.insert(key, (bitrate, opt));
            }
        } else if mime.starts_with("audio/") || f.audio_quality.is_some() {
            let kbps = ((bitrate / 1000) as u32).max(32);
            let ext = if mime.contains("mp4") { "m4a" } else { "webm" };
            let size_note = content_length
                .map(|b| format!(" · {}", format_bytes(b)))
                .unwrap_or_default();
            let opt = AudioStreamOption {
                label: format!("~{kbps} kbps ({}){size_note}", ext.to_uppercase()),
                url: stream_url,
                bitrate_kbps: kbps,
                ext: ext.into(),
                content_length,
            };

            let replace = audio_map
                .get(&kbps)
                .map(|old| ext == "m4a" && old.ext != "m4a")
                .unwrap_or(true);
            if replace {
                audio_map.insert(kbps, opt);
            }
        }
    }

    let mut video_streams: Vec<VideoStreamOption> =
        video_map.into_values().rev().map(|(_, v)| v).collect();
    if let Some(first) = video_streams.first_mut() {
        first.label = format!("Max — {}", first.label);
    }

    let mut audio_streams: Vec<AudioStreamOption> = audio_map.into_values().rev().collect();
    if let Some(first) = audio_streams.first_mut() {
        first.label = format!("Best — {}", first.label);
    }

    let max_video_height = video_streams.first().map(|v| v.height);
    let max_audio_kbps = audio_streams.first().map(|a| a.bitrate_kbps);

    if video_streams.is_empty() && audio_streams.is_empty() {
        return Err("No direct stream URLs were available for this video.".into());
    }

    Ok(MediaInfo {
        url,
        title: details.title.unwrap_or_else(|| "Untitled Video".into()),
        channel: details.author.unwrap_or_else(|| "Unknown Channel".into()),
        duration_display: format_duration(details.length_seconds.as_deref(), is_live),
        kind,
        max_video_height,
        max_audio_kbps,
        video_streams,
        audio_streams,
    })
}

async fn stream_url_to_file(
    client: &Client,
    url: &str,
    dest: &Path,
    stage: &str,
    pct_start: f64,
    pct_span: f64,
    expected_len: Option<u64>,
    tx: &UnboundedSender<BackendEvent>,
) -> Result<(), String> {
    let mut resp = client
        .get(url)
        .header(
            "User-Agent",
            "com.google.android.apps.youtube.vr.oculus/1.60.19 (Linux; U; Android 12L) gzip",
        )
        .send()
        .await
        .map_err(|e| format!("Download request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Stream server returned HTTP {}", resp.status()));
    }

    let total = resp.content_length().or(expected_len);
    let mut file = File::create(dest)
        .await
        .map_err(|e| format!("Could not create file {}: {e}", dest.display()))?;

    let started = Instant::now();
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now();

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Error while downloading stream: {e}"))?
    {
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("Disk write error: {e}"))?;
        downloaded += chunk.len() as u64;

        if last_emit.elapsed().as_millis() >= 100 || Some(downloaded) == total {
            last_emit = Instant::now();
            let elapsed = started.elapsed().as_secs_f64().max(0.05);
            let bps = downloaded as f64 / elapsed;
            let speed = format!("{}/s", format_bytes(bps as u64));

            let (frac, eta_str, total_str) = match total {
                Some(t) if t > 0 => {
                    let f = (downloaded as f64 / t as f64).clamp(0.0, 1.0);
                    let rem = t.saturating_sub(downloaded) as f64;
                    let eta_secs = if bps > 1.0 { (rem / bps) as u64 } else { 0 };
                    (f, format_eta(eta_secs), format_bytes(t))
                }
                _ => (0.5, "...".into(), "...".into()),
            };

            let _ = tx.send(BackendEvent::DownloadTick(DownloadProgress {
                percent: (pct_start + frac * pct_span).clamp(0.0, 100.0),
                speed,
                eta: eta_str,
                downloaded: format_bytes(downloaded),
                total: total_str,
                stage: stage.to_string(),
            }));
        }
    }

    file.flush()
        .await
        .map_err(|e| format!("Failed flushing file: {e}"))?;
    Ok(())
}

async fn try_fast_remux(video: &Path, audio: &Path, output: &Path) -> bool {
    let status = Command::new("ffmpeg")
        .args([
            "-y",
            "-i",
            &video.to_string_lossy(),
            "-i",
            &audio.to_string_lossy(),
            "-c",
            "copy",
            &output.to_string_lossy(),
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await;

    matches!(status, Ok(s) if s.success())
}

/// Pure-Rust downloader saving directly into the user's Downloads folder.
pub async fn run_download(
    title: String,
    mode: DownloadMode,
    video_opt: Option<VideoStreamOption>,
    audio_opt: Option<AudioStreamOption>,
    tx: UnboundedSender<BackendEvent>,
) {
    let dest_dir = downloads_dir();
    if let Err(e) = tokio::fs::create_dir_all(&dest_dir).await {
        let _ = tx.send(BackendEvent::DownloadFinished(Err(format!(
            "Failed to access Downloads folder: {e}"
        ))));
        return;
    }

    let client = match build_client() {
        Ok(c) => c,
        Err(e) => {
            let _ = tx.send(BackendEvent::DownloadFinished(Err(e)));
            return;
        }
    };

    let base_name = sanitize_filename(&title);

    match mode {
        DownloadMode::Audio | DownloadMode::Music => {
            let Some(audio) = audio_opt else {
                let _ = tx.send(BackendEvent::DownloadFinished(Err(
                    "No audio stream selected.".into(),
                )));
                return;
            };
            let out_path = dest_dir.join(format!("{base_name}.{}", audio.ext));
            match stream_url_to_file(
                &client,
                &audio.url,
                &out_path,
                "Downloading audio stream...",
                0.0,
                100.0,
                audio.content_length,
                &tx,
            )
            .await
            {
                Ok(()) => {
                    let _ = tx.send(BackendEvent::DownloadFinished(Ok(out_path)));
                }
                Err(e) => {
                    let _ = tx.send(BackendEvent::DownloadFinished(Err(e)));
                }
            }
        }
        DownloadMode::Video => {
            let Some(video) = video_opt else {
                let _ = tx.send(BackendEvent::DownloadFinished(Err(
                    "No video stream selected.".into(),
                )));
                return;
            };

            // Muxed single-file stream (zero ffmpeg needed)
            if video.has_audio || audio_opt.is_none() {
                let out_path = dest_dir.join(format!("{base_name}.{}", video.ext));
                match stream_url_to_file(
                    &client,
                    &video.url,
                    &out_path,
                    "Downloading video...",
                    0.0,
                    100.0,
                    video.content_length,
                    &tx,
                )
                .await
                {
                    Ok(()) => {
                        let _ = tx.send(BackendEvent::DownloadFinished(Ok(out_path)));
                    }
                    Err(e) => {
                        let _ = tx.send(BackendEvent::DownloadFinished(Err(e)));
                    }
                }
                return;
            }

            // High-res adaptive stream: download video (0-80%) + audio (80-100%)
            let audio = audio_opt.unwrap();
            let v_tmp = dest_dir.join(format!("{base_name}_video.{}", video.ext));
            let a_tmp = dest_dir.join(format!("{base_name}_audio.{}", audio.ext));

            if let Err(e) = stream_url_to_file(
                &client,
                &video.url,
                &v_tmp,
                "Downloading high-res video stream...",
                0.0,
                80.0,
                video.content_length,
                &tx,
            )
            .await
            {
                let _ = tx.send(BackendEvent::DownloadFinished(Err(e)));
                return;
            }

            if let Err(e) = stream_url_to_file(
                &client,
                &audio.url,
                &a_tmp,
                "Downloading audio track...",
                80.0,
                19.0,
                audio.content_length,
                &tx,
            )
            .await
            {
                let _ = tx.send(BackendEvent::DownloadFinished(Err(e)));
                return;
            }

            // If ffmpeg happens to be installed on PATH, remux cleanly in <1s; otherwise keep files
            let merged_path = dest_dir.join(format!("{base_name}.mp4"));
            if try_fast_remux(&v_tmp, &a_tmp, &merged_path).await {
                let _ = tokio::fs::remove_file(&v_tmp).await;
                let _ = tokio::fs::remove_file(&a_tmp).await;
                let _ = tx.send(BackendEvent::DownloadFinished(Ok(merged_path)));
            } else {
                let _ = tx.send(BackendEvent::DownloadFinished(Ok(v_tmp)));
            }
        }
    }
}
