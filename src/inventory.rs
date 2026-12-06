use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Item {
    RepairKit,
    Battery,
    IceSample,
    Pass,
    SampleDisk,
}

impl Item {
    pub const ALL: [Self; 5] = [
        Self::RepairKit,
        Self::Battery,
        Self::IceSample,
        Self::Pass,
        Self::SampleDisk,
    ];

    pub fn pivot_name(self) -> &'static str {
        match self {
            Self::RepairKit => "Item_RepairKit",
            Self::Battery => "Item_Battery",
            Self::IceSample => "Item_IceSample",
            Self::Pass => "Item_Pass",
            Self::SampleDisk => "Item_SampleDisk",
        }
    }
}

pub const SLOT_COUNT: usize = 6;
pub const BATTERY_SEGMENTS: u32 = 9;
pub const INITIAL_PROCESSOR_HEALTH: u8 = 100;
const TIME_PER_SEGMENT: Duration = Duration::from_secs(30);
const FULL_BATTERY: Duration = TIME_PER_SEGMENT.saturating_mul(BATTERY_SEGMENTS);

#[derive(Clone, Copy)]
pub struct BatteryCharge(Duration);

impl BatteryCharge {
    pub fn segments(self) -> usize {
        self.0.as_nanos().div_ceil(TIME_PER_SEGMENT.as_nanos()) as usize
    }

    pub fn remaining(self) -> Duration {
        self.0
    }
}

pub struct Inventory {
    slots: [Option<Item>; SLOT_COUNT],
    charge: BatteryCharge,
}

impl Default for Inventory {
    fn default() -> Self {
        let mut inventory = Self {
            slots: [const { None }; SLOT_COUNT],
            charge: BatteryCharge(TIME_PER_SEGMENT * 6),
        };
        inventory.return_disk(0);
        inventory
    }
}

impl Inventory {
    pub fn slots(&self) -> &[Option<Item>; SLOT_COUNT] {
        &self.slots
    }

    pub fn item(&self, slot: usize) -> Option<Item> {
        self.slots.get(slot).copied().flatten()
    }

    pub fn take_item(&mut self, slot: usize) -> Option<Item> {
        self.slots.get_mut(slot)?.take()
    }

    pub fn insert_item(&mut self, item: Item) -> Option<usize> {
        let index = self.slots.iter().position(Option::is_none)?;
        self.slots[index] = Some(item);
        Some(index)
    }

    pub fn charge(&self) -> BatteryCharge {
        self.charge
    }

    pub fn has_power(&self) -> bool {
        !self.charge.remaining().is_zero()
    }

    pub fn drain_battery(&mut self, elapsed: Duration) {
        self.charge.0 = self.charge.0.saturating_sub(elapsed);
    }

    pub fn take_disk(&mut self, index: usize) -> bool {
        if self.item(index) != Some(Item::SampleDisk) {
            return false;
        }
        self.slots[index] = None;
        true
    }

    pub fn return_disk(&mut self, index: usize) -> bool {
        let Some(slot) = self.slots.get_mut(index) else {
            return false;
        };
        if slot.is_some() {
            return self.insert_item(Item::SampleDisk).is_some();
        }
        *slot = Some(Item::SampleDisk);
        true
    }

    pub fn use_battery(&mut self, slot: usize) {
        if self.charge.remaining() == FULL_BATTERY || self.item(slot) != Some(Item::Battery) {
            return;
        }
        self.charge = BatteryCharge(FULL_BATTERY);
        self.slots[slot] = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_inventory_starts_with_one_disk_in_six_slots() {
        let inventory = Inventory::default();
        assert_eq!(inventory.slots().len(), 6);
        assert!(inventory.item(0) == Some(Item::SampleDisk));
        assert!(inventory.slots()[1..].iter().all(Option::is_none));
    }

    #[test]
    fn returned_disk_can_use_another_slot_after_storage_transfers() {
        let mut inventory = Inventory::default();
        assert!(inventory.take_disk(0));
        assert_eq!(inventory.insert_item(Item::Battery), Some(0));
        assert!(inventory.return_disk(0));
        assert!(inventory.item(0) == Some(Item::Battery));
        assert!(inventory.item(1) == Some(Item::SampleDisk));
        assert!(inventory.return_disk(1));
        assert!(inventory.item(2) == Some(Item::SampleDisk));
    }

    #[test]
    fn charge_stays_in_range_and_only_spends_batteries_on_refill() {
        let mut inventory = Inventory::default();
        let tick = Duration::from_millis(1);
        assert_eq!(inventory.charge().remaining(), Duration::from_secs(180));
        assert_eq!(inventory.charge().segments(), 6);
        inventory.drain_battery(TIME_PER_SEGMENT - tick);
        assert_eq!(inventory.charge().segments(), 6);
        inventory.drain_battery(tick);
        assert_eq!(inventory.charge().segments(), 5);
        inventory.drain_battery(TIME_PER_SEGMENT * 5 - tick);
        assert!(inventory.has_power());
        assert_eq!(inventory.charge().segments(), 1);
        inventory.drain_battery(Duration::from_secs(1));
        assert!(!inventory.has_power());
        inventory.use_battery(0);
        assert_eq!(inventory.charge().segments(), 0);
        assert_eq!(inventory.insert_item(Item::Battery), Some(1));
        assert_eq!(inventory.insert_item(Item::Battery), Some(2));
        inventory.use_battery(1);
        inventory.use_battery(2);
        assert!(inventory.has_power());
        assert_eq!(inventory.charge().remaining(), FULL_BATTERY);
        assert!(inventory.item(1).is_none());
        assert!(inventory.item(2) == Some(Item::Battery));
        inventory.drain_battery(tick);
        assert_eq!(inventory.charge().segments(), BATTERY_SEGMENTS as usize);
        inventory.use_battery(2);
        assert_eq!(inventory.charge().remaining(), FULL_BATTERY);
        assert!(inventory.item(2).is_none());
        inventory.drain_battery(TIME_PER_SEGMENT);
        inventory.use_battery(1);
        assert_eq!(
            inventory.charge().remaining(),
            FULL_BATTERY - TIME_PER_SEGMENT
        );
    }
}
