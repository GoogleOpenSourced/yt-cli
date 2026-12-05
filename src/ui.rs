use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Gauge, Paragraph, Wrap};
use ratatui::Frame;

use crate::app::{App, ClickRegion, ClickTarget, QualityFocus, Screen};
use crate::models::DownloadMode;
use crate::youtube;

pub fn render(frame: &mut Frame, app: &mut App) {
    app.click_regions.clear();
    let area = frame.area();

    let outer = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(10),
            Constraint::Length(2),
        ])
        .split(area);

    render_header(frame, app, outer[0]);

    match app.screen.clone() {
        Screen::Home => render_home(frame, app, outer[1]),
        Screen::SourceSelect => render_source_select(frame, app, outer[1]),
        Screen::Fetching => render_fetching(frame, app, outer[1]),
        Screen::QualitySelect => render_quality_select(frame, app, outer[1]),
        Screen::Downloading => render_downloading(frame, app, outer[1]),
        Screen::Complete(path) => render_complete(frame, app, outer[1], &path.to_string_lossy()),
        Screen::Error(msg) => render_error(frame, app, outer[1], &msg),
    }

    render_footer(frame, app, outer[2]);
}

fn render_header(frame: &mut Frame, app: &App, area: Rect) {
    let playing_text = match &app.playing {
        Some(tab) => Line::from(vec![
            Span::styled(
                " ● Currently Playing: ",
                Style::default()
                    .fg(Color::Green)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(&tab.title, Style::default().fg(Color::White)),
        ]),
        None => Line::from(vec![
            Span::styled(" ○ Currently Playing: ", Style::default().fg(Color::DarkGray)),
            Span::styled(
                "No YouTube browser tab detected",
                Style::default().fg(Color::DarkGray),
            ),
        ]),
    };

    let block = Block::default()
        .title(" YouTube CLI (Pure Rust · Zero Deps) ")
        .title_style(
            Style::default()
                .fg(Color::Red)
                .add_modifier(Modifier::BOLD),
        )
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::DarkGray));

    let p = Paragraph::new(playing_text).block(block);
    frame.render_widget(p, area);
}

fn render_home(frame: &mut Frame, app: &mut App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Min(1),
        ])
        .split(area);

    let intro = Paragraph::new("Select an option (click or press 1, 2, 3):")
        .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD));
    frame.render_widget(intro, chunks[0]);

    let items = [
        (DownloadMode::Video, "1. Download Videos  (Fetches max quality & audio)"),
        (DownloadMode::Audio, "2. Download Audio   (Direct best-quality M4A / WebM)"),
        (DownloadMode::Music, "3. Download Music   (Direct best-quality YouTube Music audio)"),
    ];

    for (idx, (mode, label)) in items.iter().enumerate() {
        let selected = app.home_index == idx;
        let style = if selected {
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::White)
        };

        let btn = Paragraph::new(format!("  {label}"))
            .style(style)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(if selected {
                        Style::default().fg(Color::Cyan)
                    } else {
                        Style::default().fg(Color::Gray)
                    }),
            );
        frame.render_widget(btn, chunks[idx + 1]);
        app.click_regions.push(ClickRegion {
            rect: chunks[idx + 1],
            target: ClickTarget::HomeMode(*mode),
        });
    }
}

