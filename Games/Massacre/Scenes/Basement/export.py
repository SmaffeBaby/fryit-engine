"""Run in background Blender with Basement.blend loaded."""
from pathlib import Path

import bmesh
import bpy


def prepare_scene():
    for material in bpy.data.materials:
        if not material.node_tree:
            continue
        shader = material.node_tree.nodes.get("Principled BSDF")
        if shader:
            # The Blender noise ramps otherwise export as white.
            for key in ["Base Color", "Normal"]:
                for link in list(shader.inputs[key].links):
                    material.node_tree.links.remove(link)
            shader.inputs["Base Color"].default_value = material.diffuse_color

    for obj in bpy.context.scene.objects:
        if obj.type == "MESH":
            for modifier in list(obj.modifiers):
                if modifier.type == "BEVEL":
                    obj.modifiers.remove(modifier)
            if obj.name in {"Wet pavers", "Channel • cast grate"}:
                mesh = bmesh.new()
                mesh.from_mesh(obj.data)
                sides = [face for face in mesh.faces if face.normal.z < 0.99]
                bmesh.ops.delete(mesh, geom=sides, context="FACES")
                mesh.to_mesh(obj.data)
                mesh.free()
        if obj.type == "LIGHT" and obj.data.type == "AREA":
            obj.data.type = "POINT"
            obj.data.energy *= 0.28


def add_collision():
    mesh = bmesh.new()

    def box(x, y, z, width, depth, height):
        for v in bmesh.ops.create_cube(mesh, size=1)["verts"]:
            v.co = (x + v.co.x * width, y + v.co.y * depth, z + v.co.z * height)

    # Continuous floor, ceiling, pipe bank and end walls.
    box(3.3, 4.4, -0.1, 11.4, 16, 0.2)
    box(3.3, 4.4, 2.77, 11.4, 16, 0.2)
    box(-1.96, 4.4, 1.3, 0.52, 16, 2.6)
    for y in [-3.19, 11.61]:
        box(0, y, 1.3, 4.6, 0.2, 2.6)
    for y in [0, 5, 10]:
        box(1.99, y, 1.2, 0.36, 0.53, 2.4)
    for start, end in [(-3.4, 1.61), (3.79, 5.71), (8.29, 12)]:
        box(2.36, (start + end) / 2, 1.3, 0.44, end - start, 2.6)

    # Pump room, cabinets, boilers and valves.
    for y in [1.36, 8.54]:
        box(5.65, y, 1.35, 7.1, 0.28, 2.7)
    box(8.55, 5, 1.35, 0.54, 7, 2.7)
    for y in [3.42, 6.54]:
        box(6, y, 1.2, 1.75, 1.75, 2.4)
        box(4.4, y - 0.06, 0.8, 1.72, 0.56, 1.6)

    data = bpy.data.meshes.new("Collision_Basement")
    mesh.to_mesh(data)
    mesh.free()
    obj = bpy.data.objects.new(data.name, data)
    bpy.context.scene.collection.objects.link(obj)


if __name__ == "__main__":
    if not bpy.app.background or Path(bpy.data.filepath).name != "Basement.blend":
        raise RuntimeError("Run blender -b Basement.blend -P export.py")
    prepare_scene()
    add_collision()
    bpy.ops.export_scene.gltf(
        filepath=str(Path(bpy.data.filepath).with_suffix(".glb")),
        export_format="GLB",
        export_yup=True,
        export_lights=True,
        export_cameras=False,
        export_animations=False,
        export_apply=True,
    )
