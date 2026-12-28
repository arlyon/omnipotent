"""RailStudy B in assembly coordinates, mm. PCB drawing Y is inverted."""
import cadquery as cq


def guides(pitch, bottom, top, reach, clearance=0):
    # Extend the root through the drafted bore. Clip at the exterior skin.
    pair = cq.Workplane()
    for x, angle, width in [(-pitch, 245, 5), (pitch, 45, 6.5)]:
        start = 12.65 - clearance
        rib = (cq.Workplane("XY", origin=(0, 0, bottom))
               .center((reach+start)/2, 0).rect(reach-start, width+2*clearance)
               .extrude(top-bottom).rotate((0, 0, 0), (0, 0, 1), angle)
               .translate((x, 0, 0)))
        pair = pair.add(rib.val())
    return cq.Workplane(obj=cq.Compound.makeCompound(pair.vals()))


def relief(pitch, top):
    return guides(pitch, -10, top+5, 40, .25)
