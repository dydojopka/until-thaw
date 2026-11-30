use ratatui::Frame;

use crate::{
    locale::{RoomStrings, Strings},
    render::{Renderer, View},
};

use super::{draw_line, draw_pixels, minimap, theme};

pub(super) fn active_room<'a>(
    renderer: &Renderer,
    strings: &'a Strings,
) -> Option<&'a RoomStrings> {
    let (interior, movement) = renderer.location_view()?;
    let name = movement.fixed_room(interior)?;
    strings.ship_rooms.get(name)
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
    let playing = view != View::ShipPreview;
    if let Some(pixels) = pixels {
        draw_pixels(frame, area, pixels, ascii_fill);
        if playing && let Some((interior, movement)) = renderer.location_view() {
            minimap::draw(frame, area, interior, movement.map_position());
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
        draw_line(
            frame,
            area,
            area.y + area.height / 2,
            message,
            theme::SECONDARY,
        );
    }
}
