pub mod benchmark;
mod computer_screen;
mod dialog;
mod inventory_screen;
mod menu;
mod minimap;
mod radar_screen;
mod robot_integrity;
mod settings_screen;
mod ship_screen;
mod storage_screen;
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
    rack::{Choice, Rack},
    render::{self, Renderer, View},
    scene::Settings,
    ship::{Action, Equipment, LookDirection},
    storage::Storage,
};

use computer_screen::ComputerScreen;
use dialog::{RoomChoice, RoomDialog};
use inventory_screen::{InspectionFrame, InventoryScreen, LeftPanel};
use radar_screen::{RadarMode, RadarScreen};
use storage_screen::StorageScreen;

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
    Rack,
    ComputerApproach,
    Computer,
    RadarApproach(RadarMode),
    Radar,
    ShipPreview,
    Location,
    Inventory,
    Storage,
}

impl Screen {
    fn view(self, item: Option<Item>) -> View {
        match self {
            Self::Menu | Self::Settings => View::Menu,
            Self::Stage => View::Stage,
            Self::Ship => View::Ship,
            Self::Rack => View::CloseUp(Equipment::Rack),
            Self::ComputerApproach | Self::Computer => View::CloseUp(Equipment::Computer),
            Self::RadarApproach(_) | Self::Radar => View::CloseUp(Equipment::Radar),
            Self::ShipPreview => View::ShipPreview,
            Self::Location => View::Location,
            Self::Inventory | Self::Storage => View::Inventory(item),
        }
    }

