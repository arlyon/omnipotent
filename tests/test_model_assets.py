"""Offline structural checks for the prepared, self-contained GLB assets."""

import hashlib
import json
import math
import struct
import unittest
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "assets/models/omnipotent"


def load_glb(path):
    data = path.read_bytes()
    magic, version, length = struct.unpack_from("<4sII", data)
    assert (magic, version, length) == (b"glTF", 2, len(data))
    cursor = 12
    chunks = {}
    while cursor < len(data):
        size, kind = struct.unpack_from("<I4s", data, cursor)
        cursor += 8
        assert size % 4 == 0
        assert cursor + size <= len(data)
        assert kind not in chunks
        chunks[kind] = data[cursor : cursor + size]
        cursor += size
    assert cursor == len(data)
    return json.loads(chunks[b"JSON"]), chunks[b"BIN\x00"]


def accessor(document, binary, index):
    spec = document["accessors"][index]
    assert "sparse" not in spec
    view = document["bufferViews"][spec["bufferView"]]
    formats = {5121: "B", 5123: "H", 5125: "I", 5126: "f"}
    widths = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}
    fmt = "<" + formats[spec["componentType"]] * widths[spec["type"]]
    size = struct.calcsize(fmt)
    stride = view.get("byteStride", size)
    offset = view.get("byteOffset", 0) + spec.get("byteOffset", 0)
    end = offset + (spec["count"] - 1) * stride + size
    assert stride >= size and end <= view.get("byteOffset", 0) + view["byteLength"]
    return [struct.unpack_from(fmt, binary, offset + i * stride) for i in range(spec["count"])]


