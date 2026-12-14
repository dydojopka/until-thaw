use std::time::Duration;

use crossterm::event::KeyCode;
use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    text::{Line, Span, Text},
    widgets::{Block, Clear, Padding, Paragraph, Wrap},
};
use unicode_segmentation::UnicodeSegmentation;

use crate::locale::RoomStrings;

use super::{minimap, theme};

const MAX_CHOICES: usize = 9;
const LETTER_INTERVAL: Duration = Duration::from_millis(26);

pub(super) struct RoomDialog<'a> {
    room: &'a RoomStrings,
    playback: Option<Playback<'a>>,
    pub extra_choices: [Option<(&'a str, RoomChoice)>; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RoomChoice {
    Disembark,
    Radar,
    Survey,
}

struct Playback<'a> {
    page: &'a str,
    remaining: &'a [String],
    grapheme_ends: Vec<usize>,
    elapsed: Duration,
    skipped: bool,
}

impl Playback<'_> {
    fn start(pages: &[String]) -> Option<Playback<'_>> {
        let mut pages = pages.iter();
        let page = pages.find(|page| !page.trim().is_empty())?;
        Some(Playback {
            page,
            remaining: pages.as_slice(),
            grapheme_ends: page
                .grapheme_indices(true)
                .map(|(offset, character)| offset + character.len())
                .collect(),
            elapsed: Duration::ZERO,
            skipped: false,
        })
    }

    fn visible(&self) -> (&str, bool) {
        let shown = self.elapsed.as_millis() / LETTER_INTERVAL.as_millis() + 1;
        if self.skipped || shown >= self.grapheme_ends.len() as u128 {
            (self.page, true)
        } else {
            (&self.page[..self.grapheme_ends[shown as usize - 1]], false)
        }
    }
}

impl<'a> RoomDialog<'a> {
    pub(super) fn update(
        current: &mut Option<Self>,
        room: Option<&'a RoomStrings>,
        delta: Duration,
    ) {
        let Some(room) = room else {
            *current = None;
            return;
        };
        // Пока игрок остаётся в комнате, завершённая вступительная реплика не запускается заново.
        if let Some(dialog) = current
            .as_mut()
            .filter(|dialog| std::ptr::eq(dialog.room, room))
        {
            if let Some(playback) = &mut dialog.playback {
                playback.elapsed = playback.elapsed.saturating_add(delta);
            }
        } else {
            *current = Some(Self {
                room,
                playback: Playback::start(&room.dialogue),
                extra_choices: [None; 2],
            });
        }
    }

    pub(super) fn handle_key(&mut self, key: KeyCode) -> Option<RoomChoice> {
        match key {
            KeyCode::Char(' ') | KeyCode::Enter => {
                if let Some(playback) = &mut self.playback {
                    if playback.visible().1 {
                        self.playback = Playback::start(playback.remaining);
                    } else {
                        playback.skipped = true;
                    }
                }
            }
            _ if self.playback.is_none() => {
                let index = choice_index(key)?;
                if let Some(extra) = index.checked_sub(self.room.actions.len()) {
                    return self
                        .extra_choices
                        .iter()
                        .flatten()
                        .nth(extra)
                        .map(|&(_, choice)| choice);
                }
                self.playback = self
                    .room
                    .actions
                    .get(index)
                    .and_then(|choice| Playback::start(choice.result.pages()));
            }
            _ => {}
        }
        None
    }

    pub(super) fn draw(&self, frame: &mut Frame) {
        let options: Vec<_> = self
            .room
            .actions
            .iter()
            .map(|action| action.label.as_str())
            .chain(self.extra_choices.iter().flatten().map(|&(label, _)| label))
            .take(MAX_CHOICES)
            .collect();
        if options.is_empty() && self.playback.is_none() {
            return;
        }
        let (text, complete) = match &self.playback {
            Some(playback) => {
                let (visible, complete) = playback.visible();
                (Text::raw(visible), complete)
            }
            None => (choice_lines(&options), false),
        };
        draw_panel(
            frame,
            &self.room.name,
            text,
            options.len().max(2) as u16 + 6,
            complete,
        );
    }
}

pub(super) fn choice_index(key: KeyCode) -> Option<usize> {
    match key {
        KeyCode::Char(digit @ '1'..='9') => Some(digit as usize - '1' as usize),
        _ => None,
    }
}

