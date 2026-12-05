use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadMode {
    Video,
    Audio,
    Music,
}

impl DownloadMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Video => "Download Videos",
            Self::Audio => "Download Audio",
            Self::Music => "Download Music",
        }
    }

    pub fn noun(self) -> &'static str {
        match self {
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Music => "music",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Video,
    Short,
    LiveStream,
    Music,
}

impl MediaKind {
    pub fn badge(self) -> &'static str {
        match self {
            Self::Video => "YouTube Video",
            Self::Short => "YouTube Short",
            Self::LiveStream => "Live Stream",
            Self::Music => "YouTube Music",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PlayingTab {
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone)]
pub struct VideoStreamOption {
    pub label: String,
    pub url: String,
    pub height: u32,
    pub ext: String,
    pub has_audio: bool,
    pub content_length: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct AudioStreamOption {
    pub label: String,
    pub url: String,
    pub bitrate_kbps: u32,
    pub ext: String,
    pub content_length: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct MediaInfo {
    pub url: String,
    pub title: String,
    pub channel: String,
    pub duration_display: String,
    pub kind: MediaKind,
    pub max_video_height: Option<u32>,
    pub max_audio_kbps: Option<u32>,
    pub video_streams: Vec<VideoStreamOption>,
    pub audio_streams: Vec<AudioStreamOption>,
}

#[derive(Debug, Clone)]
pub struct DownloadProgress {
    pub percent: f64,
    pub speed: String,
    pub eta: String,
    pub downloaded: String,
    pub total: String,
    pub stage: String,
}

impl Default for DownloadProgress {
    fn default() -> Self {
        Self {
            percent: 0.0,
            speed: "Connecting...".into(),
            eta: "Calculating...".into(),
            downloaded: "0 B".into(),
            total: "...".into(),
            stage: "Connecting to stream...".into(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum BackendEvent {
    PlayingUpdated(Option<PlayingTab>),
    MetadataReady(Result<MediaInfo, String>),
    DownloadTick(DownloadProgress),
    DownloadFinished(Result<PathBuf, String>),
}
