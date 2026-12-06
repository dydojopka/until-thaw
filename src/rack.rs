use std::time::Duration;

use crate::inventory::{Inventory, Item, SLOT_COUNT};

const TRAVEL_TIME: Duration = Duration::from_millis(650);

#[derive(Clone, Copy)]
pub enum Choice {
    Insert(usize),
    Remove,
}

#[derive(Default)]
pub enum Rack {
    #[default]
    Empty,
    Inserting(usize, Duration),
    Seated(usize),
    Removing(usize, Duration),
}

impl Rack {
    pub fn choices<'a>(&'a self, inventory: &'a Inventory) -> impl Iterator<Item = Choice> + 'a {
        (0..SLOT_COUNT).filter_map(move |index| match self {
            Self::Empty if inventory.item(index) == Some(Item::SampleDisk) => {
                Some(Choice::Insert(index))
            }
            Self::Seated(_) if index == 0 => Some(Choice::Remove),
            _ => None,
        })
    }

    pub fn choose(&mut self, inventory: &mut Inventory, choice: Choice) {
        match (&*self, choice) {
            (Self::Empty, Choice::Insert(slot)) if inventory.take_disk(slot) => {
                *self = Self::Inserting(slot, Duration::ZERO);
            }
            (Self::Seated(slot), Choice::Remove) => *self = Self::Removing(*slot, Duration::ZERO),
            _ => {}
        }
    }

    pub fn moving(&self) -> bool {
        matches!(self, Self::Inserting(..) | Self::Removing(..))
    }

    pub fn advance(&mut self, inventory: &mut Inventory, delta: Duration) {
        let (Self::Inserting(slot, elapsed) | Self::Removing(slot, elapsed)) = self else {
            return;
        };
        *elapsed = elapsed.saturating_add(delta);
        if *elapsed < TRAVEL_TIME {
            return;
        }
        let slot = *slot;
        // Пока диск в стойке, выбор хранит номер его слота в инвентаре.
        *self = if matches!(self, Self::Removing(..)) && inventory.return_disk(slot) {
            Self::Empty
        } else {
            Self::Seated(slot)
        };
    }

    pub fn distance(&self) -> Option<f32> {
        match self {
            Self::Empty => None,
            Self::Inserting(_, elapsed) => Some(1.0 - elapsed.div_duration_f32(TRAVEL_TIME)),
            Self::Seated(_) => Some(0.0),
            Self::Removing(_, elapsed) => Some(elapsed.div_duration_f32(TRAVEL_TIME)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_moves_between_inventory_and_slot_once_per_operation() {
        let mut inventory = Inventory::default();
        let mut rack = Rack::default();
        rack.choose(&mut inventory, Choice::Insert(4));
        assert!(matches!(rack, Rack::Empty));
        rack.choose(&mut inventory, Choice::Insert(0));
        assert!(inventory.item(0).is_none());
        assert_eq!(rack.distance(), Some(1.0));
        rack.choose(&mut inventory, Choice::Remove);
        assert!(rack.choices(&inventory).next().is_none());
        rack.advance(&mut inventory, TRAVEL_TIME / 2);
        assert_eq!(rack.distance(), Some(0.5));
        rack.advance(&mut inventory, TRAVEL_TIME / 2);
        assert!(matches!(
            rack.choices(&inventory).next(),
            Some(Choice::Remove)
        ));
        rack.choose(&mut inventory, Choice::Remove);
        rack.advance(&mut inventory, TRAVEL_TIME / 2);
        assert_eq!(rack.distance(), Some(0.5));
        assert!(inventory.item(0).is_none());
        rack.advance(&mut inventory, TRAVEL_TIME);
        rack.advance(&mut inventory, TRAVEL_TIME);
        assert_eq!(rack.distance(), None);
        assert!(inventory.item(0) == Some(Item::SampleDisk));
    }
}
