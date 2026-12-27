"""Generate the manual's first-party graph from local manifests and web entry points."""

import json
from graphlib import TopologicalSorter
from pathlib import Path
from subprocess import check_output

DOCS = Path(__file__).resolve().parent
ROOT = DOCS.parents[1]
nodes = {}
edges = []


def node(key, name, version, source):
    if key in nodes or not (ROOT / source).is_file():
        raise ValueError((key, source))
    nodes[key] = dict(key=key, name=name, version=version, source=str(source))


def edge(start, end, kind, detail=""):
    edges.append(dict(start=start, end=end, kind=kind, detail=detail))


for manifest in [ROOT / "Cargo.toml", *sorted(ROOT.glob("firmware/*/Cargo.toml"))]:
    metadata = check_output(
        [
            "cargo",
            "metadata",
            "--offline",
            "--locked",
            "--format-version=1",
            "--no-deps",
            "--manifest-path",
            manifest,
        ],
        cwd=ROOT,
    )
    for pkg in json.loads(metadata)["packages"]:
        key = pkg["name"].removeprefix("omnipotent-")
        node(
            key,
            pkg["name"],
            pkg["version"],
            Path(pkg["manifest_path"]).relative_to(ROOT),
        )
        for dep in pkg["dependencies"]:
            if not dep.get("path"):
                continue
            kind = dep["kind"] or ("optional" if dep["optional"] else "normal")
            detail = ", ".join(filter(None, [dep["target"], *dep["features"]]))
            edge(key, dep["name"].removeprefix("omnipotent-"), kind, detail)

path = "web/library/package.json"
pkg = json.loads((ROOT / path).read_text())
node("web", pkg["name"], pkg.get("version", ""), path)

node("panel", "Browser panel", "", "web/workbench/DevicePanel.svelte")
node("worker", "Device worker", "", "web/workbench/device.worker.mjs")
node("transport", "Device transport", "", "web/shared/device.ts")
node("kernel", "Embedding kernel", "", "web/library/inference/q4.c")

# These integrations cross build systems. Check their source evidence at every build.
for start, end, source, token in [
    ("panel", "web", "web/workbench/DevicePanel.svelte", "../library/src/App.svelte"),
    ("panel", "transport", "web/workbench/DevicePanel.svelte", "../shared/device.ts"),
    ("panel", "worker", "web/workbench/device.mjs", "device.worker.mjs"),
    ("worker", "browser", "web/workbench/device.worker.mjs", "device.wasm"),
    ("web", "transport", "web/library/src/api.ts", "../../shared/device.ts"),
    ("web", "kernel", "web/library/package.json", "inference/q4.c"),
]:
    if token not in (ROOT / source).read_text():
        raise ValueError(f"Recheck {start} → {end} in {source}")
    edge(start, end, "web", token.split("/")[-1])

if (
    'include!(env!("OMNIPOTENT_UI_ASSETS"))'
    not in (ROOT / "firmware/esp32s31/src/https.rs").read_text()
):
    raise ValueError("Recheck S31 UI packaging")
edge("esp32s31", "web", "optional", "https-library · embedded assets")

order = TopologicalSorter({key: [] for key in nodes})
for e in edges:
    order.add(e["start"], e["end"])
if set(order.static_order()) != set(nodes):
    raise ValueError("Unknown local dependency")

# Graphviz routes edges around boxes. Ship only numbers, not the renderer or SVG markup.
lines = [
    "digraph { graph [nodesep=0.18 ranksep=0.46]; node [shape=box width=1.5 height=0.43 fixedsize=true];"
]
lines.extend(f'"{key}";' for key in nodes)
lines.extend(
    f'"{e["start"]}" -> "{e["end"]}" [id="{i}" arrowsize=0.65];'
    for i, e in enumerate(edges)
)
layout = json.loads(
    check_output(["dot", "-Tjson0"], input="\n".join([*lines, "}"]).encode())
)
_, _, width, height = map(float, layout["bb"].split(","))


def point(value):
    x, y = map(float, value.split(","))
    return round(x, 1), round(height - y, 1)


for box in layout["objects"]:
    nodes[box["name"]]["x"], nodes[box["name"]]["y"] = point(box["pos"])
for line in layout["edges"]:
    tip, origin, *curve = line["pos"].split()
    path = " ".join(f"{x},{y}" for x, y in map(point, curve))
    edges[int(line["id"])]["path"] = "M%s,%s C%s L%s,%s" % (
        *point(origin),
        path,
        *point(tip.removeprefix("e,")),
    )

output = dict(nodes=list(nodes.values()), edges=edges, width=width, height=height)
(DOCS / "app/packages.json").write_text(json.dumps(output, indent=2) + "\n")
print(f"{len(nodes)} components, {len(edges)} directed edges")
