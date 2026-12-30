use super::{Mat4, Quat, StaticMesh, Vec3, Vertex};
use crate::{importer, items::Item};
use std::{collections::HashMap, error::Error, sync::OnceLock};

fn load() -> Result<HashMap<String, Vec<StaticMesh>>, Box<dyn Error>> {
    let gltf::Gltf { document, blob } =
        gltf::Gltf::from_slice(include_bytes!("../../Models/FirstPerson.glb"))?;
    let buffers = gltf::import_buffers(&document, None, blob)?;
    let mut parts = HashMap::new();
    // Blender origins are joint pivots. The game supplies the pose in world space.
    for mesh in document.meshes() {
        let mut surfaces = Vec::new();
        for primitive in mesh.primitives() {
            if let Some(part) = importer::read_mesh(primitive, Mat4::IDENTITY, &buffers)? {
                surfaces.push(part);
            }
        }
        parts.insert(
            mesh.name().ok_or("Unnamed first person mesh")?.to_owned(),
            surfaces,
        );
    }
    Ok(parts)
}

pub(super) struct Model<'a> {
    pub vertices: &'a mut Vec<Vertex>,
    pub origin: Vec3,
    pub rotation: Quat,
}

impl Model<'_> {
    pub fn draw(&mut self, name: &str) {
        self.scaled(name, Vec3::ONE);
    }

    pub fn scaled(&mut self, name: &str, scale: Vec3) {
        self.render(name, scale, false);
    }

    fn render(&mut self, name: &str, scale: Vec3, lit: bool) {
        static PARTS: OnceLock<HashMap<String, Vec<StaticMesh>>> = OnceLock::new();
        let parts = PARTS.get_or_init(|| load().expect("Invalid embedded FirstPerson.glb"));
        let transform = Mat4::from_scale_rotation_translation(scale, self.rotation, self.origin);
        let normals = glam::Mat3::from_mat4(transform).inverse().transpose();
        for part in &parts[name] {
            let emission = if lit {
                [1., 0.94, 0.72]
            } else {
                part.color.map(|v| v * 0.145)
            };
            for &i in part.triangles.iter().flatten() {
                let i = i as usize;
                self.vertices.push(Vertex {
                    position: transform.transform_point3(part.positions[i]).to_array(),
                    normal: (normals * part.normals[i]).normalize_or_zero().to_array(),
                    color: part.color,
                    emission,
                });
            }
        }
    }

    pub fn limb(&mut self, name: &str, start: Vec3, end: Vec3, length: f32, basis: Quat) {
        let delta = end - start;
        self.origin = start;
        self.rotation =
            basis * Quat::from_rotation_arc(Vec3::NEG_Y, basis.inverse() * delta.normalize());
        self.scaled(name, Vec3::new(1., delta.length() / length, 1.));
    }
}

pub(super) fn supply(vertices: &mut Vec<Vertex>, item: Item, origin: Vec3, rotation: Quat) {
    let mut model = Model {
        vertices,
        origin,
        rotation,
    };
    match item {
        Item::EnergyDrink => model.draw("EnergyDrink"),
        Item::Flashlight { on } => {
            model.draw("Flashlight");
            model.render("Lens", Vec3::ONE, on);
        }
    }
}
