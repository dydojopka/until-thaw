use crossterm::event::KeyCode;
use ratatui::{
    Frame,
    layout::{Margin, Rect},
    style::Style,
    text::Line,
    widgets::{List, ListItem, Scrollbar, ScrollbarOrientation, ScrollbarState},
};

use crate::{inventory::Item, locale::Strings, render::Renderer, storage::Storage};

use super::{
    inventory_screen::{ACCENT, InventoryScreen, item_labels, panel},
    theme,
};

#[derive(Default)]
pub(super) struct StorageScreen {
    selected: usize,
    offset: usize,
    list_focused: bool,
    no_space: bool,
}

impl StorageScreen {
    pub fn list_focused(&self) -> bool {
        self.list_focused
    }

    pub fn item(&self, storage: &Storage) -> Option<Item> {
        storage.items().get(self.selected).copied()
    }

    pub fn handle_key(
        &mut self,
        key: KeyCode,
        inventory: &mut InventoryScreen,
        renderer: &mut Renderer,
    ) {
        let Some(storage) = renderer.storage() else {
            return;
        };
        let count = storage.items().len();
        self.no_space = false;
        if inventory.select_slot_key(key) {
            self.list_focused = false;
        } else if key == KeyCode::Enter {
            if self.list_focused {
                if let Some(slot) = renderer.withdraw_item(self.selected) {
                    inventory.select_slot(slot);
                    self.selected = self.selected.min(count.saturating_sub(2));
                    self.list_focused = count > 1;
                } else {
                    self.no_space = true;
                }
            } else {
                renderer.store_item(inventory.selected_slot());
            }
        } else if count > 0 {
            self.select(key, count - 1);
        }
    }

    fn select(&mut self, key: KeyCode, last: usize) {
        self.selected = match key {
            KeyCode::Up if self.list_focused => self.selected.saturating_sub(1),
            KeyCode::Down if self.list_focused => (self.selected + 1).min(last),
            KeyCode::Up | KeyCode::Down => self.selected.min(last),
            KeyCode::Home => 0,
            KeyCode::End => last,
            _ => return,
        };
        self.list_focused = true;
    }

    pub fn draw(&mut self, frame: &mut Frame, area: Rect, storage: &Storage, strings: &Strings) {
        let mut block = panel(if self.list_focused {
            ACCENT
        } else {
            theme::BORDER
        })
        .style(Style::new().bg(theme::PANEL));
        if self.no_space {
            block = block.title_bottom(Line::styled(&strings.storage.no_space, ACCENT).centered());
        }
        let list = block.inner(area).inner(Margin::new(1, 0));
        frame.render_widget(block, area);
        if list.is_empty() {
            return;
        }

        let items = storage.items();
        let visible = usize::from(list.height);
        self.offset = self
            .offset
            .clamp(self.selected.saturating_sub(visible - 1), self.selected)
            .min(items.len().saturating_sub(visible));
        let entries = items
            .iter()
            .enumerate()
            .skip(self.offset)
            .take(visible)
            .map(|(index, &item)| {
                let name = item_labels(&strings.inventory, item).name.as_str();
                let mut style = Style::new().fg(theme::TEXT);
                if self.list_focused && index == self.selected {
                    style = style.fg(theme::HIGHLIGHT).bg(theme::SELECTION);
                }
                ListItem::new(name).style(style)
            });
        frame.render_widget(List::new(entries), list);
        if items.len() > visible {
            let mut scrollbar = ScrollbarState::new(items.len())
                .position(self.offset)
                .viewport_content_length(visible);
            frame.render_stateful_widget(
                Scrollbar::new(ScrollbarOrientation::VerticalRight)
                    .begin_symbol(None)
                    .end_symbol(None),
                area.inner(Margin::new(0, 1)),
                &mut scrollbar,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{path::Path, time::Duration};

    use ratatui::{Terminal, backend::TestBackend};

    use crate::inventory::Inventory;

    use super::*;

    #[test]
    fn last_item_remains_visible_after_scrolling_and_resizing()
    -> Result<(), Box<dyn std::error::Error>> {
        let strings = Strings::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("locales"), "ru")?;
        let mut inventory = Inventory::default();
        let mut storage = Storage::default();
        storage.open();
        storage.advance(Duration::from_secs(1));
        for item in [Item::Battery; 48].into_iter().chain([Item::RepairKit]) {
            assert_eq!(inventory.insert_item(item), Some(1));
            storage.store(&mut inventory, 1);
        }

        let mut screen = StorageScreen::default();
        screen.select(KeyCode::End, 48);
        for height in [16, 10] {
            let mut terminal = Terminal::new(TestBackend::new(37, height))?;
            terminal.draw(|frame| screen.draw(frame, frame.area(), &storage, &strings))?;
            assert_eq!(screen.offset, 49 - usize::from(height - 2));
            let bottom = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .skip(37 * usize::from(height - 2))
                .take(37)
                .map(|cell| cell.symbol())
                .collect::<String>();
            assert!(bottom.contains("Ремкомплект"));
        }
        Ok(())
    }
}
