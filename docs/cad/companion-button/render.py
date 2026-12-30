"""blender -b -t 6 -P render.py, after build.py"""
from pathlib import Path
import json
import bpy
from mathutils import Vector

out = Path(__file__).resolve().parent / 'generated'
parts = json.loads((out / 'views.json').read_text())
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.render.engine = 'CYCLES'
scene.cycles.samples = 10
scene.cycles.use_denoising = True
scene.render.resolution_percentage = 100
scene.world = bpy.data.worlds.new('Studio')
scene.world.color = (.42, .45, .50)
scene.view_settings.view_transform = 'AgX'
scene.view_settings.look = 'AgX - Medium High Contrast'


def point(obj, target):
    obj.rotation_euler = (Vector(target)-obj.location).to_track_quat('-Z', 'Y').to_euler()


def finish(name, color):
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    shader = mat.node_tree.nodes['Principled BSDF']
    shader.inputs['Base Color'].default_value = [*((v/255)**2.2 for v in bytes.fromhex(color)), 1]
    if color in ('a8b2bc', 'e6ae45'):
        shader.inputs['Metallic'].default_value = .84
        shader.inputs['Roughness'].default_value = .3
    if name == 'Cord':
        nodes, link = mat.node_tree.nodes, mat.node_tree.links.new
        wave = nodes.new('ShaderNodeTexWave')
        wave.bands_direction = 'DIAGONAL'
        wave.inputs['Scale'].default_value = .65
        ramp = nodes.new('ShaderNodeValToRGB')
        ramp.color_ramp.elements[0].position = .59
        ramp.color_ramp.elements[0].color = (.83, .025, .012, 1)
        ramp.color_ramp.elements[1].position = .63
        link(nodes.new('ShaderNodeTexCoord').outputs['Object'], wave.inputs['Vector'])
        link(wave.outputs['Fac'], ramp.inputs['Fac'])
        link(ramp.outputs['Color'], shader.inputs['Base Color'])
    return mat


for pos, energy, size in [((-25, -22, 45), 34000, 30), ((20, 35, 35), 24000, 23)]:
    bpy.ops.object.light_add(type='AREA', location=pos)
    light = bpy.context.object
    light.data.energy, light.data.size = energy, size
    point(light, (0, 8, 3))
bpy.ops.object.camera_add()
cam = scene.camera = bpy.context.object
cam.data.type = 'ORTHO'
bpy.ops.mesh.primitive_plane_add(size=500)
floor = bpy.context.object
floor.data.materials.append(finish('Ground', '555e67'))


def render(view, target, direction, scale, width, height, ground):
    floor.location.z = ground
    cam.location = Vector(target) + Vector(direction)*70
    point(cam, target)
    cam.data.ortho_scale = scale
    scene.render.resolution_x, scene.render.resolution_y = width, height
    objects = []
    for name, (color, dz, full, half) in parts.items():
        if view != 'Button' and name in ('Cord', 'CordLockEnvelope', 'LockPlunger'):
            continue
        vertices, faces = half if view == 'Section' and half else full
        mesh = bpy.data.meshes.new(name)
        mesh.from_pydata(vertices, [], faces)
        mesh.update()
        obj = bpy.data.objects.new(name, mesh)
        scene.collection.objects.link(obj)
        obj.data.materials.append(finish(name, color))
        obj.location.z = dz if view == 'Exploded' else 0
        objects.append(obj)
    scene.render.filepath = str(out / (view+'.png'))
    bpy.ops.render.render(write_still=True)
    for obj in objects:
        bpy.data.objects.remove(obj, do_unlink=True)


render('Button', (0, 32, 10), (1, -.32, .73), 98, 1440, 840, -.02)
render('Section', (0, 0, 4.7), (.04, -1, .15), 25, 1440, 840, -.02)
render('Exploded', (0, 7, 3), (.82, -1, .45), 56, 1040, 1440, -14.02)
