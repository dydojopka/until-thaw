use bevy::math::IVec2;
use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    widgets::{Block, Clear},
};

use crate::ship::{Interior, Player};

use super::theme;

pub(super) const TILE_WIDTH: u16 = 3;
const MAP_SIZE: u16 = 5;
pub(super) const PANEL_WIDTH: u16 = MAP_SIZE * TILE_WIDTH + 2;
const PANEL_HEIGHT: u16 = MAP_SIZE + 2;

pub(super) fn draw(frame: &mut Frame, body: Rect, interior: &Interior, player: Player) {
    if body.width < PANEL_WIDTH || body.height < PANEL_HEIGHT {
        return;
    }

    let panel = Rect::new(
        body.x,
        body.bottom() - PANEL_HEIGHT,
        PANEL_WIDTH,
        PANEL_HEIGHT,
    );
    let border = Block::bordered()
        .border_style(theme::BORDER)
        .style(Style::new().bg(theme::PANEL));
    let map = border.inner(panel);
    frame.render_widget(Clear, panel);
    frame.render_widget(border, panel);

    let marker = match player.direction() {
        IVec2::Y => "[↑]",
        IVec2::NEG_Y => "[↓]",
        IVec2::X => "[←]",
        _ => "[→]",
    };
    let buffer = frame.buffer_mut();
    let position = player.cell();
    // Верх карты направлен к локальной +Z, поэтому экранные оси идут в обратную сторону.
    let top_left = position + IVec2::splat(i32::from(MAP_SIZE / 2));
    for row in 0..MAP_SIZE {
        for column in 0..MAP_SIZE {
            let cell = top_left - IVec2::new(i32::from(column), i32::from(row));
            let (text, color) = if cell == position {
                (marker, theme::HIGHLIGHT)
            } else if interior.has_cell(cell) {
                ("[ ]", theme::SECONDARY)
            } else {
                ("///", theme::MUTED)
            };
            buffer.set_string(map.x + column * TILE_WIDTH, map.y + row, text, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::prelude::{PerspectiveProjection, Transform, Vec3};
    use ratatui::{Terminal, backend::TestBackend, style::Color};

    use crate::ship::{Action, Movement};

    use super::*;

    #[test]
    fn centers_player_and_moves_the_five_by_five_view() -> Result<(), Box<dyn std::error::Error>> {
        let markers = [
            ("Position_Field_1", Vec3::ZERO),
            ("Position_Field_2", Vec3::Z * 2.4),
            ("Position_Field_3", Vec3::X * 2.4),
            ("Position_Field_4", Vec3::NEG_X * 2.4),
            ("Position_Field_5", Vec3::Z * 4.8),
            ("Position_Field_6", Vec3::Z * 7.2),
            ("Position_Field_7", Vec3::new(2.4, 0.0, 7.2)),
        ];
        let interior = Interior::new(
            Transform::IDENTITY,
            Transform::from_xyz(0.0, 1.6, 0.0).looking_to(Vec3::Z, Vec3::Y),
            PerspectiveProjection::default(),
            markers.map(|(name, center)| (name.to_owned(), Transform::from_translation(center))),
        )
        .ok_or("invalid minimap layout")?;
        let body = Rect::new(2, 1, 36, 12);
        let mut terminal = Terminal::new(TestBackend::new(40, 15))?;
        terminal.draw(|frame| {
            for y in body.y..body.bottom() {
                frame.buffer_mut().set_string(
                    body.x,
                    y,
                    "#".repeat(body.width as usize),
                    Color::Red,
                );
            }
            draw(frame, body, &interior, interior.start);
        })?;
        let buffer = terminal.backend().buffer();
        let row = |y| (2..19).map(|x| buffer[(x, y)].symbol()).collect::<String>();
        assert_eq!(row(6), "┌───────────────┐");
        assert_eq!(row(7), "│//////[ ]//////│");
        assert_eq!(row(9), "│///[ ][↑][ ]///│");
        assert_eq!(row(11), "│///////////////│");
        assert_eq!(row(12), "└───────────────┘");
        assert_eq!(buffer[(2, 6)].fg, theme::BORDER);
        assert_eq!(buffer[(10, 9)].fg, theme::HIGHLIGHT);
        assert_eq!(buffer[(10, 9)].bg, theme::PANEL);
        assert_eq!(buffer[(19, 12)].symbol(), "#");

        let mut movement = Movement::new(interior.start);
        movement.request(Action::Forward);
        movement.advance(&interior, Duration::ZERO);
        movement.advance(&interior, Duration::from_secs(1));
        terminal.draw(|frame| draw(frame, body, &interior, movement.map_position()))?;
        let buffer = terminal.backend().buffer();
        let row = |y| (2..19).map(|x| buffer[(x, y)].symbol()).collect::<String>();
        assert_eq!(row(7), "│///[ ][ ]//////│");
        assert_eq!(row(9), "│//////[↑]//////│");
        assert_eq!(row(10), "│///[ ][ ][ ]///│");
        Ok(())
    }
}
