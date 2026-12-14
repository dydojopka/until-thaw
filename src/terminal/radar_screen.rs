mod survey;

use std::collections::HashMap;

use bevy::math::IVec2;
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{
        Block, List, ListState, Padding, Paragraph, Scrollbar, ScrollbarOrientation,
        ScrollbarState, Wrap,
    },
};

use crate::{locale::RadarStrings, render::RadarView, ship::CELL_SIZE};

use super::minimap::TILE_WIDTH;
use survey::{Pulse, SurveyProgress, distance_metres, distance_tenths};

const BACKGROUND: Color = Color::Rgb(11, 24, 23);
const FRAME: Color = Color::Rgb(73, 111, 102);
const OPEN_CELL: Color = Color::Rgb(109, 155, 141);
const BLOCKED_CELL: Color = Color::Rgb(68, 96, 93);
const TEXT: Color = Color::Rgb(194, 225, 209);
const SHIP: Color = Color::Rgb(240, 197, 128);
const CURSOR: Color = Color::Rgb(186, 233, 206);
const LIST_SELECTION: Color = Color::Rgb(31, 57, 48);
const RANGE_BG: Color = Color::Rgb(38, 55, 36);
const SWEEP_BG: Color = Color::Rgb(34, 79, 84);
const ECHO_BG: Color = Color::Rgb(91, 63, 32);
const SHIP_MARK: char = '@';

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum RadarMode {
    #[default]
    Map,
    Survey,
}

#[derive(Clone, Copy)]
enum PointLabel {
    Base,
    Site(char),
    Player(char),
}

#[derive(Default, PartialEq, Eq)]
enum MarkEntry {
    #[default]
    Ready,
    Editing,
    Invalid,
}

#[derive(Default)]
pub(super) struct RadarScreen {
    cursor: IVec2,
    top_left: Option<IVec2>,
    marks: HashMap<IVec2, char>,
    entry: MarkEntry,
    mode: RadarMode,
    survey: SurveyProgress,
    points_focused: bool,
    point_index: usize,
    points_state: ListState,
}

impl RadarScreen {
    pub(super) fn open(&mut self, origin: IVec2, mode: RadarMode) {
        self.center_on(origin);
        self.mode = mode;
        if mode == RadarMode::Survey {
            self.survey.restart_pulse();
        }
        self.entry = MarkEntry::Ready;
        self.points_focused = false;
        self.point_index = 0;
        self.points_state = ListState::default();
    }

    fn center_on(&mut self, cell: IVec2) {
        self.cursor = cell;
        self.top_left = None;
    }

    pub(super) fn editing(&self) -> bool {
        self.entry != MarkEntry::Ready
    }

    pub(super) fn can_start_survey(&self, map: RadarView<'_>) -> bool {
        map.survey
            .is_some_and(|area| self.survey.current(area).is_some())
    }

    pub(super) fn handle_key(&mut self, key: KeyEvent, map: RadarView<'_>) -> Option<IVec2> {
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER)
            || key.kind == KeyEventKind::Release
        {
            return None;
        }
        let pressed = key.kind == KeyEventKind::Press;
        if self.editing() {
            if pressed {
                self.edit_mark(key.code);
            }
            return None;
        }
        if pressed && matches!(key.code, KeyCode::Tab | KeyCode::BackTab) {
            self.points_focused = !self.points_focused;
            if self.points_focused {
                let points = self.points(map);
                if let Some(index) = points.iter().position(|&(cell, _)| cell == self.cursor) {
                    self.point_index = index;
                }
                self.select_point(self.point_index, &points);
            }
            return None;
        }
        if self.points_focused {
            let points = self.points(map);
            let index = match key.code {
                KeyCode::Up => self.point_index.saturating_sub(1),
                KeyCode::Down => self.point_index + 1,
                KeyCode::Home if pressed => 0,
                KeyCode::End if pressed => points.len() - 1,
                KeyCode::Enter if pressed => {
                    return points.get(self.point_index).map(|&(cell, _)| cell);
                }
                _ => return None,
            };
            self.select_point(index, &points);
            return None;
        }

