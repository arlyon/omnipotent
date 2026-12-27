"""Build the reference assembly and uninstalled PCB studies from the rail study.

Drawing coordinates, mm. The release holds in hardware/README.md still apply.
"""

import subprocess
import sys
from importlib import import_module
from math import cos, pi, sin
from pathlib import Path
from tempfile import TemporaryDirectory

sys.path.append("/usr/lib64/freecad/lib64")
App = import_module("FreeCAD")
Part = import_module("Part")
V = App.Vector
HERE = Path(__file__).resolve().parent
HW = HERE.parents[2] / "hardware"
source_packages = import_module("packages").packages
vendor = Path(sys.argv[1])
rail = App.openDocument(str(HERE / "rail-study/RailStudy.FCStd"))
doc = App.newDocument("Workbench")
compound = Part.makeCompound
box = Part.makeBox
cylinder = Part.makeCylinder


def part(name, shape, group, finish, *, study=False):
    if shape.isNull() or not shape.isValid():
        raise ValueError(f"Invalid CAD: {name}")
    obj = doc.addObject("Part::Feature", name)
    obj.Shape = shape
    for key, value in [("Assembly", group), ("Finish", finish), ("MeshName", name)]:
        obj.addProperty("App::PropertyString", key, "Workbench")
        setattr(obj, key, value)
    obj.addProperty("App::PropertyBool", "BoardStudy", "Workbench")
    obj.BoardStudy = study
    obj.Visibility = not study
    return shape


def rounded(shape, radius):
    return shape.makeFillet(radius, shape.Edges)


def ring(x, y, z, outer, inner, h):
    return cylinder(outer, h, V(x, y, z)).cut(cylinder(inner, h + 1, V(x, y, z - 0.5)))


def screw(r, head, length, depth):
    # Simplified shank and real socket recess, no thread helix.
    body = rounded(cylinder(head, depth, V(0, 0, -depth)), 0.1).fuse(
        cylinder(r, length)
    )
    points = [
        V(r * cos(i * pi / 3), r * sin(i * pi / 3), -depth - 0.1) for i in range(6)
    ]
    tool = Part.Face(Part.makePolygon(points + [points[0]])).extrude(
        V(0, 0, depth * 0.7)
    )
    return body.cut(tool)


# The flat heads bottom on the counterbore shoulders, not the seal rubber.
barrel = rail.BBarrel.Shape
inserts = []
for i, sleeve in enumerate(rail.InsertEnvelopes.Shape.Solids, 1):
    x, y, _ = sleeve.CenterOfMass
    insert = ring(x, y, 0, 1.7, 1.25, 5)
    inserts.append(insert)
    bolt = screw(1.23, 2.3, 8, 1.2).translated(V(x, y, -3.8))
    assert abs(bolt.optimalBoundingBox(False).ZMin - rail.Cap.Shape.optimalBoundingBox(False).ZMin) < 1e-5
    assert not bolt.common(rail.ScrewSeals.Shape).Solids
    assert not bolt.common(insert).Solids and not bolt.common(rail.Cap.Shape).Solids
    part(f"screw{i}", bolt, "cap", "steel")
part("inserts", compound(inserts), "shell", "brass")
part("cap", rail.Cap.Shape, "cap", "shell")
part("faceSeal", rail.FaceSeal.Shape, "cap", "dark")
part("headSeals", rail.ScrewSeals.Shape, "cap", "dark")
part("pads", rail.SeatedPads.Shape, "cap", "dark")
part("cradle", rail.Cradle.Shape, "sled", "dark")
cover = rail.Panel.Shape
for i, (x, z) in enumerate([(x, z) for x in (-35.3, 35.3) for z in (62, 18)], 1):
    cutter = cylinder(1.7, 13.5, V(x, -16, z), V(0, 1, 0))
    cover = cover.cut(cutter)
    bolt = screw(0.78, 1.6, 6, 1.35)
    bolt.rotate(V(), V(1, 0, 0), -90)
    bolt.translate(V(x, -2.5, z))
    assert bolt.common(barrel).Volume < 1e-6 and bolt.common(cover).Volume < 1e-6
    part(f"panelBolt{i}", bolt, "cover", "steel")
part("cover", cover, "cover", "white")
services = rail.Services.Shape.Solids
part("keepers", compound(services[:4]), "sled", "red")
part(
    "carriers",
    compound([s for s in services[4:] if s.BoundBox.ZLength < 1]),
    "sled",
    "mask",
)
part(
    "wiring",
    compound([s for s in services[4:] if s.BoundBox.ZLength >= 1]),
    "sled",
    "dark",
)
part(
    "contacts",
    compound([rail.getObject("Pin" + i).Shape for i in ("00", "01", "10", "11")]),
    "contacts",
    "brass",
)

