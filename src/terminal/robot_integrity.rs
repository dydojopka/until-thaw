mod diagrams;
mod processor_console;
mod system_report;

use std::time::Duration;

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    widgets::Paragraph,
};

use crate::{
    inventory::{BatteryCharge, INITIAL_PROCESSOR_HEALTH},
    locale::{InventoryStrings, ProcessorConsoleStrings},
};

const DEMO_HEALTH: [u8; 8] = [INITIAL_PROCESSOR_HEALTH, 74, 60, 50, 49, 35, 15, 0];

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
            1..=49 => Self::Critical,
            50..=74 => Self::Damaged,
            _ => Self::Operational,
        }
    }

    fn label(self, labels: &InventoryStrings) -> &str {
        match self {
            Self::Operational => &labels.operational,
            Self::Damaged => &labels.damaged,
            Self::Critical => &labels.critical,
            Self::Offline => &labels.offline,
        }
    }

    fn color(self) -> Color {
        match self {
            Self::Operational => Color::Rgb(146, 211, 172),
            Self::Damaged => Color::Rgb(238, 188, 115),
            Self::Critical => Color::Rgb(255, 131, 129),
            Self::Offline => Color::Rgb(164, 161, 168),
        }
    }
}

pub(super) struct Preview {
    indicator: Indicator,
    health: u8,
    elapsed: Duration,
    console: processor_console::Console,
}

impl Default for Preview {
    fn default() -> Self {
        Self {
            indicator: Indicator::SystemReport,
            health: INITIAL_PROCESSOR_HEALTH,
            elapsed: Duration::ZERO,
            console: processor_console::Console::default(),
        }
    }
}

impl Preview {
    pub fn select(&mut self, indicator: Indicator) {
        self.indicator = indicator;
        self.elapsed = Duration::ZERO;
    }

    pub fn cycle_condition(&mut self) {
        self.health = DEMO_HEALTH
            .into_iter()
            .find(|&level| level < self.health)
            .unwrap_or(INITIAL_PROCESSOR_HEALTH);
        self.console.record_health(self.health);
        if self.indicator != Indicator::SystemReport {
            self.elapsed = Duration::ZERO;
        }
    }

    pub fn advance(&mut self, delta: Duration) {
        self.elapsed += delta;
        self.console.advance(delta, self.health);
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

    pub fn draw(
        &self,
        frame: &mut Frame,
        area: Rect,
        labels: &InventoryStrings,
        charge: BatteryCharge,
    ) {
        use Constraint::{Fill, Length};

        let draw_diagram = match self.indicator {
            Indicator::SystemReport => {
                system_report::draw(
                    frame,
                    area,
                    &labels.system_report,
                    self.health,
                    charge,
                    self.elapsed,
                );
                return;
            }
            Indicator::Relay => diagrams::draw_relay,
            Indicator::Handshake => diagrams::draw_handshake,
            Indicator::Matrix => diagrams::draw_matrix,
            Indicator::Circuit => diagrams::draw_circuit,
        };

        let condition = Integrity::from_health(self.health);
        let color = condition.color();
        let [_, diagram, status, _] =
            Layout::vertical([Fill(1), Length(diagrams::HEIGHT), Length(1), Fill(1)]).areas(area);
        if diagram.width >= diagrams::WIDTH && diagram.height == diagrams::HEIGHT {
            let diagram = Rect {
                x: diagram.x + (diagram.width - diagrams::WIDTH) / 2,
                width: diagrams::WIDTH,
                ..diagram
            };
            draw_diagram(frame, diagram, condition, color, self.elapsed);
        }
        frame.render_widget(
            Paragraph::new(condition.label(labels))
                .centered()
                .style(Style::new().fg(color).add_modifier(Modifier::BOLD)),
            status,
        );
    }

    pub fn draw_console(&self, frame: &mut Frame, area: Rect, labels: &ProcessorConsoleStrings) {
        self.console.draw(frame, area, labels);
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
            (1, 49, &labels.critical),
            (50, 74, &labels.damaged),
            (75, 100, &labels.operational),
        ];
        let mut colors = Vec::new();
        for (min, max, expected) in cases {
            let condition = Integrity::from_health(min);
            let color = condition.color();
            assert_eq!(condition.label(&labels), expected);
            assert_eq!(Integrity::from_health(max), condition);
            assert!(!colors.contains(&color));
            colors.push(color);
        }
        Ok(())
    }

    #[test]
    fn switching_preview_restarts_animation_and_keeps_the_condition() {
        let mut preview = Preview::default();
        let start = preview.health;
        assert_eq!(Integrity::from_health(start), Integrity::Operational);
        preview.advance(Duration::from_secs(2));
        preview.select(Indicator::Relay);
        assert_eq!(preview.indicator, Indicator::Relay);
        assert_eq!(preview.health, start);
        assert_eq!(preview.elapsed, Duration::ZERO);

        for expected in [74, 60, 50, 49, 35, 15, 0, start] {
            preview.advance(Duration::from_secs(1));
            preview.cycle_condition();
            assert_eq!(preview.indicator, Indicator::Relay);
            assert_eq!(preview.health, expected);
            assert_eq!(preview.elapsed, Duration::ZERO);
        }
    }
}