        let step = match key.code {
            KeyCode::Left => IVec2::X,
            KeyCode::Right => IVec2::NEG_X,
            KeyCode::Up => IVec2::Y,
            KeyCode::Down => IVec2::NEG_Y,
            KeyCode::Enter if pressed => {
                if self.mode == RadarMode::Survey {
                    if let Some(area) = map.survey {
                        self.survey.check(area, self.cursor);
                    }
                } else if self.cursor != map.origin && map.terrain.has_cell(self.cursor) {
                    self.entry = MarkEntry::Editing;
                }
                return None;
            }
            KeyCode::Home if pressed => {
                self.center_on(map.origin);
                return None;
            }
            _ => return None,
        };
        let stride = if key.modifiers.contains(KeyModifiers::SHIFT) {
            10
        } else {
            1
        };
        let (minimum, maximum) = bounds(map);
        self.cursor = (self.cursor + step * stride).clamp(minimum, maximum);
        None
    }

    fn select_point(&mut self, index: usize, points: &[(IVec2, PointLabel)]) {
        self.point_index = index.min(points.len() - 1);
        self.center_on(points[self.point_index].0);
    }

    fn points(&self, map: RadarView<'_>) -> Vec<(IVec2, PointLabel)> {
        let mut points = vec![(map.origin, PointLabel::Base)];
        if let Some(area) = map.survey {
            points.extend(
                self.survey
                    .confirmed(area)
                    .iter()
                    .map(|site| (site.cell, PointLabel::Site(site.id))),
            );
        }
        let system_points = points.len();
        points.extend(
            self.marks
                .iter()
                .filter(|(cell, _)| map.terrain.has_cell(**cell))
                .map(|(&cell, &mark)| (cell, PointLabel::Player(mark))),
        );
        points[system_points..].sort_unstable_by_key(|(cell, _)| (-cell.y, -cell.x));
        points
    }

    fn edit_mark(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char(symbol) if valid_mark(symbol) => {
                self.marks.insert(self.cursor, symbol);
            }
            KeyCode::Backspace | KeyCode::Delete => {
                self.marks.remove(&self.cursor);
            }
            KeyCode::Esc => {}
            KeyCode::Char(_) => {
                self.entry = MarkEntry::Invalid;
                return;
            }
            _ => return,
        }
        self.entry = MarkEntry::Ready;
    }

    fn cell_marker(&self, map: RadarView<'_>, cell: IVec2, walkable: bool) -> (char, Color) {
        if cell == map.origin {
            return (SHIP_MARK, SHIP);
        }
        if walkable && let Some(&symbol) = self.marks.get(&cell) {
            return (symbol, TEXT);
        }
        if let Some(area) = map.survey
            && let Some(site) = self
                .survey
                .confirmed(area)
                .iter()
                .find(|site| site.cell == cell)
        {
            return (site.id, SHIP);
        }
        if walkable {
            (' ', OPEN_CELL)
        } else {
            ('/', BLOCKED_CELL)
        }
    }

    fn viewport(&mut self, (minimum, maximum): (IVec2, IVec2), limit: IVec2) -> (IVec2, IVec2) {
        let size = limit.min(maximum - minimum + IVec2::ONE);
        let margin = IVec2::splat(2).min((size - IVec2::ONE) / 2);
        // На радаре и мини-карте экранные оси идут в обратную сторону от осей локации.
        let cursor = -self.cursor;
        let corner = self.top_left.get_or_insert(cursor - size / 2);
        *corner = corner
            .clamp(cursor - (size - IVec2::ONE - margin), cursor - margin)
            .clamp(-maximum, -minimum - size + IVec2::ONE);
        (-*corner, size)
    }

    pub(super) fn draw(&mut self, frame: &mut Frame, map: RadarView<'_>, strings: &RadarStrings) {
        let area = frame.area();
        let [map_area, sidebar] = Layout::horizontal([
            Constraint::Fill(1),
            Constraint::Length((area.width / 4).clamp(28, 48)),
        ])
        .spacing(1)
        .areas(area);
        let map_block = panel(&strings.name);
        let map_body = map_block.inner(map_area);
        frame.render_widget(map_block, map_area);
        self.draw_map(frame, map_body, map);

        let [details, points] =
            Layout::vertical([Constraint::Length(16), Constraint::Fill(1)]).areas(sidebar);
        let (title, lines) = if self.mode == RadarMode::Survey {
            (
                &strings.survey.name,
                self.survey.lines(map, self.cursor, strings),
            )
        } else {
            (&strings.cell, self.cell_lines(map, strings))
        };
        frame.render_widget(
            Paragraph::new(lines)
                .block(panel(title).padding(Padding::new(1, 1, 1, 0)))
                .wrap(Wrap { trim: false }),
            details,
        );
        self.draw_points(frame, points, map, strings);
    }

    fn cell_lines<'a>(&self, map: RadarView<'_>, strings: &'a RadarStrings) -> Vec<Line<'a>> {
        let distance = distance_text(distance_tenths(map.origin, self.cursor), strings);
        let coordinates = coordinates(map.origin - self.cursor, strings);
        let walkable = map.terrain.has_cell(self.cursor);
        let (mark, mark_color) = self.cell_marker(map, self.cursor, walkable);
        let mark = if mark == '/' { ' ' } else { mark };
        let state = if self.cursor == map.origin {
            &strings.ship
        } else if walkable {
            &strings.walkable
        } else {
            &strings.blocked
        };
        let mut lines = vec![
            Line::styled(&strings.mark, OPEN_CELL),
            Line::styled(format!("[{mark}]"), mark_color),
            Line::default(),
            Line::styled(&strings.distance, OPEN_CELL),
            Line::styled(distance, TEXT),
            Line::default(),
            Line::styled(&strings.coordinates, OPEN_CELL),
            Line::styled(coordinates, TEXT),
            Line::default(),
            Line::styled(&strings.terrain, OPEN_CELL),
            Line::styled(state, TEXT),
        ];
        if self.editing() {
            let (status, color) = if self.entry == MarkEntry::Invalid {
                (&strings.invalid_symbol, SHIP)
            } else {
                (&strings.editing, CURSOR)
            };
            lines.extend([Line::default(), Line::styled(status, color)]);
        }
        lines
    }

    fn draw_points(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        map: RadarView<'_>,
        strings: &RadarStrings,
    ) {
        let border =
            panel(&strings.points).border_style(if self.points_focused { CURSOR } else { FRAME });
        let body = border.inner(area);
        frame.render_widget(border, area);
        let [list, footer] =
            Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(body);
        let points = self.points(map);
        let entries = points.into_iter().map(|(cell, label)| {
            let (symbol, text, color) = match label {
                PointLabel::Base => (SHIP_MARK, strings.base.clone(), SHIP),
                PointLabel::Site(id) => {
                    let key = id.to_string();
                    let name = strings
                        .survey
                        .site_names
                        .get(&key)
                        .cloned()
                        .unwrap_or_else(|| strings.survey.site.replace("{id}", &key));
                    (id, name, SHIP)
                }
                PointLabel::Player(symbol) => {
                    (symbol, coordinates(map.origin - cell, strings), TEXT)
                }
            };
            let pinned = if map.waypoint == Some(cell) { '*' } else { ' ' };
            Line::styled(format!("{pinned} [{symbol}] {text}"), color)
        });
        self.points_state
            .select(self.points_focused.then_some(self.point_index));
        frame.render_stateful_widget(
            List::new(entries)
                .highlight_style(Style::new().bg(LIST_SELECTION))
                .highlight_symbol("›"),
            list,
            &mut self.points_state,
        );
        let target = map.waypoint.map_or_else(
            || strings.no_waypoint.clone(),
            |cell| {
                strings
                    .waypoint
                    .replace("{coordinates}", &coordinates(map.origin - cell, strings))
            },
        );
        frame.render_widget(Paragraph::new(Line::styled(target, CURSOR)), footer);
    }

    fn draw_map(&mut self, frame: &mut Frame, body: Rect, map: RadarView<'_>) {
        let (columns, rows) = (body.width / TILE_WIDTH, body.height);
        if columns == 0 || rows == 0 {
            return;
        }
        let (minimum, maximum) = bounds(map);
        let (corner, size) =
            self.viewport((minimum, maximum), IVec2::new(columns.into(), rows.into()));
        let x = body.x + (body.width - size.x as u16 * TILE_WIDTH) / 2;
        let y = body.y + (body.height - size.y as u16) / 2;
        let target = map
            .survey
            .filter(|_| self.mode == RadarMode::Survey)
            .and_then(|area| self.survey.current(area));
        let scan = target.map(|site| {
            let range = distance_metres(map.origin, site.cell);
            (site.cell, range, self.survey.pulse(range))
        });
        let buffer = frame.buffer_mut();
        for row in 0..size.y as u16 {
            for column in 0..size.x as u16 {
                let cell = corner - IVec2::new(column.into(), row.into());
                let walkable = map.terrain.has_cell(cell);
                let (mut mark, mut mark_color) = self.cell_marker(map, cell, walkable);
                let (left, right, color) = if walkable || cell == map.origin {
                    ('[', ']', if mark_color == SHIP { SHIP } else { OPEN_CELL })
                } else {
                    ('/', '/', BLOCKED_CELL)
                };
                let mut background = BACKGROUND;
                if let Some((target, range, pulse)) = scan {
                    let from_ship = distance_metres(map.origin, cell);
                    let half_band = CELL_SIZE / 2.0;
                    if (from_ship - range).abs() <= half_band {
                        background = RANGE_BG;
                        if mark == ' ' {
                            mark = '·';
                            mark_color = TEXT;
                        }
                    }
                    match pulse {
                        Pulse::Sweep(radius) if (from_ship - radius).abs() <= half_band => {
                            background = SWEEP_BG;
                            if mark == ' ' || mark == '·' {
                                mark = '·';
                                mark_color = CURSOR;
                            }
                        }
                        Pulse::Echo(_) if cell == target => {
                            background = ECHO_BG;
                            mark = '*';
                            mark_color = SHIP;
                        }
                        Pulse::Echo(radius)
                            if (distance_metres(target, cell) - radius).abs() <= half_band =>
                        {
                            background = ECHO_BG;
                            if mark == ' ' || mark == '·' {
                                mark = '·';
                                mark_color = SHIP;
                            }
                        }
                        _ => {}
                    }
                }
                let selected = cell == self.cursor;
                let (left, right) = if selected {
                    ('<', '>')
                } else if map.waypoint == Some(cell) {
                    ('{', '}')
                } else {
                    (left, right)
                };
                let x = x + column * TILE_WIDTH;
                let y = y + row;
                for (offset, (symbol, fg)) in [(left, color), (mark, mark_color), (right, color)]
                    .into_iter()
                    .enumerate()
                {
                    let tile = &mut buffer[(x + offset as u16, y)];
                    tile.set_char(symbol).set_fg(fg).set_bg(background);
                    if selected {
                        tile.set_bg(CURSOR).set_fg(BACKGROUND);
                    }
                }
            }
        }

        let extent = maximum - minimum + IVec2::ONE;
        let offset = maximum - corner;
        draw_scrollbar(
            frame,
            Rect::new(body.x, body.bottom(), body.width, 1),
            ScrollbarOrientation::HorizontalBottom,
            extent.x,
            size.x,
            offset.x,
        );
        draw_scrollbar(
            frame,
            Rect::new(body.right(), body.y, 1, body.height),
            ScrollbarOrientation::VerticalRight,
            extent.y,
            size.y,
            offset.y,
        );
    }
}

