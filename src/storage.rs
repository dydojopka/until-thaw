use std::time::Duration;

use crate::inventory::{Inventory, Item};

pub const ROOM_NAME: &str = "Storage";
const LID_TRAVEL: Duration = Duration::from_millis(650);

#[derive(Default)]
enum Lid {
    #[default]
    Closed,
    Opening(Duration),
    Open,
    Closing(Duration),
}

#[derive(Default)]
pub struct Storage {
    items: Vec<Item>,
    lid: Lid,
}

impl Storage {
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn store(&mut self, inventory: &mut Inventory, slot: usize) {
        if self.is_open()
            && let Some(item) = inventory.take_item(slot)
        {
            self.items.push(item);
        }
    }

    pub fn withdraw(&mut self, inventory: &mut Inventory, index: usize) -> Option<usize> {
        if !self.is_open() {
            return None;
        }
        let slot = inventory.insert_item(*self.items.get(index)?)?;
        self.items.remove(index);
        Some(slot)
    }

    pub fn is_closed(&self) -> bool {
        matches!(self.lid, Lid::Closed)
    }

    pub fn is_open(&self) -> bool {
        matches!(self.lid, Lid::Open)
    }

    pub fn moving(&self) -> bool {
        matches!(self.lid, Lid::Opening(_) | Lid::Closing(_))
    }

    pub fn open(&mut self) {
        if self.is_closed() {
            self.lid = Lid::Opening(Duration::ZERO);
        }
    }

    pub fn close(&mut self) {
        if self.is_open() {
            self.lid = Lid::Closing(Duration::ZERO);
        }
    }

    pub fn advance(&mut self, delta: Duration) -> Option<f32> {
        let opening = matches!(self.lid, Lid::Opening(_));
        let (Lid::Opening(elapsed) | Lid::Closing(elapsed)) = &mut self.lid else {
            return None;
        };
        *elapsed = elapsed.saturating_add(delta).min(LID_TRAVEL);
        let progress = elapsed.div_duration_f32(LID_TRAVEL);
        if *elapsed == LID_TRAVEL {
            self.lid = if opening { Lid::Open } else { Lid::Closed };
        }
        Some(if opening { progress } else { 1.0 - progress })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::SLOT_COUNT;

    #[test]
    fn lid_completes_each_motion_before_allowing_another_action() {
        let mut storage = Storage::default();
        let mut inventory = Inventory::default();
        storage.open();
        assert_eq!(storage.advance(LID_TRAVEL / 2), Some(0.5));
        storage.open();
        storage.close();
        storage.store(&mut inventory, 0);
        assert!(storage.items().is_empty());
        assert!(!storage.is_open());
        assert_eq!(storage.advance(LID_TRAVEL / 2), Some(1.0));
        assert!(storage.is_open());
        storage.close();
        assert!(storage.moving());
        assert_eq!(storage.advance(LID_TRAVEL / 2), Some(0.5));
        assert_eq!(storage.advance(LID_TRAVEL), Some(0.0));
        assert!(storage.is_closed());
        assert_eq!(storage.advance(LID_TRAVEL), None);
    }

    #[test]
    fn stores_more_items_than_carried_slots_and_keeps_items_when_withdrawal_fails() {
        let mut storage = Storage::default();
        let mut inventory = Inventory::default();
        storage.open();
        storage.advance(LID_TRAVEL);
        storage.store(&mut inventory, 0);
        for _ in 0..48 {
            assert!(inventory.return_disk(0));
            storage.store(&mut inventory, 0);
        }
        assert_eq!(storage.items().len(), 49);
        storage.close();
        storage.advance(LID_TRAVEL);
        storage.open();
        storage.advance(LID_TRAVEL);
        for index in 0..SLOT_COUNT {
            assert_eq!(inventory.insert_item(Item::SampleDisk), Some(index));
        }
        assert_eq!(storage.withdraw(&mut inventory, 0), None);
        assert_eq!(storage.items().len(), 49);
        assert!(inventory.take_item(3).is_some());
        assert_eq!(storage.withdraw(&mut inventory, 0), Some(3));
        assert_eq!(storage.withdraw(&mut inventory, 0), None);
        assert_eq!(storage.items().len(), 48);
        assert!(inventory.take_item(4).is_some());
        assert_eq!(storage.withdraw(&mut inventory, 0), Some(4));
        assert_eq!(storage.items().len(), 47);
    }
}
