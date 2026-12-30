"""Check separate Hall activation and flat storage poses in the assembly study."""
from pathlib import Path
import sys

sys.path.append('/usr/lib64/freecad/lib64')
import FreeCAD as App
import Part
import pcbnew

V = App.Vector
here = Path(__file__).resolve().parent
assembly = App.openDocument(str(here.parent / 'assembly/Workbench.FCStd'))
key = App.openDocument(str(here / 'generated/Button.FCStd'))
board = pcbnew.LoadBoard(str(here.parents[2] / 'hardware/mainboard/mainboard.kicad_pcb'))
x, y, z = 12, 12.45, 83.01
sensor = Part.makeBox(2, 2, 1, V(x-1, y-1, z-.5))
support = Part.makeBox(2, 2, 1, V(x-1, y-1, z-1.7))
assert abs(support.common(assembly.board.Shape).Volume - 4) < 1e-6
# KiCad drawing Y runs opposite to assembly Y. Screen traces, vias and pads, not zones.
area = pcbnew.BOX2I(pcbnew.VECTOR2I_MM(100+x-1.25, 100-y-1.25), pcbnew.VECTOR2I_MM(2.5, 2.5))
for item in [*board.GetTracks(), *board.GetPads()]:
    if item.IsOnLayer(pcbnew.F_Cu):
        assert not item.HitTest(area, False), item.GetNetname()

# Cap toward +Y wall; local +Y (cord) points along -X. A side-sensitive Hall is needed.
rotation = App.Rotation(V(0, 0, 1), 90).multiply(App.Rotation(V(0, 1, 0), 90))
pose = App.Placement(V(x, 17.3, z), rotation)
for obj in key.Objects:
    obj.Placement = pose
key.recompute()
puck = Part.makeCompound([o.Shape for o in key.Objects if o.Name not in ('Cord', 'CordLockEnvelope', 'LockPlunger')])
for obj in assembly.Objects:
    if not hasattr(obj, 'Shape'):
        continue
    for solid in (sensor, puck):
        if obj.Shape.BoundBox.intersect(solid.BoundBox):
            assert abs(solid.common(obj.Shape).Volume) < 1e-6, obj.Name
print('Puck to shell: %.3f mm' % puck.distToShape(assembly.shell.Shape)[0])
print('Magnet centre to sensor centre: %.3f mm' % (key.Magnet.Shape.CenterOfMass-V(x, y, z)).Length)
print('Sensor to magnet near face (centreline): %.3f mm' % (key.Magnet.Shape.BoundBox.YMin-y))

# Right wall storage: local +Z faces out, +Y (the hook) faces down.
shell = Part.read(str(here / 'generated/DockShell.step'))
assert shell.isValid() and len(shell.Solids) == 1
landing, = [face for face in shell.Faces if abs(face.CenterOfMass.x-38.95) < .001
            and face.BoundBox.XLength < .001]
assert landing.BoundBox.YLength > 10 and landing.BoundBox.ZLength > 21
rotation = App.Rotation(V(0,0,1), -90).multiply(App.Rotation(V(1,0,0), -90))
for obj in key.Objects:
    obj.Placement = App.Placement(V(38.95,0,73), rotation)
key.recompute()
target = Part.makeCylinder(4,.35,V(37.6,0,73),V(-1,0,0))
button = Part.makeCompound([obj.Shape for obj in key.Objects])
assert abs(button.common(shell).Volume) < 1e-5
assert key.Cap.Shape.distToShape(landing)[0] < 1e-5
assert abs(target.common(shell).Volume) < 1e-5
for obj in assembly.Objects:
    if obj.Name!='shell' and hasattr(obj,'Shape') and not obj.BoardStudy:
        assert abs(target.common(obj.Shape).Volume) < 1e-5, obj.Name
wall = landing.distToShape(target)[0]
assert abs(wall-1.35) < .001
print('Landing span %.2f x %.2f mm, polymer to target %.2f mm' %
      (landing.BoundBox.YLength, landing.BoundBox.ZLength, wall))
Part.makeCompound([shell, target, button]).exportStep(str(here / 'generated/Docked.step'))