fn draw_scrollbar(
    frame: &mut Frame,
    area: Rect,
    orientation: ScrollbarOrientation,
    extent: i32,
    visible: i32,
    offset: i32,
) {
    if visible < extent {
        // Позиции бегунка соответствуют допустимым смещениям видимой области.
        let mut state = ScrollbarState::new((extent - visible + 1) as usize)
            .viewport_content_length(visible as usize)
            .position(offset as usize);
        // Линии сохраняют визуальную толщину на прямоугольных ячейках терминала.
        let (track, thumb) = if orientation.is_horizontal() {
            ("─", "━")
        } else {
            ("│", "┃")
        };
        frame.render_stateful_widget(
            Scrollbar::new(orientation)
                .begin_symbol(None)
                .end_symbol(None)
                .track_symbol(Some(track))
                .thumb_symbol(thumb)
                .track_style(FRAME)
                .thumb_style(CURSOR),
            area,
            &mut state,
        );
    }
}

fn bounds(map: RadarView<'_>) -> (IVec2, IVec2) {
    let (minimum, maximum) = map.terrain.map_bounds();
    (minimum.min(map.origin), maximum.max(map.origin))
}

fn distance_text(tenths: u32, strings: &RadarStrings) -> String {
    strings
        .distance_value
        .replace("{metres}", &(tenths / 10).to_string())
        .replace("{tenths}", &(tenths % 10).to_string())
}

