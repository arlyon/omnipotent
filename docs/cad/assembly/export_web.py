"""Build the seated, Y-up, metre-scale web assembly from the FreeCAD rail study."""

import json
import struct
import sys
from importlib import import_module
from io import BytesIO
from pathlib import Path

import numpy as np
from PIL import Image

sys.path.append("/usr/lib64/freecad/lib64")
App = import_module("FreeCAD")
HERE = Path(__file__).resolve().parent
cad = App.openDocument(str(HERE / "Workbench.FCStd"))
output = HERE.parents[2] / "assets/models/omnipotent"
blob = bytearray()
nodes, meshes, materials, views, accessors = [], [], [], [], []


def attribute(values, kind):
    indices = kind == "SCALAR"
    array = np.asarray(values, dtype="<u4" if indices else "<f4")
    views.append({"buffer": 0, "byteOffset": len(blob), "byteLength": array.nbytes})
    blob.extend(array.tobytes())
    accessors.append(
        {
            "bufferView": len(views) - 1,
            "componentType": 5125 if indices else 5126,
            "type": kind,
            "count": len(array),
            "min": array.min(0).tolist(),
            "max": array.max(0).tolist(),
        }
    )
    return len(accessors) - 1


def material(name, color, metal=0.0, rough=0.48):
    rgb = [(value / 255) ** 2.2 for value in bytes.fromhex(color)]
    materials.append(
        {
            "name": name,
            "pbrMetallicRoughness": {
                "baseColorFactor": rgb + [1],
                "metallicFactor": metal,
                "roughnessFactor": rough,
            },
        }
    )
    return len(materials) - 1


def grain_map():
    # Wrap the height field before differentiating so the 8 mm tile has no seams.
    height = np.random.default_rng(42).normal(size=(128, 128))
    dx, dy = [np.roll(height, 1, axis) - np.roll(height, -1, axis) for axis in (1, 0)]
    normals = np.stack([dx, dy, np.full_like(height, 6)], axis=-1)
    normals /= np.linalg.norm(normals, axis=-1, keepdims=True)
    return Image.fromarray(np.rint((normals + 1) * 127.5).astype("uint8"))


def shell_colour():
    # Front elevation in mm. Continue the same sweep across the crown and back.
    x = (np.arange(1024) + 0.5) * 100 / 1024 - 50
    y = 98 - (np.arange(1024)[:, None] + 0.5) * 100 / 1024
    boundary = (
        2
        + 6 * np.exp(-(((y - 97) / 11) ** 2))
        + 16 * np.exp(-(((y - 50) / 17) ** 2))
        - 19 * np.exp(-(((y - 15) / 19) ** 2))
    )
    red = np.array([225, 57, 39])
    porcelain = np.array([237, 236, 233])
    mask = np.clip((x - boundary) * 10 + 0.5, 0, 1)
    return Image.fromarray(
        np.rint(red + mask[..., None] * (porcelain - red)).astype("uint8")
    )


def embed(image):
    png = BytesIO()
    image.save(png, "PNG")
    data = png.getvalue()
    views.append({"buffer": 0, "byteOffset": len(blob), "byteLength": len(data)})
    blob.extend(data)
    blob.extend(bytes(-len(blob) % 4))
    return len(views) - 1


