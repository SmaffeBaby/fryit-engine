use crate::items::Item;

pub const COLS: usize = 8;
pub const ROWS: usize = 5;
pub const SLOTS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub origin: [usize; 2],
    pub rotated: bool,
}

impl Placement {
    fn cells(self, item: Item) -> impl Iterator<Item = [usize; 2]> {
        let [x, y] = self.origin;
        let [w, h] = item.size(self.rotated);
        (y..y + h).flat_map(move |row| (x..x + w).map(move |col| [col, row]))
    }
}

pub struct Inventory {
    // A slot references a backpack entry, so moving an item keeps its binding.
    entries: Vec<(Item, Placement)>,
    slots: [Option<usize>; SLOTS],
}

impl Default for Inventory {
    fn default() -> Self {
        Self::starting(Some(true))
    }
}

impl Inventory {
    pub fn starting(lamp: Option<bool>) -> Self {
        let mut bag = Self {
            entries: Vec::new(),
            slots: [None; SLOTS],
        };
        if let Some(on) = lamp {
            bag.insert(Item::Flashlight { on });
        }
        bag
    }
    pub fn entries(&self) -> impl Iterator<Item = (usize, (Item, Placement))> + '_ {
        self.entries.iter().copied().enumerate()
    }

    pub fn entry(&self, id: usize) -> (Item, Placement) {
        self.entries[id]
    }

    pub fn slot(&self, key: usize) -> Option<usize> {
        self.slots[key]
    }

    pub fn shortcut(&self, id: usize) -> Option<usize> {
        self.slots.iter().position(|&slot| slot == Some(id))
    }

    pub fn bind(&mut self, id: usize, key: usize) {
        if let Some(old) = self.shortcut(id) {
            self.slots.swap(old, key);
        } else {
            self.slots[key] = Some(id);
        }
    }

    pub fn flashlight(&self) -> Option<usize> {
        self.entries()
            .find(|(_, (item, _))| matches!(item, Item::Flashlight { .. }))
            .map(|(id, _)| id)
    }

    pub fn light_on(&self) -> bool {
        self.entries
            .iter()
            .any(|(item, _)| matches!(item, Item::Flashlight { on: true }))
    }

    pub fn at(&self, cell: [usize; 2]) -> Option<usize> {
        self.entries()
            .find(|(_, (item, place))| place.cells(*item).any(|p| p == cell))
            .map(|(id, _)| id)
    }

    pub fn fits(&self, id: usize, item: Item, place: Placement) -> bool {
        place
            .cells(item)
            .all(|[x, y]| x < COLS && y < ROWS && self.at([x, y]).is_none_or(|other| other == id))
    }

    pub fn relocate(&mut self, id: usize, place: Placement) -> bool {
        if !self.fits(id, self.entries[id].0, place) {
            return false;
        }
        self.entries[id].1 = place;
        true
    }

    pub fn insert(&mut self, item: Item) -> bool {
        let id = self.entries.len();
        for rotated in [false, true] {
            for y in 0..ROWS {
                for x in 0..COLS {
                    let place = Placement {
                        origin: [x, y],
                        rotated,
                    };
                    if self.fits(id, item, place) {
                        self.entries.push((item, place));
                        if let Some(slot) = self.slots.iter_mut().find(|s| s.is_none()) {
                            *slot = Some(id);
                        }
                        return true;
                    }
                }
            }
        }
        false
    }

    pub fn remove(&mut self, id: usize) -> Item {
        let (item, _) = self.entries.remove(id);
        for slot in &mut self.slots {
            *slot = match *slot {
                Some(index) if index == id => None,
                Some(index) if index > id => Some(index - 1),
                other => other,
            };
        }
        item
    }

    pub fn activate(&mut self, id: usize, stamina: f32) -> Result<Item, &'static str> {
        match &mut self.entries[id].0 {
            Item::Flashlight { on } => {
                *on = !*on;
                Ok(self.entries[id].0)
            }
            Item::EnergyDrink if stamina >= 1. => Err("Выносливость уже полная"),
            Item::EnergyDrink => Ok(self.remove(id)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_respects_other_items_and_grid_edges() {
        let mut bag = Inventory::default();
        assert!(bag.insert(Item::EnergyDrink));
        let original = bag.entry(0).1;
        for origin in [[2, 0], [COLS - 1, 0]] {
            assert!(!bag.relocate(
                0,
                Placement {
                    origin,
                    rotated: false
                }
            ));
            assert_eq!(bag.entry(0).1, original);
        }
        assert!(bag.relocate(
            0,
            Placement {
                origin: [COLS - 1, ROWS - 3],
                rotated: true
            }
        ));
        assert_eq!(bag.at([COLS - 1, ROWS - 1]), Some(0));
        assert_eq!(bag.at([0, 0]), None);
        assert_eq!(bag.slot(0), Some(0));
    }

    #[test]
    fn consuming_an_item_preserves_the_other_bindings() {
        let mut bag = Inventory::default();
        assert!(bag.insert(Item::EnergyDrink));
        assert!(bag.insert(Item::EnergyDrink));
        bag.bind(0, 2);
        assert_eq!(bag.slot(0), Some(2));
        assert!(bag.activate(1, 1.).is_err());
        assert_eq!(bag.slot(1), Some(1));
        assert_eq!(bag.activate(1, 0.1), Ok(Item::EnergyDrink));
        assert_eq!(bag.slot(1), None);
        assert_eq!(bag.slot(0), Some(1));
        assert_eq!(bag.slot(2), Some(0));
        bag.activate(bag.slot(2).unwrap(), 1.).unwrap();
        assert!(!bag.light_on());
        assert!(bag.insert(Item::EnergyDrink));
        assert_eq!(bag.slot(1), Some(2));
    }

    #[test]
    fn full_bag_rejects_pickups_without_replacing_items() {
        let mut bag = Inventory::default();
        while bag.insert(Item::EnergyDrink) {}
        assert_eq!(bag.entries().count(), 19);
        assert!(bag.light_on());
        assert_eq!(bag.slot(0), Some(0));
    }
}