# Nominal flat-top references. Sleeve lips, rolled shoulder and insulator all fit
# inside the original dummy; not a selected supplier's internal cell design.
for i, envelope in enumerate(
    sorted(rail.DummyCells.Shape.Solids, key=lambda s: s.CenterOfMass.x), 1
):
    x, y, _ = envelope.CenterOfMass
    z = envelope.BoundBox.ZMin
    group = f"cell{i}"
    can = rounded(cylinder(10.34, 69, V(x, y, z + 0.15)), 0.72)
    wrap = rounded(cylinder(10.5, 69.6, V(x, y, z)), 0.65).cut(can)
    wrap = wrap.cut(cylinder(8.65, 72, V(x, y, z - 1)))
    washer = ring(x, y, z + 69.15, 8.6, 5.5, 0.29)
    terminal = rounded(cylinder(5.42, 0.85, V(x, y, z + 69.15)), 0.24)
    pieces = [
        part(group, wrap, group, "wrap"),
        part(group + "Can", can, group, "steel"),
        part(group + "Seal", washer, group, "seal"),
        part(group + "Top", terminal, group, "nickel"),
    ]
    for j, piece in enumerate(pieces):
        assert piece.cut(envelope).Volume < 1e-5
        for other in pieces[:j]:
            assert piece.common(other).Volume < 1e-5

# Reference SMA bulkhead, not a selected part. The nut stays with the shell.
barrel = barrel.cut(cylinder(3.35, 8, V(-22, 0, 92)))
hexagon = [V(-22 + 4.6 * cos(i * pi / 3), 4.6 * sin(i * pi / 3), 96) for i in range(6)]
nut = Part.Face(Part.makePolygon(hexagon + [hexagon[0]])).extrude(V(0, 0, 1.6))
part("bulkheadNut", nut.cut(cylinder(3.2, 2, V(-22, 0, 95.9))), "jack", "nickel")


# Nominal 1/4-36 mating study. Sweep the same helix to form both flanks;
# profile and clearance are illustrative, not thread-manufacturing dimensions.
def thread(depth, half):
    pitch = 25.4 / 36
    guide = Part.makeHelix(pitch, 4.5, 2.85)
    points = [V(2.82, 0, -half), V(2.85 + depth, 0, 0), V(2.82, 0, half)]
    section = Part.makePolygon(points + [points[0]])
    return (
        Part.Wire(guide.Edges)
        .makePipeShell([section], True, True)
        .translated(V(-22, 0, 97.2))
    )


part(
    "bulkhead",
    ring(-22, 0, 92, 2.88, 1.8, 10)
    .fuse(ring(-22, 0, 92.5, 4.25, 2.88, 1.5))
    .fuse(thread(0.315, 0.255)),
    "jack",
    "brass",
)
part("jackInsulator", ring(-22, 0, 92, 1.8, 0.48, 10), "jack", "seal")
part("jackContact", ring(-22, 0, 92, 0.48, 0.26, 10), "jack", "brass")
part(
    "aerialBand",
    ring(-22, 0, 97.8, 4.68, 2.96, 4.5).cut(thread(0.395, 0.305)),
    "antenna",
    "steel",
)
part("aerialPin", cylinder(0.24, 3, V(-22, 0, 99.3)), "antenna", "brass")
boot = cylinder(4.95, 4, V(-22, 0, 102.3))
for level in (102.9, 104.1, 105.3):
    boot = boot.cut(ring(-22, 0, level, 5.1, 4.55, 0.36))
part(
    "antenna",
    boot.fuse(rounded(Part.makeCone(4.15, 3.05, 24.7, V(-22, 0, 106.3)), 0.75)),
    "antenna",
    "rubber",
)
part("shell", barrel, "shell", "shell")
height = 50 * 128 / 296
opening = box(50, 5, height, V(-23, -20, 63 - height / 2))
bezel = rounded(box(54, 2.6, 31, V(-25, -18.8, 47.5)), 1.15).cut(opening).cut(barrel)
gasket = box(51, 0.5, height + 1, V(-23.5, -18.85, 62.5 - height / 2)).cut(opening)
part("bezel", bezel.cut(gasket), "screen", "dark")
part(
    "gasket",
    gasket,
    "screen",
    "rubber",
)
part(
    "epaper_surface",
    box(50, 0.43, height, V(-23, -18.22, 63 - height / 2)),
    "screen",
    "paper",
)


