"""Build the documentation's board data in a copy, never in a designer's project."""

import csv
import json
import math
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
IMAGE = "docker.io/setsoft/kicad_auto@sha256:68e60f87592f448aa89c161b9072030b9fdccf909f0ae459de71f3c8ab0f91b6"
# Board revisions, not schematic revisions: the A2 radio keeps the A1 schematic.
BOARDS = {
    "mainboard": "Mainboard A2",
    "lora-carrier": "Radio A2",
    "display-pogo": "Display A1",
    "power-base": "USB-C base A0",
}

EXPORT = """
cd /work/hardware/"$1"
sch="$1.kicad_sch"
pcb="$1.kicad_pcb"
dest=/work/boards/"$1"
mkdir "$dest"
# Preserve the schematic's DNP and BOM exclusions. KiBot's default grouping
# interprets values such as '470n / XAL4020-471' and can merge distinct parts.
kicad-cli sch export bom --fields Reference,Value,Footprint,DNP,Manufacturer,MPN,Datasheet,UnitsPerFootprint \
  --labels ref,value,footprint,dnp,manufacturer,mpn,datasheet,units -o "$dest/bom.csv" "$sch"
kicad-cli sch erc --format json -o "$dest/erc.json" "$sch"
kicad-cli pcb drc --format json --refill-zones --schematic-parity -o "$dest/drc.json" "$pcb"
kicad-cli pcb export pos --format csv --units mm -o "$dest/positions.csv" "$pcb"
for side in F B; do
  kicad-cli pcb export svg --mode-single --layers "$side.Cu,$side.Silkscreen,Edge.Cuts" \
    --page-size-mode 2 --exclude-drawing-sheet -o "$dest/$side.svg" "$pcb"
done
kicad-cli pcb export step --drill-origin --board-only -o "$dest/outline.step" "$pcb"
# KiBot 1.9.1 expects quoted UUIDs; let KiCad normalise only the disposable copy.
kicad-cli sch upgrade --force "$sch"
kibot -A -c ../docs.kibot.yaml -e "$sch" -b "$pcb" -d "$dest"
"""


def placement(fp, bounds):
    # The underside sled targets belong to a front-side footprint. Use actual
    # copper for one-sided pads; use the placement side for through holes.
    pads = fp["pads"]
    layers = {layer for pad in pads for layer in pad["layers"]}
    side = next(iter(layers)) if len(layers) == 1 else fp["layer"]
    if not pads or side not in ("F", "B"):
        raise ValueError(f"Cannot locate {fp['ref']}")
    coords = []
    for axis, dimension in enumerate(("x", "y")):
        values = [pad["pos"][axis] for pad in pads]
        centre = (min(values) + max(values)) / 2
        low = bounds["min" + dimension]
        fraction = (centre - low) / (bounds["max" + dimension] - low)
        if not 0 <= fraction <= 1 or not math.isfinite(fraction):
            raise ValueError(f"Off-board pad centre: {fp['ref']}")
        coords.append(round(100 * fraction, 3))
    return dict(side=side, x=coords[0], y=coords[1])


def read_board(folder):
    html = (folder / "board.html").read_text()
    _, marker, data = html.partition("var pcbdata = ")
    if not marker:
        raise ValueError("Expected uncompressed KiBot InteractiveHtmlBom data")
    board, _ = json.JSONDecoder().raw_decode(data)
    footprints = {fp["ref"]: fp for fp in board["footprints"]}
    if len(footprints) != len(board["footprints"]):
        raise ValueError(f"Duplicate PCB references: {folder.name}")
    with (folder / "bom.csv").open(newline="") as stream:
        parts = list(csv.DictReader(stream))
    for part in parts:
        fp = footprints.pop(part["ref"], None)
        if fp is None:
            raise ValueError(
                f"{folder.name}: missing or duplicate footprint for {part['ref']}"
            )
        part.update(placement(fp, board["edges_bbox"]))
        part["units"] = int(part["units"] or 1)
        if part["units"] < 1 or part["dnp"] not in ("", "DNP"):
            raise ValueError(f"Invalid quantity or DNP: {part}")
    if not parts:
        raise ValueError(f"Empty BOM: {folder.name}")
    bounds = board["edges_bbox"]
    ratio = (bounds["maxx"] - bounds["minx"]) / (bounds["maxy"] - bounds["miny"])
    try:
        drc = json.loads((folder / "drc.json").read_text())
    except (OSError, json.JSONDecodeError) as exc:
        raise ValueError(f"{folder.name}: cannot read the KiCad DRC report") from exc
    if drc["schematic_parity"]:
        raise ValueError(f"Schematic and PCB disagree: {folder.name}")
    return parts, ratio


def sourcing(boards, stream):
    writer = csv.writer(stream)
    writer.writerow(
        [
            "Manufacturer",
            "Manufacturer Part Number",
            "Quantity",
            "Reference Designators",
            "Board",
        ]
    )
    for board in boards:
        groups = {}
        for part in board["parts"]:
            if part["manufacturer"] and part["mpn"] and not part["dnp"]:
                groups.setdefault((part["manufacturer"], part["mpn"]), []).append(part)
        for (manufacturer, mpn), parts in groups.items():
            writer.writerow(
                [
                    manufacturer,
                    mpn,
                    sum(p["units"] for p in parts),
                    ", ".join(p["ref"] for p in parts),
                    board["name"],
                ]
            )


def main():
    target = ROOT / "target"
    target.mkdir(exist_ok=True)
    public = ROOT / "web/docs/public"
    public.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=target) as tmp:
        work = Path(tmp)
        # Mount only the required hardware files, not the repository or home.
        for path in (ROOT / "hardware").rglob("*"):
            if path.suffix in {
                ".kicad_sch",
                ".kicad_pcb",
                ".kicad_pro",
                ".kicad_mod",
                ".kicad_sym",
                ".step",
            } or path.name in {"docs.kibot.yaml", "sym-lib-table", "fp-lib-table"}:
                dst = work / path.relative_to(ROOT)
                dst.parent.mkdir(exist_ok=True, parents=True)
                shutil.copyfile(path, dst)
        output = work / "boards"
        output.mkdir()
        boards = []
        for slug, name in BOARDS.items():
            subprocess.run(
                [
                    "podman",
                    "run",
                    "--rm",
                    "--network=none",
                    "--cap-drop=all",
                    "--security-opt=no-new-privileges",
                    "-v",
                    f"{work}:/work:Z",
                    IMAGE,
                    "sh",
                    "-ec",
                    EXPORT,
                    "export",
                    slug,
                ],
                check=True,
            )
            parts, ratio = read_board(output / slug)
            boards.append(dict(slug=slug, name=name, parts=parts, ratio=ratio))
            print(f"{name}: {len(parts)} references", flush=True)
        with (output / "octopart.csv").open("w", newline="") as f:
            sourcing(boards, f)
        (output / "boards.json").write_text(json.dumps(boards, indent=2) + "\n")
        # Publish only after all four boards validated. The old set stays in
        # the temporary directory until the new set is in place.
        dest = public / "boards"
        previous = work / "previous"
        if dest.exists():
            dest.rename(previous)
        try:
            output.rename(dest)
        except OSError:
            if previous.exists():
                previous.rename(dest)
            raise


if __name__ == "__main__":
    main()
