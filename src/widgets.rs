use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::widgets::{Block, Widget};

pub struct VertialMeter<'a> {
    level_db: f32,
    floor_db: f32,
    block: Option<Block<'a>>,
}

impl<'a> VertialMeter<'a> {
    pub(crate) fn new(level: f32, floor: f32) -> VertialMeter<'a> {
        VertialMeter {
            level_db: level,
            floor_db: floor,
            block: None,
        }
    }
    pub fn block(mut self, block: Block<'a>) -> Self {
        self.block = Some(block);
        self
    }
}

impl Widget for VertialMeter<'_> {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        let inner = self.block.as_ref().map_or(area, |b| b.inner(area));

        if let Some(block) = self.block {
            block.render(area, buf);
        }

        let bar_width = 3; // reserve rest of `area` for scale labels
        let pct = ((self.level_db - self.floor_db) / -self.floor_db).clamp(0.0, 1.0);
        let filled_rows = (pct * inner.height as f32) as u16;

        for y in 0..inner.height {
            let row = inner.y + y;
            let is_filled = y >= inner.height - filled_rows;
            if is_filled {
                buf.set_string(
                    inner.x,
                    row,
                    "█".repeat(bar_width as usize),
                    Style::default().fg(Color::Green),
                );
            }
        }

        // scale marks alongside, e.g. every -20dB
        for mark_db in [0, -20, -40, -60] {
            let y = inner.y + inner.height
                - ((mark_db as f32 - self.floor_db) / -self.floor_db * inner.height as f32) as u16;
            buf.set_string(
                inner.x + bar_width + 1,
                y.min(inner.bottom() - 1),
                format!("{mark_db}"),
                Style::default(),
            );
        }
    }
}