def kicad(name, folder, layer=None):
    path = folder / (name + ("-" + layer if layer else "") + ".step")
    flags = (
        ["--no-board-body", "--no-components", "--include-" + layer]
        if layer
        else ["--subst-models"]
    )
    subprocess.run(
        [
            "kicad-cli",
            "pcb",
            "export",
            "step",
            "--drill-origin",
            *flags,
            "-o",
            str(path),
            str(HW / name / (name + ".kicad_pcb")),
        ],
        check=True,
    )
    return Part.read(str(path))


# The original board files stay in STEP coordinates. The installed mechanical
# proposal brings J3 to the front while retaining the rear battery target datum.
# This requires J1 rerouting; it is not a fabrication export.
carrier_z = 85.25


def place(shape, group):
    result = shape.copy()
    if group == "radio":
        result.rotate(V(), V(0, 0, 1), 180)
        result.translate(V(-20, -1.85, carrier_z))
    elif group == "driver":
        result.translate(V(12, -10, carrier_z))
    else:
        result.translate(V(0, 0, 81))
    return result


def populated(name, group, packages, study):
    shapes = [s if study else place(s, group) for s, _, _ in packages]
    body = compound(shapes)
    part(
        name,
        body,
        group if study else ("board" if group == "host" else "lora"),
        "epoxy",
        study=study,
    )
    obj = doc.getObject(name)
    obj.addProperty("App::PropertyStringList", "FaceFinishes", "Workbench")
    obj.FaceFinishes = [style for _, styles, _ in packages for style in styles]
    assert len(obj.FaceFinishes) == len(body.Faces)
    obj.addProperty("App::PropertyStringList", "PackageSources", "Workbench")
    obj.PackageSources = [label for _, _, label in packages]


interfaces = {}
rf_sockets = []
with TemporaryDirectory() as folder:
    for name, group in [
        ("mainboard", "host"),
        ("power-base", "power"),
        ("lora-carrier", "radio"),
        ("display-pogo", "driver"),
    ]:
        solids = sorted(kicad(name, Path(folder)).Solids, key=lambda s: -s.Volume)
        pads = kicad(name, Path(folder), "pads")
        ink = kicad(name, Path(folder), "silkscreen")
        assert len(solids) > 1 and pads.Solids and ink.Faces
        packages = source_packages(
            Path(folder) / (name + ".step"), vendor if group == "radio" else None
        )
        if group == "host":
            (socket,) = [s for s, _, label in packages if "microSD_Socket" in label]
            packages = [p for p in packages if "microSD_Socket" not in p[2]]
            for suffix, shape, assembly, finish in import_module("card").reader(
                socket.BoundBox
            ):
                part("hostSD" + suffix, shape, group, finish, study=True)
                part("sd" + suffix, place(shape, group), assembly, finish)
        if group in ("host", "power"):
            tracks = kicad(name, Path(folder), "tracks")
            part(group + "Tracks", tracks, group, "masked", study=True)
            if group == "host":
                # The proposed J1 underside differs from the routed board. Show
                # only the unchanged upper routing on the relieved assembly.
                outer = compound([f for f in tracks.Faces if f.BoundBox.ZMin > 1.5449])
                part("traces", place(outer, group), "board", "masked")
            else:
                part(
                    "powerPour",
                    kicad(name, Path(folder), "zones"),
                    group,
                    "masked",
                    study=True,
                )
        populated(group + "Packages", group, packages, True)
        if group != "power":
            interfaces[group] = [
                place(s, group)
                for s in pads.Solids
                if abs(s.BoundBox.XLength - 1.5) < 1e-4
                and abs(s.BoundBox.YLength - 1.5) < 1e-4
            ]
        if group == "radio":
            rf_sockets.extend(
                place(s, group).BoundBox for s, _, label in packages if "U_FL" in label
            )
            populated("installedRadio", group, packages, False)
        for suffix, shape, finish in [
            ("Laminate", solids[0], "mask"),
            ("Pads", pads, "brass"),
            ("Silkscreen", ink, "ink"),
        ]:
            part(group + suffix, shape, group, finish, study=True)
            if group == "radio":
                part("mounted" + suffix, place(shape, group), "lora", finish)
        if group == "host":
            part("board", rail.Host.Shape, "board", "mask")
            populated("components", group, packages, False)
            part(
                "silkscreen",
                place(ink, group),
                "board",
                "ink",
            )
            # Keep the rail study's target datum; do not overlay another 40 um
            # of copper on its already compressed underside contact plane.
            top = compound([s for s in pads.Solids if s.BoundBox.ZMin > 1])
            part(
                "lands",
                place(top, group),
                "board",
                "brass",
            )
