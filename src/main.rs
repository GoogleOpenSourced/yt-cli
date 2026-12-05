mod app;
mod deps;
mod detector;
mod downloader;
mod models;
mod ui;

use std::io;
use std::time::Duration;

use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use tokio::sync::mpsc;

use crate::app::App;
use crate::models::BackendEvent;

#[tokio::main]
async fn main() -> io::Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(
        stdout,
        EnterAlternateScreen,
        EnableMouseCapture,
        EnableBracketedPaste
    )?;

    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let res = run_app(&mut terminal).await;

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        DisableBracketedPaste,
        DisableMouseCapture,
        LeaveAlternateScreen
    )?;
    terminal.show_cursor()?;

    if let Err(err) = res {
        eprintln!("yt-cli error: {err}");
    }
    Ok(())
}

async fn run_app(terminal: &mut Terminal<CrosstermBackend<io::Stdout>>) -> io::Result<()> {
    let (backend_tx, mut backend_rx) = mpsc::unbounded_channel::<BackendEvent>();
    let (input_tx, mut input_rx) = mpsc::unbounded_channel::<Event>();

    // Dedicated lightweight OS thread for terminal input (zero busy-wait CPU usage)
    std::thread::spawn(move || loop {
        if let Ok(ev) = event::read() {
            if input_tx.send(ev).is_err() {
                break;
            }
        }
    });

    // Auto-bootstrap standalone yt-dlp & ffmpeg on first launch
    let setup_tx = backend_tx.clone();
    tokio::spawn(async move {
        let res = deps::ensure_tools(&setup_tx).await;
        let _ = setup_tx.send(BackendEvent::ToolsReady(res));
    });

    // Background browser-tab detector (polls every 3s without blocking UI)
    let poll_tx = backend_tx.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(3));
        loop {
            interval.tick().await;
            let tab = detector::detect_playing_youtube().await;
            if poll_tx.send(BackendEvent::PlayingUpdated(tab)).is_err() {
                break;
            }
        }
    });

    let mut app = App::new(backend_tx);
    let mut ui_tick = tokio::time::interval(Duration::from_millis(120));

    loop {
        terminal.draw(|frame| ui::render(frame, &mut app))?;

        if app.should_quit {
            break;
        }

        tokio::select! {
            Some(ev) = input_rx.recv() => {
                match ev {
                    Event::Key(k) => app.handle_key(k),
                    Event::Mouse(m) => app.handle_mouse(m),
                    Event::Paste(s) => app.handle_paste(s),
                    _ => {}
                }
            }
            Some(bev) = backend_rx.recv() => {
                app.handle_backend_event(bev);
            }
            _ = ui_tick.tick() => {
                app.on_tick();
            }
        }
    }

    Ok(())
}
