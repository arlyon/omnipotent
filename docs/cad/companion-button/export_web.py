"""After build.py: blender -b --python-exit-code 1 -P export_web.py"""
import json
from pathlib import Path
import bpy

here = Path(__file__).resolve().parent
parts = json.loads((here / 'generated/views.json').read_text())
lock_vertices = parts['CordLockEnvelope'][2][0]
_, lock_y, lock_z = [(min(axis)+max(axis))/2 for axis in zip(*lock_vertices)]
bpy.ops.wm.read_factory_settings(use_empty=True)
# Only the outside is visible. Keep CAD axes, centre body and slider separately.
for name in ('Housing', 'Cap', 'Bezel', 'Membrane', 'CordLockEnvelope', 'LockPlunger'):
    color, _, (vertices, faces), _ = parts[name]
    lock = name in ('CordLockEnvelope', 'LockPlunger')
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata([(x/1000, (y-(lock_y if lock else 0))/1000,
                       (z-(lock_z if lock else 4.85))/1000) for x, y, z in vertices], [], faces)
    mesh.update()
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)
    # CAD tessellation includes the cap threads, bores and fillets. Keep the
    # silhouette but reduce subpixel triangles in the web copy only.
    bpy.context.view_layer.objects.active = obj
    modifier = obj.modifiers.new('Web tessellation', 'DECIMATE')
    modifier.ratio = min(1, max(.20, 1550 / len(mesh.polygons)))
    bpy.ops.object.modifier_apply(modifier=modifier.name)
    mesh = obj.data
    mesh.set_sharp_from_angle(angle=.55)
    for face in mesh.polygons:
        face.use_smooth = True
    material = bpy.data.materials.new(name)
    material.use_backface_culling = True
    material.node_tree.nodes['Principled BSDF'].inputs['Base Color'].default_value = [
        *((v/255)**2.2 for v in bytes.fromhex(color)), 1]
    mesh.materials.append(material)

bpy.ops.export_scene.gltf(filepath=str(here.parents[2]/'assets/models/omnipotent/button.glb'),
                         export_yup=False, export_format='GLB')
