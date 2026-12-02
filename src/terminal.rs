pub mod benchmark;
mod dialog;
mod inventory_screen;
mod menu;
mod minimap;
mod robot_integrity;
mod settings_screen;
mod ship_screen;
mod theme;

use std::{
    io,
    path::Path,
    time::{Duration, Instant},
};

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::{DefaultTerminal, Frame, layout::Rect, style::Color};

use crate::{
    inventory::Item,
    locale::Strings,
    preferences::Preferences,
    render::{self, Renderer, View},
    scene::Settings,
    ship::Action,
};

use inventory_screen::InventoryScreen;

use dialog::RoomDialog;

const MIN_COLUMNS: u16 = 120;
const MIN_ROWS: u16 = 30;
const FRAME_INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / 30);
const FRAME_TIMEOUT: Duration = Duration::from_secs(20);
const PALETTE: [char; 10] = [' ', '.', ':', '-', '=', '+', '*', '#', '%', '@'];

pub fn run(
    renderer: &mut Renderer,
    strings: &Strings,
    initial_view: View,
    settings_path: &Path,
) -> io::Result<()> {
    with_terminal(|terminal| display_loop(terminal, renderer, strings, initial_view, settings_path))
}

fn with_terminal<T>(action: impl FnOnce(&mut DefaultTerminal) -> io::Result<T>) -> io::Result<T> {
    let mut terminal = ratatui::try_init().inspect_err(|_| {
        let _ = ratatui::try_restore();
    })?;
    let result = action(&mut terminal);
    let restored = ratatui::try_restore();
    let value = result?;
    restored?;
    Ok(value)
}