    fn render_view(
        self,
        renderer: &Renderer,
        inventory: &InventoryScreen,
        storage: &StorageScreen,
    ) -> View {
        let item = match self {
            Self::Inventory | Self::Storage if inventory.shows_description() => None,
            Self::Storage if storage.list_focused() => renderer
                .storage()
                .and_then(|contents| storage.item(contents)),
            Self::Inventory | Self::Storage => inventory.item(renderer.inventory()),
            _ => None,
        };
        self.view(item)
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
        View::CloseUp(Equipment::Rack) => Screen::Rack,
        View::CloseUp(Equipment::Computer) => Screen::ComputerApproach,
        View::CloseUp(Equipment::Radar) => Screen::RadarApproach(RadarMode::Map),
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
    let mut computer = ComputerScreen::default();
    let mut radar = RadarScreen::default();
    let mut inventory = InventoryScreen::default();
    let mut storage = StorageScreen::default();
    let mut inventory_return = screen;

    loop {
        if event::poll(deadline.saturating_duration_since(Instant::now()))? {
            if let Event::Key(key) = event::read()? {
                if screen == Screen::Computer && key.code != KeyCode::Esc {
                    if key.kind == KeyEventKind::Press
                        || (key.kind == KeyEventKind::Repeat
                            && matches!(key.code, KeyCode::Char(_) | KeyCode::Backspace))
                    {
                        computer.handle_key(key, &strings.computer);
                    }
                    continue;
                }
                if screen == Screen::Radar && (key.code != KeyCode::Esc || radar.editing()) {
                    if let Some(map) = renderer.radar_map() {
                        let size = terminal.size()?;
                        if (fits(size.width, size.height) || key.code == KeyCode::Esc)
                            && let Some(cell) = radar.handle_key(key, map)
                        {
                            renderer.set_radar_waypoint(cell);
                        }
                    }
                    continue;
                }
                let location_action = if screen == Screen::Location
                    && key.kind == KeyEventKind::Repeat
                    && !key.modifiers.contains(KeyModifiers::SHIFT)
                {
                    ship_action(KeyEvent::new(key.code, key.modifiers))
                        .filter(|action| matches!(action, Action::Forward | Action::Backward))
                } else if matches!(screen, Screen::Ship | Screen::Location) {
                    ship_action(key)
                } else {
                    None
                };
                let scroll_repeat = screen == Screen::Storage
                    && key.kind == KeyEventKind::Repeat
                    && matches!(key.code, KeyCode::Up | KeyCode::Down);
                if key.kind != KeyEventKind::Press && location_action.is_none() && !scroll_repeat {
                    continue;
                }
                let storage_moving =
                    screen == Screen::Ship && renderer.storage().is_some_and(Storage::moving);
                let close_panel = key.code == KeyCode::Esc
                    && (matches!(
                        screen,
                        Screen::Rack
                            | Screen::ComputerApproach
                            | Screen::Computer
                            | Screen::RadarApproach(_)
                            | Screen::Radar
                            | Screen::Inventory
                            | Screen::Storage
                    ) || storage_moving);
                let back_to_menu = key.code == KeyCode::Esc
                    && screen != Screen::Menu
                    && !close_panel
                    && initial_view == View::Menu;
                if is_exit_key(key) && !back_to_menu && !close_panel {
                    return Ok(());
                }
                if storage_moving {
                    continue;
                }
                let previous_view = screen.render_view(renderer, &inventory, &storage);
                let next_screen = match (screen, key.code) {
                    (Screen::Ship | Screen::Location, KeyCode::Tab)
                        if renderer.location_view().is_some() && !renderer.close_up_moving() =>
                    {
                        inventory_return = screen;
                        inventory.reset_inspection();
                        Some(Screen::Inventory)
                    }
                    (Screen::Inventory, KeyCode::Esc | KeyCode::Tab) => Some(inventory_return),
                    (Screen::Inventory | Screen::Storage, KeyCode::Char(' ')) => {
                        inventory.toggle_inspection();
                        None
                    }
                    (Screen::Inventory, KeyCode::Enter) => {
                        renderer.use_battery(inventory.selected_slot());
                        None
                    }
                    (Screen::Inventory, code) => {
                        inventory.handle_key(code);
                        None
                    }
                    (Screen::Storage, KeyCode::Esc | KeyCode::Tab) => {
                        renderer.close_storage();
                        Some(Screen::Ship)
                    }
                    (Screen::Storage, code) => {
                        storage.handle_key(code, &mut inventory, renderer);
                        None
                    }
                    (Screen::Rack, code) => {
                        if let Some((rack, inventory)) = renderer.rack() {
                            match code {
                                KeyCode::Esc | KeyCode::Char('e' | 'E' | 'у' | 'У')
                                    if !rack.moving() =>
                                {
                                    Some(Screen::Ship)
                                }
                                KeyCode::Char(digit @ '1'..='9')
                                    if !renderer.close_up_moving()
                                        && !key.modifiers.intersects(
                                            KeyModifiers::CONTROL
                                                | KeyModifiers::ALT
                                                | KeyModifiers::SUPER,
                                        ) =>
                                {
                                    let size = terminal.size()?;
                                    if fits(size.width, size.height) {
                                        let choice = rack
                                            .choices(inventory)
                                            .nth(digit as usize - '1' as usize);
                                        if let Some(choice) = choice {
                                            renderer.choose_rack(choice);
                                        }
                                    }
                                    None
                                }
                                _ => None,
                            }
                        } else {
                            Some(Screen::Ship)
                        }
                    }
                    (
                        Screen::ComputerApproach
                        | Screen::Computer
                        | Screen::RadarApproach(_)
                        | Screen::Radar,
                        KeyCode::Esc,
                    ) => Some(Screen::Ship),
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
                            radar = RadarScreen::default();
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
                        if !renderer.close_up_moving()
                            && renderer.location_view().is_some()
                            && renderer
                                .inventory()
                                .is_some_and(|inventory| inventory.has_power())
                            && !key.modifiers.intersects(
                                KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER,
                            ) =>
                    {
                        let size = terminal.size()?;
                        if fits(size.width, size.height) {
                            if screen == Screen::Location
                                && location_action == Some(Action::Interact)
                                && renderer
                                    .location_view()
                                    .is_some_and(|(map, movement)| movement.can_board(map))
                            {
                                Some(Screen::Ship)
                            } else if let Some(action) = location_action {
                                renderer.location_action(action);
                                None
                            } else if screen == Screen::Ship
                                && matches!(code, KeyCode::Char('1') | KeyCode::Enter)
                                && renderer.can_open_storage()
                            {
                                renderer.open_storage();
                                None
                            } else if let Some(dialog) = &mut room_dialog {
                                dialog.handle_key(code).map(|choice| match choice {
                                    RoomChoice::Disembark => Screen::Location,
                                    RoomChoice::Radar => Screen::RadarApproach(RadarMode::Map),
                                    RoomChoice::Survey => Screen::RadarApproach(RadarMode::Survey),
                                })
                            } else {
                                dialog::choice_index(code)
                                    .and_then(|index| renderer.equipment_choices().nth(index))
                                    .map(|equipment| match equipment {
                                        Equipment::Rack => Screen::Rack,
                                        Equipment::Computer => Screen::ComputerApproach,
                                        Equipment::Radar => Screen::RadarApproach(RadarMode::Map),
                                    })
                            }
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                let next = next_screen.unwrap_or(screen);
                let next_view = next.render_view(renderer, &inventory, &storage);
                if previous_view != next_view {
                    renderer.set_view(next_view);
                    if !previous_view.close_up_transition(next_view)
                        && !previous_view.crosses_airlock(next_view)
                    {
                        deadline = Instant::now();
                        last_tick = None;
                        last_readback = deadline;
                        rate = FrameRate::new(deadline);
                        pixels = None;
                    }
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
        let camera_arrived = matches!(screen, Screen::ComputerApproach | Screen::RadarApproach(_))
            && !renderer.close_up_moving();
        if fits(size.width, size.height) && !matches!(screen, Screen::Computer | Screen::Radar) {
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
            if renderer.scene_unavailable() {
                pixels = None;
            }
            if matches!(screen, Screen::Ship | Screen::Location)
                && pixels.is_some()
                && !renderer.close_up_moving()
            {
                RoomDialog::update(
                    &mut room_dialog,
                    ship_screen::active_room(renderer, strings),
                    delta,
                );
                if screen == Screen::Ship
                    && let Some(dialog) = &mut room_dialog
                {
                    dialog.extra_choices = ship_screen::room_choices(renderer, strings, &radar);
                }
            }
            let view = screen.render_view(renderer, &inventory, &storage);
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
                    Screen::Inventory | Screen::Storage => {
                        if let Some(contents) = renderer.inventory() {
                            let left = match (screen, renderer.storage()) {
                                (Screen::Storage, Some(chest)) => {
                                    LeftPanel::Storage(&mut storage, chest)
                                }
                                _ => LeftPanel::Condition,
                            };
                            inventory.draw(
                                frame,
                                contents,
                                strings,
                                InspectionFrame {
                                    pixels: pixels.as_deref(),
                                    unavailable: renderer.scene_unavailable(),
                                    ascii_fill: preferences.ascii_fill,
                                },
                                left,
                            );
                        }
                    }
                    Screen::Computer => computer.draw(frame, &strings.computer),
                    Screen::Radar => {
                        if let Some(map) = renderer.radar_map() {
                            radar.draw(frame, map, &strings.radar);
                        }
                    }
                    Screen::Ship
                    | Screen::Rack
                    | Screen::ComputerApproach
                    | Screen::RadarApproach(_)
                    | Screen::ShipPreview
                    | Screen::Location => {
                        ship_screen::draw(
                            frame,
                            pixels.as_deref(),
                            renderer,
                            screen.view(None),
                            strings,
                            preferences.ascii_fill,
                        );
                        if screen == Screen::Rack {
                            if pixels.is_some()
                                && !renderer.close_up_moving()
                                && let Some((rack, inventory)) = renderer.rack()
                                && !rack.moving()
                            {
                                let choices: Vec<_> = rack
                                    .choices(inventory)
                                    .map(|choice| match choice {
                                        Choice::Insert(_) => {
                                            strings.inventory.sample_disk.name.as_str()
                                        }
                                        Choice::Remove => strings.rack.remove.as_str(),
                                    })
                                    .collect();
                                dialog::draw_choices(
                                    frame,
                                    &strings.rack.name,
                                    &choices,
                                    &strings.rack.no_disks,
                                );
                            }
                        } else if screen == Screen::Ship
                            && pixels.is_some()
                            && renderer.can_open_storage()
                        {
                            dialog::draw_choices(
                                frame,
                                &strings.storage.title,
                                &[&strings.storage.open],
                                "",
                            );
                        } else if let Some(dialog) = &room_dialog {
                            dialog.draw(frame);
                        } else if screen == Screen::Ship && pixels.is_some() {
                            ship_screen::draw_equipment(frame, renderer, strings);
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
        // Показываем крупный план монитора перед переключением на его 2D-интерфейс.
        if camera_arrived && shown {
            match screen {
                Screen::ComputerApproach => {
                    let disk_present = renderer
                        .rack()
                        .is_some_and(|(rack, _)| matches!(rack, Rack::Seated(_)));
                    computer.open(disk_present);
                    screen = Screen::Computer;
                }
                Screen::RadarApproach(mode) => {
                    if let Some(map) = renderer.radar_map() {
                        radar.open(map.origin, mode);
                        screen = Screen::Radar;
                    }
                }
                _ => {}
            }
            deadline = Instant::now();
        }
        // Сначала показываем кадр с открытой крышкой, затем переключаемся на осмотр предметов.
        if screen == Screen::Ship && shown && renderer.storage().is_some_and(Storage::is_open) {
            screen = Screen::Storage;
            storage = StorageScreen::default();
            inventory.reset_inspection();
            renderer.set_view(screen.render_view(renderer, &inventory, &storage));
            pixels = None;
            deadline = Instant::now();
            last_tick = None;
            last_readback = deadline;
        }
    }
}

fn ship_action(key: KeyEvent) -> Option<Action> {
    let (movement, look) = match key.code {
        KeyCode::Up | KeyCode::Char('w' | 'W' | 'ц' | 'Ц') => {
            (Action::Forward, LookDirection::Up)
        }
        KeyCode::Down | KeyCode::Char('s' | 'S' | 'ы' | 'Ы') => {
            (Action::Backward, LookDirection::Down)
        }
        KeyCode::Left | KeyCode::Char('a' | 'A' | 'ф' | 'Ф') => {
            (Action::TurnLeft, LookDirection::Left)
        }
        KeyCode::Right | KeyCode::Char('d' | 'D' | 'в' | 'В') => {
            (Action::TurnRight, LookDirection::Right)
        }
        KeyCode::Char('e' | 'E' | 'у' | 'У') if key.kind == KeyEventKind::Press => {
            return Some(Action::Interact);
        }
        _ => return None,
    };
    match key.kind {
        KeyEventKind::Press | KeyEventKind::Repeat
            if key.modifiers.contains(KeyModifiers::SHIFT) =>
        {
            Some(Action::Look(look))
        }
        KeyEventKind::Press => Some(movement),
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
    fn shift_remaps_direction_keys_only_while_pressed() {
        use KeyCode::{Char, Down, Left, Right, Up};

        for (codes, movement, look) in [
            (
                [Up, Char('w'), Char('W'), Char('ц'), Char('Ц')],
                Action::Forward,
                LookDirection::Up,
            ),
            (
                [Down, Char('s'), Char('S'), Char('ы'), Char('Ы')],
                Action::Backward,
                LookDirection::Down,
            ),
            (
                [Left, Char('a'), Char('A'), Char('ф'), Char('Ф')],
                Action::TurnLeft,
                LookDirection::Left,
            ),
            (
                [Right, Char('d'), Char('D'), Char('в'), Char('В')],
                Action::TurnRight,
                LookDirection::Right,
            ),
        ] {
            for code in codes {
                assert_eq!(
                    ship_action(KeyEvent::new(code, KeyModifiers::NONE)).as_ref(),
                    Some(&movement)
                );
                for kind in [KeyEventKind::Press, KeyEventKind::Repeat] {
                    let shifted = KeyEvent::new_with_kind(code, KeyModifiers::SHIFT, kind);
                    assert_eq!(ship_action(shifted), Some(Action::Look(look)));
                }
                let released =
                    KeyEvent::new_with_kind(code, KeyModifiers::SHIFT, KeyEventKind::Release);
                assert_eq!(ship_action(released), None);
            }
        }
        assert_eq!(
            ship_action(KeyEvent::new(Char('E'), KeyModifiers::SHIFT)),
            Some(Action::Interact),
        );
    }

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
