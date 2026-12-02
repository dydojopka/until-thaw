mod diagrams;
mod system_report;

use std::time::Duration;

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    widgets::Paragraph,
};

use crate::{inventory::INITIAL_PROCESSOR_HEALTH, locale::InventoryStrings};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Indicator {
    SystemReport,
    Relay,
    Handshake,
    Matrix,
    Circuit,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Integrity {
    Operational,
    Damaged,
    Critical,
    Offline,
}

impl Integrity {
    fn from_health(health: u8) -> Self {
        match health {
            0 => Self::Offline,
            1..=34 => Self::Critical,
            35..=74 => Self::Damaged,
            _ => Self::Operational,
        }
    }

    fn label_and_color(self, labels: &InventoryStrings) -> (&str, Color) {
        match self {
            Self::Operational => (&labels.operational, Color::Rgb(146, 211, 172)),
            Self::Damaged => (&labels.damaged, Color::Rgb(238, 188, 115)),
            Self::Critical => (&labels.critical, Color::Rgb(255, 131, 129)),
            Self::Offline => (&labels.offline, Color::Rgb(164, 161, 168)),
        }
    }

    fn next(self) -> Self {
        match self {
            Self::Operational => Self::Damaged,
            Self::Damaged => Self::Critical,
            Self::Critical => Self::Offline,
            Self::Offline => Self::Operational,
        }
    }
}

pub(super) struct Preview {
    indicator: Indicator,
    condition: Integrity,
    elapsed: Duration,
}

impl Default for Preview {
    fn default() -> Self {
        Self {
            indicator: Indicator::SystemReport,
            condition: Integrity::from_health(INITIAL_PROCESSOR_HEALTH),
            elapsed: Duration::ZERO,
        }
    }
}

impl Preview {
    pub fn select(&mut self, indicator: Indicator) {
        self.indicator = indicator;
        self.elapsed = Duration::ZERO;
    }

    pub fn cycle_condition(&mut self) {
        self.condition = self.condition.next();
        self.elapsed = Duration::ZERO;
    }

    pub fn advance(&mut self, delta: Duration) {
        self.elapsed += delta;
    }

    pub fn name<'a>(&self, labels: &'a InventoryStrings) -> &'a str {
        match self.indicator {
            Indicator::SystemReport => &labels.system_report.title,
            Indicator::Relay => &labels.indicator_relay,
            Indicator::Handshake => &labels.indicator_handshake,
            Indicator::Matrix => &labels.indicator_matrix,
            Indicator::Circuit => &labels.indicator_circuit,
        }
    }

    pub fn draw(&self, frame: &mut Frame, area: Rect, labels: &InventoryStrings, charge: u8) {
        use Constraint::{Fill, Length};

        let (label, color) = self.condition.label_and_color(labels);
        let [_, diagram, _, status, _] = Layout::vertical([
            Length(2),
            Length(diagrams::HEIGHT),
            Length(1),
            Length(1),
            Fill(1),
        ])
        .areas(area);
        let width = match self.indicator {
            Indicator::SystemReport => system_report::WIDTH,
            _ => diagrams::WIDTH,
        };
        if diagram.width >= width && diagram.height == diagrams::HEIGHT {
            let diagram = Rect {
                x: diagram.x + (diagram.width - width) / 2,
                width,
                ..diagram
            };
            match self.indicator {
                Indicator::SystemReport => system_report::draw(
                    frame,
                    diagram,
                    &labels.system_report,
                    self.condition,
                    color,
                    charge,
                    self.elapsed,
                ),
                Indicator::Relay => {
                    diagrams::draw_relay(frame, diagram, self.condition, color, self.elapsed)
                }
                Indicator::Handshake => {
                    diagrams::draw_handshake(frame, diagram, self.condition, color, self.elapsed)
                }
                Indicator::Matrix => {
                    diagrams::draw_matrix(frame, diagram, self.condition, color, self.elapsed)
                }
                Indicator::Circuit => {
                    diagrams::draw_circuit(frame, diagram, self.condition, color, self.elapsed)
                }
            }
        }
        if self.indicator != Indicator::SystemReport {
            frame.render_widget(
                Paragraph::new(label)
                    .centered()
                    .style(Style::new().fg(color).add_modifier(Modifier::BOLD)),
                status,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integrity_chooses_a_distinct_label_and_color_at_each_threshold()
    -> Result<(), Box<dyn std::error::Error>> {
        let locales = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
        let labels = crate::locale::Strings::load(&locales, "ru")?.inventory;
        let cases = [
            (0, 0, &labels.offline),
            (1, 34, &labels.critical),
            (35, 74, &labels.damaged),
            (75, 100, &labels.operational),
        ];
        let mut colors = Vec::new();
        for (min, max, expected) in cases {
            let (label, color) = Integrity::from_health(min).label_and_color(&labels);
            assert_eq!(label, expected);
            assert_eq!(
                Integrity::from_health(max).label_and_color(&labels),
                (label, color)
            );
            assert!(!colors.contains(&color));
            colors.push(color);
        }
        Ok(())
    }

    #[test]
    fn switching_preview_restarts_animation_and_keeps_the_condition() {
        let mut preview = Preview::default();
        let start = preview.condition;
        assert_eq!(start, Integrity::Operational);
        preview.advance(Duration::from_secs(2));
        preview.select(Indicator::Relay);
        assert_eq!(preview.indicator, Indicator::Relay);
        assert_eq!(preview.condition, start);
        assert_eq!(preview.elapsed, Duration::ZERO);

        for _ in 0..4 {
            preview.advance(Duration::from_secs(1));
            preview.cycle_condition();
            assert_eq!(preview.indicator, Indicator::Relay);
            assert_eq!(preview.elapsed, Duration::ZERO);
        }
        assert_eq!(preview.condition, start);
    }
}
