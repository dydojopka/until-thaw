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
    inventory::{Inventory, Item, SLOT_COUNT},
    locale::{InventoryStrings, ItemStrings, Strings},
};

use super::{
    draw_pixels,
    robot_integrity::{Indicator, Preview},
    theme,
};

const ACCENT: Color = Color::Rgb(229, 184, 126);

#[derive(Default)]
pub(super) struct InventoryScreen {
    selected: usize,
    integrity: Preview,
}

impl InventoryScreen {
    pub fn item(&self, contents: Option<&Inventory>) -> Option<Item> {
        contents?.item(self.selected)
    }

    pub fn selected_slot(&self) -> usize {
        self.selected
    }

    pub fn advance(&mut self, delta: Duration) {
        self.integrity.advance(delta);
    }

    pub fn handle_key(&mut self, key: KeyCode) {
        match key {
            KeyCode::Left if self.selected > 0 => self.selected -= 1,
            KeyCode::Right if self.selected + 1 < SLOT_COUNT => self.selected += 1,
            KeyCode::Char(digit @ '1'..='6') => self.selected = (digit as u8 - b'1').into(),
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
        pixels: Option<&[u8]>,
        strings: &Strings,
        unavailable: bool,
        ascii_fill: bool,
    ) {
        use Constraint::{Fill, Length};

        let labels = &strings.inventory;
        let occupied = contents.slots().iter().flatten().count();
        let screen = frame.area();
        let shell = panel(ACCENT)
            .title(format!(" {} ", labels.title))
            .title(Line::from(format!(" {occupied}/{SLOT_COUNT} ")).right_aligned());
        let body = shell.inner(screen);
        frame.render_widget(shell, screen);

        let [upper, slots] = Layout::vertical([Fill(1), Length(5)])
            .spacing(1)
            .areas(body);
        let [condition, inspection] = Layout::horizontal([Length(37), Fill(1)])
            .spacing(1)
            .areas(upper);
        self.draw_slots(frame, slots, labels, contents);
        draw_condition(frame, condition, labels, &self.integrity, contents.charge());
        draw_inspection(
            frame,
            inspection,
            contents.item(self.selected),
            pixels,
            strings,
            unavailable,
            ascii_fill,
        );
    }

    fn draw_slots(
        &self,
        frame: &mut Frame,
        area: Rect,
        labels: &InventoryStrings,
        contents: &Inventory,
    ) {
        let slots = Layout::horizontal([Constraint::Fill(1); SLOT_COUNT])
            .spacing(1)
            .split(area);
        for (index, (&slot, item)) in slots.iter().zip(contents.slots()).enumerate() {
            let (border, background) = if index == self.selected {
                (ACCENT, theme::SELECTION)
            } else {
                (theme::BORDER, theme::PANEL)
            };
            let block = panel(border).title(format!(" {} ", index + 1));
            let inner = block.inner(slot);
            let (text, color) = match item {
                Some(stack) => (
                    format!("{} ×{}", item_labels(labels, stack.item).name, stack.count),
                    theme::TEXT,
                ),
                None => ("—".to_owned(), theme::SECONDARY),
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

fn panel(color: Color) -> Block<'static> {
    Block::new().borders(Borders::ALL).border_style(color)
}

fn item_labels(labels: &InventoryStrings, item: Item) -> &ItemStrings {
    match item {
        Item::RepairKit => &labels.repair_kit,
        Item::Battery => &labels.battery,
        Item::IceSample => &labels.ice_sample,
        Item::Pass => &labels.pass,
    }
}

fn draw_condition(
    frame: &mut Frame,
    area: Rect,
    labels: &InventoryStrings,
    preview: &Preview,
    charge: u8,
) {
    use Constraint::{Fill, Length};

    let [indicator, effects] = Layout::vertical([Length(14), Fill(1)])
        .spacing(1)
        .areas(area);
    let integrity_block = panel(theme::BORDER)
        .title(format!(" {} ", labels.integrity))
        .title_bottom(Line::from(format!(" {} ", preview.name(labels))).centered())
        .style(Style::new().bg(theme::PANEL));
    let indicator_body = integrity_block.inner(indicator);
    frame.render_widget(integrity_block, indicator);
    preview.draw(frame, indicator_body, labels, charge);

    let effects_block = panel(theme::BORDER)
        .title(format!(" {} ", labels.effects))
        .style(Style::new().bg(theme::PANEL));
    let list = effects_block.inner(effects).inner(Margin::new(1, 1));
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
    pixels: Option<&[u8]>,
    strings: &Strings,
    unavailable: bool,
    ascii_fill: bool,
) {
    let labels = &strings.inventory;
    let block = panel(theme::BORDER).title(format!(" {} ", labels.inspection));
    let image = block.inner(area);
    frame.render_widget(block, area);
    let Some(item) = item else {
        centered(frame, image, &labels.empty);
        return;
    };
    let labels = item_labels(labels, item);
    let [title, image, caption] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(2),
    ])
    .areas(image);
    frame.render_widget(
        Paragraph::new(labels.name.as_str())
            .centered()
            .style(theme::TEXT),
        title,
    );
    if let Some(pixels) = pixels {
        draw_pixels(frame, image, pixels, ascii_fill);
    } else {
        centered(
            frame,
            image,
            if unavailable {
                &strings.inventory.unavailable
            } else {
                &strings.loading
            },
        );
    }
    frame.render_widget(
        Paragraph::new(labels.description.as_str())
            .centered()
            .style(theme::SECONDARY)
            .wrap(Wrap { trim: true }),
        caption,
    );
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
