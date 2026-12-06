use std::time::Duration;

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::Color,
    text::{Line, Span},
    widgets::Paragraph,
};

use super::Integrity;
use crate::{
    inventory::{BATTERY_SEGMENTS, BatteryCharge},
    locale::SystemReportStrings,
    terminal::theme,
};

const LOGO: &str = concat!(" ####.\n", " ##  #\n", " ####'\n", " ## \\ \n", " ##  \\",);
const LOGO_COLOR: Color = Color::Rgb(184, 210, 220);
const CORE_COUNT: usize = 8;
const BAR_GLYPHS: [char; 9] = [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
const CHARGE_BLINK: Duration = Duration::from_millis(500);

fn chassis_reading(labels: &SystemReportStrings, condition: Integrity) -> &str {
    match condition {
        Integrity::Operational => &labels.chassis_healthy,
        Integrity::Damaged => &labels.chassis_damaged,
        Integrity::Critical => &labels.chassis_critical,
        Integrity::Offline => &labels.no_data,
    }
}

fn core_activity(health: u8, time: f32, core: usize) -> f32 {
    if health == 0 {
        return 0.0;
    }
    let phase = core as f32 * 1.7;
    let smooth = 0.56 + 0.19 * (time * 1.7 + phase).sin() + 0.12 * (time * 1.1 + phase * 1.5).cos();
    // У каждого ядра своя фаза. Повреждение усиливает вклад быстрых колебаний.
    let irregular = 0.52
        + 0.31 * (time * 9.1 + phase * 2.7).sin()
        + 0.24 * (time * 13.7 + phase * 0.6).cos()
        + 0.20 * (time * 21.4 + phase * 1.3).sin();
    let damage = f32::from(100_u8.saturating_sub(health)) / 100.0;
    (smooth + (irregular - smooth) * damage.powi(2)).clamp(0.0, 1.0)
}

fn draw_cores(frame: &mut Frame, area: Rect, health: u8, elapsed: Duration, color: Color) {
    let steps = BAR_GLYPHS.len() - 1;
    let max_fill = usize::from(area.height) * steps;
    let time = elapsed.as_secs_f32();
    let heights: [usize; CORE_COUNT] = std::array::from_fn(|core| {
        // Одно деление оставляет на графике видимую отметку остановившегося ядра.
        ((core_activity(health, time, core) * max_fill as f32).round() as usize).max(1)
    });
    let lines: Vec<_> = (0..usize::from(area.height))
        .rev()
        .map(|row| {
            let mut line = String::new();
            for (core, &height) in heights.iter().enumerate() {
                if core > 0 {
                    line.push(' ');
                }
                let glyph = BAR_GLYPHS[height.saturating_sub(row * steps).min(steps)];
                line.push(glyph);
                line.push(glyph);
            }
            Line::styled(line, color)
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), area);
}

pub(super) fn draw(
    frame: &mut Frame,
    area: Rect,
    labels: &SystemReportStrings,
    health: u8,
    charge: BatteryCharge,
    elapsed: Duration,
) {
    use Constraint::{Fill, Length};

    let condition = Integrity::from_health(health);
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

    let [os, rule, battery, timer, chassis, processor, chart] = Layout::vertical([
        Length(1),
        Length(1),
        Length(1),
        Length(1),
        Length(1),
        Length(1),
        Fill(1),
    ])
    .areas(report);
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

    draw_field(frame, battery, &labels.charge, charge_bar(charge, elapsed));
    draw_field(
        frame,
        timer,
        &labels.shutdown,
        Line::styled(countdown(charge.remaining()), LOGO_COLOR),
    );
    draw_field(
        frame,
        chassis,
        &labels.chassis,
        Line::styled(chassis_reading(labels, condition), theme::TEXT),
    );
    frame.render_widget(
        Line::styled(labels.processor.as_str(), theme::SECONDARY),
        processor,
    );
    draw_cores(frame, chart, health, elapsed, condition.color());
}

fn charge_bar(charge: BatteryCharge, elapsed: Duration) -> Line<'static> {
    let segments = charge.segments();
    let mut spans = vec![
        Span::styled("[", theme::SECONDARY),
        Span::styled("#".repeat(segments.saturating_sub(1)), LOGO_COLOR),
    ];
    if segments != 0 {
        let lit = (elapsed.as_millis() / CHARGE_BLINK.as_millis()).is_multiple_of(2);
        spans.push(Span::styled(
            "#",
            if lit { LOGO_COLOR } else { theme::PANEL },
        ));
    }
    spans.extend([
        Span::styled(
            "_".repeat(BATTERY_SEGMENTS as usize - segments),
            theme::MUTED,
        ),
        Span::styled("]", theme::SECONDARY),
    ]);
    Line::from(spans)
}

fn countdown(remaining: Duration) -> String {
    let seconds = remaining.as_secs() + u64::from(remaining.subsec_nanos() != 0);
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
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
    fn countdown_shows_zero_only_when_empty_and_only_the_active_hash_blinks() {
        use crate::inventory::Inventory;

        let tick = Duration::from_millis(1);
        assert_eq!(countdown(Duration::from_secs(60) + tick), "01:01");
        assert_eq!(countdown(tick), "00:01");
        assert_eq!(countdown(Duration::ZERO), "00:00");

        let mut inventory = Inventory::default();
        let lit = charge_bar(inventory.charge(), Duration::ZERO);
        let dimmed = charge_bar(inventory.charge(), CHARGE_BLINK);
        assert_eq!(lit.to_string(), "[######___]");
        assert_eq!(lit.to_string(), dimmed.to_string());
        assert_eq!(lit.spans[1].content, "#####");
        assert_eq!(lit.spans[1], dimmed.spans[1]);
        assert_eq!(lit.spans[2].content, "#");
        assert_eq!(lit.spans[2].style.fg, Some(LOGO_COLOR));
        assert_eq!(dimmed.spans[2].style.fg, Some(theme::PANEL));
        assert_eq!(lit.spans[3], dimmed.spans[3]);

        inventory.drain_battery(Duration::MAX);
        assert_eq!(
            charge_bar(inventory.charge(), CHARGE_BLINK).to_string(),
            "[_________]"
        );
    }

    #[test]
    fn damaged_cores_fluctuate_faster_and_stop_at_zero() {
        fn movement(health: u8) -> f32 {
            (0..CORE_COUNT)
                .map(|core| {
                    (0..240)
                        .map(|frame| {
                            let time = frame as f32 / 30.0;
                            let current = core_activity(health, time, core);
                            let next = core_activity(health, time + 1.0 / 30.0, core);
                            (next - current).abs()
                        })
                        .sum::<f32>()
                })
                .sum()
        }

        assert_ne!(core_activity(100, 0.0, 0), core_activity(100, 0.0, 1));
        assert!(movement(100) > 0.0);
        assert!(movement(55) > movement(100));
        assert!(movement(15) > movement(55));
        assert_eq!(movement(0), 0.0);
    }
}