fn coordinates(delta: IVec2, strings: &RadarStrings) -> String {
    strings
        .coordinate_value
        .replace("{x}", &delta.x.to_string())
        .replace("{y}", &delta.y.to_string())
}

fn valid_mark(symbol: char) -> bool {
    !matches!(symbol, '\\' | '|' | '/')
        && !symbol.is_whitespace()
        && !symbol.is_control()
        && Span::raw(symbol.to_string()).width() == 1
}

fn panel(name: &str) -> Block<'_> {
    Block::bordered()
        .title(Line::styled(format!(" {name} "), TEXT))
        .border_style(FRAME)
        .style(Style::new().bg(BACKGROUND))
}

#[cfg(test)]
mod tests {
    use bevy::prelude::{PerspectiveProjection, Transform, Vec3};
    use ratatui::{Terminal, backend::TestBackend};

    use crate::{
        blender_scene::{SurveyArea, SurveySite},
        locale::Strings,
        ship::Interior,
    };

    use super::*;

    fn map(terrain: &Interior) -> RadarView<'_> {
        RadarView {
            terrain,
            origin: IVec2::ZERO,
            survey: None,
            waypoint: None,
        }
    }

    fn terrain(extent: i32) -> Result<Interior, &'static str> {
        let markers = [
            IVec2::splat(-extent),
            IVec2::splat(extent),
            IVec2::Y,
            IVec2::NEG_X,
        ];
        Interior::new(
            Transform::IDENTITY,
            Transform::from_xyz(0.0, 1.6, CELL_SIZE).looking_to(Vec3::Z, Vec3::Y),
            PerspectiveProjection::default(),
            markers.into_iter().enumerate().map(|(index, point)| {
                (
                    format!("Position_Surface_{index}"),
                    Transform::from_xyz(
                        point.x as f32 * CELL_SIZE,
                        0.0,
                        point.y as f32 * CELL_SIZE,
                    ),
                )
            }),
        )
        .ok_or("invalid terrain fixture")
    }

    #[test]
    fn pans_near_edges_and_clamps_cursor_to_the_extent() -> Result<(), &'static str> {
        let terrain = terrain(100)?;
        let origin = IVec2::ZERO;
        let bounds = bounds(map(&terrain));
        let size = IVec2::new(9, 7);
        let mut radar = RadarScreen::default();
        radar.open(origin, RadarMode::Map);
        assert_eq!(radar.viewport(bounds, size), (IVec2::new(4, 3), size));

        for _ in 0..3 {
            let key =
                KeyEvent::new_with_kind(KeyCode::Right, KeyModifiers::NONE, KeyEventKind::Repeat);
            radar.handle_key(key, map(&terrain));
        }
        assert_eq!(radar.cursor, IVec2::new(-3, 0));
        assert_eq!(radar.viewport(bounds, size), (IVec2::new(3, 3), size));
        for _ in 0..11 {
            for code in [KeyCode::Right, KeyCode::Down] {
                radar.handle_key(KeyEvent::new(code, KeyModifiers::SHIFT), map(&terrain));
            }
        }
        assert_eq!(radar.cursor, IVec2::new(-100, -100));
        assert_eq!(radar.viewport(bounds, size), (IVec2::new(-92, -94), size));

        let resized = IVec2::new(18, 12);
        assert_eq!(
            radar.viewport(bounds, resized),
            (IVec2::new(-83, -89), resized)
        );
        radar.handle_key(
            KeyEvent::new(KeyCode::Home, KeyModifiers::NONE),
            map(&terrain),
        );
        assert_eq!(radar.cursor, origin);
        assert_eq!(radar.viewport(bounds, size), (IVec2::new(4, 3), size));
        Ok(())
    }

    #[test]
    fn edits_only_walkable_cells_and_accepts_single_cell_symbols() -> Result<(), &'static str> {
        let terrain = terrain(10)?;
        let origin = IVec2::ZERO;
        let mut radar = RadarScreen::default();
        radar.open(origin, RadarMode::Map);
        let key = |radar: &mut RadarScreen, code| {
            radar.handle_key(KeyEvent::new(code, KeyModifiers::NONE), map(&terrain));
        };
        key(&mut radar, KeyCode::Enter);
        key(&mut radar, KeyCode::Char('?'));
        assert!(!radar.editing());
        assert!(radar.marks.is_empty());
        assert_eq!(radar.cell_marker(map(&terrain), origin, false).0, SHIP_MARK);

        key(&mut radar, KeyCode::Down);
        assert!(!terrain.has_cell(radar.cursor));
        key(&mut radar, KeyCode::Enter);
        key(&mut radar, KeyCode::Char('?'));
        assert!(!radar.editing());
        assert!(radar.marks.is_empty());

        radar.open(origin, RadarMode::Map);
        key(&mut radar, KeyCode::Right);
        let target = radar.cursor;
        assert!(terrain.has_cell(target));
        key(&mut radar, KeyCode::Enter);
        for symbol in [' ', '\\', '|', '/', '\u{301}', '界'] {
            key(&mut radar, KeyCode::Char(symbol));
            assert!(radar.entry == MarkEntry::Invalid);
            assert!(radar.marks.is_empty());
        }
        key(&mut radar, KeyCode::Up);
        assert_eq!(radar.cursor, target);
        key(&mut radar, KeyCode::Char('я'));
        assert_eq!(radar.marks.get(&target), Some(&'я'));

        radar.open(origin, RadarMode::Map);
        key(&mut radar, KeyCode::Right);
        key(&mut radar, KeyCode::Enter);
        key(&mut radar, KeyCode::Esc);
        assert!(!radar.editing());
        assert_eq!(radar.marks.get(&target), Some(&'я'));
        key(&mut radar, KeyCode::Enter);
        key(&mut radar, KeyCode::Backspace);
        assert!(!radar.marks.contains_key(&target));
        Ok(())
    }

    #[test]
    fn fits_small_terrain_and_displays_mark_distance_and_passability()
    -> Result<(), Box<dyn std::error::Error>> {
        let terrain = terrain(2)?;
        let strings: Strings = toml::from_str(include_str!("../../locales/ru.toml"))?;
        let mut radar = RadarScreen::default();
        let origin = IVec2::ZERO;
        radar.open(origin, RadarMode::Map);
        for code in [KeyCode::Right, KeyCode::Enter, KeyCode::Char('?')] {
            radar.handle_key(KeyEvent::new(code, KeyModifiers::NONE), map(&terrain));
        }

        let mut terminal = Terminal::new(TestBackend::new(120, 30))?;
        terminal.draw(|frame| radar.draw(frame, map(&terrain), &strings.radar))?;
        let buffer = terminal.backend().buffer();
        let row = |y| {
            (0..120)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        };
        assert!(row(0).starts_with('┌'));
        assert!(row(0).contains("┐ ┌"));
        assert!(row(0).contains(&strings.radar.name));
        assert!(row(0).contains(&strings.radar.cell));
        assert!(row(13).contains("//////[ ]//////"));
        assert!(row(14).contains("//////[@]<?>///"));
        assert_eq!(buffer[(47, 14)].bg, CURSOR);
        assert!(row(3).contains("[?]"));
        assert!(row(6).contains("2,4 м"));
        assert!(row(12).contains(&strings.radar.walkable));
        assert!(!row(29).contains('━'));
        assert_eq!(buffer[(88, 14)].symbol(), "│");
        Ok(())
    }

    #[test]
    fn scrollbars_follow_the_viewport_and_reach_both_ends() -> Result<(), Box<dyn std::error::Error>>
    {
        let terrain = terrain(100)?;
        let strings: Strings = toml::from_str(include_str!("../../locales/ru.toml"))?;
        let mut radar = RadarScreen::default();
        let mut terminal = Terminal::new(TestBackend::new(120, 30))?;
        for (cursor, expected) in [
            (IVec2::splat(100), ["━", "─", "┃", "│"]),
            (IVec2::splat(-100), ["─", "━", "│", "┃"]),
        ] {
            radar.cursor = cursor;
            terminal.draw(|frame| radar.draw(frame, map(&terrain), &strings.radar))?;
            let buffer = terminal.backend().buffer();
            assert_eq!(
                [(1, 29), (87, 29), (88, 1), (88, 28)].map(|point| buffer[point].symbol()),
                expected
            );
        }
        Ok(())
    }

    #[test]
    fn confirms_sites_in_order_and_sets_waypoints_from_the_list() -> Result<(), &'static str> {
        let terrain = terrain(20)?;
        let area = SurveyArea {
            sites: vec![
                SurveySite {
                    id: 'A',
                    cell: IVec2::NEG_X,
                },
                SurveySite {
                    id: 'B',
                    cell: IVec2::Y,
                },
            ],
        };
        let map = RadarView {
            survey: Some(&area),
            ..map(&terrain)
        };
        let mut radar = RadarScreen::default();
        let key = |radar: &mut RadarScreen, code| {
            radar.handle_key(KeyEvent::new(code, KeyModifiers::NONE), map)
        };
        radar.open(map.origin, RadarMode::Survey);
        assert!(radar.can_start_survey(map));
        key(&mut radar, KeyCode::Up);
        assert_eq!(key(&mut radar, KeyCode::Enter), None);
        assert!(radar.survey.confirmed(&area).is_empty());
        key(&mut radar, KeyCode::Home);
        key(&mut radar, KeyCode::Right);
        assert_eq!(key(&mut radar, KeyCode::Enter), None);
        assert_eq!(radar.survey.confirmed(&area)[0].id, 'A');
        assert!(radar.can_start_survey(map));

        key(&mut radar, KeyCode::Tab);
        assert_eq!(key(&mut radar, KeyCode::Enter), Some(IVec2::NEG_X));
        key(&mut radar, KeyCode::Up);
        assert_eq!(radar.cursor, map.origin);
        assert_eq!(radar.top_left, None);
        key(&mut radar, KeyCode::Home);
        assert_eq!(key(&mut radar, KeyCode::Enter), Some(map.origin));
        key(&mut radar, KeyCode::Tab);
        key(&mut radar, KeyCode::Up);
        key(&mut radar, KeyCode::Enter);
        assert!(!radar.can_start_survey(map));

        radar.open(map.origin, RadarMode::Map);
        assert!(!radar.can_start_survey(map));
        key(&mut radar, KeyCode::Up);
        key(&mut radar, KeyCode::Enter);
        key(&mut radar, KeyCode::Char('?'));
        let points = radar.points(map);
        assert!(matches!(points[2], (IVec2::Y, PointLabel::Site('B'))));
        assert!(matches!(points[3], (IVec2::Y, PointLabel::Player('?'))));
        key(&mut radar, KeyCode::Tab);
        key(&mut radar, KeyCode::End);
        assert_eq!(key(&mut radar, KeyCode::Enter), Some(IVec2::Y));
        Ok(())
    }
}