def mesh(name, mat, points, uv=None, cad_normals=None):
    # Rotate Z-up to Y-up without reflection. Keep true scale and a common origin.
    xyz = np.asarray(points).reshape(-1, 3)[:, [0, 2, 1]] * [0.001, 0.001, -0.001]
    triangles = xyz.reshape(-1, 3, 3)
    normals = np.cross(
        triangles[:, 1] - triangles[:, 0], triangles[:, 2] - triangles[:, 0]
    )
    lengths = np.linalg.norm(normals, axis=1)
    keep = lengths > 1e-16
    normals = normals[keep] / lengths[keep, None]
    positions = triangles[keep].reshape(-1, 3)
    smooth = normals.repeat(3, axis=0)
    if cad_normals is not None:
        smooth = cad_normals[keep].reshape(-1, 3)[:, [0, 2, 1]] * [1, 1, -1]
        # Offset surfaces can project onto the opposite branch, and sphere poles
        # have ambiguous parameters. Reject those samples against the local facet.
        facets = normals.repeat(3, axis=0)
        invalid = (smooth * facets).sum(axis=1) < 0.95
        smooth[invalid] = facets[invalid]
        if not np.isfinite(smooth).all() or not np.allclose(
            np.linalg.norm(smooth, axis=1), 1
        ):
            raise ValueError(f"{name}: invalid CAD normal")
    if "normalTexture" in materials[mat]:
        # Box project at physical scale; choose one projection per triangle.
        axes = np.array([[1, 2], [2, 0], [0, 1]])[np.abs(normals).argmax(axis=1)]
        period = 0.002 if mat in (finishes["epoxy"], finishes["ferrite"]) else 0.008
        uv = np.take_along_axis(positions, axes.repeat(3, axis=0), axis=1) / period
    if mat == finishes["edge"]:
        # Align glass plies with the PCB on straight runs and curved ends.
        across = np.where(np.abs(normals[:, 0]) > np.abs(normals[:, 2]), 2, 0).repeat(3)
        uv = (
            np.column_stack(
                [positions[np.arange(len(positions)), across], positions[:, 1]]
            )
            / 0.0016
        )
    # Reuse identical corners, preserving both normals and UV seams at creases.
    data = [positions, smooth] if uv is None else [positions, smooth, uv]
    _, rows, indices = np.unique(
        np.hstack(data).astype("<f4"), axis=0, return_index=True, return_inverse=True
    )
    positions = positions[rows]
    attrs = {
        "POSITION": attribute(positions, "VEC3"),
        "NORMAL": attribute(smooth[rows], "VEC3"),
    }
    if name == "epaper_surface":
        lo, hi = positions.min(axis=0), positions.max(axis=0)
        uv = (positions[:, :2] - lo[:2]) / (hi[:2] - lo[:2])
        uv[:, 1] = 1 - uv[:, 1]
    if uv is not None:
        attrs["TEXCOORD_0"] = attribute(
            uv if name == "epaper_surface" else uv[rows], "VEC2"
        )
    if mat == finishes["shell"]:
        # Keep the colour boundary independent of tessellation and grain tiling.
        attrs["TEXCOORD_1"] = attribute(
            positions[:, :2] * [10, -10] + [0.5, 0.98], "VEC2"
        )
    meshes.append(
        {
            "name": name,
            "primitives": [
                {
                    "attributes": attrs,
                    "material": mat,
                    "indices": attribute(indices.reshape(-1, 1), "SCALAR"),
                }
            ],
        }
    )
    nodes.append({"name": name, "mesh": len(meshes) - 1})


def solid(obj):
    name, shape = obj.MeshName, obj.Shape
    coatings = getattr(obj, "FaceFinishes", None)
    if name == "epaper_surface":
        shape = min(shape.Faces, key=lambda face: face.CenterOfMass.y)
    tessellation = import_module("MeshPart").meshFromShape(
        Shape=shape,
        LinearDeflection=0.09,
        AngularDeflection=0.22 if name == "shell" else 0.36,
        Relative=False,
        Segments=True,
    )
    vertices, faces = tessellation.Topology
    triangles = np.array(faces)
    normals = np.full((len(faces), 3, 3), np.nan)
    by_finish = {}
    # Preserve both normals at a crease instead of welding corners by position.
    for i, face in enumerate(shape.Faces):
        rows = tessellation.getSegment(i)
        if not rows:
            continue
        coating = coatings[i] if coatings else obj.Finish
        if coating == "green" and face.BoundBox.ZLength > 1:
            coating = "edge"
        by_finish.setdefault(coating, []).extend(rows)
        surface = face.Surface
        ids, inverse = np.unique(triangles[rows], return_inverse=True)
        vectors = [tuple(face.normalAt(*surface.parameter(vertices[j]))) for j in ids]
        normals[rows] = np.asarray(vectors)[inverse.reshape(-1, 3)]
    positions = np.array([tuple(v) for v in vertices])[triangles]
    assert sum(map(len, by_finish.values())) == len(triangles)
    for finish, rows in by_finish.items():
        label = name + "_" + finish if coatings or finish == "edge" else name
        mesh(label, finishes[finish], positions[rows], cad_normals=normals[rows])
        nodes[-1]["extras"] = {"part": obj.Assembly, "finish": finish}
        if name == "sdRetainer":
            axis = cad.sdHinge.Shape.BoundBox.Center
            nodes[-1]["extras"]["pivot"] = [
                axis.x / 1000,
                axis.z / 1000,
                -axis.y / 1000,
            ]


def asa(name, colour):
    idx = material(name, colour, rough=0.205)
    materials[idx]["normalTexture"] = {"index": 0, "scale": 0.055}
    materials[idx]["extensions"] = {
        "KHR_materials_clearcoat": {
            "clearcoatFactor": 0.22,
            "clearcoatRoughnessFactor": 0.145,
        }
    }
    return idx