fn is_exit_key(key: KeyEvent) -> bool {
    match key.code {
        KeyCode::Esc | KeyCode::Char('q' | 'Q' | 'й' | 'Й') => true,
        KeyCode::Char('c' | 'с') => key.modifiers.contains(KeyModifiers::CONTROL),
        _ => false,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Menu,
    Settings,
    Stage,
    Ship,
    ShipPreview,
    Location,
    Inventory,
}

impl Screen {
    fn view(self, item: Option<Item>) -> View {
        match self {
            Self::Menu | Self::Settings => View::Menu,
            Self::Stage => View::Stage,
            Self::Ship => View::Ship,
            Self::ShipPreview => View::ShipPreview,
            Self::Location => View::Location,
            Self::Inventory => View::Inventory(item),
        }
    }
}

fn display_loop(
    terminal: &mut DefaultTerminal,
    renderer: &mut Renderer,
    strings: &Strings,
    initial_view: View,
    settings_path: &Path,
) -> io::Result<()> {
    let frame_interval = if initial_view == View::Stage {
        Duration::ZERO
    } else {
        FRAME_INTERVAL
    };
    let mut screen = match initial_view {
        View::Menu => Screen::Menu,
        View::Stage => Screen::Stage,
        View::Ship => Screen::Ship,
        View::ShipPreview => Screen::ShipPreview,
        View::Location => Screen::Location,
        View::Inventory(_) => Screen::Inventory,
    };
    let mut selection = menu::Selection::Ship;
    let mut settings = Settings::default();
    let (mut preferences, mut settings_notice) = match Preferences::load(settings_path) {
        Ok(preferences) => (preferences, None),
        Err(error) => (
            Preferences::default(),
            Some(
                strings
                    .settings
                    .load_error
                    .replace("{error}", &error.to_string()),
            ),
        ),
    };
    let mut deadline = Instant::now();
    let mut last_tick = None;
    let mut last_readback = deadline;
    let mut rate = FrameRate::new(deadline);
    let mut pixels = None;
    let mut room_dialog: Option<RoomDialog<'_>> = None;
    let mut inventory = InventoryScreen::default();
    let mut inventory_return = screen;

    loop {
        if event::poll(deadline.saturating_duration_since(Instant::now()))? {
            if let Event::Key(key) = event::read()?
                && key.kind == KeyEventKind::Press
            {
                let back_to_menu = key.code == KeyCode::Esc
                    && !matches!(screen, Screen::Menu | Screen::Inventory)
                    && initial_view == View::Menu;
                let close_inventory = screen == Screen::Inventory && key.code == KeyCode::Esc;
                if is_exit_key(key) && !back_to_menu && !close_inventory {
                    return Ok(());
                }
                let previous_view = screen.view(inventory.item(renderer.inventory()));
                let next_screen = match (screen, key.code) {
                    (Screen::Ship | Screen::Location, KeyCode::Tab)
                        if renderer.inventory().is_some() =>
                    {
                        inventory_return = screen;
                        Some(Screen::Inventory)
                    }
                    (Screen::Inventory, KeyCode::Esc | KeyCode::Tab) => Some(inventory_return),
                    (Screen::Inventory, KeyCode::Enter) => {
                        renderer.use_battery(inventory.selected_slot());
                        None
                    }
                    (Screen::Inventory, code) => {
                        inventory.handle_key(code);
                        None
                    }
                    (_, KeyCode::Esc) if back_to_menu => Some(Screen::Menu),
                    (Screen::Menu, KeyCode::Up) => {
                        selection = selection.previous();
                        None
                    }
                    (Screen::Menu, KeyCode::Down) => {
                        selection = selection.next();
                        None
                    }
                    (Screen::Menu, KeyCode::Enter) => match selection {
                        menu::Selection::Ship => {
                            inventory = InventoryScreen::default();
                            Some(Screen::Ship)
                        }
                        menu::Selection::Stage => Some(Screen::Stage),
                        menu::Selection::Settings => Some(Screen::Settings),
                        menu::Selection::Exit => return Ok(()),
                    },
                    (Screen::Settings, code) => {
                        let ascii_fill = match code {
                            KeyCode::Left => false,
                            KeyCode::Right => true,
                            KeyCode::Enter | KeyCode::Char(' ') => !preferences.ascii_fill,
                            _ => preferences.ascii_fill,
                        };
                        if ascii_fill != preferences.ascii_fill {
                            let updated = Preferences { ascii_fill };
                            match updated.save(settings_path) {
                                Ok(()) => {
                                    preferences = updated;
                                    settings_notice = None;
                                }
                                Err(error) => {
                                    settings_notice = Some(
                                        strings
                                            .settings
                                            .save_error
                                            .replace("{error}", &error.to_string()),
                                    );
                                }
                            }
                        }
                        None
                    }
                    (Screen::Stage, KeyCode::Char(' ')) => {
                        settings.paused = !settings.paused;
                        None
                    }
                    (Screen::Stage, KeyCode::Char('b' | 'B' | 'и' | 'И')) => {
                        settings.load = settings.load.toggle();
                        rate = FrameRate::new(Instant::now());
                        None
                    }
                    (Screen::Ship | Screen::Location, code)
                        if !key.modifiers.intersects(
                            KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER,
                        ) =>
                    {
                        let size = terminal.size()?;
                        if fits(size.width, size.height) {
                            if let Some(action) = ship_action(code) {
                                renderer.location_action(action);
                            } else if let Some(dialog) = &mut room_dialog {
                                dialog.handle_key(code);
                            }
                        }
                        None
                    }
                    _ => None,
                };
                let next = next_screen.unwrap_or(screen);
                let next_view = next.view(inventory.item(renderer.inventory()));
                if previous_view != next_view {
                    renderer.set_view(next_view);
                    deadline = Instant::now();
                    last_tick = None;
                    last_readback = deadline;
                    rate = FrameRate::new(deadline);
                    pixels = None;
                    if screen != Screen::Inventory && next != Screen::Inventory {
                        room_dialog = None;
                    }
                }
                screen = next;
            }
            continue;
        }

        let now = Instant::now();
        let size = terminal.size()?;
        let mut has_new_frame = false;
        if fits(size.width, size.height) {
            deadline = now + frame_interval;
            let delta = last_tick
                .replace(now)
                .map_or(Duration::ZERO, |tick| now - tick);
            if screen == Screen::Inventory {
                inventory.advance(delta);
            }
            if let Some(frame) = renderer.update(settings, delta) {
                last_readback = Instant::now();
                pixels = Some(frame);
                has_new_frame = true;
            }
            if matches!(screen, Screen::Ship | Screen::Location) && pixels.is_some() {
                RoomDialog::update(
                    &mut room_dialog,
                    ship_screen::active_room(renderer, strings),
                    delta,
                );
            }
            let view = screen.view(inventory.item(renderer.inventory()));
            if now.saturating_duration_since(last_readback) >= FRAME_TIMEOUT
                && !matches!(view, View::Inventory(None))
                && !(view != View::Stage && renderer.scene_unavailable())
            {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    strings.frame_timeout.clone(),
                ));
            }
        } else {
            deadline = now + FRAME_INTERVAL;
            last_tick = None;
            last_readback = now;
            rate = FrameRate::new(now);
        }

        let mut shown = false;
        terminal.draw(|frame| {
            let area = frame.area();
            if fits(area.width, area.height) {
                match screen {
                    Screen::Menu => menu::draw(
                        frame,
                        pixels.as_deref(),
                        selection,
                        strings,
                        renderer.scene_unavailable(),
                        preferences.ascii_fill,
                    ),
                    Screen::Settings => settings_screen::draw(
                        frame,
                        area,
                        pixels.as_deref(),
                        preferences.ascii_fill,
                        strings,
                        settings_notice.as_deref(),
                        renderer.scene_unavailable(),
                    ),
                    Screen::Stage => draw_scene(
                        frame,
                        pixels.as_deref(),
                        settings,
                        &rate,
                        strings,
                        preferences.ascii_fill,
                    ),
                    Screen::Inventory => {
                        if let Some(contents) = renderer.inventory() {
                            inventory.draw(
                                frame,
                                contents,
                                pixels.as_deref(),
                                strings,
                                renderer.scene_unavailable(),
                                preferences.ascii_fill,
                            );
                        }
                    }
                    Screen::Ship | Screen::ShipPreview | Screen::Location => {
                        ship_screen::draw(
                            frame,
                            pixels.as_deref(),
                            renderer,
                            screen.view(None),
                            strings,
                            preferences.ascii_fill,
                        );
                        if let Some(dialog) = &room_dialog {
                            dialog.draw(frame);
                        }
                    }
                }
                shown = has_new_frame;
            } else {
                let message = strings
                    .small_terminal
                    .replace("{columns}", &MIN_COLUMNS.to_string())
                    .replace("{rows}", &MIN_ROWS.to_string());
                draw_line(frame, area, area.y, &message, theme::HIGHLIGHT);
            }
        })?;
        rate.record(shown, Instant::now());
    }
}

