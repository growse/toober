mod app;
mod stream_with_meter;
mod widgets;
use crate::app::App;
use anyhow::Result;
use log::LevelFilter;
use ratatui::crossterm;
use signal_hook::iterator::Signals;
use std::ffi::c_int;
use std::sync::mpsc;
use std::sync::mpsc::{Receiver, Sender};
use std::{io, thread};
use tracing::error;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

fn main() {
    if let Err(err) = run() {
        error!("{}", err);
        eprintln!("{}", err);
        std::process::exit(1);
    }
}

fn setup_signal_handler() -> Result<(Receiver<c_int>, Sender<c_int>)> {
    let mut signals = Signals::new([signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT])?;
    let (tx, rx) = mpsc::channel();
    let value = tx.clone();
    thread::spawn(move || {
        if let Some(sig) = signals.forever().next() {
            let send_result = &tx.send(sig);
            if let Err(err) = send_result {
                error!("Could not send terminate signal {}", err);
            }
        }
    });
    Ok((rx, value))
}

fn run() -> Result<()> {
    let (rx, tx) = setup_signal_handler()?;

    // Logging!
    tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .with(tui_logger::TuiTracingSubscriberLayer)
        .init();
    tui_logger::init_logger(LevelFilter::Info)?;

    let app = App::new(rx, tx)?;

    start_ui(app)?;

    Ok(())
}

fn start_ui(mut app: App) -> Result<()> {
    // clear the terminal
    crossterm::execute!(
        io::stdout(),
        crossterm::terminal::Clear(crossterm::terminal::ClearType::All),
        crossterm::cursor::MoveTo(0, 0),
    )?;
    let mut terminal = ratatui::init();
    app.ui_event_loop(&mut terminal)?;
    ratatui::try_restore()?;
    Ok(())
}
