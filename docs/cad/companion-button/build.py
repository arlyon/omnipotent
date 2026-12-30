"""FreeCAD fit study, millimetres. Run with /usr/bin/python3 build.py."""
import itertools
import json
import math
from pathlib import Path
import sys

sys.path.append('/usr/lib64/freecad/lib64')
import FreeCAD as App
import Part
import MeshPart

V = App.Vector
Z = V(0, 0, 1)
OUT = Path(__file__).resolve().parent / 'generated'
OUT.mkdir(exist_ok=True)
doc = App.newDocument('Companion')
parts = {}
cream, red, dark = 'f3eddc', 'ea3822', '303538'
metal, gold, green = 'a8b2bc', 'e6ae45', '185650'
cell_r, cell_h = 6.25, 2.0
mag_r, mag_h = 3.0, 2.0
pitch, major, root = 1.1, 8.03, 7.54
bore = cell_r + .5


def cylinder(r, low, high):
    return Part.makeCylinder(r, high-low, V(0, 0, low))


def box(x, y, z, dx, dy, dz):
    return Part.makeBox(dx, dy, dz, V(x, y, z))


def turned(points):
    wire = Part.makePolygon([V(r, 0, z) for r, z in points + points[:1]])
    return Part.Face(wire).revolve(V(), Z, 360)


def add(name, shape, color, lift=0):
    assert shape.isValid() and len(shape.Solids) == 1 and shape.Volume > 0, name
    obj = doc.addObject('Part::Feature', name)
    obj.Shape = shape
    obj.addProperty('App::PropertyString', 'Finish').Finish = color
    parts[name] = (shape, color, lift)


def thread(clearance):
    # Matched helical sweeps, extended at the female entrance for unscrewing.
    start = 3.55 - (pitch if clearance else 0)
    end = 5.28 + (.10 if clearance else 0)
    path = Part.makeHelix(pitch, end-start, root)
    path.translate(V(0, 0, start))
    profile = [(root-.1, -.36), (major, -.10), (major, .10), (root-.1, .36)]
    section = [V(r+clearance*.5, 0, start+z+math.copysign(clearance*.5, z))
               for r, z in profile]
    return Part.Wire(path.Edges).makePipeShell([Part.makePolygon(section+section[:1])], True, True)


# Cap, tool recesses and sealed-in magnet. No exposed magnet at cell replacement.
cap = turned([(0, 0), (10.45, 0), (10.45, 2.95), (10.3, 3.1),
              (root, 3.1), (root, 5.7), (bore, 5.7), (bore, 3.1), (0, 3.1)])
cap = cap.makeFillet(1.35, [e for e in cap.Edges if e.BoundBox.ZMax < .01])
cap = cap.cut(cylinder(mag_r+.12, .55, 3.2)).fuse(thread(0))
for x in (-6, 6):
    cap = cap.cut(Part.makeCylinder(.9, 1, V(x, 0, -.1)))
# Face seal in a rectangular gland; model the installed section, not free rubber.
cap = cap.cut(cylinder(9.26, 2.48, 3.2).cut(cylinder(8.24, 2.4, 3.3)))
add('Cap', cap, cream, -14)
add('Seal', turned([(8.32, 2.48), (9.18, 2.48), (9.18, 3.1), (8.32, 3.1)]), dark, -13)
add('Magnet', cylinder(mag_r, .55, .55+mag_h), metal, -11)
add('BondedCover', cylinder(mag_r+.1, 2.6, 3.1), cream, -9)
add('CellSupport', cylinder(5.9, 3.1, 3.45), dark, -7)
add('CR1220', cylinder(cell_r, 3.45, 3.45+cell_h), metal, -4)

# Intersect two silhouettes: the plan blends tangentially into the battery
# drum; the side stays straight before turning up into a rounded return.
tip_y, tip_z = 29, 15.5
half_width = 3.3
shoulder = 10.5 / math.sqrt(2)


def side(y, z):
    return V(-10, y, z)


