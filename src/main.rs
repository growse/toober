mod app;
mod stream_with_meter;
mod widgets;
use crate::app::App;
use crate::stream_with_meter::{StreamWithMeter, new_stream_with_meter};
use anyhow::Result;
use cpal::traits::DeviceTrait;
use cpal::traits::HostTrait;

use cpal::{BufferSize, SupportedBufferSize};
use log::LevelFilter;
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::event;
use ratatui::crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::{Terminal, crossterm};
use signal_hook::iterator::Signals;
use std::ffi::c_int;
use std::sync::mpsc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};
use std::{io, thread};
use tracing::{error, info};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

const INPUT_SAMPLE_RATE: u32 = 48000;
const PEAK_DECAY_RATE_DB_PER_SECOND: f32 = 2.0;

fn main() {
    if let Err(err) = run() {
        error!("{}", err);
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

fn setup_streams() -> Result<StreamWithMeter> {
    let host = cpal::default_host();
    info!("Default host is {}", host.id());
    let input = host
        .default_input_device()
        .ok_or(anyhow::anyhow!("No input device"))?;
    info!("Input device is {}", input);

    let output = host
        .default_output_device()
        .ok_or(anyhow::anyhow!("No output device"))?;
    info!("Output device is {}", output);

    let supported_input_configs = input
        .supported_input_configs()?
        .filter(|config| config.channels() == 1)
        .filter(|config| config.sample_format() == cpal::SampleFormat::F32)
        .filter(|config| config.contains_rate(INPUT_SAMPLE_RATE))
        .collect::<Vec<_>>();

    if supported_input_configs.is_empty() {
        anyhow::bail!(
            "No supported input format for channelcount=1, sample_format=F32 and sample_rate={}",
            INPUT_SAMPLE_RATE
        );
    }

    let chosen_input_config = supported_input_configs[0];

    let supported_buffer_size = chosen_input_config.buffer_size();
    let chosen_buffer_size = match supported_buffer_size {
        SupportedBufferSize::Range { min: m, max: _ } => BufferSize::Fixed(*m),

        _ => BufferSize::Default,
    };

    let input = new_stream_with_meter(
        input,
        chosen_input_config.channels(),
        INPUT_SAMPLE_RATE,
        chosen_buffer_size,
    )?;

    Ok(input)
}

fn run() -> Result<()> {
    let (rx, tx) = setup_signal_handler()?;

    // Logging!
    tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .with(tui_logger::TuiTracingSubscriberLayer)
        .init();
    tui_logger::init_logger(LevelFilter::Info)?;

    // Create the audio I/O
    let input_stream = setup_streams()?;

    let app = App::new(input_stream, rx, tx);

    start_ui(app)?;

    Ok(())
}

fn start_ui(app: App) -> Result<()> {
    // clear the terminal
    crossterm::execute!(
        io::stdout(),
        crossterm::terminal::Clear(crossterm::terminal::ClearType::All),
        crossterm::cursor::MoveTo(0, 0),
    )?;
    let mut terminal = ratatui::init();
    ui_event_loop(&mut terminal, app)?;
    ratatui::try_restore()?;
    Ok(())
}

fn ui_event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    mut app: App,
) -> Result<()> {
    loop {
        // Key presses. 33ms = 30fps
        if event::poll(Duration::from_millis(33))?
            && let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            match key.code {
                KeyCode::Char('c') if key.modifiers == KeyModifiers::CONTROL => {
                    let _ = &app.shutdown_tx.send(0);
                }
                KeyCode::Char('m') => app.toggle_input()?,
                _ => {}
            }
        }

        // Detect signals and quit.
        if app.shutdown_rx.try_recv().is_ok() {
            break;
        }

        // Input peak level decay.
        let elapsed = app.input_peak_hold_last_update.elapsed();
        if app.input.level() > app.input_peak_hold_db {
            app.input_peak_hold_db = app.input.level();
            app.input_peak_hold_last_update = Instant::now();
        } else {
            app.input_peak_hold_db -= elapsed.as_secs_f32() * PEAK_DECAY_RATE_DB_PER_SECOND;
        }

        app.draw(terminal)?;
    }
    let _ = app.stop();

    Ok(())
}

fn humanize_sample_rate(input: u32) -> String {
    format!("{}Hz", input)
}
