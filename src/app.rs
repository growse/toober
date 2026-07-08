use crate::stream_with_meter::{FLOOR, StreamWithMeter};
use crate::widgets::vertical_meter::VerticalMeter;
use crate::{INPUT_SAMPLE_RATE, humanize_sample_rate};
use anyhow::Result;
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::Constraint::{Fill, Length};
use ratatui::layout::Direction::{Horizontal, Vertical};
use ratatui::layout::Layout;
use ratatui::prelude::{Color, Line, Span, Style, Text};
use ratatui::symbols::Marker;
use ratatui::symbols::merge::MergeStrategy;
use ratatui::widgets::canvas::{Canvas, Map, MapResolution};
use ratatui::widgets::{Block, Borders, Paragraph};
use std::ffi::c_int;
use std::io::Stdout;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Instant;
use tui_checkbox::Checkbox;
use tui_logger::TuiLoggerWidget;

pub struct App {
    pub(crate) input: StreamWithMeter,
    pub(crate) shutdown_rx: Receiver<c_int>,
    pub(crate) shutdown_tx: Sender<c_int>,
    pub(crate) input_peak_hold_db: f32,
    pub(crate) input_peak_hold_last_update: Instant,
}

impl App {
    pub(crate) fn new(
        input: StreamWithMeter,
        shutdown_rx: Receiver<c_int>,
        shutdown_tx: Sender<c_int>,
    ) -> App {
        App {
            input,
            shutdown_rx,
            shutdown_tx,
            input_peak_hold_db: FLOOR,
            input_peak_hold_last_update: Instant::now(),
        }
    }
}

impl App {
    pub(crate) fn toggle_input(&mut self) -> Result<()> {
        self.input.toggle()?;
        Ok(())
    }
}

impl App {
    pub(crate) fn draw(&self, terminal: &mut Terminal<CrosstermBackend<Stdout>>) -> Result<()> {
        terminal.draw(|frame| {
            let my_border = Block::default()
                .merge_borders(MergeStrategy::Replace)
                .borders(Borders::ALL);
            // Header
            let header = Paragraph::new("I have no idea what's going on.")
                .block(my_border.clone().title("TOOBER"));

            // Input widget
            let input_header_text = Text::from(vec![
                Line::from(Span::styled("Input", Style::default().fg(Color::Cyan))),
                Line::from(vec![
                    Span::styled(
                        humanize_sample_rate(INPUT_SAMPLE_RATE),
                        Style::default().fg(Color::Red),
                    ),
                    Span::raw(" "),
                    Span::styled("32bit", Style::default().fg(Color::Yellow)),
                ]),
            ]);

            let input_header = Paragraph::new(input_header_text).block(my_border.clone());

            let input_control = Checkbox::new("Muted", self.input.is_muted())
                .checked_symbol("● ")
                .unchecked_symbol("○ ")
                .block(my_border.clone());

            let input_meter =
                VerticalMeter::new(self.input.level(), self.input_peak_hold_db, FLOOR)
                    .block(my_border.clone());

            // Output widget
            let output_header = Paragraph::new("Output")
                .block(Block::default().borders(Borders::LEFT | Borders::BOTTOM | Borders::TOP));

            let output_control = Checkbox::new("Muted", true)
                .checked_symbol("● ")
                .unchecked_symbol("○ ")
                .block(Block::default().borders(Borders::LEFT | Borders::BOTTOM | Borders::TOP));

            let output_meter = VerticalMeter::new(FLOOR, FLOOR, FLOOR)
                .block(Block::default().borders(Borders::LEFT));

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
                .constraints([Length(3), Length(3), Fill(1)])
                .split(body_chunks[0]);

            let main_panel = Layout::default()
                .direction(Vertical)
                .constraints([Fill(1), Length(10)])
                .split(body_chunks[1]);

            let output_bit = Layout::default()
                .direction(Vertical)
                .constraints([Length(3), Length(3), Fill(1)])
                .split(body_chunks[2]);

            let main_canvas = Canvas::default()
                .x_bounds([-180.0, 180.0])
                .y_bounds([-90.0, 90.0])
                .marker(Marker::Braille)
                .paint(|ctx| {
                    ctx.draw(&Map {
                        resolution: MapResolution::High,
                        color: Color::White,
                    });
                });

            // Render
            frame.render_widget(header, root_chunks[0]);

            frame.render_widget(input_header, input_bit[0]);
            frame.render_widget(input_control, input_bit[1]);
            frame.render_widget(input_meter, input_bit[2]);

            frame.render_widget(main_canvas, main_panel[0]);
            frame.render_widget(TuiLoggerWidget::default().block(my_border), main_panel[1]);

            frame.render_widget(output_header, output_bit[0]);
            frame.render_widget(output_control, output_bit[1]);
            frame.render_widget(output_meter, output_bit[2]);
        })?;
        Ok(())
    }
}

impl App {
    pub(crate) fn stop(&self) -> Result<()> {
        self.input.stop()
    }
}