# The S31 study is three envelopes: PCB, package and USB connector.
s31 = Part.read(str(HW / "lib/models/S31_Zero.step"))
laminate, package, usb = sorted(s31.Solids, key=lambda s: s.BoundBox.ZLength)
assert abs(laminate.BoundBox.ZLength - 1) < 1e-5
part("processor", laminate, "processor", "moduleMask", study=True)
part("processorPackage", package, "processor", "dark", study=True)
part("processorUSB", usb, "processor", "steel", study=True)

# Align the two provisional spring banks by pad centre, not by visual proximity.
for group, tag in [("radio", "radioPort"), ("driver", "displayPort")]:
    pins = []
    targets = [
        pad
        for pad in interfaces["host"]
        if (pad.CenterOfMass.y < 0) == (group == "driver")
    ]
    assert len(targets) == len(interfaces[group]) == 10
    for pad in interfaces[group]:
        x, y, _ = pad.CenterOfMass
        (match,) = [
            p
            for p in targets
            if (p.CenterOfMass.x - x) ** 2 + (p.CenterOfMass.y - y) ** 2 < 1e-8
        ]
        z = match.BoundBox.ZMax
        pins.extend(
            [
                cylinder(0.3, 0.85, V(x, y, z)),
                cylinder(0.52, pad.BoundBox.ZMin - z - 0.85, V(x, y, z + 0.85)),
            ]
        )
    housing = box(
        13,
        4.4,
        1.5,
        V(
            (-20 if group == "radio" else 20) - 6.5,
            (-10 if group == "driver" else 10) - 2.2,
            carrier_z - 1.7,
        ),
    )
    part(tag + "Pins", compound(pins), tag, "brass")
    part(tag + "Housing", housing.cut(compound(pins)), tag, "epoxy")

# Opposed edge clips bridge the two laminates independently of the springs.
# Slide outwards after withdrawing the stack. Spring force, material and flex
# during installation are not established by the zero-load geometry.
radio = doc.mountedLaminate.Shape.BoundBox
host = doc.board.Shape.BoundBox
for sign, name in [(-1, "Front"), (1, "Rear")]:
    edge = abs(radio.YMin) if sign < 0 else radio.YMax
    clips = []
    for x in (-20.25, -12.55):

        def ledge(y, end, z, top, x=x, sign=sign):
            return box(1.45, end - y, top - z, V(x - 0.725, y if sign > 0 else -end, z))

        # Clear the spring housing and top lands; keep the underside lip above
        # the battery shoulder at z=80. The inner shelf sets the working gap.
        toe = 12.28 if sign > 0 and x < -13.5 else edge - 0.85
        clip = (
            ledge(14, 14.55, 80.4, host.ZMax)
            .multiFuse(
                [
                    ledge(12.85, 14.55, 80.4, host.ZMin),
                    # Step in below the crown roll, not at the top of the PCB.
                    ledge(12.85, 14.55, host.ZMax, 83.5),
                    ledge(12.85, 13.5, 83.5, carrier_z - 0.45),
                    ledge(toe, 13.5, carrier_z - 0.45, carrier_z),
                    ledge(edge, 13.5, carrier_z, radio.ZMax + 0.65),
                    ledge(edge - 0.4, 13.5, radio.ZMax + 0.1, radio.ZMax + 0.65),
                ]
            )
            .removeSplitter()
        )
        assert len(clip.Solids) == 1
        clips.append(clip)
    part("radioClip" + name, compound(clips), "radioClips", "dark")

# Socket position comes from the supplier STEP, not a decorative endpoint.
if len(rf_sockets) != 1:
    raise ValueError("Expected exactly one Core126X U.FL socket for the pigtail")
socket_bounds = rf_sockets[0]
centre = socket_bounds.Center
plug_z = socket_bounds.ZMax
plug = part(
    "uflPlug", cylinder(1.23, 1.68, V(centre.x, centre.y, plug_z)), "coax", "nickel"
)
# Side exits avoid a pair of very tight vertical bends on the longer A2 run.
heel = part("jackHeel", cylinder(1.05, 1.1, V(-22, 0, 90.9)), "jack", "nickel")
wire_start = V(centre.x, centre.y, plug_z + 1.18)
wire_end = V(-22, 0, 91.45)
run = V(wire_end.x - wire_start.x, wire_end.y - wire_start.y, 0)
curve = Part.BezierCurve()
curve.setPoles([wire_start, wire_start + run / 3, wire_end - run / 3, wire_end])
path_wire = Part.Wire([curve.toShape()])
section = Part.Wire([Part.makeCircle(0.47, wire_start, run)])
wire = path_wire.makePipeShell([section], True, False).cut(plug).cut(heel)
part("pigtail", wire, "coax", "rubber")