grain = embed(grain_map())
colour = embed(shell_colour())
shell = asa("Vermilion and porcelain ASA", "ffffff")
materials[shell]["pbrMetallicRoughness"]["baseColorTexture"] = {
    "index": 1,
    "texCoord": 1,
}
red = asa("Vermilion ASA", "e13927")
porcelain = asa("Porcelain ASA", "edece9")
graphite = material("Graphite", "302f32")
metal = material("Steel", "babcc1", 0.8, 0.35)
brass = material("Brass", "e9ac40", 0.72, 0.28)
green = material("Solder mask", "16634f")
finishes = {
    "shell": shell,
    "red": red,
    "white": porcelain,
    "dark": graphite,
    "steel": metal,
    "brass": brass,
    "green": green,
    "masked": material("Copper beneath green mask", "268064", rough=0.32),
    "edge": material("Milled FR-4", "ffffff", rough=0.68),
    "radioMask": material("Core126X blue laminate", "164980", rough=0.32),
    "epoxy": material("Moulded epoxy", "26262a", rough=0.78),
    "ceramic": material("Ceramic dielectric", "98674e", rough=0.43),
    "lens": material("LED lens", "64aa80", rough=0.25),
    "ferrite": material("Ferrite", "46454a", rough=0.86),
    "wrap": material("Glossy petrol sleeve", "158996", rough=0.155),
    "seal": material("Insulator", "f0eee0"),
    "nickel": material("Nickel", "d1d4d3", 0.84, 0.24),
    "rubber": material("Rubber", "212124", rough=0.74),
    "paper": material("E-paper", "f5f3e9", rough=0.72),
    "ink": material("Silkscreen", "f8f7e6", rough=0.78),
}
materials[finishes["ink"]]["doubleSided"] = True
# glTF packs roughness in green and metalness in blue. Keep the package colour
# independent of the fine stipple so markings remain legible under changing light.
noise = (
    np.random.default_rng(17).normal(205, 26, (128, 128)).clip(96, 255).astype("uint8")
)
roughness = embed(
    Image.fromarray(
        np.stack([np.zeros_like(noise), noise, np.zeros_like(noise)], axis=-1)
    )
)
for finish, scale in [("epoxy", 0.24), ("ferrite", 0.36)]:
    surface = materials[finishes[finish]]
    surface["normalTexture"] = {"index": 0, "scale": scale}
    surface["pbrMetallicRoughness"]["metallicRoughnessTexture"] = {"index": 2}


# Milled glass/epoxy: fine longitudinal striations and short, alternating
# fibre bundles. This is a surface finish, not a count of electrical layers.
y, x = np.mgrid[:256, :256] * 2 * np.pi / 256
rng = np.random.default_rng(19)
weave = np.cos(8 * y + 0.24 * np.sin(9 * x)) * np.cos(9 * x)
fibres = (
    1
    + 0.065 * weave
    + 0.04 * np.sin(48 * y)
    + rng.normal(0, 0.04, (256, 256))
    + rng.normal(0, 0.042, (256, 1))
)
edge_image = embed(
    Image.fromarray((fibres[:, :, None] * [169, 145, 89]).clip(0, 255).astype("uint8"))
)
materials[finishes["edge"]]["pbrMetallicRoughness"]["baseColorTexture"] = {"index": 3}
for key, strength in [("edge", 0.16), ("masked", 0.036), ("green", 0.05)]:
    materials[finishes[key]]["normalTexture"] = {"index": 0, "scale": strength}
for key in ("masked", "green"):
    materials[finishes[key]]["extensions"] = {
        "KHR_materials_clearcoat": {
            "clearcoatFactor": 0.23,
            "clearcoatRoughnessFactor": 0.29,
        }
    }


def export(filename, studies):
    for obj in cad.Objects:
        if obj.BoardStudy != studies:
            continue
        solid(obj)
    scene = {
        "asset": {"version": "2.0", "generator": "Omnipotent rail study"},
        "scene": 0,
        "scenes": [{"nodes": list(range(len(nodes)))}],
        "nodes": nodes,
        "meshes": meshes,
        "materials": materials,
        "extensionsUsed": ["KHR_materials_clearcoat"],
        "images": [
            {"bufferView": view, "mimeType": "image/png"}
            for view in (grain, colour, roughness, edge_image)
        ],
        "textures": [
            {"source": 0},
            {"source": 1, "sampler": 0},
            {"source": 2},
            {"source": 3},
        ],
        "samplers": [{"wrapS": 33071, "wrapT": 33071}],
        "buffers": [{"byteLength": len(blob)}],
        "bufferViews": views,
        "accessors": accessors,
    }
    header = json.dumps(scene, separators=(",", ":")).encode()
    header += b" " * (-len(header) % 4)
    with (output / filename).open("wb") as stream:
        stream.write(
            struct.pack(
                "<4sIII4s",
                b"glTF",
                2,
                28 + len(header) + len(blob),
                len(header),
                b"JSON",
            )
        )
        stream.write(header)
        stream.write(struct.pack("<I4s", len(blob), b"BIN\0"))
        stream.write(blob)
    print(filename, len(nodes), "meshes,", len(blob), "buffer bytes")


texture_bytes = len(blob)
export("assembly.glb", False)
nodes.clear()
meshes.clear()
accessors.clear()
del blob[texture_bytes:]
del views[edge_image + 1 :]
export("boards.glb", True)
