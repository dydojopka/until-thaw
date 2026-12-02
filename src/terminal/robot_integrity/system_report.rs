use std::time::Duration;

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::Color,
    text::{Line, Span},
    widgets::Paragraph,
};

use super::Integrity;
use crate::{inventory::BATTERY_SEGMENTS, locale::SystemReportStrings, terminal::theme};

pub(super) const WIDTH: u16 = 35;
const LOGO: &str = concat!(" ####.\n", " ##  #\n", " ####'\n", " ## \\ \n", " ##  \\",);
const LOGO_COLOR: Color = Color::Rgb(184, 210, 220);

fn chassis_reading(labels: &SystemReportStrings, condition: Integrity) -> &str {
    match condition {
        Integrity::Operational => &labels.chassis_healthy,
        Integrity::Damaged => &labels.chassis_damaged,
        Integrity::Critical => &labels.chassis_critical,
        Integrity::Offline => &labels.no_data,
    }
}

fn processor_trace(condition: Integrity, elapsed: Duration) -> String {
    let cycle: &[u8] = match condition {
        Integrity::Operational => b"__|--|",
        Integrity::Damaged => b"__|--|_____|-|____",
        Integrity::Critical => b"_______|-|____________",
        Integrity::Offline => b"_",
    };
    let head = (elapsed.as_millis() / 160 % cycle.len() as u128) as usize;
    (0..11)
        .map(|column| char::from(cycle[(head + column) % cycle.len()]))
        .collect()
}

pub(super) fn draw(
    frame: &mut Frame,
    area: Rect,
    labels: &SystemReportStrings,
    condition: Integrity,
    color: Color,
    charge: u8,
    elapsed: Duration,
) {
    use Constraint::{Fill, Length};

    let [logo, report] = Layout::horizontal([Length(9), Fill(1)])
        .spacing(2)
        .areas(area);
    let [_, emblem, model] = Layout::vertical([Length(1), Length(5), Length(1)]).areas(logo);
    frame.render_widget(Paragraph::new(LOGO).centered().style(LOGO_COLOR), emblem);
    frame.render_widget(
        Paragraph::new(labels.model.as_str())
            .centered()
            .style(LOGO_COLOR),
        model,
    );

    let [_, os, rule, processor, battery, chassis, _] =
        Layout::vertical([Length(1); 7]).areas(report);
    draw_field(
        frame,
        os,
        &labels.os,
        Line::styled(labels.os_name.as_str(), LOGO_COLOR),
    );
    frame.render_widget(
        Paragraph::new("─".repeat(usize::from(rule.width))).style(theme::BORDER),
        rule,
    );

    draw_field(
        frame,
        processor,
        &labels.processor,
        Line::styled(processor_trace(condition, elapsed), color),
    );
    draw_field(
        frame,
        battery,
        &labels.charge,
        Line::from(vec![
            Span::styled("[", theme::SECONDARY),
            Span::styled("#".repeat(usize::from(charge)), LOGO_COLOR),
            Span::styled(
                "_".repeat(usize::from(BATTERY_SEGMENTS - charge)),
                theme::MUTED,
            ),
            Span::styled("]", theme::SECONDARY),
        ]),
    );
    draw_field(
        frame,
        chassis,
        &labels.chassis,
        Line::styled(chassis_reading(labels, condition), theme::TEXT),
    );
}

fn draw_field(frame: &mut Frame, area: Rect, label: &str, value: Line<'_>) {
    use Constraint::{Fill, Length};

    let [name, reading] = Layout::horizontal([Length(11), Fill(1)])
        .spacing(1)
        .areas(area);
    frame.render_widget(Paragraph::new(label).style(theme::SECONDARY), name);
    frame.render_widget(value, reading);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processor_clock_scrolls_and_shows_distinct_failure_patterns() {
        let start = Duration::ZERO;
        let next = Duration::from_millis(160);
        let nominal = processor_trace(Integrity::Operational, start);
        let damaged = processor_trace(Integrity::Damaged, start);
        assert_eq!(nominal, "__|--|__|--");
        assert_ne!(nominal, processor_trace(Integrity::Operational, next));
        assert_ne!(damaged, nominal);
        assert_ne!(damaged, processor_trace(Integrity::Critical, start));
        assert_eq!(processor_trace(Integrity::Offline, next), "___________");
    }
}
