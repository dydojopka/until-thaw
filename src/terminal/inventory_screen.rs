use std::time::Duration;

use crossterm::event::KeyCode;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Margin, Rect},
    style::{Color, Style},
    text::Line,
    widgets::{Block, Borders, Paragraph, Wrap},
};

use crate::{
    inventory::{BatteryCharge, Inventory, Item, SLOT_COUNT},
    locale::{InventoryStrings, ItemStrings, Strings},
};

use super::{
    draw_pixels,
    robot_integrity::{Indicator, Preview},
    storage_screen::StorageScreen,
    theme,
};
use crate::storage::Storage;

pub(super) const ACCENT: Color = Color::Rgb(229, 184, 126);

pub(super) struct InspectionFrame<'a> {
    pub pixels: Option<&'a [u8]>,
    pub unavailable: bool,
    pub ascii_fill: bool,
}

pub(super) enum LeftPanel<'a> {
    Condition,
    Storage(&'a mut StorageScreen, &'a Storage),
}

#[derive(Default)]
pub(super) struct InventoryScreen {
    selected: usize,
    integrity: Preview,
    show_description: bool,
}

impl InventoryScreen {
    pub fn item(&self, contents: Option<&Inventory>) -> Option<Item> {
        contents?.item(self.selected)
    }

    pub fn selected_slot(&self) -> usize {
        self.selected
    }

    pub fn select_slot(&mut self, slot: usize) {
        self.selected = slot.min(SLOT_COUNT - 1);
    }

    pub fn shows_description(&self) -> bool {
        self.show_description
    }

    pub fn toggle_inspection(&mut self) {
        self.show_description = !self.show_description;
    }

    pub fn reset_inspection(&mut self) {
        self.show_description = false;
    }

    pub fn advance(&mut self, delta: Duration) {
        self.integrity.advance(delta);
    }

    pub fn select_slot_key(&mut self, key: KeyCode) -> bool {
        match key {
            KeyCode::Left => self.selected = self.selected.saturating_sub(1),
            KeyCode::Right => self.select_slot(self.selected + 1),
            KeyCode::Char(digit @ '1'..='6') => self.select_slot((digit as u8 - b'1').into()),
            _ => return false,
        }
        true
    }

    pub fn handle_key(&mut self, key: KeyCode) {
        if self.select_slot_key(key) {
            return;
        }
        match key {
            KeyCode::F(1) => self.integrity.select(Indicator::Relay),
            KeyCode::F(2) => self.integrity.select(Indicator::Handshake),
            KeyCode::F(3) => self.integrity.select(Indicator::Matrix),
            KeyCode::F(4) => self.integrity.select(Indicator::Circuit),
            KeyCode::F(5) => self.integrity.cycle_condition(),
            KeyCode::F(6) => self.integrity.select(Indicator::SystemReport),
            _ => {}
        }
    }

    pub fn draw(
        &self,
        frame: &mut Frame,
        contents: &Inventory,
        strings: &Strings,
        inspection_frame: InspectionFrame<'_>,
        left_panel: LeftPanel<'_>,
    ) {
        use Constraint::{Fill, Length};

        let labels = &strings.inventory;
        let carried_item = contents.item(self.selected);
        let (title, carried_focused, item) = match &left_panel {
            LeftPanel::Condition => (&labels.title, true, carried_item),
            LeftPanel::Storage(screen, storage) if screen.list_focused() => {
                (&strings.storage.title, false, screen.item(storage))
            }
            LeftPanel::Storage(..) => (&strings.storage.title, true, carried_item),
        };
        let screen = frame.area();
        let shell = panel(ACCENT).title(format!(" {title} "));
        let body = shell.inner(screen);
        frame.render_widget(shell, screen);

        let [upper, slots] = Layout::vertical([Fill(1), Length(5)])
            .spacing(1)
            .areas(body);
        let [condition, inspection] = Layout::horizontal([Length(37), Fill(1)])
            .spacing(1)
            .areas(upper);
        self.draw_slots(frame, slots, labels, contents, carried_focused);
        match left_panel {
            LeftPanel::Condition => {
                draw_condition(frame, condition, labels, &self.integrity, contents.charge());
            }
            LeftPanel::Storage(screen, storage) => screen.draw(frame, condition, storage, strings),
        }
        draw_inspection(
            frame,
            inspection,
            item,
            strings,
            inspection_frame,
            self.show_description,
        );
    }

    fn draw_slots(
        &self,
        frame: &mut Frame,
        area: Rect,
        labels: &InventoryStrings,
        contents: &Inventory,
        focused: bool,
    ) {
        let slots = Layout::horizontal([Constraint::Fill(1); SLOT_COUNT])
            .spacing(1)
            .split(area);
        for (index, (&slot, &item)) in slots.iter().zip(contents.slots()).enumerate() {
            let (border, background) = if focused && index == self.selected {
                (ACCENT, theme::SELECTION)
            } else {
                (theme::BORDER, theme::PANEL)
            };
            let block = panel(border).title(format!(" {} ", index + 1));
            let inner = block.inner(slot);
            let (text, color) = match item {
                Some(item) => (item_labels(labels, item).name.as_str(), theme::TEXT),
                None => ("—", theme::SECONDARY),
            };
            frame.render_widget(block.style(Style::new().bg(background)), slot);
            frame.render_widget(
                Paragraph::new(text)
                    .style(color)
                    .centered()
                    .wrap(Wrap { trim: true }),
                Rect {
                    y: inner.y + inner.height.saturating_sub(2) / 2,
                    height: inner.height.min(2),
                    ..inner
                },
            );
        }
    }
}

