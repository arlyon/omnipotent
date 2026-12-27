"""Provisional J4 mechanism in the KiCad socket envelope, dimensions in mm.

The land pattern defines the contact pitch, not the hinge or latch travel. No
manufacturer STEP for the 47219-2001 is supplied with this board.
"""

from importlib import import_module


def reader(bounds):
    part = import_module("Part")
    v = import_module("FreeCAD").Vector
    assert abs(bounds.XLength - 14.5) < 1e-4 and abs(bounds.YLength - 13.6) < 1e-4
    x, y, z = bounds.Center.x, bounds.Center.y, bounds.ZMin

    def box(a, b, c, w, d, h):
        return part.makeBox(w, d, h, v(x + a, y + b, z + c))

    # The contact end points towards -X; the grip projects past the +X edge.
    # Keep the transverse pin order fixed by the J4 land pattern.
    outline = [
        (8.6, -5.5),
        (8.6, 5.5),
        (-6.4, 5.5),
        (-6.4, -3.7),
        (-5.6, -4.5),
        (1.7, -4.5),
        (2.7, -5.5),
        (4.05, -5.5),
        (4.5, -5.05),
        (5.45, -5.05),
        (5.8, -5.5),
    ]
    points = [v(x + a, y + b, z + 0.48) for a, b in outline]
    card = part.Face(part.makePolygon(points + [points[0]])).extrude(v(0, 0, 1))
    lands = []
    fingers = []
    for i in range(8):
        b = -3.205 + i * 1.1
        length = 3.8 if i in (3, 5) else 3.45
        lands.append(box(-5.85, b - 0.375, 0.48, length, 0.75, 0.035))
        fingers.append(box(-4.25, b - 0.21, 0.22, 2.6, 0.42, 0.12))
        fingers.append(box(-4.25, b - 0.21, 0.34, 0.42, 0.42, 0.14))
    pads = part.makeCompound(lands)
    base = [box(-7.25, -6.8, 0, 14.5, 13.6, 0.22)]
    rim = []
    barrels = []
    for side in (-1, 1):
        base.append(box(-6.65, side * 6.2 - 0.6, 0.22, 13.9, 1.2, 1.04))
        rim.append(box(-6.65, side * 6.5 - 0.1, 1.26, 13.55, 0.2, 0.31))
        barrels.append(
            part.makeCylinder(
                0.35, 1.2, v(x - 7.1, y + side * 6.15 - 0.6, z + 1.18), v(0, 1, 0)
            )
        )
    lid = box(-7.1, -6.6, 1.57, 14, 13.2, 0.2)
    for a in (-5.55, 1.2):
        window = box(a, -4.65, 1.5, 4.55, 9.3, 0.4)
        window = window.makeFillet(
            0.55, [edge for edge in window.Edges if edge.BoundBox.ZLength > 0.3]
        )
        lid = lid.cut(window)
    return [
        ("Socket", part.makeCompound(base), "board", "epoxy"),
        ("Springs", part.makeCompound(fingers), "board", "brass"),
        ("Hinge", part.makeCompound(barrels), "board", "steel"),
        ("Retainer", part.makeCompound([lid, *rim]), "sdLid", "steel"),
        ("Card", card.cut(pads), "sdCard", "epoxy"),
        ("Fingers", pads, "sdCard", "brass"),
    ]