pub(super) fn draw_choices(frame: &mut Frame, name: &str, options: &[&str], empty: &str) {
    let text = if options.is_empty() {
        Text::raw(empty)
    } else {
        choice_lines(options)
    };
    draw_panel(frame, name, text, options.len().max(1) as u16 + 4, false);
}

fn choice_lines<'a>(choices: &[&'a str]) -> Text<'a> {
    let key_style = Style::new()
        .fg(theme::HIGHLIGHT)
        .bg(theme::SELECTION)
        .bold();
    Text::from_iter(choices.iter().enumerate().map(|(index, action)| {
        Line::from_iter([
            Span::styled(format!("[{}]", index + 1), key_style),
            Span::raw("  "),
            Span::styled(*action, theme::HIGHLIGHT),
        ])
    }))
}

fn draw_panel(frame: &mut Frame, name: &str, text: Text<'_>, height: u16, complete: bool) {
    let area = frame.area();
    let margin = (area.width / 10).max(minimap::PANEL_WIDTH + 2);
    let width = area.width.saturating_sub(2 * margin).min(144);
    let height = height.min(area.height.saturating_sub(1));
    let panel = Rect::new(
        area.x + (area.width - width) / 2,
        area.bottom().saturating_sub(height + 1),
        width,
        height,
    );
    let mut border = Block::bordered()
        .border_style(theme::BORDER)
        .title(Line::styled(name, theme::ACCENT))
        .padding(Padding::new(2, 2, 1, 1));
    if complete {
        border = border.title_bottom(Line::styled(" ▾ ", theme::HIGHLIGHT).centered());
    }
    frame.render_widget(Clear, panel);
    frame.render_widget(
        Paragraph::new(text)
            .wrap(Wrap { trim: true })
            .block(border)
            .style(Style::new().fg(theme::TEXT).bg(theme::PANEL)),
        panel,
    );
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};

    use super::*;

    #[test]
    fn skip_and_advance_are_separate_presses() -> Result<(), Box<dyn std::error::Error>> {
        let room: RoomStrings = toml::from_str(
            r#"
            name = "Шлюз"
            actions = [
                { label = "Слушать", result = ["е́лка", "Продолжение"] },
                { label = "Осмотреть", result = "Обычный текст" },
            ]
            "#,
        )?;
        let mut dialog = None;
        RoomDialog::update(&mut dialog, Some(&room), Duration::ZERO);
        let state = dialog.as_mut().ok_or("missing dialogue")?;
        assert_eq!(state.handle_key(KeyCode::Char('3')), None);
        state.extra_choices[0] = Some(("Выйти", RoomChoice::Disembark));
        assert_eq!(
            state.handle_key(KeyCode::Char('3')),
            Some(RoomChoice::Disembark)
        );
        state.handle_key(KeyCode::Char('1'));
        assert_eq!(state.handle_key(KeyCode::Char('3')), None);
        assert_eq!(
            state.playback.as_ref().map(Playback::visible),
            Some(("е́", false))
        );

        RoomDialog::update(&mut dialog, Some(&room), LETTER_INTERVAL);
        let state = dialog.as_mut().ok_or("missing dialogue")?;
        assert_eq!(
            state.playback.as_ref().map(Playback::visible),
            Some(("е́л", false))
        );
        state.handle_key(KeyCode::Char(' '));
        state.handle_key(KeyCode::Char('2'));
        assert_eq!(
            state.playback.as_ref().map(Playback::visible),
            Some(("е́лка", true))
        );
        state.handle_key(KeyCode::Char(' '));
        assert_eq!(
            state.playback.as_ref().map(Playback::visible),
            Some(("П", false))
        );

        RoomDialog::update(&mut dialog, Some(&room), Duration::from_secs(1));
        let state = dialog.as_mut().ok_or("missing dialogue")?;
        assert_eq!(
            state.playback.as_ref().map(Playback::visible),
            Some(("Продолжение", true))
        );
        state.handle_key(KeyCode::Char(' '));
        assert!(state.playback.is_none());
        state.handle_key(KeyCode::Char('2'));
        state.handle_key(KeyCode::Enter);
        assert_eq!(
            state.playback.as_ref().map(Playback::visible),
            Some(("Обычный текст", true))
        );
        state.handle_key(KeyCode::Enter);
        assert!(state.playback.is_none());
        Ok(())
    }

    #[test]
    fn completed_standalone_text_stays_closed_until_reentry()
    -> Result<(), Box<dyn std::error::Error>> {
        let room: RoomStrings = toml::from_str("name = 'Hall'\ndialogue = ['', 'Signal lost.']")?;
        let mut dialog = None;
        RoomDialog::update(&mut dialog, Some(&room), Duration::ZERO);
        let state = dialog.as_mut().ok_or("missing dialogue")?;
        assert_eq!(
            state.playback.as_ref().map(Playback::visible),
            Some(("S", false))
        );
        state.handle_key(KeyCode::Char(' '));
        state.handle_key(KeyCode::Char(' '));
        RoomDialog::update(&mut dialog, Some(&room), Duration::from_secs(1));
        let state = dialog.as_ref().ok_or("missing dialogue")?;
        assert!(state.playback.is_none());
        let mut terminal = Terminal::new(TestBackend::new(120, 30))?;
        terminal.draw(|frame| state.draw(frame))?;
        assert!(
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .all(|cell| cell.symbol() == " ")
        );

        RoomDialog::update(&mut dialog, None, Duration::ZERO);
        assert!(dialog.is_none());
        RoomDialog::update(&mut dialog, Some(&room), Duration::ZERO);
        let state = dialog.as_ref().ok_or("missing dialogue")?;
        assert_eq!(
            state.playback.as_ref().map(Playback::visible),
            Some(("S", false))
        );
        Ok(())
    }

    #[test]
    fn replaces_choices_with_typewritten_text_in_the_same_panel()
    -> Result<(), Box<dyn std::error::Error>> {
        let room: RoomStrings = toml::from_str(
            r#"
            name = "Airlock"
            actions = [
                { label = "Inspect panel", result = "Air pressure is stable.\nBoth hatches are shut." },
                { label = "Inspect lockers", result = "The lockers are empty." },
            ]
            "#,
        )?;
        for (width, height) in [(120, 30), (200, 55)] {
            let mut active = None;
            RoomDialog::update(&mut active, Some(&room), Duration::ZERO);
            let dialog = active.as_mut().ok_or("missing dialogue")?;
            let mut terminal = Terminal::new(TestBackend::new(width, height))?;
            let row = |buffer: &Buffer, y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            };
            terminal.draw(|frame| dialog.draw(frame))?;
            let buffer = terminal.backend().buffer();
            let top = height - 9;
            let border = row(buffer, top);
            let x = border
                .chars()
                .position(|ch| ch == '┌')
                .ok_or("missing border")? as u16;
            assert!(x > minimap::PANEL_WIDTH);
            assert!(row(buffer, top + 2).contains("[1]  Inspect panel"));
            assert!(row(buffer, top + 3).contains("[2]  Inspect lockers"));
            assert_eq!(buffer[(x + 3, top + 2)].bg, theme::SELECTION);
            assert_eq!(buffer[(x + 8, top + 2)].fg, theme::HIGHLIGHT);

            dialog.handle_key(KeyCode::Char('1'));
            terminal.draw(|frame| dialog.draw(frame))?;
            let buffer = terminal.backend().buffer();
            assert_eq!(row(buffer, top), border);
            assert_eq!(buffer[(x + 3, top + 2)].symbol(), "A");
            assert_eq!(buffer[(x + 4, top + 2)].symbol(), " ");
            assert!(!row(buffer, height - 2).contains('▾'));

            dialog.handle_key(KeyCode::Char(' '));
            terminal.draw(|frame| dialog.draw(frame))?;
            let buffer = terminal.backend().buffer();
            assert_eq!(row(buffer, top), border);
            assert!(row(buffer, top + 2).contains("Air pressure is stable."));
            assert!(row(buffer, top + 3).contains("Both hatches are shut."));
            assert_eq!(buffer[(x + 3, top + 2)].fg, theme::TEXT);
            assert_eq!(buffer[(x + 3, top + 2)].bg, theme::PANEL);
            assert!(
                row(buffer, height - 2)
                    .chars()
                    .position(|ch| ch == '▾')
                    .is_some_and(|x| x.abs_diff(usize::from(width / 2)) <= 1)
            );
        }
        Ok(())
    }
}