class ModelAssets(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.manifest = json.loads((ASSETS / "manifest.json").read_text())
        cls.variants = [(v, *load_glb(ASSETS / v["file"])) for v in cls.manifest["variants"]]

    def test_rail_study_assembly(self):
        doc, binary = load_glb(ASSETS / 'assembly.glb')
        self.assertEqual(doc['buffers'], [{'byteLength': len(binary)}])
        parts = {node['name']: doc['meshes'][node['mesh']]['primitives'][0]['attributes']
                 for node in doc['nodes']}
        self.assertEqual(len(parts), 77)
        for name in ('traces', 'board_edge'):
            self.assertIn('TEXCOORD_0', parts[name])
        hinge = next(n for n in doc['nodes'] if n['name'] == 'sdRetainer')
        self.assertEqual(hinge['extras']['part'], 'sdLid')
        self.assertAlmostEqual(hinge['extras']['pivot'][0], .012825)
        fingers = doc['accessors'][parts['sdFingers']['POSITION']]
        self.assertLess(fingers['max'][0], .019925)
        card = doc['accessors'][parts['sdCard']['POSITION']]
        for low, high, span in zip(card['min'],card['max'],(.015,.001,.011),strict=True):
            self.assertAlmostEqual(high-low,span)
        for name in ('displayPortPins', 'radioPortPins', 'uflPlug', 'pigtail', 'bulkhead', 'installedRadio_moduleMask'):
            self.assertIn(name, parts)
        # J3 faces the screen (+web Z); the battery contacts stay behind it.
        for name in ('displayPortPins', 'epaper_surface'):
            self.assertGreater(doc['accessors'][parts[name]['POSITION']]['min'][2], 0)
        for name in ('radioPortPins', 'contacts'):
            self.assertLess(doc['accessors'][parts[name]['POSITION']]['max'][2], 0)
        self.assertFalse({'button', 'buttonRing', 'powerMark'}.intersection(parts))
        groups = {node['name']: node['extras']['part'] for node in doc['nodes']}
        for name in ('radioClipFront', 'radioClipRear'):
            self.assertEqual(groups[name], 'radioClips')
        self.assertEqual(groups['jackHeel'], 'jack')
        for name in ('cap_red', 'cap_white', 'screw1', 'screw2', 'faceSeal', 'headSeals'):
            self.assertEqual(groups[name], 'cap')
        for name in ('cap_red', 'cap_white', 'screw1', 'screw2'):
            self.assertAlmostEqual(doc['accessors'][parts[name]['POSITION']]['min'][1], -.005, places=6)
        for name, thickness in [('faceSeal', .00064), ('headSeals', .0004)]:
            bounds = doc['accessors'][parts[name]['POSITION']]
            self.assertAlmostEqual(bounds['max'][1] - bounds['min'][1], thickness, delta=.00001)
        for name in ('cover', 'panelBolt1', 'panelBolt2', 'panelBolt3', 'panelBolt4'):
            self.assertEqual(groups[name], 'cover')
        for i in range(1, 4):
            cell = [n for n in doc['nodes'] if n['extras']['part'] == f'cell{i}']
            self.assertEqual({n['extras']['finish'] for n in cell}, {'steel','seal','wrap','nickel'})
        indices = {m['name']: [i for i, in accessor(doc, binary, m['primitives'][0]['indices'])]
                   for m in doc['meshes']}
        for name, attrs in parts.items():
            with self.subTest(part=name):
                points = accessor(doc, binary, attrs['POSITION'])
                normals = accessor(doc, binary, attrs['NORMAL'])
                self.assertEqual(len(points), len(normals))
                self.assertEqual(len(indices[name]) % 3, 0)
                self.assertLess(max(indices[name]), len(points))
                self.assertTrue(all(abs(math.hypot(*n) - 1) < 1e-5 for n in normals))
                self.assertTrue(all(abs(v) < 0.15 for p in points for v in p))
        # Only triangles entirely on the drafted front plane share its normal.
        # Other faces at the same positions must retain their own crease normals.
        attrs = parts['shell_red']
        vertices = accessor(doc, binary, attrs['POSITION'])
        normals = accessor(doc, binary, attrs['NORMAL'])
        triangles = iter(indices['shell_red'])
        front = [tri for tri in zip(triangles, triangles, triangles, strict=True)
                 if all(abs(x) < .0227 and y < .0472 and abs(.0178 - y * .0008 / .082 - z) < 1e-7
                        for x, y, z in (vertices[j] for j in tri))]
        self.assertTrue(front)
        self.assertEqual(len({normals[j] for tri in front for j in tri}), 1)
        self.assertEqual(len(accessor(doc, binary, attrs['TEXCOORD_0'])), len(vertices))
        primitives = {m['name']: m['primitives'][0] for m in doc['meshes']}
        primitive = primitives['shell_red']
        finish = doc['materials'][primitive['material']]
        normal_map = finish['normalTexture']
        pbr = finish['pbrMetallicRoughness']
        self.assertEqual(pbr['metallicFactor'], 0)
        self.assertLess(pbr['roughnessFactor'], .3)
        self.assertIn('KHR_materials_clearcoat', doc['extensionsUsed'])
        self.assertGreater(finish['extensions']['KHR_materials_clearcoat']['clearcoatFactor'], 0)
        # Both parts must meet at the same exterior points on the seated rim.
        seams = {}
        for part in ('shell', 'cap'):
            regions = {}
            edges = Counter()
            for colour, sign in [('red', 1), ('white', -1)]:
                name = f'{part}_{colour}'
                self.assertEqual(groups[name], part)
                material = primitives[name]['material']
                self.assertEqual(material, primitives[f'shell_{colour}']['material'])
                self.assertNotIn('baseColorTexture', doc['materials'][material]['pbrMetallicRoughness'])
                self.assertNotIn('TEXCOORD_1', parts[name])
                self.assertIn('TEXCOORD_0', parts[name])
                points = accessor(doc, binary, parts[name]['POSITION'])
                regions[colour] = set(points)
                corners = iter(indices[name])
                for a, b, c in zip(corners, corners, corners, strict=True):
                    for i, j in ((a, b), (b, c), (c, a)):
                        edges[tuple(sorted((points[i], points[j])))] += 1
                for x, height, depth in regions[colour]:
                    # Undo the Y-up export and allow for cubic interpolation in mm.
                    t = math.pi * (height * 1000 + 1.4) / 30.4
                    d = math.pi * (-depth * 1000) / 35.2
                    boundary = -4 + 12*(math.cos(d) - .05*math.cos(3*d)) - 16*(math.sin(t) + .06*math.sin(3*t))
                    self.assertLess(sign * (x * 1000 - boundary), .002)
            # Weld by position across both materials: no gaps or internal cut faces.
            self.assertEqual(set(edges.values()), {2})
            shared = regions['red'] & regions['white']
            self.assertTrue(any(abs(z) < .001 for _, _, z in shared))
            seams[part] = {p for p in shared if abs(p[1]) < 1e-7 and abs(p[2]) > .01779}
        self.assertNotEqual(primitives['shell_red']['material'], primitives['shell_white']['material'])
        self.assertEqual(len(seams['shell']), 2)
        self.assertEqual(seams['shell'], seams['cap'])
        screen_mesh = next(m for m in doc['meshes'] if m['name'] == 'epaper_surface')
        screen_finish = doc['materials'][screen_mesh['primitives'][0]['material']]
        self.assertNotIn('KHR_materials_clearcoat', screen_finish.get('extensions', {}))
        image = doc['images'][doc['textures'][normal_map['index']]['source']]
        start = doc['bufferViews'][image['bufferView']]['byteOffset']
        self.assertEqual(binary[start:start+8], b'\x89PNG\r\n\x1a\n')
        left = doc['accessors'][parts['shell_red']['POSITION']]
        right = doc['accessors'][parts['shell_white']['POSITION']]
        self.assertAlmostEqual(right['max'][0] - left['min'][0], 0.0808, delta=0.00009)
        screen = parts['epaper_surface']
        xyz = accessor(doc, binary, screen['POSITION'])
        uv = accessor(doc, binary, screen['TEXCOORD_0'])
        self.assertEqual(set(uv), {(0, 0), (1, 0), (1, 1), (0, 1)})
        for (x, y, _), (u, v) in zip(xyz, uv, strict=True):
            self.assertAlmostEqual(x, -0.023 + u * 0.05)
            self.assertAlmostEqual(y, 0.063 + (0.5 - v) * 0.05 * 128 / 296)

    def test_pcb_colours(self):
        for asset, modules in [('assembly', {'installedRadio_moduleMask'}),
                               ('boards', {'processor', 'radioPackages_moduleMask'})]:
            doc, _ = load_glb(ASSETS / f'{asset}.glb')
            blue = set()
            for node in doc['nodes']:
                finish = node['extras']['finish']
                if finish not in ('mask', 'masked', 'moduleMask'):
                    continue
                primitive = doc['meshes'][node['mesh']]['primitives'][0]
                pbr = doc['materials'][primitive['material']]['pbrMetallicRoughness']
                r, g, b, _ = pbr['baseColorFactor']
                if finish == 'moduleMask':
                    blue.add(node['name'])
                    self.assertTrue(b > 2 * g > r and b > .1)
                else:
                    self.assertLess(max(r, g, b), .03)
            self.assertEqual(blue, modules)

    def test_board_studies(self):
        doc, binary = load_glb(ASSETS / 'boards.glb')
        groups = {node['extras']['part'] for node in doc['nodes']}
        self.assertEqual(groups, {'host','power','driver','radio','processor'})
        masked = {n['name'] for n in doc['nodes'] if n['extras']['finish']=='masked'}
        self.assertEqual(masked, {'hostTracks','powerTracks','powerPour'})
        edges = {n['extras']['part'] for n in doc['nodes'] if n['extras']['finish']=='edge'}
        self.assertEqual(edges, groups - {'processor'})
        for group in groups - {'processor'}:
            nodes = [n for n in doc['nodes'] if n['extras']['part'] == group]
            self.assertTrue({'ink','brass','mask','epoxy','ceramic','nickel'} <= {n['extras']['finish'] for n in nodes})
            for node in nodes:
                primitive = doc['meshes'][node['mesh']]['primitives'][0]
                if node['extras']['finish'] == 'epoxy':
                    finish = doc['materials'][primitive['material']]
                    self.assertIn('normalTexture',finish)
                    self.assertIn('metallicRoughnessTexture',finish['pbrMetallicRoughness'])
                    self.assertIn('TEXCOORD_0',primitive['attributes'])
                count = doc['accessors'][primitive['attributes']['POSITION']]['count']
                self.assertLess(max(i for i, in accessor(doc,binary,primitive['indices'])),count)

    def test_self_contained_buffers_and_images(self):
        for variant, doc, binary in self.variants:
            with self.subTest(file=variant["file"]):
                self.assertEqual((ASSETS / variant["file"]).stat().st_size, variant["bytes"])
                self.assertEqual(len(doc["buffers"]), 1)
                self.assertNotIn("uri", doc["buffers"][0])
                self.assertLessEqual(doc["buffers"][0]["byteLength"], len(binary))
                for view in doc["bufferViews"]:
                    self.assertEqual(view["buffer"], 0)
                    self.assertLessEqual(view.get("byteOffset", 0) + view["byteLength"], len(binary))
                self.assertEqual(len(doc["images"]), 3)
                for image in doc["images"]:
                    self.assertNotIn("uri", image)
                    view = doc["bufferViews"][image["bufferView"]]
                    start = view.get("byteOffset", 0)
                    payload = binary[start : start + view["byteLength"]]
                    self.assertEqual(payload[:8], b"\x89PNG\r\n\x1a\n")
                    self.assertEqual(struct.unpack_from(">II", payload, 16), (variant["texture_size"],) * 2)

    def test_hierarchy_and_independent_sled(self):
        for variant, doc, _ in self.variants:
            with self.subTest(file=variant["file"]):
                names = {n["name"]: i for i, n in enumerate(doc["nodes"])}
                root = doc["nodes"][names["omnipotent"]]
                self.assertEqual(set(root["children"]), {
                    names["enclosure_with_antenna"], names["epaper_surface"],
                    names["sled_assembly"], names["unidentified_fragments"],
                })
                self.assertEqual(len(doc["nodes"][names["unidentified_fragments"]]["children"]), 4)
                self.assertEqual(len(doc["meshes"]), 7)
                self.assertIn("cleaned", root["extras"]["display_status"])
                offset = root["extras"]["sled_seat_offset"]
                self.assertEqual(len(offset), 3)
                self.assertTrue(all(math.isfinite(x) for x in offset))
                self.assertGreater(offset[1], 0)
                self.assertLess(offset[2], 0)
                self.assertNotIn("animations", doc)
                self.assertNotIn("cameras", doc)

    def test_pbr_maps_are_connected(self):
        for _, doc, _ in self.variants:
            self.assertEqual(len(doc["materials"]), 2)
            mat = doc["materials"][0]
            self.assertIn("normalTexture", mat)
            pbr = mat["pbrMetallicRoughness"]
            self.assertIn("baseColorTexture", pbr)
            self.assertIn("metallicRoughnessTexture", pbr)
            self.assertEqual(mat.get("alphaMode", "OPAQUE"), "OPAQUE")

    def test_screen_is_flat_matte_and_has_no_bump_map(self):
        self.assertEqual(self.manifest["screen"]["resolution"], [296, 160])
        self.assertGreater(self.manifest["screen"]["cleaned_atlas_pixels"], 80000)
        for _, doc, binary in self.variants:
            node = next(node for node in doc["nodes"] if node["name"] == "epaper_surface")
            self.assertEqual(node["extras"]["resolution"], [296, 160])
            mesh = doc["meshes"][node["mesh"]]
            for primitive in mesh["primitives"]:
                mat = doc["materials"][primitive["material"]]
                self.assertNotIn("normalTexture", mat)
                self.assertNotIn("occlusionTexture", mat)
                self.assertNotIn("baseColorTexture", mat["pbrMetallicRoughness"])
                self.assertNotIn("metallicRoughnessTexture", mat["pbrMetallicRoughness"])
                self.assertEqual(mat["pbrMetallicRoughness"]["metallicFactor"], 0)
                self.assertAlmostEqual(mat["pbrMetallicRoughness"]["roughnessFactor"], 0.95, places=5)
                attrs = primitive["attributes"]
                normals = accessor(doc, binary, attrs["NORMAL"])
                positions = accessor(doc, binary, attrs["POSITION"])
                # Blender packs custom normals before export. Check geometric
                # planarity against the analytic plane independently of that
                # quantization, then check the exported normals are uniform.
                normal = (0, 0.795936388, 0.605380237)
                offsets = [sum(p[i] * normal[i] for i in range(3)) for p in positions]
                self.assertLess(max(offsets) - min(offsets), 1e-5)
                self.assertTrue(all(max(abs(a - b) for a, b in zip(n, normal, strict=True)) < 1e-4 for n in normals))
                self.assertEqual(len(set(normals)), 1)
                width = max(p[0] for p in positions) - min(p[0] for p in positions)
                vertical = [p[1] * 0.605380237 - p[2] * 0.795936388 for p in positions]
                self.assertAlmostEqual(width / (max(vertical) - min(vertical)), 296 / 160, places=4)

    def test_geometry_is_finite_and_indexed_correctly(self):
        expected = sum(p["triangles"] for p in self.manifest["parts"])
        for variant, doc, binary in self.variants:
            count = 0
            with self.subTest(file=variant["file"]):
                for mesh in doc["meshes"]:
                    for primitive in mesh["primitives"]:
                        self.assertEqual(primitive.get("mode", 4), 4)
                        attrs = primitive["attributes"]
                        positions = accessor(doc, binary, attrs["POSITION"])
                        self.assertTrue(all(math.isfinite(x) for point in positions for x in point))
                        required = ["NORMAL", "TEXCOORD_0"]
                        if mesh["name"] != "epaper_flat_surface":
                            required.append("TANGENT")
                        for name in required:
                            values = accessor(doc, binary, attrs[name])
                            self.assertEqual(len(values), len(positions))
                            self.assertTrue(all(math.isfinite(x) for item in values for x in item))
                        indices = accessor(doc, binary, primitive["indices"])
                        self.assertEqual(len(indices) % 3, 0)
                        self.assertTrue(all(0 <= i[0] < len(positions) for i in indices))
                        count += len(indices) // 3
                self.assertEqual(count, expected)
                self.assertEqual(count, 25824)

    def test_variants_preserve_geometry(self):
        signatures = []
        for _, doc, binary in self.variants:
            parts = []
            for mesh in doc["meshes"]:
                for primitive in mesh["primitives"]:
                    attrs = primitive["attributes"]
                    parts.append((mesh["name"], accessor(doc, binary, attrs["POSITION"]),
                                  accessor(doc, binary, primitive["indices"])))
            signatures.append(hashlib.sha256(repr(parts).encode()).hexdigest())
        self.assertEqual(len(set(signatures)), 1)

    def test_poster_is_rgba(self):
        header = (ASSETS / "poster.png").read_bytes()[:33]
        self.assertEqual(header[:8], b"\x89PNG\r\n\x1a\n")
        self.assertEqual(struct.unpack_from(">II", header, 16), (1000, 1200))
        self.assertEqual(header[25], 6)  # PNG truecolour with alpha


if __name__ == "__main__":
    unittest.main()
