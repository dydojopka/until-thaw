"""Обновляет игровой файл сцены после сохранения исходника Blender."""

from pathlib import Path
from tempfile import TemporaryDirectory

import bpy
from bpy.app.handlers import persistent
from mathutils import Matrix


bl_info = {
    "name": "Until Thaw — экспорт сцен",
    "author": "Until Thaw",
    "version": (1, 5, 0),
    "blender": (4, 2, 0),
    "category": "Import-Export",
}


SCENES = {
    "menu.blend": ("MenuCamera", "FireOrigin"),
    "ship.blend": ("ShipCamera", "ShipRoot"),
    "inventory.blend": ("InventoryCamera", "InventoryRoot"),
}


def export_scene(blend_path):
    source = Path(blend_path).resolve()
    is_location = source.parts[-4:-1] == ("art", "blender", "locations") and source.suffix == ".blend"
    if is_location:
        root = source.parents[3]
        scene_requirements = ("PlayerCamera", "LocationRoot")
        output_directory = Path("assets/models/locations")
    elif source.parts[-3:-1] == ("art", "blender") and source.name in SCENES:
        root = source.parents[2]
        scene_requirements = SCENES[source.name]
        output_directory = Path("assets/models")
    else:
        return None
    if not (root / "Cargo.toml").is_file() or not (root / "locales/ru.toml").is_file():
        return None
    if is_location and not all(char.isascii() and (char.isalnum() or char == "-") for char in source.stem):
        raise ValueError("Имя файла локации задаётся латинскими буквами, цифрами и дефисами.")

    scene = bpy.context.scene
    camera_name, anchor_name = scene_requirements
    if not scene.camera or scene.camera.name != camera_name:
        raise ValueError(f"Активная камера сцены должна называться {camera_name}.")
    if scene.objects.get(anchor_name) is None:
        raise ValueError(f"В сцене нужен объект {anchor_name}.")

    output = root / output_directory / source.with_suffix(".glb").name
    write_glb(output, apply=is_location or source.name in ("ship.blend", "inventory.blend"))
    if is_location and source.name == "sample-disks.blend":
        export_disk(scene, root / "assets/models/sample-disk.glb")
    return output


def write_glb(output, *, apply, include_shot=True):
    output.parent.mkdir(parents=True, exist_ok=True)
    # Меняем готовый файл целиком после успешного экспорта.
    with TemporaryDirectory(dir=output.parent, prefix=f".{output.stem}-export-") as directory:
        exported = Path(directory) / output.name
        result = bpy.ops.export_scene.gltf(
            filepath=str(exported),
            export_format="GLB",
            use_active_scene=True,
            export_cameras=include_shot,
            export_lights=include_shot,
            export_animations=False,
            use_mesh_vertices=output.name == "surface.glb",
            export_apply=apply,
        )
        if result != {"FINISHED"} or not exported.is_file():
            raise RuntimeError(f"Blender не записал {output.name}.")
        exported.replace(output)


def export_disk(scene, output):
    archive = scene.objects.get("Item_SampleDisk_Archive")
    if archive is None:
        raise ValueError("В сцене нужен объект Item_SampleDisk_Archive.")
    # Отдельный ресурс использует локальные координаты диска без витрины и считывателя.
    depsgraph = bpy.context.evaluated_depsgraph_get()
    to_disk = archive.evaluated_get(depsgraph).matrix_world.inverted()
    parts = [(obj, to_disk @ obj.evaluated_get(depsgraph).matrix_world)
             for obj in archive.children_recursive]
    window = bpy.context.window
    model = bpy.data.scenes.new("Sample Disk Export")
    copies = {archive: None}
    try:
        for obj, transform in parts:
            copy = obj.copy()
            model.collection.objects.link(copy)
            copies[obj] = copy
            copy.animation_data_clear()
            copy.parent = copies[obj.parent]
            copy.matrix_parent_inverse = Matrix.Identity(4)
            copy.matrix_world = transform
        window.scene = model
        write_glb(output, apply=True, include_shot=False)
    finally:
        window.scene = scene
        bpy.data.batch_remove(ids=[model, *(copy for copy in copies.values() if copy is not None)])


@persistent
def export_on_save(filepath):
    path = filepath if isinstance(filepath, str) and filepath else bpy.data.filepath
    if not path:
        return
    try:
        output = export_scene(path)
        if output:
            print(f"Until Thaw — обновлена сцена {output}")
    except (OSError, RuntimeError, ValueError) as error:
        message = str(error)
        print(f"Until Thaw — ошибка экспорта сцены. {message}")
        if not bpy.app.background and bpy.context.window_manager:
            def draw_message(menu, _context):
                menu.layout.label(text=message)

            bpy.context.window_manager.popup_menu(draw_message, title="Until Thaw", icon="ERROR")


def register():
    bpy.app.handlers.save_post.append(export_on_save)


def unregister():
    bpy.app.handlers.save_post.remove(export_on_save)
