use crate::stream_with_meter::{FLOOR, StreamWithMeter};
use crate::widgets::VertialMeter;
use crate::{INPUT_SAMPLE_RATE, humanize_sample_rate};
use anyhow::Result;
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::Direction::{Horizontal, Vertical};
use ratatui::layout::{Constraint, Layout};
use ratatui::prelude::{Color, Line, Span, Style, Text};
use ratatui::widgets::{Block, Borders, Paragraph};
use std::ffi::c_int;
use std::io::Stdout;
use std::sync::mpsc::{Receiver, Sender};
use tui_logger::TuiLoggerWidget;

pub struct App {
    pub(crate) input: StreamWithMeter,
    pub(crate) shutdown_rx: Receiver<c_int>,
    pub(crate) shutdown_tx: Sender<c_int>,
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
            // Header
            let header = Paragraph::new("I have no idea what's going on.")
                .block(Block::default().borders(Borders::ALL).title("TOOBER"));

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

            let input_header = Paragraph::new(input_header_text)
                .block(Block::default().borders(Borders::RIGHT & Borders::BOTTOM));

            let _input_control = Paragraph::new("M")
                .block(Block::default().borders(Borders::RIGHT & Borders::BOTTOM));

            let input_meter = VertialMeter::new(self.input.level(), FLOOR)
                .block(Block::default().borders(Borders::RIGHT));

            // Layout
            let root_chunks = Layout::default()
                .direction(Vertical)
                .spacing(1)
                .constraints([Constraint::Length(3), Constraint::Min(0)])
                .split(frame.area());
            let body_chunks = Layout::default()
                .direction(Horizontal)
                .constraints([Constraint::Percentage(10), Constraint::Percentage(90)])
                .split(root_chunks[1]);

            let input_bit = Layout::default()
                .direction(Vertical)
                .constraints([Constraint::Length(3), Constraint::Min(0)])
                .split(body_chunks[0]);

            // Render
            frame.render_widget(header, root_chunks[0]);

            frame.render_widget(input_header, input_bit[0]);
            frame.render_widget(input_meter, input_bit[1]);

            frame.render_widget(TuiLoggerWidget::default(), body_chunks[1]);
        })?;
        Ok(())
    }
}

impl App {
    pub(crate) fn stop(&self) -> Result<()> {
        self.input.stop()
    }
}