def curve(*points):
    edge = Part.BezierCurve()
    edge.setPoles([side(*point) for point in points])
    return edge.toShape()


def flank(sign):
    edge = Part.BezierCurve()
    edge.setPoles([V(sign*x, y, 0) for x,y in [(shoulder, shoulder),
                   (shoulder-3.1, shoulder+3.1), (half_width, 13), (half_width, 15)]])
    return edge.toShape()


outline = Part.Wire([flank(1), Part.makeLine(V(half_width,15,0), V(half_width,35,0)),
                     Part.makeLine(V(half_width,35,0), V(-half_width,35,0)),
                     Part.makeLine(V(-half_width,35,0), V(-half_width,15,0)), flank(-1),
                     Part.makeLine(V(-shoulder,shoulder,0), V(shoulder,shoulder,0))])
profile = Part.Wire([
    Part.makeLine(side(6,3.1), side(17,3.1)),
    curve((17,3.1), (26,3.1), (28.8,7.9), (32,13.9)),
    Part.Arc(side(32,13.9), side(tip_y+1.6,tip_z+3), side(26,17.1)).toShape(),
    curve((26,17.1), (22.8,11.1), (22.5,8.3), (16.5,8.3)),
    Part.makeLine(side(16.5,8.3), side(6,8.3)),
    Part.makeLine(side(6,8.3), side(6,3.1))
])
hook = Part.Face(profile).extrude(V(20,0,0)).common(Part.Face(outline).extrude(V(0,0,22)))
body = cylinder(10.5,3.1,8.3).fuse(hook).removeSplitter()
# Roll the outside edge into the grip without rounding the board seating face.
body = body.makeFillet(.6, [e for e in body.Edges if e.BoundBox.YMin > 22 and e.Length > 9])
body = body.cut(cylinder(root+.14,3,6.1)).cut(cylinder(8.65,6,9)).cut(thread(.16))
# A radiused 5.6 x 2.6 mm slot follows the last straight run of the hook.
slot = box(-6, -1.5, -1.3, 12, 3, 2.6)
for y in (-1.5,1.5):
    slot = slot.fuse(Part.makeCylinder(1.3,12,V(-6,y,0),V(1,0,0)))
slot.rotate(V(),V(1,0,0),62)
slot.translate(V(0,tip_y-.65,tip_z-1.2))
body = body.cut(slot.removeSplitter())
add('Housing', body, cream)
add('PCB', cylinder(8.5, 6, 6.6), green, 3)
add('NegativeContact', cylinder(1.55, 5.45, 6), gold, 2)
add('PositiveContact', box(6.25, -.45, 4.65, .22, .9, 1.35), gold, 2)
add('RadioEnvelope', box(-1.2, 4.45, 6.6, 2.4, 2.1, .9), dark, 4)
add('AntennaReserve', box(-2.5, -7.75, 6.6, 5, 1.4, 1.15), gold, 4)
add('Dome', turned([(0, 7.15), (1, 7.10), (3, 6.6), (3.28, 6.6),
                    (3.25, 6.73), (1, 7.26), (0, 7.30)]), metal, 5)
add('Membrane', turned([(0, 7.30), (1.1, 7.30), (1.1, 8.2), (5.45, 8.2),
                        (6.15, 8.02), (6.7, 8.3), (8.1, 8.3), (8.1, 8.78),
                        (6.45, 8.78), (6, 8.59), (5.5, 9.15), (5, 9.35),
                        (1.4, 9.15), (1.25, 9.06), (0, 9.06)]), red, 8)
add('Bezel', turned([(8.25, 8.3), (10.5, 8.3), (10.25, 9.04), (9.6, 9.58),
                     (9.15, 9.7), (7, 9.7), (6.6, 9.34), (6.6, 8.78),
                     (8.25, 8.78)]), cream, 11)

