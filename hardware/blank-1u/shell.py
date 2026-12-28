"""Bottom-loading capsule. All coordinates in mm, Z=0 at the sled heel."""
import argparse
import json
from math import radians, tan
from pathlib import Path

import cadquery as cq
from rails import guides, relief

sled = json.loads((Path(__file__).resolve().parents[2] /
                   "docs/cad/battery-sled/parameters.json").read_text())
pitch = sled["cell_pitch"]
wall = 2.4
heel = 7
pcb_r = 14
pcb_t = 1.6


def capsule(r, z):
    return cq.Workplane("XY", origin=(0, 0, z)).slot2D(2 * (pitch + r), 2 * r)


def taper(bottom, top, radius, slope):
    wires = [capsule(radius + (top-z)*slope, z).val() for z in (bottom, top)]
    return cq.Workplane(obj=cq.Solid.makeLoft(wires, ruled=True))


def spacer():
    return (capsule(pcb_r, 0).extrude(pcb_t).cut(relief(pitch, pcb_t))
            .cut(cq.Workplane("XY").center(-29, 0).circle(5.5).extrude(pcb_t)))


def rim(height):
    # Leave a continuous web inside both rail notches.
    return (capsule(14.4, 0).extrude(height).edges(">Z").chamfer(.85)
            .cut(capsule(11.4, -1).extrude(height+2))
            .cut(relief(pitch, height))
            .cut(cq.Workplane("XY").center(-29, 0).circle(5.5).extrude(height)))


def build(slots=2, packs=1, unit=6, draft=1, gap=0.5):
    if slots < 0 or packs < 1 or unit < 4 or not 0 <= draft <= 3 or gap < 0.2:
        raise ValueError("Check slot count, pack count, pitch, draft and clearance")
    slope = tan(radians(draft))
    stack = packs * 80
    top = stack + 16 + slots * unit
    bore = sled["outer_radius"] + gap
    mouth = bore + (top+heel)*slope
    # Matched crown radii preserve wall thickness around the turn.
    core = taper(-heel-1, top, bore, slope).edges(">Z").fillet(1)
    outside = taper(-heel, top+wall, bore+wall+wall*slope, slope)
    cuts = relief(pitch, top)
    ribs = guides(pitch, -heel-1, top+1, mouth+wall)
    blank = outside.edges(">Z").fillet(1+wall).cut(core.cut(ribs))

    # Secondary operations, so the mould has a single axial draw.
    window = (cq.Workplane("XY").box(50, 2*mouth, 50*128/296)
              .edges("|Y").fillet(2).translate((2, -mouth, stack-17)))
    sma = cq.Workplane("XY", origin=(-29, 0, top-1)).circle(3.35).extrude(wall+2)
    pins = (cq.Workplane("XZ").pushPoints([(-18, -3.5), (18, -3.5)])
            .circle(1.15).extrude(mouth+wall+1, both=True))
    shell = blank.cut(window).cut(sma).cut(pins)

    # Slip-in rim and two removable transverse pins below the battery plane.
    lip = capsule(mouth+wall, -heel-wall).extrude(wall).edges("<Z").fillet(1.5)
    plug = taper(-heel, 0, mouth-heel*slope-0.35, slope)
    cap = lip.union(plug).cut(capsule(mouth-3.5, -heel).extrude(heel+1)).cut(pins).cut(cuts)

    parts = dict(blank=blank, shell=shell, cap=cap, riser1=rim(unit-pcb_t),
                 riser2=rim(2*unit-pcb_t))
    for name, part in parts.items():
        assert len(part.solids().vals()) == 1 and part.val().isValid(), name
    assert shell.intersect(cap).val().Volume() < 1e-6
    sweep = capsule(sled["outer_radius"], -heel).extrude(stack+heel).cut(cuts)
    assert blank.intersect(sweep).val().Volume() < 1e-6
    assembly = cq.Assembly()
    for name, part, color in [('shell', shell, 'gold'), ('cap', cap, 'black'),
                              ('sled_envelope', capsule(sled['outer_radius'], 0)
                               .extrude(stack).cut(cuts), 'gray'),
                              ('host_envelope', capsule(pcb_r, stack+1)
                               .extrude(pcb_t).cut(cuts), 'green')]:
        assembly.add(part, name=name, color=cq.Color(color))
    for i in range(slots):
        z = stack+16+i*unit
        board = spacer().translate((0, 0, z))
        ring = parts["riser1"].translate((0, 0, z+pcb_t))
        assert blank.intersect(ring).val().Volume() < 1e-6
        assembly.add(ring, name=f"rim_{i+1}", color=cq.Color("orange"))
        assert board.intersect(sma.translate((0, 0, -unit*(slots-i)+1))).val().Volume() < 1e-6
        assert blank.intersect(board).val().Volume() < 1e-6
        assembly.add(board, name=f"slot_{i+1}", color=cq.Color('black'))
    return parts, assembly


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    for name, default in dict(slots=2, packs=1, unit=6., draft=1., gap=.5).items():
        parser.add_argument("--"+name, type=type(default), default=default)
    args = vars(parser.parse_args())
    out = args.pop("output")
    parts, assembly = build(**args)
    out.mkdir(parents=True, exist_ok=True)
    for name, part in parts.items():
        for ext in ("step", "stl"):
            cq.exporters.export(part, str(out / f"{name}.{ext}"), tolerance=.02)
    assembly.export(str(out / "fit.step"))
