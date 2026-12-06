use std::{collections::VecDeque, time::Duration};

use ratatui::{
    Frame,
    layout::Rect,
    text::{Line, Span},
    widgets::Paragraph,
};

use super::Integrity;
use crate::{locale::ProcessorConsoleStrings, terminal::theme};

const INFO_INTERVAL: Duration = Duration::from_secs(8);
const HISTORY_LIMIT: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    condition: Integrity,
    index: usize,
}

pub(super) struct Console {
    entries: VecDeque<Entry>,
    next_message: [usize; 4],
    info_timer: Duration,
    alert_timer: Option<Duration>,
}

impl Default for Console {
    fn default() -> Self {
        let mut console = Self {
            entries: VecDeque::new(),
            next_message: [0; 4],
            info_timer: INFO_INTERVAL,
            alert_timer: None,
        };
        console.push(Integrity::Operational);
        console
    }
}

impl Console {
    pub fn record_health(&mut self, health: u8) {
        let condition = Integrity::from_health(health);
        if condition == Integrity::Operational {
            self.info_timer = INFO_INTERVAL;
        }
        self.push(condition);
        self.alert_timer = alert_interval(health);
    }

    pub fn advance(&mut self, delta: Duration, health: u8) {
        self.info_timer = self.info_timer.saturating_sub(delta);
        if self.info_timer.is_zero() {
            self.push(Integrity::Operational);
            self.info_timer = INFO_INTERVAL;
        }
        if let Some(remaining) = &mut self.alert_timer {
            *remaining = remaining.saturating_sub(delta);
            if remaining.is_zero() {
                self.record_health(health);
            }
        }
    }

    pub fn draw(&self, frame: &mut Frame, area: Rect, labels: &ProcessorConsoleStrings) {
        let first = self.entries.len().saturating_sub(usize::from(area.height));
        let lines: Vec<_> = self
            .entries
            .iter()
            .skip(first)
            .map(|&entry| entry.line(labels))
            .collect();
        frame.render_widget(Paragraph::new(lines), area);
    }

    fn push(&mut self, condition: Integrity) {
        if self.entries.len() == HISTORY_LIMIT {
            self.entries.pop_front();
        }
        let index = &mut self.next_message[condition as usize];
        self.entries.push_back(Entry {
            condition,
            index: *index,
        });
        *index = index.wrapping_add(1);
    }
}

impl Entry {
    fn line(self, labels: &ProcessorConsoleStrings) -> Line<'_> {
        let (tag, body, color) = match self.condition {
            Integrity::Operational => (
                &labels.info_tag,
                message(&labels.info, self.index),
                self.condition.color(),
            ),
            Integrity::Damaged => (
                &labels.warning_tag,
                message(&labels.warning, self.index),
                self.condition.color(),
            ),
            Integrity::Critical => (
                &labels.error_tag,
                message(&labels.error, self.index),
                self.condition.color(),
            ),
            Integrity::Offline => {
                let variant = self.index % (labels.offline_variants.len() + 1);
                let body = match variant {
                    0 => labels.offline.as_str(),
                    variant => labels.offline_variants[variant - 1].as_str(),
                };
                (&labels.error_tag, body, Integrity::Critical.color())
            }
        };
        Line::from(vec![
            Span::styled(tag.as_str(), color),
            Span::raw(" "),
            Span::styled(body, theme::TEXT),
        ])
    }
}

fn message(messages: &[String], index: usize) -> &str {
    messages
        .get(index % messages.len().max(1))
        .map_or("", String::as_str)
}

fn alert_interval(health: u8) -> Option<Duration> {
    let millis = match Integrity::from_health(health) {
        Integrity::Operational => return None,
        Integrity::Damaged => 2_300 + u64::from(health - 50) * 170,
        Integrity::Critical | Integrity::Offline => 650 + u64::from(health) * 30,
    };
    Some(Duration::from_millis(millis))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_state_cycles_its_messages_and_fits_the_console()
    -> Result<(), Box<dyn std::error::Error>> {
        use std::{collections::HashSet, path::Path};

        let locales = Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
        let labels = crate::locale::Strings::load(&locales, "ru")?
            .inventory
            .system_report
            .console;
        let mut offline = vec![labels.offline.clone()];
        offline.extend_from_slice(&labels.offline_variants);
        for (health, tag, messages) in [
            (100, &labels.info_tag, &labels.info[..]),
            (50, &labels.warning_tag, &labels.warning[..]),
            (49, &labels.error_tag, &labels.error[..]),
            (0, &labels.error_tag, &offline[..]),
        ] {
            let mut console = Console::default();
            if health < 100 {
                console.record_health(health);
            }
            let interval = alert_interval(health).unwrap_or(INFO_INTERVAL);
            assert_eq!(
                messages.iter().collect::<HashSet<_>>().len(),
                messages.len()
            );
            assert!(messages.len() > 1);
            for expected in messages.iter().chain(messages.first()) {
                let entry = console.entries.back().ok_or("empty console")?;
                let line = entry.line(&labels);
                assert_eq!(line.to_string(), format!("{tag} {expected}"));
                // У панели ширина 37 столбцов, два занимает рамка и ещё два — отступы.
                assert!(line.width() <= 33 && expected.is_ascii(), "{line}");
                console.advance(interval, health);
            }
        }
        Ok(())
    }

    #[test]
    fn alerts_accelerate_all_the_way_to_shutdown() {
        assert_eq!(alert_interval(75), None);
        for health in 1..=74 {
            assert!(alert_interval(health) > alert_interval(health - 1));
        }
    }

    #[test]
    fn console_keeps_recent_entries_and_updates_its_cadence_on_damage() {
        let mut console = Console::default();
        let tick = Duration::from_millis(1);

        console.advance(INFO_INTERVAL - tick, 100);
        assert_eq!(console.entries.len(), 1);
        console.advance(tick, 100);
        assert_eq!(
            console.entries.back(),
            Some(&Entry {
                condition: Integrity::Operational,
                index: 1
            })
        );

        console.record_health(50);
        assert_eq!(
            console.entries.back(),
            Some(&Entry {
                condition: Integrity::Damaged,
                index: 0
            })
        );
        let until_warning = Duration::from_millis(2_300);
        console.advance(until_warning - tick, 50);
        assert_eq!(console.entries.len(), 3);
        console.advance(tick, 50);
        assert_eq!(
            console.entries.back(),
            Some(&Entry {
                condition: Integrity::Damaged,
                index: 1
            })
        );

        console.record_health(49);
        assert_eq!(
            console.entries.back(),
            Some(&Entry {
                condition: Integrity::Critical,
                index: 0
            })
        );
        console.record_health(0);
        for _ in 0..HISTORY_LIMIT {
            console.advance(Duration::from_millis(650), 0);
        }
        assert_eq!(console.entries.len(), HISTORY_LIMIT);
        assert_eq!(
            console.entries.back(),
            Some(&Entry {
                condition: Integrity::Offline,
                index: HISTORY_LIMIT
            })
        );

        console.record_health(100);
        console.advance(Duration::from_secs(7), 100);
        assert!(matches!(
            console.entries.back(),
            Some(Entry {
                condition: Integrity::Operational,
                ..
            })
        ));
        assert_eq!(console.alert_timer, None);
    }
}
