use crate::{door::Door, items::Item, massacre};
use glam::Vec3;

use std::{error::Error, path::Path};

#[cfg_attr(feature = "studio", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone)]
pub struct Project {
    #[cfg(any(feature = "studio", test))]
    pub revision: i64,
    pub rooms: Vec<Room>,
    pub start: usize,
    pub flashlight: Option<bool>,
    pub story: Vec<Node>,
    pub first: usize,
}

#[cfg_attr(feature = "studio", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone)]
pub struct Room {
    pub name: String,
    pub scene: String,
    #[cfg(any(feature = "studio", test))]
    pub floor: i32,
    #[cfg(any(feature = "studio", test))]
    pub map_position: Option<[f32; 2]>,
    pub spawn: [f32; 3],
    pub yaw: f32,
    pub doors: [Exit; 2],
    pub objects: Vec<Object>,
}

#[cfg_attr(feature = "studio", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone)]
pub struct Exit {
    pub feet: [f32; 3],
    pub target: Option<usize>,
}

#[cfg_attr(feature = "studio", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone)]
pub struct Object {
    pub item: Item,
    pub position: [f32; 3],
}

#[cfg_attr(feature = "studio", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone)]
pub struct Node {
    pub text: String,
    pub branches: Vec<Branch>,
}

#[cfg_attr(feature = "studio", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone)]
pub struct Branch {
    pub room: usize,
    pub action: Action,
    pub next: usize,
}

#[cfg_attr(feature = "studio", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Enter,
    Drink,
    Lamp,
    Interact,
}

impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Self::Enter => "Войти",
            Self::Drink => "Подобрать энергетик",
            Self::Lamp => "Подобрать фонарь",
            Self::Interact => "Выполнить действие [R]",
        }
    }
}

impl Project {
    pub fn validate(&self) -> Result<(), Box<dyn Error>> {
        if self.start >= self.rooms.len() || self.first >= self.story.len().max(1) {
            return Err("Проверьте начало игры и сюжета".into());
        }
        for (i, room) in self.rooms.iter().enumerate() {
            if room.name.trim().is_empty()
                || self.rooms[..i]
                    .iter()
                    .any(|r| r.name.trim() == room.name.trim())
            {
                return Err("У каждой локации должно быть уникальное название".into());
            }
            if room.scene.is_empty()
                || room.scene.contains(['/', '\\', '.'])
                || (room.scene != "ServiceCorridor"
                    && !massacre::scene_path(Path::new(&room.scene)).is_file())
            {
                return Err(format!("Сцена «{}» не найдена", room.scene).into());
            }
            #[cfg(any(feature = "studio", test))]
            if room
                .map_position
                .is_some_and(|point| point.iter().any(|v| !v.is_finite()))
            {
                return Err(format!("Проверьте положение на карте: {}", room.name).into());
            }
            for exit in &room.doors {
                if exit.target.is_some_and(|t| t >= self.rooms.len() || t == i) {
                    return Err(format!("Проверьте двери в {}", room.name).into());
                }
            }
        }
        for (i, node) in self.story.iter().enumerate() {
            if node.text.trim().is_empty() {
                return Err(format!("Введите текст этапа №{}", i + 1).into());
            }
            for (j, b) in node.branches.iter().enumerate() {
                if b.next >= self.story.len()
                    || b.room >= self.rooms.len()
                    || b.next == i
                    || node.branches[..j]
                        .iter()
                        .any(|other| other.action == b.action && other.room == b.room)
                {
                    return Err(format!(
                        "Этап №{}: проверьте цель и повторяющиеся условия веток",
                        i + 1
                    )
                    .into());
                }
            }
        }
        Ok(())
    }

    pub fn doors(&self, from: usize) -> Vec<Door> {
        let room = &self.rooms[from];
        room.doors
            .iter()
            .zip([Vec3::NEG_Z, Vec3::Z])
            .filter_map(|(exit, inward)| {
                let to = exit.target?;
                Some(Door {
                    from,
                    to,
                    feet: exit.feet.into(),
                    inward,
                    basement: room.scene == "Basement" || self.rooms[to].scene == "Basement",
                })
            })
            .collect()
    }

    pub fn advance(&self, current: &mut usize, room: usize, action: Action) {
        if let Some(node) = self.story.get(*current) {
            if let Some(branch) = node
                .branches
                .iter()
                .find(|b| b.room == room && b.action == action)
            {
                *current = branch.next;
            }
        }
    }
}
