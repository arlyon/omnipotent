# CAD-derived web assembly

[Cap comparison](../../../docs/cad/assembly/rail-study/cap-comparison.webp) · [Screw and seal section](../../../docs/cad/assembly/rail-study/cap-section.svg). The cap and shell share one colour sweep in assembly coordinates. The R3.6 roll blends into flat screw lands. Both screw axes moved 0.45 mm inward; the old shell and new cap are not a matched pair. The perimeter seal (0.8 mm cord) and two under-head seals (0.5 mm cord) are shown seated at 20% nominal squeeze, not in their free shapes. The 0.25 mm outer groove lip, narrow screw seats, insert support and two-screw clamping need tolerance, stiffness and leak testing. No IP rating is implied.

`assembly.glb` is the seated, metre-scale, Y-up export used by the homepage and `workbench.html`. Rebuild `docs/cad/assembly/Workbench.FCStd` from the rail study and KiCad projects with `/usr/bin/python3 docs/cad/assembly/detail.py /path/to/Core126X.step` using the extracted [Waveshare family model](https://files.waveshare.com/wiki/Core1262-XXXM/3D/Core126X.zip) (hash checked by `packages.py`), then run `/usr/bin/python3 docs/cad/assembly/export_web.py` (KiCad 10, FreeCAD, MeshPart, NumPy and Pillow). The exporter samples CAD face normals and embeds a repeating 8 mm plastic-grain normal map. The exporter intersects both seated parts with one smooth X = F(Y,Z) surface in CAD millimetres. It keeps only the exterior faces on each side as separate vermilion and porcelain materials. The split stays attached to each part when the cap opens and requires no colour texture or shader. The ASA finish uses glTF clearcoat over a nonmetallic base. Both views use `js/studio.mjs` for reflections; the GLB contains no baked lighting. The live e-paper material samples the original WASM canvas separately; selecting E-paper in the workbench shows that same canvas without the 3D filtering. Update `docs/cad/assembly/rail-study/RailStudy.FCStd` first when changing the underlying fit study. The exporter uses each CAD object's assembly and finish metadata. `assembly.glb` contains a registration study, not a resolved fit. J3 faces the display; rear J1 targets need rerouting. Both spring banks are provisional. The A2 LoRa carrier, edge clips, U.FL plug and side-exit cable clear the unmodified crown in nominal CAD. Both renderers include them in the closed assembly. The study checks the swept radio envelopes and a provisional centred S31 laminate, not the final populated S31. The display carrier still overhangs and is shown separately. The threaded jack and cable are reference geometry; tool access, cable bend radius, shield clearance and mating hardware need verification. The charging stack is conceptual; the actual A0 base is direct-power only. `boards.glb` is loaded on demand for separate KiCad studies. The relieved host and battery travel together in the viewer; no physical latch has been qualified. The screen, antenna, cells and fasteners are provisional. The cap and retaining panel each carry their own fasteners as one removable assembly. The pin tails and wire envelopes overlap by 0.193 mm³; solder joints remain unresolved. Do not fabricate or power these studies.

`assembly.png` and `assets/images/model-{poster,ready}.webp` are transparent 1000 × 1200 renders of the homepage model in its open and seated poses. Check geometry with `python3 -B -m unittest discover -s tests -p 'test_model_assets.py'` and interactions with `node tests/workbench.browser.cjs` against a local HTTP server (`SITE_URL`).

## Board detail and device simulator

The board studies use KiCad outer tracks and vias on the mainboard and USB base, including the latter's two outer ground fills. The mainboard planes are internal. The relieved assembly shows the upper routes only, not a fictitious reroute of J1. The Omnipotent PCBs have black solder mask; the S31 and Core126X modules have blue solder mask. These colours, the sheen above copper and the glass-fibre cut edges are illustrative finishes. J4 uses the KiCad socket datum with a provisional hinged retainer, springs and nominal microSD geometry from `card.py`. Retainer clearance is sampled in 5° steps after stack extraction. This is not a manufacturer model or a verified latch. Removing the card also unmounts its persistent virtual volume. With J4 open and the card out, select the card in Inspect to choose or create a card (1–3072 MiB). In Device → Settings select the destination for downloads. Each volume has its own sources and installed collections; maps and search read both, preferring internal storage for duplicate IDs. The connected e-paper shows live library activity, storage and power source; disconnecting the display retains its last frame.

Run `npm run build:workbench` in `web/library` with the existing library dependencies, Clang, Cargo and `wasm32-unknown-unknown` available. This rebuilds `assets/device.wasm` and `assets/workbench/`. The standalone library keeps its own build. Serve the site on HTTPS or loopback. Device uses exclusive OPFS files (3 GiB internal plus the mounted card, subject to browser quotas and eviction); close other workbench tabs before starting it. The local registry picker accepts `index.json` and its hash-named OMNIBIN files together. Select the source files again after reboot for new downloads. Remote sources require CORS. Each object streams from one response; resuming requires byte ranges with exposed `Content-Range`. Payload writes are flushed before metadata checkpoints. Only the device API is in-process; remote sources and uncached inference weights need network access. `node tests/device.browser.cjs` needs a built `omnipotent-pack` binary (`PACK` or `target/debug/omnipotent-pack`).

## Archived visual concept

Browser-oriented derivatives of `~/Downloads/model-obj.zip`, the lower-face-count split export. Original downloads are untouched. This is concept geometry, not engineering CAD.

## Files

| File | Purpose |
| --- | --- |
| `omnipotent-1k.glb` | Browser version, 1024 px textures, approximately 5.1 MiB |
| `omnipotent-2k.glb` | Higher-resolution version, 2048 px textures, approximately 12.2 MiB |
| `omnipotent.blend` | Editable assembly with packed 2K textures |
| `poster.png` | Transparent, front-facing open/blank fallback render |
| `manifest.json` | Source hashes, geometry counts, screen repair, and export details |

Both GLBs have identical geometry and three embedded shell maps. The independent screen material is untextured matte paper until the browser supplies a canvas. No external texture URL, script, animation, camera, light, compression decoder, or network dependency is embedded in the GLBs.

## Scene contract

```text
omnipotent
├── enclosure_with_antenna
├── sled_assembly
├── epaper_surface
└── unidentified_fragments
    ├── unidentified_fragment_1
    ├── unidentified_fragment_2
    ├── unidentified_fragment_3
    └── unidentified_fragment_4
```

The original assembly is centered with its longest original axis normalized to 2 presentation units. GLB uses glTF Y-up coordinates. These are not physical millimetres or metres. The source's open pose is preserved in the file, and the mesh origins are centered on their own bounds.

Root metadata includes `sled_seat_offset`, a three-component glTF-space translation for seating the sled. The browser moves the sled and nearby retained fragments together, leaving the enclosure stationary. This is a visually fitted presentation offset, not a mechanically verified travel distance or collision-free CAD assembly.

The antenna remains fused to the enclosure. No independent antenna animation is claimed.

## Screen cleanup

The original display was baked into a fragmented atlas and the shell's surface maps. The measured screen region was repaired before texture downsampling:

- Base colour is replaced with uniform paper-white.
- Tangent-space normal is replaced with a neutral normal.
- Surface data is replaced with uniform high roughness and zero metallic.
- A one-texel gutter avoids sampling old artwork at atlas edges.

The repaired 4096 px atlas mask covers 86,344 pixels. The original source files are not modified; repair operates in a temporary copy during preparation.

A new rounded, planar `epaper_surface` fits the existing bezel. Its aspect ratio is **296:160** with UVs dedicated to the live UI. It has a matte material with no texture, normal, bump, or occlusion map. Analytic flat normals prevent shading variation from small fan triangles. The browser replaces only this material with its shared four-colour canvas renderer.

The bezel and remaining shell maps are retained. The source still has uneven generated geometry and baked lighting outside the repaired screen. The display fitting is approximate concept work, not a specification for a manufactured panel.

## Geometry

No decimation is applied. The source has 25,798 triangular faces; Blender imports 25,796, omitting two enclosure faces from a source containing zero-area triangles. The new screen adds 28 triangles, for **25,824 triangles across seven meshes**. Both texture variants retain that same geometry. The model is not validated for fabrication, watertightness, physical dimensions, or electrical safety.

## Checked-in assets

The published GLBs were prepared in Blender 5.2.2 LTS. They are checked in and served as-is; the repository no longer includes a rebuild script.

The original web posters have been superseded by the CAD-derived renders.

## Validation and limits

Run `python3 -B -m unittest discover -s tests -p 'test_model_assets.py'`. The model tests check buffer bounds, embedded maps, geometry/UVs/normals, material connections, exact screen aspect, analytic planarity, absence of screen normal/bump inputs, metadata, hierarchy, and texture-variant geometry equality. Browser checks cover the live display and assembly; see the root README.

Additional Blender inspection hid the added screen and rendered the underlying atlas. Its old lettering was gone. Numerical checks of the cleaned interior confirmed uniform colour, neutral normal, and matte/nonmetallic data within PNG precision. Front-facing and separated views were inspected, and the exported GLB was loaded in the browser.

The local exporter reports an unavailable optional MeshOptimizer bridge; compression is not requested or used. It also emits shared-image sampler and future Blender API notices. No renderer sandbox or permission control was weakened. A formal Khronos validator run, physical panel colour calibration, manufacturing fit, and publication rights remain unverified.
