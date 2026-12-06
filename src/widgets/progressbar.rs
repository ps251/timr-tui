use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    symbols::line,
    widgets::{Fill, Widget},
};

#[derive(Debug, Clone)]
pub struct Progressbar {
    pub percentage: u16,
}

impl Progressbar {
    pub fn new(percentage: u16) -> Self {
        Self { percentage }
    }

    pub(crate) fn areas(&self, area: Rect) -> [Rect; 2] {
        Layout::horizontal([Constraint::Percentage(self.percentage), Constraint::Fill(0)])
            .areas(area)
    }
}

impl Widget for Progressbar {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let [h1, h2] = self.areas(area);
        Fill::new(line::THICK_HORIZONTAL).render(h1, buf);
        Fill::new(line::HORIZONTAL).render(h2, buf);
    }
}

/// Elapsed millis at which a progress bar of `width` cells changes next
/// (percentage = `elapsed_ms * 100 / total_ms`)
pub fn next_step(elapsed_ms: u128, total_ms: u128, width: u16) -> Option<u128> {
    if total_ms == 0 {
        return None;
    }
    let filled =
        |percentage: u16| Progressbar::new(percentage).areas(Rect::new(0, 0, width, 1))[0].width;
    let percentage = (elapsed_ms * 100 / total_ms).min(100) as u16;
    let current = filled(percentage);
    if filled(100) == current {
        return None;
    }
    // first percentage with a different width
    let (mut low, mut high) = (percentage + 1, 100);
    while low < high {
        let mid = (low + high) / 2;
        if filled(mid) == current {
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    Some((u128::from(low) * total_ms).div_ceil(100))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_step_by_width() {
        // 200 cells: each percent changes the bar
        assert_eq!(next_step(0, 60_000, 200), Some(600));
        assert_eq!(next_step(600, 60_000, 200), Some(1_200));
        // 10 cells: rounded, every 10 percent
        assert_eq!(next_step(0, 60_000, 10), Some(3_000));
        assert_eq!(next_step(3_000, 60_000, 10), Some(9_000));
        // complete or empty
        assert_eq!(next_step(60_000, 60_000, 200), None);
        assert_eq!(next_step(0, 0, 200), None);
    }
}
