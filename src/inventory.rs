#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Item {
    RepairKit,
    Battery,
    IceSample,
    Pass,
}

impl Item {
    pub const ALL: [Self; 4] = [Self::RepairKit, Self::Battery, Self::IceSample, Self::Pass];

    pub fn pivot_name(self) -> &'static str {
        match self {
            Self::RepairKit => "Item_RepairKit",
            Self::Battery => "Item_Battery",
            Self::IceSample => "Item_IceSample",
            Self::Pass => "Item_Pass",
        }
    }
}

pub struct Stack {
    pub item: Item,
    pub count: u8,
}

pub const SLOT_COUNT: usize = 6;
pub const BATTERY_SEGMENTS: u8 = 9;
pub const INITIAL_PROCESSOR_HEALTH: u8 = 100;

pub struct Inventory {
    slots: [Option<Stack>; SLOT_COUNT],
    charge: u8,
}

impl Default for Inventory {
    fn default() -> Self {
        Self {
            slots: [const { None }; SLOT_COUNT],
            charge: 6,
        }
    }
}

impl Inventory {
    pub fn slots(&self) -> &[Option<Stack>; SLOT_COUNT] {
        &self.slots
    }

    pub fn item(&self, slot: usize) -> Option<Item> {
        self.slots.get(slot)?.as_ref().map(|stack| stack.item)
    }

    pub fn charge(&self) -> u8 {
        self.charge
    }

    pub fn spend_step(&mut self) {
        self.charge = self.charge.saturating_sub(1);
    }

    pub fn use_battery(&mut self, slot: usize) {
        if self.charge == BATTERY_SEGMENTS {
            return;
        }
        let Some(slot) = self.slots.get_mut(slot) else {
            return;
        };
        let Some(stack) = slot.as_mut().filter(|stack| stack.item == Item::Battery) else {
            return;
        };
        self.charge = BATTERY_SEGMENTS;
        stack.count -= 1;
        if stack.count == 0 {
            *slot = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_inventory_starts_with_six_empty_slots() {
        let inventory = Inventory::default();
        assert_eq!(inventory.slots().len(), 6);
        assert!(inventory.slots().iter().all(Option::is_none));
    }

    #[test]
    fn charge_stays_in_range_and_only_spends_batteries_on_refill() {
        let mut inventory = Inventory::default();
        assert_eq!(inventory.charge(), 6);
        for _ in 0..BATTERY_SEGMENTS {
            inventory.spend_step();
        }
        assert_eq!(inventory.charge(), 0);
        inventory.use_battery(0);
        assert_eq!(inventory.charge(), 0);
        inventory.slots[1] = Some(Stack {
            item: Item::Battery,
            count: 2,
        });
        inventory.use_battery(1);
        inventory.use_battery(1);
        assert_eq!(inventory.charge(), BATTERY_SEGMENTS);
        assert_eq!(
            inventory.slots()[1].as_ref().map(|stack| stack.count),
            Some(1)
        );
        inventory.spend_step();
        inventory.use_battery(1);
        assert_eq!(inventory.charge(), BATTERY_SEGMENTS);
        assert!(inventory.item(1).is_none());
        inventory.spend_step();
        inventory.use_battery(1);
        assert_eq!(inventory.charge(), BATTERY_SEGMENTS - 1);
    }
}
