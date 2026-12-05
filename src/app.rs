use std::path::PathBuf;

use crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::Rect;
use tokio::sync::mpsc::UnboundedSender;

use crate::downloader;
use crate::models::{
    AudioCodec, BackendEvent, DownloadMode, DownloadProgress, MediaInfo, PlayingTab, ToolPaths,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Screen {
    SettingUp(String),
    Home,
    SourceSelect,
    Fetching,
    QualitySelect,
    Downloading,
    Complete(PathBuf),
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualityFocus {
    Primary,
    Secondary,
}

#[derive(Debug, Clone)]
pub enum ClickTarget {
    HomeMode(DownloadMode),
    SourcePaste,
    SourcePlaying,
    SourceSubmit,
    Back,
    SelectVideoQuality(usize),
    SelectAudioQuality(usize),
    SelectAudioCodec(usize),
    StartDownload,
    DownloadAnother,
    Quit,
}

#[derive(Debug, Clone)]
pub struct ClickRegion {
    pub rect: Rect,
    pub target: ClickTarget,
}

pub struct App {
    pub screen: Screen,
    pub tools: Option<ToolPaths>,
    pub mode: DownloadMode,
    pub home_index: usize,
    pub playing: Option<PlayingTab>,
    pub url_input: String,
    pub input_active: bool,
    pub media_info: Option<MediaInfo>,
    pub video_quality_idx: usize,
    pub audio_quality_idx: usize,
    pub audio_codec_idx: usize,
    pub quality_focus: QualityFocus,
    pub progress: DownloadProgress,
    pub spinner_tick: usize,
    pub status_hint: Option<String>,
    pub should_quit: bool,
    pub click_regions: Vec<ClickRegion>,
    pub tx: UnboundedSender<BackendEvent>,
}

impl App {
    pub fn new(tx: UnboundedSender<BackendEvent>) -> Self {
        Self {
            screen: Screen::SettingUp("Checking yt-dlp & ffmpeg...".into()),
            tools: None,
            mode: DownloadMode::Video,
            home_index: 0,
            playing: None,
            url_input: String::new(),
            input_active: false,
            media_info: None,
            video_quality_idx: 0,
            audio_quality_idx: 0,
            audio_codec_idx: 0,
            quality_focus: QualityFocus::Primary,
            progress: DownloadProgress::default(),
            spinner_tick: 0,
            status_hint: None,
            should_quit: false,
            click_regions: Vec::new(),
            tx,
        }
    }

    pub fn spinner_char(&self) -> &'static str {
        const FRAMES: [&str; 8] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧"];
        FRAMES[self.spinner_tick % FRAMES.len()]
    }

    pub fn on_tick(&mut self) {
        self.spinner_tick = self.spinner_tick.wrapping_add(1);
    }

    pub fn handle_backend_event(&mut self, event: BackendEvent) {
        match event {
            BackendEvent::SetupStatus(msg) => {
                if matches!(self.screen, Screen::SettingUp(_)) {
                    self.screen = Screen::SettingUp(msg);
                }
            }
            BackendEvent::ToolsReady(res) => match res {
                Ok(tools) => {
                    self.tools = Some(tools);
                    if matches!(self.screen, Screen::SettingUp(_)) {
                        self.screen = Screen::Home;
                    }
                }
                Err(err) => {
                    self.screen = Screen::Error(format!("First-run setup failed: {err}"));
                }
            },
            BackendEvent::PlayingUpdated(tab) => {
                self.playing = tab;
            }
            BackendEvent::MetadataReady(res) => {
                if self.screen != Screen::Fetching {
                    return;
                }
                match res {
                    Ok(info) => {
                        self.media_info = Some(info);
                        self.video_quality_idx = 0;
                        self.audio_quality_idx = 0;
                        self.audio_codec_idx = 0;
                        self.quality_focus = QualityFocus::Primary;
                        self.screen = Screen::QualitySelect;
                    }
                    Err(err) => {
                        self.screen = Screen::Error(err);
                    }
                }
            }
            BackendEvent::DownloadTick(prog) => {
                if self.screen == Screen::Downloading {
                    self.progress = prog;
                }
            }
            BackendEvent::DownloadFinished(res) => {
                if self.screen != Screen::Downloading {
                    return;
                }
                match res {
                    Ok(path) => {
                        self.progress.percent = 100.0;
                        self.screen = Screen::Complete(path);
                    }
                    Err(err) => {
                        self.screen = Screen::Error(err);
                    }
                }
            }
        }
    }

    pub fn handle_paste(&mut self, text: String) {
        if self.screen == Screen::SourceSelect {
            self.input_active = true;
            let cleaned = text.trim().replace(['\r', '\n'], "");
            self.url_input.push_str(&cleaned);
            self.status_hint = None;
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        if key.kind != KeyEventKind::Press {
            return;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.should_quit = true;
            return;
        }

        match &self.screen {
            Screen::SettingUp(_) => {
                if key.code == KeyCode::Char('q') {
                    self.should_quit = true;
                }
            }
            Screen::Home => self.handle_home_key(key.code),
            Screen::SourceSelect => self.handle_source_key(key.code),
            Screen::Fetching => {
                if matches!(key.code, KeyCode::Esc | KeyCode::Char('q')) {
                    self.screen = Screen::SourceSelect;
                }
            }
            Screen::QualitySelect => self.handle_quality_key(key.code),
            Screen::Downloading => {
                if key.code == KeyCode::Char('q') {
                    self.should_quit = true;
                }
            }
            Screen::Complete(_) => match key.code {
                KeyCode::Char('1') | KeyCode::Enter | KeyCode::Esc => self.reset_to_home(),
                KeyCode::Char('2') | KeyCode::Char('q') => self.should_quit = true,
                _ => {}
            },
            Screen::Error(_) => match key.code {
                KeyCode::Enter | KeyCode::Esc | KeyCode::Char('1') => {
                    if self.tools.is_some() {
                        self.reset_to_home();
                    } else {
                        self.should_quit = true;
                    }
                }
                KeyCode::Char('q') => self.should_quit = true,
                _ => {}
            },
        }
    }

    fn handle_home_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('1') => self.enter_mode(DownloadMode::Video),
            KeyCode::Char('2') => self.enter_mode(DownloadMode::Audio),
            KeyCode::Char('3') => self.enter_mode(DownloadMode::Music),
            KeyCode::Up | KeyCode::Char('k') => {
                self.home_index = self.home_index.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.home_index = (self.home_index + 1).min(2);
            }
            KeyCode::Enter => {
                let mode = match self.home_index {
                    0 => DownloadMode::Video,
                    1 => DownloadMode::Audio,
                    _ => DownloadMode::Music,
                };
                self.enter_mode(mode);
            }
            KeyCode::Char('q') | KeyCode::Esc => self.should_quit = true,
            _ => {}
        }
    }

    fn handle_source_key(&mut self, code: KeyCode) {
        if self.input_active {
            match code {
                KeyCode::Esc => {
                    self.input_active = false;
                }
                KeyCode::Enter => self.submit_pasted_url(),
                KeyCode::Backspace => {
                    self.url_input.pop();
                }
                KeyCode::Char(c) => {
                    self.url_input.push(c);
                    self.status_hint = None;
                }
                _ => {}
            }
            return;
        }

        match code {
            KeyCode::Char('1') => {
                self.input_active = true;
                self.status_hint = None;
            }
            KeyCode::Char('2') => self.use_playing_tab(),
            KeyCode::Enter => {
                if !self.url_input.trim().is_empty() {
                    self.submit_pasted_url();
                } else {
                    self.input_active = true;
                }
            }
            KeyCode::Esc => self.screen = Screen::Home,
            KeyCode::Char('q') => self.should_quit = true,
            _ => {}
        }
    }

    fn handle_quality_key(&mut self, code: KeyCode) {
        let Some(info) = &self.media_info else {
            return;
        };

        let (primary_len, secondary_len) = match self.mode {
            DownloadMode::Video => (info.video_qualities.len(), info.audio_qualities.len()),
            DownloadMode::Audio | DownloadMode::Music => {
                (info.audio_qualities.len(), AudioCodec::ALL.len())
            }
        };

        match code {
            KeyCode::Tab | KeyCode::Left | KeyCode::Right => {
                self.quality_focus = match self.quality_focus {
                    QualityFocus::Primary => QualityFocus::Secondary,
                    QualityFocus::Secondary => QualityFocus::Primary,
                };
            }
            KeyCode::Up | KeyCode::Char('k') => match (self.mode, self.quality_focus) {
                (DownloadMode::Video, QualityFocus::Primary) => {
                    self.video_quality_idx = self.video_quality_idx.saturating_sub(1);
                }
                (DownloadMode::Video, QualityFocus::Secondary)
                | (DownloadMode::Audio | DownloadMode::Music, QualityFocus::Primary) => {
                    self.audio_quality_idx = self.audio_quality_idx.saturating_sub(1);
                }
                (DownloadMode::Audio | DownloadMode::Music, QualityFocus::Secondary) => {
                    self.audio_codec_idx = self.audio_codec_idx.saturating_sub(1);
                }
            },
            KeyCode::Down | KeyCode::Char('j') => match (self.mode, self.quality_focus) {
                (DownloadMode::Video, QualityFocus::Primary) => {
                    self.video_quality_idx =
                        (self.video_quality_idx + 1).min(primary_len.saturating_sub(1));
                }
                (DownloadMode::Video, QualityFocus::Secondary) => {
                    self.audio_quality_idx =
                        (self.audio_quality_idx + 1).min(secondary_len.saturating_sub(1));
                }
                (DownloadMode::Audio | DownloadMode::Music, QualityFocus::Primary) => {
                    self.audio_quality_idx =
                        (self.audio_quality_idx + 1).min(primary_len.saturating_sub(1));
                }
                (DownloadMode::Audio | DownloadMode::Music, QualityFocus::Secondary) => {
                    self.audio_codec_idx =
                        (self.audio_codec_idx + 1).min(secondary_len.saturating_sub(1));
                }
            },
            KeyCode::Char(c) if ('1'..='9').contains(&c) => {
                let idx = (c as usize) - ('1' as usize);
                match (self.mode, self.quality_focus) {
                    (DownloadMode::Video, QualityFocus::Primary) if idx < primary_len => {
                        self.video_quality_idx = idx;
                    }
                    (DownloadMode::Video, QualityFocus::Secondary) if idx < secondary_len => {
                        self.audio_quality_idx = idx;
                    }
                    (DownloadMode::Audio | DownloadMode::Music, QualityFocus::Primary)
                        if idx < primary_len =>
                    {
                        self.audio_quality_idx = idx;
                    }
                    (DownloadMode::Audio | DownloadMode::Music, QualityFocus::Secondary)
                        if idx < secondary_len =>
                    {
                        self.audio_codec_idx = idx;
                    }
                    _ => {}
                }
            }
            KeyCode::Enter => self.start_download(),
            KeyCode::Esc => self.screen = Screen::SourceSelect,
            KeyCode::Char('q') => self.should_quit = true,
            _ => {}
        }
    }

    pub fn handle_mouse(&mut self, mouse: MouseEvent) {
        if !matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left)) {
            return;
        }
        let col = mouse.column;
        let row = mouse.row;

        let target = self
            .click_regions
            .iter()
            .rev()
            .find(|r| hit(r.rect, col, row))
            .map(|r| r.target.clone());

        if let Some(t) = target {
            self.activate_click(t);
        }
    }

    fn activate_click(&mut self, target: ClickTarget) {
        match target {
            ClickTarget::HomeMode(mode) => self.enter_mode(mode),
            ClickTarget::SourcePaste => {
                self.input_active = true;
                self.status_hint = None;
            }
            ClickTarget::SourcePlaying => self.use_playing_tab(),
            ClickTarget::SourceSubmit => self.submit_pasted_url(),
            ClickTarget::Back => match self.screen {
                Screen::SourceSelect => self.screen = Screen::Home,
                Screen::QualitySelect | Screen::Fetching => self.screen = Screen::SourceSelect,
                _ => self.reset_to_home(),
            },
            ClickTarget::SelectVideoQuality(i) => {
                self.video_quality_idx = i;
                self.quality_focus = QualityFocus::Primary;
            }
            ClickTarget::SelectAudioQuality(i) => {
                self.audio_quality_idx = i;
                self.quality_focus = match self.mode {
                    DownloadMode::Video => QualityFocus::Secondary,
                    DownloadMode::Audio | DownloadMode::Music => QualityFocus::Primary,
                };
            }
            ClickTarget::SelectAudioCodec(i) => {
                self.audio_codec_idx = i;
                self.quality_focus = QualityFocus::Secondary;
            }
            ClickTarget::StartDownload => self.start_download(),
            ClickTarget::DownloadAnother => {
                if self.tools.is_some() {
                    self.reset_to_home();
                } else {
                    self.should_quit = true;
                }
            }
            ClickTarget::Quit => self.should_quit = true,
        }
    }

    fn enter_mode(&mut self, mode: DownloadMode) {
        self.mode = mode;
        self.url_input.clear();
        self.input_active = false;
        self.status_hint = None;
        self.screen = Screen::SourceSelect;
    }

    fn submit_pasted_url(&mut self) {
        let url = self.url_input.trim().to_string();
        if url.is_empty() || (!url.starts_with("http://") && !url.starts_with("https://")) {
            self.status_hint = Some("Please enter a valid http(s) YouTube link.".into());
            return;
        }
        self.begin_fetch(url);
    }

    fn use_playing_tab(&mut self) {
        if let Some(tab) = &self.playing {
            let url = tab.url.clone();
            self.url_input = url.clone();
            self.begin_fetch(url);
        } else {
            self.status_hint = Some(
                "No active YouTube tab found. Paste a link or launch Chrome with --remote-debugging-port=9222."
                    .into(),
            );
        }
    }

    fn begin_fetch(&mut self, url: String) {
        let Some(tools) = self.tools.clone() else {
            self.screen = Screen::Error("Tools are still initializing.".into());
            return;
        };

        self.input_active = false;
        self.status_hint = None;
        self.media_info = None;
        self.screen = Screen::Fetching;

        let tx = self.tx.clone();
        tokio::spawn(async move {
            let res = downloader::fetch_metadata(tools, url).await;
            let _ = tx.send(BackendEvent::MetadataReady(res));
        });
    }

    fn start_download(&mut self) {
        let (Some(info), Some(tools)) = (self.media_info.clone(), self.tools.clone()) else {
            return;
        };

        let video_height = info
            .video_qualities
            .get(self.video_quality_idx)
            .and_then(|q| q.height);
        let audio_abr = info
            .audio_qualities
            .get(self.audio_quality_idx)
            .and_then(|q| q.abr);
        let audio_codec = AudioCodec::ALL
            .get(self.audio_codec_idx)
            .copied()
            .unwrap_or(AudioCodec::Mp3);

        self.progress = DownloadProgress::default();
        self.screen = Screen::Downloading;

        let mode = self.mode;
        let tx = self.tx.clone();
        tokio::spawn(async move {
            downloader::run_download(
                tools,
                info.url,
                mode,
                video_height,
                audio_abr,
                audio_codec,
                tx,
            )
            .await;
        });
    }

    fn reset_to_home(&mut self) {
        self.screen = Screen::Home;
        self.url_input.clear();
        self.input_active = false;
        self.media_info = None;
        self.status_hint = None;
        self.progress = DownloadProgress::default();
    }
}

fn hit(rect: Rect, col: u16, row: u16) -> bool {
    col >= rect.x
        && col < rect.x.saturating_add(rect.width)
        && row >= rect.y
        && row < rect.y.saturating_add(rect.height)
}
