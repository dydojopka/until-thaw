use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Style},
    text::Line,
    widgets::{Block, Borders, Clear, Paragraph},
};

use crate::locale::Strings;

use super::{draw_pixels, fit_image, theme};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Selection {
    Ship,
    Stage,
    Settings,
    Exit,
}

impl Selection {
    pub(super) fn next(self) -> Self {
        match self {
            Self::Ship => Self::Stage,
            Self::Stage => Self::Settings,
            Self::Settings => Self::Exit,
            Self::Exit => Self::Ship,
        }
    }

    pub(super) fn previous(self) -> Self {
        match self {
            Self::Ship => Self::Exit,
            Self::Stage => Self::Ship,
            Self::Settings => Self::Stage,
            Self::Exit => Self::Settings,
        }
    }
}

pub(super) fn draw(
    frame: &mut Frame,
    pixels: Option<&[u8]>,
    selection: Selection,
    strings: &Strings,
    scene_unavailable: bool,
    ascii_fill: bool,
) {
    let area = frame.area();
    let image = fit_image(area);
    if let Some(pixels) = pixels {
        draw_pixels(frame, area, pixels, ascii_fill);
    } else {
        centered(
            frame,
            image,
            image.y + image.height * 2 / 3,
            if scene_unavailable {
                &strings.menu.scene_unavailable
            } else {
                &strings.loading
            },
            theme::SECONDARY,
        );
    }

    let title_colors = [
        Color::Rgb(255, 216, 216),
        Color::Rgb(255, 196, 197),
        theme::HIGHLIGHT,
        Color::Rgb(225, 137, 138),
        theme::ACCENT,
    ];
    for (row, (line, color)) in strings.menu.title.lines().zip(title_colors).enumerate() {
        centered(frame, image, image.y + 1 + row as u16, line, color);
    }

    let panel = Rect::new(image.x + 3, image.y + 7 + image.height / 12, 29, 11);
    frame.render_widget(Clear, panel);
    frame.render_widget(
        Block::new()
            .borders(Borders::ALL)
            .border_style(theme::BORDER)
            .style(Style::new().bg(theme::PANEL)),
        panel,
    );

    let items = [
        (Selection::Ship, &strings.menu.ship),
        (Selection::Stage, &strings.menu.stage),
        (Selection::Settings, &strings.menu.settings),
        (Selection::Exit, &strings.menu.exit),
    ];
    for (index, (item, label)) in items.into_iter().enumerate() {
        let active = item == selection;
        let row = Rect::new(
            panel.x + 1,
            panel.y + 2 + index as u16 * 2,
            panel.width - 2,
            1,
        );
        let (marker, style) = if active {
            (
                '>',
                Style::new()
                    .fg(theme::HIGHLIGHT)
                    .bg(theme::SELECTION)
                    .bold(),
            )
        } else {
            (' ', Style::new().fg(theme::TEXT))
        };
        frame.render_widget(
            Paragraph::new(format!(" {marker}  {label}")).style(style),
            row,
        );
    }
}

fn centered(frame: &mut Frame, area: Rect, y: u16, text: &str, color: Color) {
    let row = Rect::new(area.x, y, area.width, 1);
    frame.render_widget(Paragraph::new(Line::styled(text, color)).centered(), row);
}
