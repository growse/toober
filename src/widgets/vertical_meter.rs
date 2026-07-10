use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::widgets::{Block, Widget};

pub struct VerticalMeter<'a> {
    /// The current level to draw the meter at
    level_db: f32,
    /// The peak indicator level
    peak_hold_db: f32,
    /// The level floor
    floor_db: f32,
    /// Holds the block for borders etc.
    block: Option<Block<'a>>,
}

impl<'a> VerticalMeter<'a> {
    pub(crate) fn new(level_db: f32, peak_hold_db: f32, floor_db: f32) -> VerticalMeter<'a> {
        VerticalMeter {
            level_db,
            peak_hold_db,
            floor_db,
            block: None,
        }
    }
    pub fn block(mut self, block: Block<'a>) -> Self {
        self.block = Some(block);
        self
    }
}

const YELLOW_THRESHOLD: i32 = -9;
const RED_THRESHOLD: i32 = -3;

// TODO make this a StateWidget for storing the peaks in
impl Widget for VerticalMeter<'_> {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        let inner = self.block.as_ref().map_or(area, |b| b.inner(area));

        if let Some(block) = self.block {
            block.render(area, buf);
        }

        let bar_width = area.width - 5; // reserve rest of `area` for scale labels

        // This turns any db level to a percentage fill.
        let pct = |db: f32| ((db - self.floor_db) / -self.floor_db).clamp(0.0, 1.0);

        // The number of rows to draw filled in
        let filled_rows = (pct(self.level_db) * inner.height as f32) as u16;
        // Where we start colouring yellow
        let yellow_boundary_row =
            inner.height - (pct(YELLOW_THRESHOLD as f32) * inner.height as f32) as u16;
        // Where we start colouring red
        let red_boundary_row =
            inner.height - (pct(RED_THRESHOLD as f32) * inner.height as f32) as u16;
        let peak_row = inner.height - (pct(self.peak_hold_db) * inner.height as f32) as u16;

        let row_to_colour = |y: u16| -> Color {
            if y < red_boundary_row {
                Color::Red
            } else if y < yellow_boundary_row {
                Color::Yellow
            } else {
                Color::Green
            }
        };

        // loop from the top down
        for y in 0..inner.height {
            let row = inner.y + y;
            let is_filled = y >= inner.height - filled_rows;
            if is_filled {
                buf.set_string(
                    inner.x,
                    row,
                    "█".repeat(bar_width as usize),
                    Style::default().fg(row_to_colour(y)),
                );
            } else if y == peak_row {
                buf.set_string(
                    inner.x,
                    inner.y + peak_row,
                    "▔".repeat(bar_width as usize),
                    Style::default().fg(row_to_colour(y)),
                );
            }
        }

        // scale marks alongside, e.g. every -20dB
        for mark_db in (0..=39).step_by(3).map(|db| -db).collect::<Vec<_>>() {
            let y = inner.y + inner.height
                - ((mark_db as f32 - self.floor_db) / -self.floor_db * inner.height as f32) as u16;
            buf.set_string(
                inner.x + bar_width + 1,
                y.min(inner.bottom() - 1),
                format!("{mark_db:>3}"),
                if mark_db < YELLOW_THRESHOLD {
                    Style::new().fg(Color::Cyan)
                } else if mark_db < RED_THRESHOLD {
                    Style::new().fg(Color::Yellow)
                } else {
                    Style::new().fg(Color::Red)
                },
            );
        }
    }
}
