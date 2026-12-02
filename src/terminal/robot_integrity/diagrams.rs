use std::{ops::Range, time::Duration};

use ratatui::{Frame, layout::Rect, style::Color, text::Line, widgets::Paragraph};

use super::Integrity;
use crate::terminal::theme;

pub(super) const WIDTH: u16 = 17;
pub(super) const HEIGHT: u16 = 7;

fn phase(elapsed: Duration, step_ms: u64, steps: usize) -> usize {
    (elapsed.as_millis() / u128::from(step_ms) % steps as u128) as usize
}

const RELAY: &str = concat!(
    "\n\n\n",
    "o----o      o---o\n",
    "     :\n",
    "   .-+-------.\n",
    "   '(( [#] ))'",
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Lever {
    Open,
    Approaching,
    Closed,
}

fn lever_at(condition: Integrity, elapsed: Duration) -> Lever {
    match (condition, phase(elapsed, 160, 18)) {
        (Integrity::Operational, 2..=13) | (Integrity::Damaged, 8..=12) => Lever::Closed,
        (Integrity::Operational, 1)
        | (Integrity::Damaged, 2..=7)
        | (Integrity::Critical, 1..=2 | 6..=7) => Lever::Approaching,
        _ => Lever::Open,
    }
}

pub(super) fn draw_relay(
    frame: &mut Frame,
    area: Rect,
    condition: Integrity,
    color: Color,
    elapsed: Duration,
) {
    frame.render_widget(Paragraph::new(RELAY).style(theme::SECONDARY), area);
    let posture = lever_at(condition, elapsed);
    let lever: &[(u16, u16, char)] = match posture {
        Lever::Open => &[
            (6, 2, '/'),
            (7, 2, '/'),
            (8, 1, '/'),
            (9, 1, '/'),
            (10, 0, '/'),
            (11, 0, '/'),
        ],
        Lever::Approaching => &[
            (6, 3, '-'),
            (7, 2, '_'),
            (8, 2, '_'),
            (9, 2, '_'),
            (10, 2, '_'),
            (11, 2, '_'),
        ],
        Lever::Closed => &[
            (6, 3, '-'),
            (7, 3, '-'),
            (8, 3, '-'),
            (9, 3, '-'),
            (10, 3, '-'),
            (11, 3, '-'),
        ],
    };
    let buffer = frame.buffer_mut();
    for &(x, y, glyph) in lever {
        buffer[(area.x + x, area.y + y)]
            .set_char(glyph)
            .set_fg(color);
    }
    if posture == Lever::Closed {
        buffer[(area.x + 12, area.y + 3)].set_fg(color);
    }
}

const HANDSHAKE: &str = concat!(
    "\n",
    ".---.       .---.\n",
    "|   |       |   |\n",
    "| > o-------o < |\n",
    "|   |       |   |\n",
    "'---'       '---'",
);

fn packet_at(condition: Integrity, elapsed: Duration) -> Option<(u16, char)> {
    let step = phase(elapsed, 125, 32) as u16;
    match (condition, step) {
        (Integrity::Offline, _) => None,
        (_, 0..=8) => Some((4 + step, '>')),
        (Integrity::Damaged, 9..=15) => Some((12, 'o')),
        (Integrity::Operational, 9..=17) => Some((12 - (step - 9), '<')),
        (Integrity::Damaged, 16..=24) => Some((12 - (step - 16), '<')),
        _ => None,
    }
}

pub(super) fn draw_handshake(
    frame: &mut Frame,
    area: Rect,
    condition: Integrity,
    color: Color,
    elapsed: Duration,
) {
    frame.render_widget(Paragraph::new(HANDSHAKE).style(theme::SECONDARY), area);
    if let Some((x, glyph)) = packet_at(condition, elapsed) {
        frame.buffer_mut()[(area.x + x, area.y + 3)]
            .set_char(glyph)
            .set_fg(color);
    }
}

const MATRIX: &str = concat!(
    "  .-----------.\n",
    "  |           |\n",
    "  |           |\n",
    "  |           |\n",
    "  |           |\n",
    "  |           |\n",
    "  '-----------'",
);
const PATTERN: [&str; 5] = [
    "##. .#. #..",
    "#.# ##. .##",
    ".## ..# #.#",
    "##. #.# ..#",
    "#.. .## ##.",
];

fn scanned_row(condition: Integrity, elapsed: Duration) -> Option<usize> {
    let step = phase(elapsed, 220, 12);
    match (condition, step) {
        (Integrity::Operational, 0..=4)
        | (Integrity::Critical, 0..=1)
        | (Integrity::Damaged, 0..=1) => Some(step),
        (Integrity::Damaged, 2..=4) => Some(2),
        (Integrity::Damaged, 5..=6) => Some(step - 2),
        _ => None,
    }
}

pub(super) fn draw_matrix(
    frame: &mut Frame,
    area: Rect,
    condition: Integrity,
    color: Color,
    elapsed: Duration,
) {
    frame.render_widget(Paragraph::new(MATRIX).style(theme::SECONDARY), area);
    let scan = scanned_row(condition, elapsed);
    for (row, pattern) in PATTERN.into_iter().enumerate() {
        let pattern = match (condition, row) {
            (Integrity::Offline, _) => "           ",
            (Integrity::Damaged, 2) => ".##     #.#",
            (Integrity::Critical, 2..) => "... ... ...",
            _ => pattern,
        };
        let ink = if scan == Some(row) {
            color
        } else {
            theme::SECONDARY
        };
        let y = area.y + 1 + row as u16;
        frame.render_widget(Line::styled(pattern, ink), Rect::new(area.x + 3, y, 11, 1));
        if scan == Some(row) {
            let buffer = frame.buffer_mut();
            buffer[(area.x + 1, y)].set_char('>').set_fg(color);
            buffer[(area.x + 15, y)].set_char('<').set_fg(color);
        }
    }
}

const CIRCUIT: &str = concat!(
    "o---+-------+---o\n",
    "|   |       |   |\n",
    "|  .+-------+.  |\n",
    "+--| : : : : |--+\n",
    "|  '+-------+'  |\n",
    "|   |       |   |\n",
    "o---+-------+---o",
);

// Контрольный сигнал обходит внешнюю дорожку по часовой стрелке.
const CONTACTS: [(u16, u16); 28] = [
    (0, 0),
    (2, 0),
    (4, 0),
    (6, 0),
    (8, 0),
    (10, 0),
    (12, 0),
    (14, 0),
    (16, 0),
    (16, 1),
    (16, 2),
    (16, 3),
    (16, 4),
    (16, 5),
    (16, 6),
    (14, 6),
    (12, 6),
    (10, 6),
    (8, 6),
    (6, 6),
    (4, 6),
    (2, 6),
    (0, 6),
    (0, 5),
    (0, 4),
    (0, 3),
    (0, 2),
    (0, 1),
];
const CIRCUIT_STEP_MS: u64 = 125;

fn gap(condition: Integrity) -> Range<usize> {
    match condition {
        Integrity::Damaged => 10..13,
        Integrity::Critical => 5..7,
        Integrity::Operational | Integrity::Offline => 0..0,
    }
}

fn circuit_signal(condition: Integrity, elapsed: Duration) -> Option<(u16, u16)> {
    let step = phase(elapsed, CIRCUIT_STEP_MS, CONTACTS.len());
    match condition {
        Integrity::Operational => Some(CONTACTS[step]),
        Integrity::Damaged if !gap(condition).contains(&step) => Some(CONTACTS[step]),
        Integrity::Critical if step < gap(condition).start => Some(CONTACTS[step]),
        _ => None,
    }
}

pub(super) fn draw_circuit(
    frame: &mut Frame,
    area: Rect,
    condition: Integrity,
    color: Color,
    elapsed: Duration,
) {
    frame.render_widget(Paragraph::new(CIRCUIT).style(theme::SECONDARY), area);
    let buffer = frame.buffer_mut();
    for &(x, y) in &CONTACTS[gap(condition)] {
        buffer[(area.x + x, area.y + y)].set_char('.').set_fg(color);
    }
    if let Some((x, y)) = circuit_signal(condition, elapsed) {
        buffer[(area.x + x, area.y + y)].set_char('*').set_fg(color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relay_closes_later_when_damaged_and_stays_open_when_offline() {
        let before_delayed_closure = Duration::from_millis(640);
        let delayed_closure = Duration::from_millis(1280);
        assert_eq!(
            lever_at(Integrity::Operational, before_delayed_closure),
            Lever::Closed
        );
        assert_eq!(
            lever_at(Integrity::Damaged, before_delayed_closure),
            Lever::Approaching
        );
        assert_eq!(lever_at(Integrity::Damaged, delayed_closure), Lever::Closed);
        assert_eq!(
            lever_at(Integrity::Critical, Duration::from_millis(160)),
            Lever::Approaching
        );
        assert_eq!(lever_at(Integrity::Critical, delayed_closure), Lever::Open);
        assert_eq!(lever_at(Integrity::Offline, delayed_closure), Lever::Open);
    }

    #[test]
    fn handshake_delays_the_reply_or_loses_it() {
        let early_reply = Duration::from_millis(1250);
        let late_reply = Duration::from_millis(2250);
        assert!(matches!(
            packet_at(Integrity::Operational, early_reply),
            Some((_, '<'))
        ));
        assert_eq!(packet_at(Integrity::Damaged, early_reply), Some((12, 'o')));
        assert!(matches!(
            packet_at(Integrity::Damaged, late_reply),
            Some((_, '<'))
        ));
        assert_eq!(packet_at(Integrity::Critical, early_reply), None);
        assert_eq!(packet_at(Integrity::Offline, Duration::ZERO), None);
    }

    #[test]
    fn matrix_pauses_at_damage_or_aborts_the_scan() {
        let third_row = Duration::from_millis(440);
        let fourth_row = Duration::from_millis(660);
        assert_eq!(scanned_row(Integrity::Operational, fourth_row), Some(3));
        assert_eq!(scanned_row(Integrity::Damaged, third_row), Some(2));
        assert_eq!(scanned_row(Integrity::Damaged, fourth_row), Some(2));
        assert_eq!(scanned_row(Integrity::Critical, third_row), None);
        assert_eq!(scanned_row(Integrity::Offline, Duration::ZERO), None);
    }

    #[test]
    fn circuit_signal_crosses_the_circuit_skips_a_gap_or_stops_by_state() {
        for (step, &contact) in CONTACTS.iter().enumerate() {
            let elapsed = Duration::from_millis(CIRCUIT_STEP_MS * step as u64);
            assert_eq!(
                circuit_signal(Integrity::Operational, elapsed),
                Some(contact)
            );
            assert_eq!(
                circuit_signal(Integrity::Damaged, elapsed),
                (!(10..13).contains(&step)).then_some(contact)
            );
            assert_eq!(
                circuit_signal(Integrity::Critical, elapsed),
                (step < 5).then_some(contact)
            );
            assert_eq!(circuit_signal(Integrity::Offline, elapsed), None);
        }
        let next_cycle = Duration::from_millis(CIRCUIT_STEP_MS * CONTACTS.len() as u64);
        assert_eq!(
            circuit_signal(Integrity::Critical, next_cycle),
            Some(CONTACTS[0])
        );
    }
}
