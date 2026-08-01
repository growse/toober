use crate::audio_stream::{AudioStream, FLOOR};
use crate::widgets::vertical_meter::VerticalMeter;
use anyhow::Result;
use cpal::traits::{DeviceTrait, HostTrait};
use cpal::{BufferSize, Host, HostId, SampleFormat, SampleRate, StreamConfig, SupportedBufferSize};
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::event;
use ratatui::crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::layout::Constraint::{Fill, Length};
use ratatui::layout::Direction::{Horizontal, Vertical};
use ratatui::layout::Layout;
use ratatui::prelude::{Color, Line, Span, Style, Text};
use ratatui::widgets::canvas::Canvas;
use ratatui::widgets::{Block, BorderType, Borders, Paragraph};
use ratatui::{DefaultTerminal, Frame, Terminal};
use ratatui_interact::components::{CheckBoxState, Select, SelectState};
use rtrb::{Consumer, Producer, RingBuffer};
use std::ffi::c_int;
use std::io::Stdout;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};
use tui_logger::TuiLoggerWidget;

const INPUT_SAMPLE_RATE: u32 = 48000;
const OUTPUT_SAMPLE_RATE: u32 = 48000;
const PEAK_DECAY_RATE_DB_PER_SECOND: f32 = 2.0;
const BUFFER_SIZE: usize = 1_000_000;

enum View {
    Main,
    Options,
}

/// The App contains the channels, signal channels and draws the UI.
pub struct App {
    pub(crate) input: AudioStream,
    pub(crate) output: AudioStream,
    pub(crate) shutdown_rx: Receiver<c_int>,
    pub(crate) shutdown_tx: Sender<c_int>,
    pub(crate) input_peak_hold_db: f32,
    pub(crate) input_peak_hold_last_update: Instant,
    pub(crate) output_peak_hold_db: f32,
    pub(crate) output_peak_hold_last_update: Instant,
    pub(crate) view: View,
}

impl App {
    pub(crate) fn new(shutdown_rx: Receiver<c_int>, shutdown_tx: Sender<c_int>) -> Result<App> {
        // Let's have a ring buffer to shuffle things around on:
        let (rb_producer, rb_consumer) = RingBuffer::<f32>::new(BUFFER_SIZE);

        // Create the audio I/O

        let host = cpal::host_from_id(HostId::Alsa)?;
        let input = Self::create_input_stream(rb_producer, &host)?;
        let output = Self::create_output_stream(rb_consumer, host)?;

        Ok(App {
            input,
            output,
            shutdown_rx,
            shutdown_tx,
            input_peak_hold_db: FLOOR,
            input_peak_hold_last_update: Instant::now(),
            output_peak_hold_db: FLOOR,
            output_peak_hold_last_update: Instant::now(),
            view: View::Main,
        })
    }
    pub(crate) fn ui_event_loop(&mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        loop {
            // Key presses. 33ms = 30fps
            if event::poll(Duration::from_millis(33))?
                && let Event::Key(key) = event::read()?
                && key.kind == KeyEventKind::Press
            {
                match key.code {
                    KeyCode::Char('c') if key.modifiers == KeyModifiers::CONTROL => {
                        let _ = &self.shutdown_tx.send(0);
                    }
                    KeyCode::Char('m') => self.toggle_input()?,
                    _ => {}
                }
            }

            // Detect signals and quit.
            if self.shutdown_rx.try_recv().is_ok() {
                break;
            }

            // peak level decay.
            {
                let elapsed = self.input_peak_hold_last_update.elapsed();
                if self.input.level() > self.input_peak_hold_db {
                    self.input_peak_hold_db = self.input.level();
                    self.input_peak_hold_last_update = Instant::now();
                } else {
                    self.input_peak_hold_db -=
                        elapsed.as_secs_f32() * PEAK_DECAY_RATE_DB_PER_SECOND;
                }
            }
            {
                let elapsed = self.output_peak_hold_last_update.elapsed();
                if self.output.level() > self.output_peak_hold_db {
                    self.output_peak_hold_db = self.output.level();
                    self.output_peak_hold_last_update = Instant::now();
                } else {
                    self.output_peak_hold_db -=
                        elapsed.as_secs_f32() * PEAK_DECAY_RATE_DB_PER_SECOND;
                }
            }
            // Output peak level decay

            self.draw(terminal)?;
        }
        let _ = self.stop();

        Ok(())
    }

    pub(crate) fn toggle_input(&mut self) -> Result<()> {
        self.input.toggle()?;
        Ok(())
    }