fn render_source_select(frame: &mut Frame, app: &mut App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Min(2),
        ])
        .split(area);

    let title = Paragraph::new(format!(
        "Mode: {}  —  Choose how to load your link:",
        app.mode.label()
    ))
    .style(Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD));
    frame.render_widget(title, chunks[0]);

    let opt_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(chunks[1]);

    let paste_btn = Paragraph::new("  [1] Paste Link")
        .alignment(Alignment::Center)
        .style(if app.input_active {
            Style::default()
                .fg(Color::Black)
                .bg(Color::Green)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::White)
        })
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(Color::Green)),
        );
    frame.render_widget(paste_btn, opt_cols[0]);
    app.click_regions.push(ClickRegion {
        rect: opt_cols[0],
        target: ClickTarget::SourcePaste,
    });

    let playing_label = match &app.playing {
        Some(t) => format!("  [2] Playing: {}", truncate(&t.title, 28)),
        None => "  [2] Currently Playing (None)".into(),
    };
    let playing_color = if app.playing.is_some() {
        Color::Cyan
    } else {
        Color::DarkGray
    };
    let playing_btn = Paragraph::new(playing_label)
        .alignment(Alignment::Center)
        .style(Style::default().fg(playing_color).add_modifier(Modifier::BOLD))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(playing_color)),
        );
    frame.render_widget(playing_btn, opt_cols[1]);
    app.click_regions.push(ClickRegion {
        rect: opt_cols[1],
        target: ClickTarget::SourcePlaying,
    });

    let display_input = if app.url_input.is_empty() && !app.input_active {
        "Click [1] Paste Link or press 1, then paste your YouTube / Shorts / Music / Live URL..."
            .to_string()
    } else if app.input_active {
        format!("{}▌", app.url_input)
    } else {
        app.url_input.clone()
    };

    let input_box = Paragraph::new(display_input)
        .style(if app.input_active {
            Style::default().fg(Color::White)
        } else {
            Style::default().fg(Color::DarkGray)
        })
        .block(
            Block::default()
                .title(if app.input_active {
                    " Link Input (Typing/Paste Active — Press Enter to Fetch) "
                } else {
                    " Link Input "
                })
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(if app.input_active {
                    Style::default().fg(Color::Yellow)
                } else {
                    Style::default().fg(Color::DarkGray)
                }),
        );
    frame.render_widget(input_box, chunks[2]);
    app.click_regions.push(ClickRegion {
        rect: chunks[2],
        target: ClickTarget::SourcePaste,
    });

    let act_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(65), Constraint::Percentage(35)])
        .split(chunks[3]);

    let submit_btn = Paragraph::new("Fetch Qualities (Enter)")
        .alignment(Alignment::Center)
        .style(
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )
        .block(Block::default().borders(Borders::ALL).border_type(BorderType::Rounded));
    frame.render_widget(submit_btn, act_cols[0]);
    app.click_regions.push(ClickRegion {
        rect: act_cols[0],
        target: ClickTarget::SourceSubmit,
    });

    let back_btn = Paragraph::new("← Back (Esc)")
        .alignment(Alignment::Center)
        .style(Style::default().fg(Color::Gray))
        .block(Block::default().borders(Borders::ALL).border_type(BorderType::Rounded));
    frame.render_widget(back_btn, act_cols[1]);
    app.click_regions.push(ClickRegion {
        rect: act_cols[1],
        target: ClickTarget::Back,
    });

    if let Some(hint) = &app.status_hint {
        let p = Paragraph::new(hint.as_str())
            .style(Style::default().fg(Color::LightRed))
            .wrap(Wrap { trim: true });
        frame.render_widget(p, chunks[4]);
    }
}

fn render_fetching(frame: &mut Frame, app: &App, area: Rect) {
    let text = vec![
        Line::from(""),
        Line::from(Span::styled(
            format!("{}  Fetching max video & audio qualities...", app.spinner_char()),
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "Auto-detecting: Video / Short / Live Stream / YouTube Music",
            Style::default().fg(Color::DarkGray),
        )),
    ];

    let p = Paragraph::new(text)
        .alignment(Alignment::Center)
        .block(
            Block::default()
                .title(" Fetching Media Info ")
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(Color::Cyan)),
        );
    frame.render_widget(p, area);
}