# Continuous bottom withdrawal: each box contains the part at every height
# down to the open end. Split the clips at the step to bound the crown closely.
def sweep_clearance(shape):
    bounds = shape.BoundBox
    sweep = box(
        bounds.XLength, bounds.YLength, bounds.ZMax + 1, V(bounds.XMin, bounds.YMin, -1)
    )
    if sweep.common(barrel).Volume > 1e-6:
        raise ValueError("Radio withdrawal blocked: " + str(bounds))
    return sweep.distToShape(barrel)[0]


travel = [
    doc.mountedLaminate.Shape,
    doc.mountedPads.Shape,
    doc.mountedSilkscreen.Shape,
    doc.installedRadio.Shape,
    doc.radioPortPins.Shape,
    doc.radioPortHousing.Shape,
]
for pair in (doc.radioClipFront, doc.radioClipRear):
    for clip in pair.Shape.Solids:
        for z in (73.5, 83.5):
            travel.append(clip.common(box(40, 40, 10, V(-35, -20, z))))
clearance = min(map(sweep_clearance, travel))
assert clearance >= 0.3, clearance
print("A2 swept clearance to shell (mm):", clearance)
# The plug is lifted before extraction. The installed cable is an envelope,
# not a flex or tool-access model. Report the lift clearance independently.
lift = cylinder(1.23, 1.68 + 0.8, V(centre.x, centre.y, plug_z))
assert lift.common(barrel).Volume < 1e-6
print(
    "Plug lift to shell / coax to shell (mm):",
    lift.distToShape(barrel)[0],
    wire.distToShape(barrel)[0],
)
# Bound only the S31 laminate, centred on provisional J5 at its 0.8 mm gap.
# The inverted USB and package reliefs remain an independent host problem.
reserve = box(28, 18, 1, V(-8.8 - 14, -3.5 - 9, host.ZMax + 0.8))
for obj in doc.Objects:
    if obj.Assembly in ("lora", "radioClips", "radioPort"):
        assert obj.Shape.common(reserve).Volume < 1e-6, obj.MeshName

# J4 opens only once the stack is out of the shell. Test the proposed
# retainer at five-degree stations and bound the vertical card lift.
axis = doc.sdHinge.Shape.BoundBox.Center
for angle in range(0, 106, 5):
    cover = doc.sdRetainer.Shape.copy()
    cover.rotate(axis, V(0, 1, 0), -angle)
    for obj in [
        doc.sdCard,
        doc.sdSocket,
        doc.sdHinge,
        doc.components,
        doc.displayPortHousing,
    ]:
        assert cover.common(obj.Shape).Volume < 1e-6, (angle, obj.MeshName)
card = doc.sdCard.Shape.BoundBox
lift_card = box(card.XLength, card.YLength, 21, V(card.XMin, card.YMin, card.ZMin))
assert lift_card.common(cover).Volume < 1e-6
assert lift_card.common(doc.components.Shape).Volume < 1e-6
# All eight spring tips must land on the underside of the seated card.
for pad in doc.sdFingers.Shape.Solids:
    assert pad.distToShape(doc.sdSprings.Shape)[0] < 1e-6
print("J4 hinge study (mm):", axis)

# Check installed groups; contact-tail and wire envelopes intentionally require a
# joint design (overlap in the original rail study). Report, never claim clearance.
installed = [o for o in doc.Objects if not o.BoardStudy]
for i, obj in enumerate(installed):
    for other in installed[:i]:
        if obj.Assembly == other.Assembly or not obj.Shape.BoundBox.intersect(
            other.Shape.BoundBox
        ):
            continue
        volume = sum(s.Volume for s in obj.Shape.common(other.Shape).Solids)
        if volume > 1e-5:
            print("Interference (mm³):", obj.MeshName, other.MeshName, volume)
            if {obj.Assembly, other.Assembly} & {
                "lora",
                "radioPort",
                "radioClips",
                "coax",
                "jack",
            }:
                raise ValueError("RF assembly collision")

doc.recompute()
path = HERE / "Workbench.FCStd"
doc.saveAs(str(path))
count = len(doc.Objects)
App.closeDocument(doc.Name)
saved = App.openDocument(str(path))
assert len(saved.Objects) == count and all(o.Shape.isValid() for o in saved.Objects)
print(path, count, "validated reference objects")
