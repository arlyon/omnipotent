"""Emit the editable KiCad coupon. Coordinates local to the host drill origin."""
from pathlib import Path
from shell import spacer

lines = ['''(kicad_pcb (version 20221018) (generator blank1u)
(general (thickness 1.6)) (paper "A4")
(layers (0 "F.Cu" signal) (31 "B.Cu" signal)
(36 "B.SilkS" user "b.silkscreen") (37 "F.SilkS" user "f.silkscreen")
(38 "B.Mask" user) (39 "F.Mask" user) (44 "Edge.Cuts" user))
(setup (aux_axis_origin 100 100)
(stackup (layer "F.SilkS" (type "Top Silk Screen"))
(layer "F.Mask" (type "Top Solder Mask") (color "Black") (thickness 0.01))
(layer "F.Cu" (type "copper") (thickness 0.035))
(layer "dielectric 1" (type "core") (thickness 1.53) (material "FR4"))
(layer "B.Cu" (type "copper") (thickness 0.035))
(layer "B.Mask" (type "Bottom Solder Mask") (color "Black") (thickness 0.01))
(layer "B.SilkS" (type "Bottom Silk Screen")) (copper_finish "ENIG")))
''']
emit = lines.append


def xy(x, y):
    return f"{100+x:.3f} {100+y:.3f}"


def stroke(a, b, layer="F.SilkS", width=.16):
    emit(f'(gr_line (start {xy(*a)}) (end {xy(*b)}) (layer "{layer}") (width {width}))')


def label(value, x, y, size=.8, side="F"):
    mirror = "mirror" if side == "B" else ""
    emit(f'(gr_text "{value}" (at {xy(x,y)}) (layer "{side}.SilkS") '
         f'(effects (font (size {size} {size}) (thickness {size*.16:.3f})) '
         f'(justify {mirror})))')


# Use the same perimeter as the STEP assembly, including both rail slots.
def drawing_point(edge, fraction):
    point = edge.positionAt(fraction)
    return xy(point.x, -point.y)


for edge in spacer().faces(">Z").val().outerWire().Edges():
    start, mid, end = [drawing_point(edge, u) for u in (0, .5, 1)]
    kind = "line" if edge.geomType() == "LINE" else "arc"
    via = "" if kind == "line" else f"(mid {mid})"
    emit(f'(gr_{kind} (start {start}) {via} (end {end}) (layer "Edge.Cuts") (width .05))')
# Keep the axial SMA path clear through every spacer.
emit(f'(gr_circle (center 71 100) (end 76.5 100) (layer "Edge.Cuts") (width .05))')
for n in range(1, 41):
    emit(f'(net {n} "BUS{n:02}")')


def footprint(ref, value):
    emit(f'(footprint "{value}" (layer "F.Cu") (at 100 100)')
    for kind, text in [('reference', ref), ('value', value)]:
        emit(f'(fp_text {kind} "{text}" (at 0 0) (layer "F.SilkS") hide '
             '(effects (font (size 1 1) (thickness .15))))')


for ref, rows in [('J1', (-8,-6)), ('J2', (-10,-4))]:
    footprint(ref, "Stack_2mm" if ref == 'J1' else "Breakout")
    for i in range(40):
        x, y = (i//2)*2-19, rows[i%2]
        shape = "rect" if not i else "circle"
        emit(f'(pad "{i+1}" thru_hole {shape} (at {x} {y}) (size 1.4 1.4) '
             f'(drill 0.8) (layers "*.Cu" "*.Mask") (net {i+1} "BUS{i+1:02}"))')
    emit(")")

for i in range(40):
    x, y = (i//2)*2-19, (-8,-6)[i%2]
    emit(f'(segment (start {xy(x,y)}) (end {xy(x,(-10,-4)[i%2])}) '
         f'(width 0.3) (layer "F.Cu") (net {i+1}))')

footprint("X1", "Patch_18x5")
for row in range(5):
    for col in range(18):
        emit(f'(pad "{chr(65+row)}{col+1}" thru_hole circle '
             f'(at {(col-8.5)*2.54:.2f} {row*2.54:.2f}) (size 1.7 1.7) '
             '(drill 1) (layers "*.Cu" "*.Mask"))')
emit(")")
for side in ("F", "B"):
    for i in range(40):
        label(f"{i+1:02}", (i//2)*2-19, (-11.8,-2.35)[i%2], .8, side)
    for i in range(5):
        label(chr(65+i), 23.4, i*2.54, .8, side)
    for i in range(18):
        label(i+1, (i-8.5)*2.54, 12.15, .8, side)
    label("BLANK", 28, -6.7, 1.2, side)
    label("01U", 29, -3.9, 1, side)
    label("OMNI", 29, 2, 1.35, side)
    label("A0", 29, 4.6, .9, side)
    label("SMA", -29, 7.5, .9, side)
    label("1", -21.3, -8, 1, side)
    for y in (-9, -5):
        stroke((-20,y), (20,y), side+".SilkS")
    for i in range(4):
        stroke((26+i*1.55,-1.6), (27+i*1.55,-.3), side+".SilkS", .6)
emit(")")
Path(__file__).with_name("blank-1u.kicad_pcb").write_text("\n".join(lines)+"\n")
