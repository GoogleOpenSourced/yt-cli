use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
#[cfg(any(target_os = "macos", target_os = "linux"))]
use tokio::process::Command;
use tokio::time::{timeout, Duration};

use crate::models::PlayingTab;

#[derive(Debug, Deserialize)]
struct CdpTab {
    #[serde(default)]
    title: String,
    #[serde(default)]
    url: String,
    #[serde(rename = "type", default)]
    tab_type: String,
}

/// Checks local browser tabs / media sessions for an active YouTube or YouTube Music video.
pub async fn detect_playing_youtube() -> Option<PlayingTab> {
    if let Some(tab) = detect_via_chrome_cdp().await {
        return Some(tab);
    }

    #[cfg(target_os = "macos")]
    if let Some(tab) = detect_via_macos_applescript().await {
        return Some(tab);
    }

    #[cfg(target_os = "linux")]
    if let Some(tab) = detect_via_linux_playerctl().await {
        return Some(tab);
    }

    None
}

fn is_youtube_media_url(url: &str) -> bool {
    url.contains("youtube.com/watch")
        || url.contains("youtube.com/shorts/")
        || url.contains("youtube.com/live/")
        || url.contains("music.youtube.com/watch")
        || url.contains("youtu.be/")
}

fn clean_title(title: &str) -> String {
    title
        .trim()
        .trim_end_matches(" - YouTube")
        .trim_end_matches(" - YouTube Music")
        .trim()
        .to_string()
}

/// Lightweight zero-dependency HTTP GET to http://127.0.0.1:9222/json
async fn detect_via_chrome_cdp() -> Option<PlayingTab> {
    let mut stream = timeout(Duration::from_millis(250), TcpStream::connect("127.0.0.1:9222"))
        .await
        .ok()?
        .ok()?;

    let req = b"GET /json HTTP/1.1\r\nHost: 127.0.0.1:9222\r\nConnection: close\r\n\r\n";
    timeout(Duration::from_millis(250), stream.write_all(req))
        .await
        .ok()?
        .ok()?;

    let mut raw = Vec::with_capacity(4096);
    timeout(Duration::from_millis(400), stream.read_to_end(&mut raw))
        .await
        .ok()?
        .ok()?;

    let text = String::from_utf8_lossy(&raw);
    let body = text.split("\r\n\r\n").nth(1)?;
    let tabs: Vec<CdpTab> = serde_json::from_str(body).ok()?;

    for tab in tabs {
        if tab.tab_type == "page" && is_youtube_media_url(&tab.url) {
            let title = clean_title(&tab.title);
            return Some(PlayingTab {
                title: if title.is_empty() {
                    "YouTube Video".into()
                } else {
                    title
                },
                url: tab.url,
            });
        }
    }

    None
}

#[cfg(target_os = "macos")]
async fn detect_via_macos_applescript() -> Option<PlayingTab> {
    let script = r#"
tell application "System Events"
    if not (exists process "Google Chrome") then return ""
end tell
tell application "Google Chrome"
    repeat with w in windows
        repeat with t in tabs of w
            set u to URL of t
            if (u contains "youtube.com/watch") or (u contains "youtube.com/shorts/") or (u contains "music.youtube.com/watch") then
                return (title of t) & "|||" & u
            end if
        end repeat
    end repeat
end tell
return ""
"#;

    let output = timeout(
        Duration::from_millis(700),
        Command::new("osascript").arg("-e").arg(script).output(),
    )
    .await
    .ok()?
    .ok()?;

    if !output.status.success() {
        return None;
    }

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let (title, url) = stdout.split_once("|||")?;
    Some(PlayingTab {
        title: clean_title(title),
        url: url.trim().to_string(),
    })
}

#[cfg(target_os = "linux")]
async fn detect_via_linux_playerctl() -> Option<PlayingTab> {
    let url_out = timeout(
        Duration::from_millis(400),
        Command::new("playerctl")
            .args(["metadata", "xesam:url"])
            .output(),
    )
    .await
    .ok()?
    .ok()?;

    if !url_out.status.success() {
        return None;
    }

    let url = String::from_utf8_lossy(&url_out.stdout).trim().to_string();
    if !is_youtube_media_url(&url) {
        return None;
    }

    let title_out = timeout(
        Duration::from_millis(400),
        Command::new("playerctl")
            .args(["metadata", "title"])
            .output(),
    )
    .await
    .ok()
    .and_then(|r| r.ok());

    let title = title_out
        .filter(|o| o.status.success())
        .map(|o| clean_title(&String::from_utf8_lossy(&o.stdout)))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "YouTube Media".into());

    Some(PlayingTab { title, url })
}