fn render_quality_select(frame: &mut Frame, app: &mut App, area: Rect) {
    let Some(info) = app.media_info.clone() else {
        return;
    };

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(5),
            Constraint::Min(8),
            Constraint::Length(3),
        ])
        .split(area);

    let max_v = info
        .max_video_height
        .map(|h| format!("{h}p"))
        .unwrap_or_else(|| "N/A".into());
    let max_a = info
        .max_audio_kbps
        .map(|a| format!("~{a} kbps"))
        .unwrap_or_else(|| "Best".into());

    let meta_lines = vec![
        Line::from(vec![
            Span::styled(
                format!(" [{}] ", info.kind.badge()),
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Magenta)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(" "),
            Span::styled(
                &info.title,
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled(" Channel: ", Style::default().fg(Color::DarkGray)),
            Span::raw(&info.channel),
            Span::styled("   Duration: ", Style::default().fg(Color::DarkGray)),
            Span::raw(&info.duration_display),
            Span::styled("   Max Video: ", Style::default().fg(Color::DarkGray)),
            Span::styled(max_v, Style::default().fg(Color::Green)),
            Span::styled("   Max Audio: ", Style::default().fg(Color::DarkGray)),
            Span::styled(max_a, Style::default().fg(Color::Green)),
        ]),
    ];

    let meta_box = Paragraph::new(meta_lines)
        .wrap(Wrap { trim: true })
        .block(
            Block::default()
                .title(format!(" Detected Media — {} ", app.mode.label()))
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(Color::Magenta)),
        );
    frame.render_widget(meta_box, chunks[0]);

    match app.mode {
        DownloadMode::Video => {
            let cols = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
                .split(chunks[1]);

            render_selectable_list(
                frame,
                app,
                cols[0],
                " Video Quality ",
                &info
                    .video_streams
                    .iter()
                    .map(|q| q.label.clone())
                    .collect::<Vec<_>>(),
                app.video_quality_idx,
                app.quality_focus == QualityFocus::Primary,
                ClickTarget::SelectVideoQuality,
            );
            render_selectable_list(
                frame,
                app,
                cols[1],
                " Audio Quality ",
                &info
                    .audio_streams
                    .iter()
                    .map(|q| q.label.clone())
                    .collect::<Vec<_>>(),
                app.audio_quality_idx,
                app.quality_focus == QualityFocus::Secondary,
                ClickTarget::SelectAudioQuality,
            );
        }
        DownloadMode::Audio | DownloadMode::Music => {
            render_selectable_list(
                frame,
                app,
                chunks[1],
                " Audio Quality (Direct Download — No FFmpeg Needed) ",
                &info
                    .audio_streams
                    .iter()
                    .map(|q| q.label.clone())
                    .collect::<Vec<_>>(),
                app.audio_quality_idx,
                true,
                ClickTarget::SelectAudioQuality,
            );
        }
    }

    let act_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(70), Constraint::Percentage(30)])
        .split(chunks[2]);

    let start_btn = Paragraph::new("⬇  Start Download to Downloads Folder (Enter)")
        .alignment(Alignment::Center)
        .style(
            Style::default()
                .fg(Color::Black)
                .bg(Color::Green)
                .add_modifier(Modifier::BOLD),
        )
        .block(Block::default().borders(Borders::ALL).border_type(BorderType::Rounded));
    frame.render_widget(start_btn, act_cols[0]);
    app.click_regions.push(ClickRegion {
        rect: act_cols[0],
        target: ClickTarget::StartDownload,
    });

    let back_btn = Paragraph::new("← Back (Esc)")
        .alignment(Alignment::Center)
        .style(Style::default().fg(Color::Gray))
        .block(Block::default().borders(Borders::ALL).border_type(BorderType::Rounded));
    frame.render_widget(back_btn, act_cols[1]);
    app.click_regions.push(ClickRegion {
        rect: act_cols[1],
        target: ClickTarget::Back,
    });
}

#[allow(clippy::too_many_arguments)]
fn render_selectable_list<F>(
    frame: &mut Frame,
    app: &mut App,
    area: Rect,
    title: &str,
    items: &[String],
    selected: usize,
    focused: bool,
    make_target: F,
) where
    F: Fn(usize) -> ClickTarget,
{
    let border_color = if focused { Color::Cyan } else { Color::DarkGray };
    let block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_color));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let max_rows = inner.height as usize;
    for (idx, label) in items.iter().take(max_rows).enumerate() {
        let row_rect = Rect {
            x: inner.x,
            y: inner.y + idx as u16,
            width: inner.width,
            height: 1,
        };
        let is_sel = idx == selected;
        let prefix = if is_sel { "▶" } else { " " };
        let style = if is_sel {
            Style::default()
                .fg(Color::Black)
                .bg(if focused { Color::Cyan } else { Color::Gray })
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::White)
        };
        let line = Paragraph::new(format!(" {prefix} {}. {label}", idx + 1)).style(style);
        frame.render_widget(line, row_rect);
        app.click_regions.push(ClickRegion {
            rect: row_rect,
            target: make_target(idx),
        });
    }
}

fn render_downloading(frame: &mut Frame, app: &App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Min(5),
        ])
        .split(area);

    let title = app
        .media_info
        .as_ref()
        .map(|m| m.title.as_str())
        .unwrap_or("Media");

    let header = Paragraph::new(format!(
        " {}  {}  —  {}",
        app.spinner_char(),
        app.progress.stage,
        title
    ))
    .style(
        Style::default()
            .fg(Color::Yellow)
            .add_modifier(Modifier::BOLD),
    )
    .block(
        Block::default()
            .title(" Downloading ")
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(Color::Yellow)),
    );
    frame.render_widget(header, chunks[0]);

    let pct = app.progress.percent.clamp(0.0, 100.0);
    let gauge = Gauge::default()
        .block(
            Block::default()
                .title(" Progress ")
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded),
        )
        .gauge_style(
            Style::default()
                .fg(Color::Green)
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        )
        .label(format!("{pct:.1}%"))
        .ratio(pct / 100.0);
    frame.render_widget(gauge, chunks[1]);

    let dest = youtube::downloads_dir();
    let stats = vec![
        Line::from(vec![
            Span::styled("  Estimated Time (ETA): ", Style::default().fg(Color::Cyan)),
            Span::styled(
                &app.progress.eta,
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled("  Download Speed:       ", Style::default().fg(Color::Cyan)),
            Span::raw(&app.progress.speed),
        ]),
        Line::from(vec![
            Span::styled("  Transferred:          ", Style::default().fg(Color::Cyan)),
            Span::raw(format!("{} / {}", app.progress.downloaded, app.progress.total)),
        ]),
        Line::from(vec![
            Span::styled("  Saving To:            ", Style::default().fg(Color::Cyan)),
            Span::styled(
                dest.to_string_lossy().to_string(),
                Style::default().fg(Color::Gray),
            ),
        ]),
    ];

    let stats_box = Paragraph::new(stats).block(
        Block::default()
            .title(" Download Estimate & Details ")
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(Color::DarkGray)),
    );
    frame.render_widget(stats_box, chunks[2]);
}