fn ship_action(code: KeyCode) -> Option<Action> {
    match code {
        KeyCode::Up | KeyCode::Char('w' | 'W' | 'ц' | 'Ц') => Some(Action::Forward),
        KeyCode::Down | KeyCode::Char('s' | 'S' | 'ы' | 'Ы') => Some(Action::Backward),
        KeyCode::Left | KeyCode::Char('a' | 'A' | 'ф' | 'Ф') => Some(Action::TurnLeft),
        KeyCode::Right | KeyCode::Char('d' | 'D' | 'в' | 'В') => Some(Action::TurnRight),
        KeyCode::Char('e' | 'E' | 'у' | 'У') => Some(Action::Interact),
        _ => None,
    }
}

fn fits(width: u16, height: u16) -> bool {
    width >= MIN_COLUMNS && height >= MIN_ROWS
}

fn draw_scene(
    frame: &mut Frame,
    pixels: Option<&[u8]>,
    settings: Settings,
    rate: &FrameRate,
    strings: &Strings,
    ascii_fill: bool,
) {
    let area = frame.area();
    let rate_text = rate
        .fps
        .map_or_else(|| "—".into(), |fps| format!("{fps:.1}"));
    let motion = if settings.paused {
        &strings.paused
    } else {
        &strings.running
    };
    let status = strings
        .status
        .replace("{objects}", &settings.load.object_count().to_string())
        .replace("{fps}", &rate_text)
        .replace("{motion}", motion);
    draw_line(frame, area, area.y, &status, theme::ACCENT);

    let body = Rect::new(area.x, area.y + 1, area.width, area.height - 1);
    if let Some(pixels) = pixels {
        draw_pixels(frame, body, pixels, ascii_fill);
    } else {
        draw_line(
            frame,
            body,
            body.y + body.height / 2,
            &strings.loading,
            theme::SECONDARY,
        );
    }
}

fn draw_line(frame: &mut Frame, area: Rect, y: u16, text: &str, color: Color) {
    if !area.is_empty() {
        frame
            .buffer_mut()
            .set_stringn(area.x, y, text, area.width as usize, color);
    }
}

