"""Round 9 mechanical screening, mm. Run with system Python and a new output directory."""
import json
import subprocess
import sys
from importlib import import_module
from pathlib import Path

sys.path.append('/usr/lib64/freecad/lib64')
App = import_module('FreeCAD')
Part = import_module('Part')

V = App.Vector
CAD = Path(__file__).resolve().parents[1]
ROOT = CAD.parents[1]
SLED = CAD / 'battery-sled'
try:
    P = json.loads((SLED / 'parameters.json').read_text())
except (OSError, ValueError) as error:
    raise SystemExit(f'Cannot load sled dimensions: {error}') from error
OUT = Path(sys.argv[1]).resolve()
OUT.mkdir(parents=True, exist_ok=False)
Z = V(0, 0, 1)
EPS = 1e-5


def box(x, y, z, w, d, h):
    return Part.makeBox(w, d, h, V(x, y, z))


def compound(parts):
    return Part.makeCompound(list(parts))


def capsule(r, z, h):
    return box(-22.6, -r, z, 45.2, 2*r, h).multiFuse([
        Part.makeCylinder(r, h, V(x, 0, z)) for x in (-22.6, 22.6)]).removeSplitter()


def compressed_ring(radius, cord, depth, top, straight=0.0):
    # Seated envelope: approximate incompressible rubber by an equal-area ellipse.
    profile = Part.Ellipse(V(radius, 0, top-depth/2), cord**2/(2*depth), depth/2)
    section = Part.Face(Part.Wire(profile.toShape()))
    section.rotate(V(0, 0, top-depth/2), V(1, 0, 0), 90)
    if not straight:
        return section.revolve(V(), Z, 360)
    ends = section.revolve(V(), Z, 180)
    ends.rotate(V(), Z, -90)
    half = ends.translated(V(straight/2, 0, 0))
    side = section.rotated(V(), Z, 90).translated(V(-straight/2, 0, 0))
    half = half.fuse(side.extrude(V(straight, 0, 0)))
    return half.fuse(half.rotated(V(), Z, 180))


def board(name):
    path = OUT / (name + '.step')
    subprocess.run(['kicad-cli', 'pcb', 'export', 'step', '--drill-origin', '--subst-models',
                    '-o', str(path), str(ROOT / 'hardware' / name / (name+'.kicad_pcb'))], check=True)
    # Study in drawing coordinates (+Y toward wires); never export mirrored parts for fab.
    solids = sorted(Part.read(str(path)).Solids, key=lambda s: -s.Volume)
    return [s.mirror(V(), V(0, 1, 0)) for s in (solids[0], compound(solids[1:]))]


def place(shape, x, angle):
    shape.rotate(V(), Z, angle)
    shape.translate(V(x, 0, 0))
    return shape


def layout(kind):
    for sign, width in [(-1, 5), (1, 6.5)]:
        angle = {'A': 0, 'B': 45, 'C': 90}[kind]
        # Stagger the screws across the cap. The front key must miss the lid bores.
        if sign < 0:
            angle = 245 if kind == 'B' else 180-angle
        yield sign * (11.3 if kind == 'C' else 22.6), angle, width


def guides(kind, gap=0.0, bottom=0, height=83):
    return compound(place(box(12.65-gap, -w/2-gap, bottom, 3.15+gap, w+2*gap, height), x, a)
                    for x, a, w in layout(kind))


def overlaps(a, b):
    return round(sum(s.Volume for s in a.common(b).Solids), 5)


shell = App.openDocument(str(CAD / 'shell/studies/Round9.FCStd')).Shell.Shape.copy()
holder = App.openDocument(str(SLED / 'generated/21700-pogo-holder.FCStd'))


def sled(name):
    s = holder.getObject(name).Shape.copy()
    s.translate(V(-22.6, 0, 0))
    return s


frame = sled('RearFrame')
lid = sled('SidePanel')
services = compound(sled(n) for n in ['WireCover1', 'WireCover2', 'TopKeeper', 'BottomKeeper'] +
                    [o.Name for o in holder.Objects if o.Name.startswith(('Wire0', 'Wire1', 'PinCarrier', 'TargetCarrier'))])
# Preserve the actual side-panel pilot and clearance volumes, even though CAD holes are empty.
pilots = compound(Part.makeCylinder(.8, 5, V(x, 0, z), V(0, 1, 0))
                  for x in (-35.3, 35.3) for z in (18, 62))
bores = compound(Part.makeCylinder(1.15, 15, V(x, -15, z), V(0, 1, 0))
                 for x in (-35.3, 35.3) for z in (18, 62))
liners = compound(Part.makeCylinder(10.8, 74, V(x, 0, 3)) for x in (-22.6, 0, 22.6))
boards = {name: board(name) for name in ('mainboard', 'power-base')}
report = {}
doc = App.newDocument('RailStudy')


def show(name, shape):
    assert shape.isValid() and shape.Solids, name
    doc.addObject('Part::Feature', name).Shape = shape