# Two ends pass through the lock. Keep a straight section inside the eyelet.
points = [V(x, 12.66, 6) for x in (-3.7, 3.7)]
for sign in (1, -1):
    bend = [V(sign*x, y, 6) for x, y in [(3.7, 12.66), (6.2, 14.8), (5.5, 18),
            (2.25, 23), (1.32, 26), (1.32, 30), (1.32, 34), (2.5, 40),
            (5, 49), (5, 56)]]
    spline = Part.BSplineCurve()
    spline.interpolate(bend, InitialTangent=V(sign, 0, 0), FinalTangent=V(0, 1, 0))
    path = Part.Wire([spline.toShape()])
    circle = Part.Wire([Part.makeCircle(.9, bend[0], V(1, 0, 0))])
    tail = path.makePipeShell([circle], True, False)
    if sign == 1:
        cord = Part.makeCylinder(.9, 7.4, points[0], V(1, 0, 0))
    cord = cord.fuse(tail)
# Continuous loop (splice not modelled).
arc = Part.Arc(V(5, 56, 6), V(0, 61, 6), V(-5, 56, 6)).toShape()
end_profile = Part.Wire([Part.makeCircle(.9, V(5, 56, 6), V(0, 1, 0))])
loop = Part.Wire([arc]).makePipeShell([end_profile], True, False)
# Translate the entire cord and slider together, keeping the lock centred on the strands.
cord_offset = V(0, tip_y-12.66, tip_z-6)
add('Cord', cord.fuse(loop).translated(cord_offset), red)
lock = box(-4.15, 26, 3.45, 8.3, 8, 5.1)
lock = lock.makeFillet(1.7, lock.Edges)
for x in (-1.32, 1.32):
    lock = lock.cut(Part.makeCylinder(1.18, 10, V(x, 25, 6), V(0, 1, 0)))
add('CordLockEnvelope', lock.translated(cord_offset), dark)
add('LockPlunger', Part.makeCylinder(2.15, .85, V(0, 30, 8.55)+cord_offset), red)

# Exact nominal interference, plus axial removal through the fixed housing.
for (a, (sa, *_)), (b, (sb, *_)) in itertools.combinations(parts.items(), 2):
    if sa.BoundBox.intersect(sb.BoundBox):
        overlap = sa.common(sb).Volume
        assert abs(overlap) < 1e-5, (a, b, overlap)
assert bore > cell_r and root+.14 < major
# Rigid central actuator travel to the flat-dome envelope; rubber flex is not simulated.
assert 7.30 - 6.73 >= .25
assert 9.7 - parts['Membrane'][0].BoundBox.ZMax >= .3
# Check engagement during the first turn, not just the closed pose.
for angle in (45, 90, 180, 270, 360, 540, 720):
    moving = cap.copy()
    moving.rotate(V(), Z, -angle)
    moving.translate(V(0, 0, -pitch*angle/360))
    assert abs(moving.common(body).Volume) < 1e-5, angle
for name in ('Housing', 'PositiveContact', 'NegativeContact'):
    assert cylinder(cell_r, -1, 5.45).common(parts[name][0]).Volume < 1e-5
print('Validated', len(parts), 'solids, pairwise fit and axial cell extraction')
doc.recompute()
doc.saveAs(str(OUT/'Button.FCStd'))
Part.export(doc.Objects, str(OUT/'Button.step'))


def tessellate(shape):
    return MeshPart.meshFromShape(Shape=shape, LinearDeflection=.025, AngularDeflection=.12, Relative=False)


for name in ('Housing', 'Cap', 'Bezel', 'Membrane', 'BondedCover', 'CR1220', 'Magnet'):
    printable = tessellate(parts[name][0])
    assert printable.isSolid(), name
    printable.write(str(OUT / (name + '.stl')))


def mesh(shape):
    m = tessellate(shape)
    vertices, triangles = m.Topology
    return [list(v) for v in vertices], triangles


cut = box(-20, -21, -1, 40, 21, 15)
with (OUT/'views.json').open('w') as f:
    json.dump({n: [color, dz, mesh(s), mesh(s.cut(cut)) if s.BoundBox.YMin < 0 else None]
               for n, (s, color, dz) in parts.items()}, f)