fn render_complete(frame: &mut Frame, app: &mut App, area: Rect, saved_path: &str) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(7), Constraint::Length(3)])
        .split(area);

    let msg = vec![
        Line::from(""),
        Line::from(Span::styled(
            format!("✔  100% Complete — Your {} is in your Downloads!", app.mode.noun()),
            Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled("Saved file: ", Style::default().fg(Color::DarkGray)),
            Span::styled(saved_path, Style::default().fg(Color::White)),
        ]),
    ];

    let box_widget = Paragraph::new(msg)
        .alignment(Alignment::Center)
        .wrap(Wrap { trim: true })
        .block(
            Block::default()
                .title(" Download Complete ")
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(Color::Green)),
        );
    frame.render_widget(box_widget, chunks[0]);

    let btns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(chunks[1]);

    let again = Paragraph::new("[1] Download Another (Enter)")
        .alignment(Alignment::Center)
        .style(
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )
        .block(Block::default().borders(Borders::ALL).border_type(BorderType::Rounded));
    frame.render_widget(again, btns[0]);
    app.click_regions.push(ClickRegion {
        rect: btns[0],
        target: ClickTarget::DownloadAnother,
    });

    let quit = Paragraph::new("[2] Quit (q)")
        .alignment(Alignment::Center)
        .style(Style::default().fg(Color::White))
        .block(Block::default().borders(Borders::ALL).border_type(BorderType::Rounded));
    frame.render_widget(quit, btns[1]);
    app.click_regions.push(ClickRegion {
        rect: btns[1],
        target: ClickTarget::Quit,
    });
}

fn render_error(frame: &mut Frame, app: &mut App, area: Rect, msg: &str) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(6), Constraint::Length(3)])
        .split(area);

    let text = vec![
        Line::from(""),
        Line::from(Span::styled(
            "Something went wrong:",
            Style::default()
                .fg(Color::LightRed)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(Span::styled(msg, Style::default().fg(Color::White))),
    ];

    let p = Paragraph::new(text)
        .alignment(Alignment::Center)
        .wrap(Wrap { trim: true })
        .block(
            Block::default()
                .title(" Error ")
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(Color::LightRed)),
        );
    frame.render_widget(p, chunks[0]);

    let back = Paragraph::new("[1] Back to Home (Enter)")
        .alignment(Alignment::Center)
        .style(
            Style::default()
                .fg(Color::Black)
                .bg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        )
        .block(Block::default().borders(Borders::ALL).border_type(BorderType::Rounded));
    frame.render_widget(back, chunks[1]);
    app.click_regions.push(ClickRegion {
        rect: chunks[1],
        target: ClickTarget::DownloadAnother,
    });
}

fn render_footer(frame: &mut Frame, app: &App, area: Rect) {
    let hint = match app.screen {
        Screen::Home => "Click any item or press [1-3]  |  ↑/↓ + Enter  |  [q] Quit",
        Screen::SourceSelect => "[1] Paste Link  |  [2] Use Playing  |  [Enter] Fetch  |  [Esc] Back",
        Screen::Fetching => "Fetching streams directly in pure Rust...  |  [Esc] Cancel",
        Screen::QualitySelect => "Click options or use [Tab] Switch Column  |  [↑/↓] or [1-9] Select  |  [Enter] Download",
        Screen::Downloading => "Downloading directly to your Downloads folder...  |  [q] Quit",
        Screen::Complete(_) => "[1 / Enter] Download Another  |  [2 / q] Quit",
        Screen::Error(_) => "[Enter / Esc] Return Home  |  [q] Quit",
    };
    let p = Paragraph::new(hint)
        .alignment(Alignment::Center)
        .style(Style::default().fg(Color::DarkGray));
    frame.render_widget(p, area);
}

fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
