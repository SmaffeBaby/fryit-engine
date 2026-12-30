use crate::level::{CollisionMesh, PointLight, Spawn, StaticMesh};
use glam::{Mat3, Mat4, Vec3};
use gltf::{buffer::Data, mesh::Mode, Node, Primitive};
use hecs::World;
use std::{error::Error, path::Path};

pub fn load(path: &Path) -> Result<World, Box<dyn Error>> {
    let gltf::Gltf { document, blob } = gltf::Gltf::open(path)?;
    let buffers = gltf::import_buffers(&document, path.parent(), blob)?;
    let scene = document
        .default_scene()
        .or_else(|| document.scenes().next())
        .ok_or("glTF contains no scene")?;
    let mut world = World::new();
    let mut spawn = None;
    for node in scene.nodes() {
        visit(node, Mat4::IDENTITY, &buffers, &mut world, &mut spawn)?;
    }
    if world.query::<&StaticMesh>().iter().next().is_none() {
        return Err("No triangles found. Export mesh objects from Blender.".into());
    }
    world.spawn((spawn.unwrap_or_default(),));
    Ok(world)
}

fn visit(
    node: Node,
    parent: Mat4,
    buffers: &[Data],
    world: &mut World,
    spawn: &mut Option<Spawn>,
) -> Result<(), Box<dyn Error>> {
    let transform = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
    if node.name() == Some("EnergyDrink") {
        world.spawn((crate::items::Pickup::drink(
            transform.transform_point3(Vec3::ZERO),
        ),));
    }
    if node.name() == Some("PlayerSpawn") {
        if spawn.is_some() {
            return Err("Multiple PlayerSpawn nodes".into());
        }
        // Blender +Y becomes -Z under the standard Y-up export.
        let forward = transform.transform_vector3(Vec3::NEG_Z);
        *spawn = Some(Spawn {
            feet: transform.transform_point3(Vec3::ZERO),
            yaw: forward.x.atan2(-forward.z),
        });
    }
    if let Some(light) = node.light() {
        if matches!(light.kind(), gltf::khr_lights_punctual::Kind::Point) {
            world.spawn((PointLight {
                position: transform.transform_point3(Vec3::ZERO),
                color: light.color(),
                intensity: light.intensity(),
                range: light.range(),
            },));
        }
    }
    if let Some(mesh) = node.mesh() {
        for primitive in mesh.primitives() {
            if primitive.mode() != Mode::Triangles {
                continue;
            }
            if let Some(part) = read_mesh(primitive, transform, buffers)
                .map_err(|e| format!("{}: {e}", node.name().unwrap_or("Mesh")))?
            {
                if node
                    .name()
                    .is_some_and(|name| name.starts_with("Collision_"))
                {
                    world.spawn((CollisionMesh {
                        positions: part.positions,
                        triangles: part.triangles,
                    },));
                } else {
                    world.spawn((part,));
                }
            }
        }
    }
    for child in node.children() {
        visit(child, transform, buffers, world, spawn)?;
    }
    Ok(())
}

pub(crate) fn read_mesh(
    primitive: Primitive,
    transform: Mat4,
    buffers: &[Data],
) -> Result<Option<StaticMesh>, Box<dyn Error>> {
    let reader = primitive.reader(|buffer| Some(&buffers[buffer.index()]));
    let positions: Vec<_> = reader
        .read_positions()
        .ok_or("Missing POSITION")?
        .map(|p| transform.transform_point3(p.into()))
        .collect();
    if positions.iter().any(|v| !v.is_finite()) {
        return Err("Invalid vertex coordinates".into());
    }
    let indices: Vec<u32> = match reader.read_indices() {
        Some(indices) => indices.into_u32().collect(),
        None => (0..positions.len() as u32).collect(),
    };
    let (faces, remainder) = indices.as_chunks::<3>();
    if !remainder.is_empty() || indices.iter().any(|&i| i as usize >= positions.len()) {
        return Err("Invalid triangle indices".into());
    }
    let linear = Mat3::from_mat4(transform);
    let mirrored = linear.determinant() < 0.;
    let mut triangles = Vec::with_capacity(faces.len());
    for &face in faces {
        let [a, b, c] = face.map(|i| positions[i as usize]);
        if (b - a).cross(c - a).length_squared() > 0. {
            let mut triangle = face;
            if mirrored {
                triangle.swap(1, 2);
            }
            triangles.push(triangle);
        }
    }
    if triangles.is_empty() {
        return Ok(None);
    }
    let mut normals = Vec::new();
    if let Some(values) = reader.read_normals() {
        if values.len() != positions.len() {
            return Err("NORMAL count differs from POSITION count".into());
        }
        if linear.determinant() != 0. {
            let normal_matrix = linear.inverse().transpose();
            normals.extend(values.map(|n| (normal_matrix * Vec3::from(n)).normalize_or_zero()));
        }
    }
    let [r, g, b, _] = primitive
        .material()
        .pbr_metallic_roughness()
        .base_color_factor();
    // The retro shader writes display values directly to an unorm target.
    let color = [r, g, b].map(|channel| channel.powf(1. / 2.2));
    let emission = primitive
        .material()
        .emissive_factor()
        .map(|v| v.powf(1. / 2.2));
    Ok(Some(StaticMesh {
        emission,
        positions,
        normals,
        triangles,
        color,
    }))
}