for kind in 'ABC':
    tool = guides(kind, .25, -6, 100)
    result = report[kind] = {'pilot_overlap_mm3': overlaps(tool, pilots),
                             'services_overlap_mm3': overlaps(tool, services),
                             'liner_gap_mm': round(tool.distToShape(liners)[0], 3)}
    for name, (pcb, parts) in boards.items():
        result[name] = {'notch_area_mm2': round(overlaps(pcb, tool)/pcb.BoundBox.ZLength, 2),
                        'component_overlap_mm3': overlaps(parts, tool)}
    if kind != 'B':
        show(kind+'RejectedRails', guides(kind))
        continue
    assert not result['pilot_overlap_mm3'] and not result['services_overlap_mm3']
    result['lid_bore_gap_mm'] = round(tool.distToShape(bores)[0], 3)
    assert result['lid_bore_gap_mm'] > 1.5
    assert result['liner_gap_mm'] >= 1.5
    # End shoulders bypass the PCB and plungers. Long-edge stops cut peripheral pads.
    stops = compound(box(x, -5.5, 80, 4, 11, 5) for x in (-37.9, 33.9))
    relief = compound(box(x, -5.75, -6, 4.5, 11.5, 100) for x in (-38.15, 33.65))
    cuts = tool.fuse(relief)
    rails = guides(kind)
    seat_z = 81 + boards['mainboard'][0].BoundBox.ZLength
    seats = compound(box(x-1.5, y, seat_z, 3, 2.7, 2) for x in (-16.5, 16.5) for y in (-15.6, 12.9))
    body = shell.multiFuse(rails.Solids + stops.Solids + seats.Solids)
    # 3.4 OD x 5 insert envelope, not a pilot drill specification.
    # Shift the axes inward to leave a continuous face seal outside both inserts.
    axis = 14.65
    sockets = compound(place(Part.makeCylinder(1.7, 5, V(axis, 0, 0)), x, a) for x, a, w in layout(kind))
    assert abs(overlaps(body, sockets)-sockets.Volume) < EPS
    body = body.cut(sockets)
    assert len(body.Solids) == 1
    show('BBarrel', body)
    show('InsertEnvelopes', sockets)
    for label, s in [('Cradle', frame), ('Panel', lid)]:
        part = s.cut(tool)
        assert len(part.Solids) == 1 and not overlaps(body, part)
        show(label, part)
    show('Services', services)
    show('DummyCells', compound(sled('Cell'+str(i)) for i in range(1, 4)))
    assert not overlaps(body, services)
    swept = capsule(14.5, -1, 81).cut(tool)
    assert not overlaps(body, swept)
    reverse = swept.copy()
    reverse.rotate(V(), Z, 180)
    assert overlaps(rails, reverse) > 0
    result['stop_area_mm2'] = round(overlaps(compound([frame, lid]), stops.translated(V(0, 0, -.1)))/.1, 2)
    assert result['stop_area_mm2'] > 60
    for name, (pcb, parts) in boards.items():
        blank = pcb.cut(cuts)
        assert len(blank.Solids) == 1
        result[name]['total_area_removed_mm2'] = round((pcb.Volume-blank.Volume)/pcb.BoundBox.ZLength, 2)
        result[name]['component_in_relief_mm3'] = overlaps(cuts, parts)
        copper = OUT / (name+'-copper.step')
        subprocess.run(['kicad-cli', 'pcb', 'export', 'step', '--drill-origin', '--no-board-body',
                        '--no-components', '--include-tracks', '--include-inner-copper', '--include-pads',
                        '-o', str(copper), str(ROOT / 'hardware' / name / (name+'.kicad_pcb'))], check=True)
        metal = Part.read(str(copper)).mirror(V(), V(0, 1, 0))
        local = [s for s in metal.Solids if any(s.BoundBox.intersect(c.BoundBox) for c in cuts.Solids)]
        result[name]['cut_copper_solids_excluding_zones'] = sum(overlaps(cuts, s) > 0 for s in local)
        assert not result[name]['cut_copper_solids_excluding_zones']
        if name == 'mainboard':
            assert not result[name]['component_in_relief_mm3']
            assert not overlaps(body, capsule(14, -1, 82+pcb.BoundBox.ZLength).cut(cuts))
            for label, s in [('Host', blank), ('HostParts', parts)]:
                s.translate(V(0, 0, 81))
                assert not overlaps(body, s)
                show(label, s)
        else:
            result['usb_base_outside_bore_mm3'] = round(parts.cut(capsule(15, -6, 12)).Volume, 3)
    cap = capsule(17.8, -5, 5)
    cap = cap.makeFillet(3.6, [e for e in cap.Edges if e.BoundBox.ZMax < -4.99])
    centres = [s.CenterOfMass for s in sockets.Solids]

    def posts(radius, bottom, height):
        return compound(Part.makeCylinder(radius, height, V(p.x, p.y, bottom)) for p in centres)

    # Blend the straight screw lands into the rolled underside before boring them.
    cap = cap.multiFuse(posts(2.8, -5, 4).Solids).removeSplitter()
    roots = [e for e in cap.Edges if isinstance(e.Curve, Part.BSplineCurve)]
    cap = cap.makeFillet(0.6, roots)
    cap = cap.cut(posts(1.4, -5.5, 6)).cut(posts(2.45, -5.5, 1.7))
    groove = capsule(17.55, -.64, .74).cut(capsule(16.45, -.7, 1))
    face_seal = compressed_ring(17, .8, .64, 0, 45.2)
    # Both penetrations are inside the perimeter: seal under each flat head.
    glands = posts(2.15, -3.9, .5).cut(posts(1.5, -4, 1))
    washer = compressed_ring(1.825, .5, .4, -3.4)
    washers = compound(washer.translated(V(p.x, p.y, 0)) for p in centres)
    cap = cap.cut(groove).cut(glands)
    assert len(face_seal.Solids) == 1 and not overlaps(cap, face_seal)
    assert not overlaps(cap, washers) and not overlaps(body, face_seal)
    assert face_seal.distToShape(sockets)[0] > .14
    assert not overlaps(groove, posts(1.4, -1, 2))
    # Check the contact footprint against the actual shell, including the inserts.
    footprint = capsule(17.5, 0, .01).cut(capsule(16.5, -.1, 1))
    assert footprint.cut(body).Volume < EPS
    assert len(washers.Solids) == 2 and not overlaps(washers, posts(1.4, -4, 1))
    show('FaceSeal', face_seal)
    show('ScrewSeals', washers)
    pads = compound(box(x-3, y, -1.5, 6, 2.5, 1.5) for x in (-22.6, 22.6) for y in (-14, 11.5))
    # Recess only inside the guides: keep a rigid screw land around each insert.
    # The frame can retreat 0.20 before the cap catches it, not a full pin stroke.
    pocket = capsule(14.8, -.2, .3).cut(guides(kind, .1, -1, 2))
    cap = cap.cut(pocket).cut(pads)
    assert not overlaps(cap, body) and cap.isValid() and len(cap.Solids) == 1
    lowered = frame.cut(tool).translated(V(0, 0, -.2))
    assert not overlaps(cap, lowered)
    assert overlaps(cap, lowered.translated(V(0, 0, -.01))) > 0
    assert abs(overlaps(frame, pads.translated(V(0, 0, .1))) - 6) < EPS
    result['nominal_reverse_travel_mm'] = .2
    show('Cap', cap)
    show('SeatedPads', pads)
    assert not overlaps(pads, sockets)
    # Model only the pin tip at working length; leave CAD sources unchanged.
    for i in ('00', '01', '10', '11'):
        pin = sled('Pogo'+i)
        travel = pin.BoundBox.ZMax - 81
        assert abs(travel-P['pogo_compression']) < EPS
        show('Pin'+i, pin.cut(box(-20, 0, 81, 40, 15, 2)))
    result['remaining_stroke_mm'] = round(P['pogo_max_stroke']-travel, 4)
    result['compression_at_reverse_stop_mm'] = round(travel-.2, 4)
    assert 0 < travel-.2 < travel < P['pogo_max_stroke']

