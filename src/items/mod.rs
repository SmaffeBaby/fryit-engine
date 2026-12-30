use glam::Vec3;

#[cfg_attr(feature = "studio", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    Flashlight { on: bool },
    EnergyDrink,
}

impl Item {
    pub fn name(self) -> &'static str {
        match self {
            Self::Flashlight { .. } => "Фонарь",
            Self::EnergyDrink => "Энергетик",
        }
    }

    pub fn size(self, rotated: bool) -> [usize; 2] {
        let [w, h] = match self {
            Self::Flashlight { .. } => [3, 1],
            Self::EnergyDrink => [1, 2],
        };
        if rotated {
            [h, w]
        } else {
            [w, h]
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Pickup {
    pub position: Vec3,
    pub item: Item,
}

impl Pickup {
    pub fn drink(position: Vec3) -> Self {
        Self {
            position,
            item: Item::EnergyDrink,
        }
    }
}
