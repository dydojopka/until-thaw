use ratatui::{
    Frame,
    layout::Rect,
    style::Color,
    widgets::{Block, Clear, Padding, Paragraph, Wrap},
};

use crate::{
    locale::{RoomStrings, Strings},
    render::{Renderer, View},
    ship::Action,
};

use super::{SHIP_PANEL_STYLE, draw_line, draw_pixels, minimap};

pub(super) fn is_offered(action: &Action, renderer: &Renderer, strings: &Strings) -> bool {
    let Action::Select(index) = action else {
        return true;
    };
    renderer
        .location_view()
        .and_then(|(interior, movement)| movement.fixed_room(interior))
        .and_then(|room| strings.ship_rooms.get(room))
        .is_some_and(|room| *index < room.actions.len())
}

pub(super) fn draw(
    frame: &mut Frame,
    pixels: Option<&[u8]>,
    renderer: &Renderer,
    view: View,
    strings: &Strings,
    ascii_fill: bool,
) {
    let area = frame.area();
    let labels = &strings.ship;
    let body = Rect::new(area.x, area.y + 1, area.width, area.height - 2);
    let playing = view != View::ShipPreview;
    let title = if view == View::Location {
        &strings.location.title
    } else {
        &labels.title
    };
    draw_line(frame, area, area.y, title, Color::LightCyan);
    let mut controls = match view {
        View::Location => &strings.location.controls,
        View::ShipPreview => &labels.controls,
        _ => &labels.movement_controls,
    };
    if let Some(pixels) = pixels {
        draw_pixels(frame, body, pixels, ascii_fill);
        if playing && let Some((interior, movement)) = renderer.location_view() {
            minimap::draw(frame, body, interior, movement.map_position());
            if let Some(room) = movement.fixed_room(interior) {
                controls = if view == View::Location {
                    &strings.location.room_controls
                } else {
                    &labels.room_controls
                };
                if let Some(room) = strings.ship_rooms.get(room) {
                    draw_room(frame, body, room, movement.selection());
                }
            } else if movement.door_animation(interior).is_some() {
                controls = &labels.door_in_motion;
            } else if let Some(room) = movement.facing_door(interior)
                && let Some(room) = strings.ship_rooms.get(room)
            {
                let hint = labels.door_prompt.replace("{room}", &room.name);
                let hint_row = Rect::new(body.x, body.y, body.width, 1);
                frame.render_widget(Clear, hint_row);
                draw_line(frame, hint_row, hint_row.y, &hint, Color::LightYellow);
            }
        }
    } else {
        let message = if !renderer.scene_unavailable() {
            &strings.loading
        } else if view == View::Location {
            &strings.location.unavailable
        } else if playing {
            &labels.interior_unavailable
        } else {
            &labels.scene_unavailable
        };
        draw_line(frame, body, body.y + body.height / 2, message, Color::Gray);
    }
    draw_line(frame, area, area.bottom() - 1, controls, Color::Gray);
}

fn draw_room(frame: &mut Frame, body: Rect, room: &RoomStrings, selection: Option<usize>) {
    let mut text =
        room.actions
            .iter()
            .take(9)
            .enumerate()
            .fold(String::new(), |mut text, (index, action)| {
                use std::fmt::Write;
                let _ = writeln!(text, "{}  {}", index + 1, action.label);
                text
            });
    if let Some(result) = selection.and_then(|index| room.actions.get(index)) {
        text.push('\n');
        text.push_str(&result.result);
    }
    let width = (body.width / 2).min(58);
    let height = (room.actions.len().min(9) as u16 + 6).min(body.height);
    let panel = Rect::new(
        body.right() - width - 1,
        body.bottom() - height,
        width,
        height,
    );
    frame.render_widget(Clear, panel);
    frame.render_widget(
        Paragraph::new(text)
            .wrap(Wrap { trim: true })
            .block(
                Block::bordered()
                    .title(room.name.as_str())
                    .padding(Padding::horizontal(1)),
            )
            .style(SHIP_PANEL_STYLE),
        panel,
    );
}