# Hide rejected overlays by default; enable them individually to compare.
for label in ('ARejectedRails', 'CRejectedRails'):
    doc.getObject(label).Visibility = False
assert report['A']['pilot_overlap_mm3'] and report['C']['services_overlap_mm3']
doc.recompute()
path = OUT / 'RailStudy.FCStd'
doc.saveAs(str(path))
App.closeDocument(doc.Name)
reopened = App.openDocument(str(path))
assert all(o.Shape.isValid() for o in reopened.Objects)
# Section the saved solids rather than drawing an idealised profile.
svg = ['<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 900 840" width="900" height="840">',
       '<rect width="100%" height="100%" fill="#faf9f4"/>']
for row, (z, title, names) in enumerate([
    (40, '01    Cartridge   /   diagonal guides and dummy cells', ['Cradle', 'Panel', 'DummyCells']),
    (81.4, '02    Head   /   end stops bypass the board', ['Host']),
]):
    top = 34 + row*418
    svg.append(f'<text x="42" y="{top}" font-family="sans-serif" font-size="21">{title}</text>')
    svg.append(f'<g transform="translate(450 {top+195}) scale(10 -10)">')
    for label, color in zip(['BBarrel']+names, ['#213b49', '#1a9982', '#69b9a3', '#dfaa56'], strict=False):
        shape = reopened.getObject(label).Shape
        paths = []
        for wire in shape.slice(Z, z):
            points = wire.discretize(Deflection=.015)
            paths.append('M'+' L'.join(f'{v.x:.3f},{v.y:.3f}' for v in points)+' Z')
        assert paths, label
        svg.append(f'<path fill="{color}" fill-rule="evenodd" d="{" ".join(paths)}"/>')
    svg.append('</g>')
(OUT / 'sections.svg').write_text('\n'.join(svg+['</svg>']))
text = json.dumps(report, indent=2)
(OUT / 'measurements.json').write_text(text+'\n')
print(text)
