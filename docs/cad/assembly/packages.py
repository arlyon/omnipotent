"""Extract STEP face finishes and register the supplier Core126X on the KiCad carrier."""

from hashlib import sha256
from importlib import import_module

App = import_module("FreeCAD")
Import = import_module("Import")
Part = import_module("Part")
V = App.Vector


def read_step(path):
    # Import.insert returns the XCAF per-face colours even without a GUI. Part.read
    # alone flattens the same assembly and loses those styles and parent names.
    source = App.newDocument("PackageSource")
    try:
        colours = {
            obj.Name: values for obj, values in Import.insert(str(path), source.Name)
        }
        for obj in source.Objects:
            if obj.TypeId != "Part::Feature":
                continue
            shape = obj.Shape.copy()
            shape.Placement = obj.getGlobalPlacement()
            labels = [obj.Label]
            parent = obj.getParentGeoFeatureGroup()
            while parent:
                labels.append(parent.Label)
                parent = parent.getParentGeoFeatureGroup()
            paint = colours.get(obj.Name, [])
            if len(paint) == 1:
                paint = paint * len(shape.Faces)
            if paint and len(paint) != len(shape.Faces):
                raise ValueError(f"Inconsistent STEP styles: {labels}")
            yield shape, " / ".join(reversed(labels)), paint
    finally:
        App.closeDocument(source.Name)


def finish(rgb):
    r, g, b = [round(c * 255) for c in rgb[:3]]
    if g > r and g > b and g - r > 30:
        return "lens"
    if r > 180 and r - b > 50:
        return "brass"
    if r > 190 and b > 180 and r - b > 15:
        return "seal"
    if r > 150:
        return "nickel"
    if r > b + 20:
        return "ceramic"
    return "epoxy"


def packages(path, vendor):
    result = []
    module_datums = []
    for shape, label, paint in read_step(path):
        if "_PCB" in label:
            continue
        if "Core1262" in label:
            # The local proxy carries KiCad's placement even when replaced by
            # the vendor solids. Select the laminate, not its shield envelope.
            if shape.BoundBox.ZLength < 1.1:
                module_datums.append(shape.Placement)
            continue
        if "Pogo4" in label:
            base = "brass"
        elif "microSD_Socket" in label:
            base = "steel"
        elif "Inductor" in label or "Coilcraft" in label:
            base = "ferrite"
        else:
            base = "epoxy"
        styles = []
        for rgb in paint:
            coating = finish(rgb)
            if "USB_C" in label and 0.25 < rgb[0] < 0.35:
                coating = "steel"
            styles.append(base if coating == "epoxy" else coating)
        result.append((shape, styles or [base] * len(shape.Faces), label))
    if vendor:
        if (
            sha256(vendor.read_bytes()).hexdigest()
            != "e33067b759c97e393653458358fb0251d6147fb178c0c5793576d6e97b209229"
        ):
            raise ValueError(
                "Unexpected Core126X STEP; recheck package datum and socket location"
            )
        (datum,) = module_datums
        for shape, label, paint in read_step(vendor):
            # Map the family STEP's lower-left origin and top surface to the
            # footprint centre and underside, then apply KiCad's rotation once.
            shape.rotate(V(), V(0, 0, 1), 90)
            shape.translate(V(9.5, -11, 1.12268))
            shape.Placement = datum.multiply(shape.Placement)
            if "U_FL" in label:
                styles = [finish(c) for c in paint]
            else:
                coating = (
                    "moduleMask"
                    if "Board" in label
                    else "nickel"
                    if shape.Volume > 300
                    else "epoxy"
                )
                styles = [coating] * len(shape.Faces)
            result.append((shape, styles, "Core126X / " + label))
    return result