fn draw_pixels(frame: &mut Frame, body: Rect, pixels: &[u8], ascii_fill: bool) {
    let image = fit_image(body);
    let buffer = frame.buffer_mut();
    for y in 0..image.height {
        let source_y = (2 * usize::from(y) + 1) * render::HEIGHT / (2 * image.height as usize);
        for x in 0..image.width {
            let source_x = (2 * usize::from(x) + 1) * render::WIDTH / (2 * image.width as usize);
            let pixel = (source_y * render::WIDTH + source_x) * 4;
            let (red, green, blue) = (pixels[pixel], pixels[pixel + 1], pixels[pixel + 2]);
            let luma =
                (54 * usize::from(red) + 183 * usize::from(green) + 19 * usize::from(blue)) / 256;
            let symbol = PALETTE[luma * (PALETTE.len() - 1) / 255];
            if ascii_fill || symbol != ' ' {
                let cell = &mut buffer[(image.x + x, image.y + y)];
                if ascii_fill {
                    let dim = |channel: u8| (u16::from(channel) * 2 / 5) as u8;
                    cell.set_bg(Color::Rgb(dim(red), dim(green), dim(blue)));
                }
                if symbol != ' ' {
                    cell.set_char(symbol).set_fg(Color::Rgb(red, green, blue));
                }
            }
        }
    }
}

fn fit_image(body: Rect) -> Rect {
    // У типичной моноширинной ячейки высота примерно вдвое больше ширины.
    let max_width = body.height as usize * render::WIDTH * 2 / render::HEIGHT;
    let max_height = body.width as usize * render::HEIGHT / (render::WIDTH * 2);
    let width = (body.width as usize).min(max_width) as u16;
    let height = (body.height as usize).min(max_height) as u16;
    Rect::new(
        body.x + (body.width - width) / 2,
        body.y + (body.height - height) / 2,
        width,
        height,
    )
}

struct FrameRate {
    since: Instant,
    frames: u32,
    fps: Option<f64>,
}

impl FrameRate {
    fn new(since: Instant) -> Self {
        Self {
            since,
            frames: 0,
            fps: None,
        }
    }

    fn record(&mut self, shown: bool, now: Instant) {
        self.frames += u32::from(shown);
        let elapsed = now - self.since;
        if elapsed >= Duration::from_secs(1) {
            self.fps = Some(f64::from(self.frames) / elapsed.as_secs_f64());
            self.frames = 0;
            self.since = now;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn image_respects_cell_aspect_and_uses_rgb_order() -> Result<(), std::convert::Infallible> {
        let pixels = [199, 150, 100, 255].repeat(render::WIDTH * render::HEIGHT);
        let mut terminal = Terminal::new(TestBackend::new(24, 4))?;
        terminal.draw(|frame| draw_pixels(frame, frame.area(), &pixels, false))?;
        let buffer = terminal.backend().buffer();
        let content = fit_image(buffer.area);
        assert_eq!(content, Rect::new(5, 0, 14, 4));
        assert_eq!(buffer[(5, 0)].symbol(), "+");
        assert_eq!(buffer[(18, 3)].fg, Color::Rgb(199, 150, 100));
        assert_eq!(buffer[(18, 3)].bg, Color::Reset);
        assert_eq!(buffer[(19, 3)].symbol(), " ");
        terminal.draw(|frame| draw_pixels(frame, frame.area(), &pixels, true))?;
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(18, 3)].symbol(), "+");
        assert_eq!(buffer[(18, 3)].bg, Color::Rgb(79, 60, 40));
        assert_eq!(buffer[(19, 3)].bg, Color::Reset);

        let dark = [10, 20, 25, 255].repeat(render::WIDTH * render::HEIGHT);
        terminal.draw(|frame| draw_pixels(frame, frame.area(), &dark, true))?;
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(18, 3)].symbol(), " ");
        assert_eq!(buffer[(18, 3)].bg, Color::Rgb(4, 8, 10));

        terminal.draw(|frame| draw_pixels(frame, frame.area(), &dark, false))?;
        assert_eq!(terminal.backend().buffer()[(18, 3)].bg, Color::Reset);
        Ok(())
    }
}