pub(super) fn panel(color: Color) -> Block<'static> {
    Block::new().borders(Borders::ALL).border_style(color)
}

pub(super) fn item_labels(labels: &InventoryStrings, item: Item) -> &ItemStrings {
    match item {
        Item::RepairKit => &labels.repair_kit,
        Item::Battery => &labels.battery,
        Item::IceSample => &labels.ice_sample,
        Item::Pass => &labels.pass,
        Item::SampleDisk => &labels.sample_disk,
    }
}

fn draw_condition(
    frame: &mut Frame,
    area: Rect,
    labels: &InventoryStrings,
    preview: &Preview,
    charge: BatteryCharge,
) {
    use Constraint::{Fill, Length};

    let integrity_height = (area.height / 2 + 1).clamp(12, 15);
    // У рамки эффектов остаются две строки с содержимым даже при 120 × 30.
    let console_height = area.height.saturating_sub(integrity_height + 6).min(12);
    let [indicator, console, effects] =
        Layout::vertical([Length(integrity_height), Length(console_height), Fill(1)])
            .spacing(1)
            .areas(area);
    let integrity_block = panel(theme::BORDER)
        .title(format!(" {} ", labels.integrity))
        .title_bottom(Line::from(format!(" {} ", preview.name(labels))).centered())
        .style(Style::new().bg(theme::PANEL));
    let indicator_body = integrity_block.inner(indicator);
    frame.render_widget(integrity_block, indicator);
    preview.draw(frame, indicator_body, labels, charge);

    let console_labels = &labels.system_report.console;
    let console_block = panel(theme::BORDER)
        .title(format!(" {} ", console_labels.title))
        .style(Style::new().bg(theme::PANEL));
    let console_body = console_block.inner(console).inner(Margin::new(1, 0));
    frame.render_widget(console_block, console);
    preview.draw_console(frame, console_body, console_labels);

    let effects_block = panel(theme::BORDER)
        .title(format!(" {} ", labels.effects))
        .style(Style::new().bg(theme::PANEL));
    let effects_body = effects_block.inner(effects);
    let list = effects_body.inner(Margin::new(1, u16::from(effects_body.height >= 4)));
    frame.render_widget(effects_block, effects);
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled(format!("− {}", labels.frost), Color::Rgb(234, 178, 126)),
            Line::styled(
                format!("+ {}", labels.self_repair),
                Color::Rgb(163, 209, 157),
            ),
        ])
        .wrap(Wrap { trim: true }),
        list,
    );
}

fn draw_inspection(
    frame: &mut Frame,
    area: Rect,
    item: Option<Item>,
    strings: &Strings,
    inspection: InspectionFrame<'_>,
    show_description: bool,
) {
    let labels = &strings.inventory;
    let block = panel(theme::BORDER);
    let body = block.inner(area);
    frame.render_widget(block, area);
    let Some(item) = item else {
        centered(frame, body, &labels.empty);
        return;
    };
    if show_description {
        let body = body.centered_horizontally(Constraint::Max(64));
        let offset = body.height / 3;
        frame.render_widget(
            Paragraph::new(item_labels(labels, item).description.as_str())
                .centered()
                .style(theme::TEXT)
                .wrap(Wrap { trim: true }),
            Rect {
                y: body.y + offset,
                height: body.height - offset,
                ..body
            },
        );
    } else if let Some(pixels) = inspection.pixels {
        draw_pixels(frame, body, pixels, inspection.ascii_fill);
    } else {
        centered(
            frame,
            body,
            if inspection.unavailable {
                &labels.unavailable
            } else {
                &strings.loading
            },
        );
    }
}

fn centered(frame: &mut Frame, area: Rect, text: &str) {
    frame.render_widget(
        Paragraph::new(text).centered().style(theme::SECONDARY),
        Rect {
            y: area.y + area.height / 2,
            height: 1,
            ..area
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_navigation_stays_in_the_six_slot_row() {
        let contents = Inventory::default();
        let mut inventory = InventoryScreen::default();
        inventory.handle_key(KeyCode::Left);
        assert_eq!(inventory.selected_slot(), 0);
        inventory.handle_key(KeyCode::Right);
        assert_eq!(inventory.selected_slot(), 1);
        inventory.handle_key(KeyCode::Char('4'));
        assert_eq!(inventory.selected_slot(), 3);
        inventory.handle_key(KeyCode::Char('6'));
        inventory.handle_key(KeyCode::Right);
        assert_eq!(inventory.selected_slot(), 5);
        assert!(inventory.item(Some(&contents)).is_none());
        inventory.handle_key(KeyCode::Char('1'));
        assert_eq!(inventory.selected_slot(), 0);
    }
}