    pub(crate) fn stop(&self) -> Result<()> {
        self.input.stop()
    }
    fn header_text_builder<'a>(
        title: &'a str,
        device_name: &'a str,
        sample_rate: SampleRate,
        sample_format: SampleFormat,
        latency: u32,
    ) -> Paragraph<'a> {
        Paragraph::new(Text::from(vec![
            Line::from(Span::styled(title, Style::default().fg(Color::Cyan))),
            Line::from(vec![
                Span::styled(
                    human_units::si::Frequency::from_si(sample_rate as u64).to_string(),
                    Style::default().fg(Color::Red),
                ),
                Span::raw(" "),
                Span::styled(
                    format!("{}", sample_format),
                    Style::default().fg(Color::Yellow),
                ),
            ]),
            Line::from(Span::raw(device_name)),
            Line::from(Span::raw(format!("Latency {:}ms", latency))),
        ]))
    }

    fn get_header<'a>() -> Paragraph<'a> {
        Paragraph::new("I have no idea what's going on.").block(
            Block::bordered()
                .border_type(BorderType::LightDoubleDashed)
                .title("TOOBER"),
        )
    }
    fn draw_options(&self, frame: &mut Frame) {
        let layout = Layout::default()
            .direction(Vertical)
            .split(Default::default());
        frame.render_widget(Paragraph::new("Hi There"), layout[0]);
    }
    fn draw_main(&self, frame: &mut Frame) {
        // Input widget
        let input_header = Self::header_text_builder(
            "Input",
            &self.input.name,
            self.input.sample_rate(),
            self.input.sample_format(),
            self.input.latency(),
        );

        let muted = &CheckBoxState::new(self.input.is_muted());
        let input_muter = ratatui_interact::components::CheckBox::new("Muted", muted);

        let input_meter = VerticalMeter::new(self.input.level(), self.input_peak_hold_db, FLOOR);

        // Output widget
        let output_header = Self::header_text_builder(
            "Output",
            &self.output.name,
            self.output.sample_rate(),
            self.output.sample_format(),
            self.output.latency(),
        );

        let output_meter = VerticalMeter::new(self.output.level(), self.output_peak_hold_db, FLOOR);

        // Layout
        let root_chunks = Layout::default()
            .direction(Vertical)
            .constraints([Length(3), Fill(1)])
            .split(frame.area());

        let body_chunks = Layout::default()
            .direction(Horizontal)
            .constraints([Length(20), Fill(1), Length(20)])
            .split(root_chunks[1]);

        let input_bit = Layout::default()
            .direction(Vertical)
            .spacing(0)
            .constraints([Length(5), Length(3), Fill(1)])
            .split(body_chunks[0]);

        let main_panel = Layout::default()
            .direction(Vertical)
            .constraints([Fill(1), Length(10)])
            .split(body_chunks[1]);

        let output_bit = Layout::default()
            .direction(Vertical)
            .constraints([Length(6), Fill(1)])
            .split(body_chunks[2]);

        let main_canvas = Canvas::default()
            .x_bounds([0.0, 100.0])
            .y_bounds([0.0, 100.0])
            .paint(|ctx| ctx.print(50.0, 50.0, "This whole space is a giant TODO"));

        // Render
        frame.render_widget(Self::get_header(), root_chunks[0]);

        frame.render_widget(input_header, input_bit[0]);

        frame.render_widget(input_muter, input_bit[1]);
        frame.render_widget(input_meter, input_bit[2]);

        frame.render_widget(main_canvas, main_panel[0]);
        frame.render_widget(
            TuiLoggerWidget::default().block(Block::new().borders(Borders::TOP)),
            main_panel[1],
        );

        frame.render_widget(output_header, output_bit[0]);
        frame.render_widget(output_meter, output_bit[1]);
    }

    pub(crate) fn draw(&self, terminal: &mut Terminal<CrosstermBackend<Stdout>>) -> Result<()> {
        terminal.draw(|frame| match self.view {
            View::Main => self.draw_main(frame),
            View::Options => self.draw_options(frame),
        })?;
        Ok(())
    }

    fn create_output_stream(rb_consumer: Consumer<f32>, host: Host) -> Result<AudioStream> {
        let output_device = host
            .default_output_device()
            .ok_or(anyhow::anyhow!("No output device"))?;

        let supported_output_configs = output_device
            .supported_output_configs()?
            .filter(|config| {
                config.channels() == 1
                    && config.sample_format() == SampleFormat::F32
                    && config.contains_rate(OUTPUT_SAMPLE_RATE)
            })
            .collect::<Vec<_>>();

        if supported_output_configs.is_empty() {
            output_device
                .supported_output_configs()?
                .for_each(|config| {
                    eprintln!("{:?}", config);
                });

            anyhow::bail!(
                "No supported output format for channelcount=1, sample_format=F32 and sample_rate={}",
                OUTPUT_SAMPLE_RATE
            );
        }

        let output = AudioStream::new_output(
            output_device,
            StreamConfig {
                channels: 1,
                sample_rate: INPUT_SAMPLE_RATE,
                buffer_size: BufferSize::Fixed(64),
            },
            rb_consumer,
        )?;
        Ok(output)
    }

    fn create_input_stream(rb_producer: Producer<f32>, host: &Host) -> Result<AudioStream> {
        let input_device = host
            .default_input_device()
            .ok_or(anyhow::anyhow!("No input device"))?;

        let supported_input_configs = input_device
            .supported_input_configs()?
            .filter(|config| {
                config.channels() == 1
                    && config.sample_format() == SampleFormat::F32
                    && config.contains_rate(INPUT_SAMPLE_RATE)
            })
            .collect::<Vec<_>>();

        if supported_input_configs.is_empty() {
            input_device.supported_input_configs()?.for_each(|config| {
                eprintln!("{:?}", config);
            });

            anyhow::bail!(
                "No supported input format for channelcount=1, sample_format=F32 and sample_rate={}",
                INPUT_SAMPLE_RATE
            );
        }

        let chosen_input_config = supported_input_configs[0];

        let supported_input_buffer_size = chosen_input_config.buffer_size();
        let chosen_input_buffer_size = match supported_input_buffer_size {
            SupportedBufferSize::Range { min: m, max: _ } => BufferSize::Fixed(*m),

            _ => BufferSize::Default,
        };

        let stream_config = StreamConfig {
            channels: chosen_input_config.channels(),
            sample_rate: INPUT_SAMPLE_RATE,
            buffer_size: chosen_input_buffer_size,
        };

        let input = AudioStream::new_input(input_device, stream_config, rb_producer)?;
        Ok(input)
    }
}
