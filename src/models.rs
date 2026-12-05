use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct ToolPaths {
    pub yt_dlp: PathBuf,
    pub ffmpeg_dir: Option<PathBuf>,
}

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
pub struct VideoQualityOption {
    pub label: String,
    pub height: Option<u32>, // None means best available (Max)
}

#[derive(Debug, Clone)]
pub struct AudioQualityOption {
    pub label: String,
    pub abr: Option<u32>, // None means best available
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioCodec {
    Mp3,
    M4a,
    Opus,
    Flac,
}

impl AudioCodec {
    pub const ALL: [AudioCodec; 4] = [
        AudioCodec::Mp3,
        AudioCodec::M4a,
        AudioCodec::Opus,
        AudioCodec::Flac,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Mp3 => "MP3 (Universal)",
            Self::M4a => "M4A / AAC (High Compatibility)",
            Self::Opus => "OPUS (Smallest / Native YT)",
            Self::Flac => "FLAC (Lossless)",
        }
    }

    pub fn yt_dlp_arg(self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::M4a => "m4a",
            Self::Opus => "opus",
            Self::Flac => "flac",
        }
    }
}

#[derive(Debug, Clone)]
pub struct MediaInfo {
    pub url: String,
    pub title: String,
    pub channel: String,
    pub duration_display: String,
    pub kind: MediaKind,
    pub max_video_height: Option<u32>,
    pub max_audio_abr: Option<u32>,
    pub video_qualities: Vec<VideoQualityOption>,
    pub audio_qualities: Vec<AudioQualityOption>,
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
            speed: "Calculating...".into(),
            eta: "Calculating...".into(),
            downloaded: "0 B".into(),
            total: "...".into(),
            stage: "Starting yt-dlp...".into(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum BackendEvent {
    SetupStatus(String),
    ToolsReady(Result<ToolPaths, String>),
    PlayingUpdated(Option<PlayingTab>),
    MetadataReady(Result<MediaInfo, String>),
    DownloadTick(DownloadProgress),
    DownloadFinished(Result<PathBuf, String>),
}
