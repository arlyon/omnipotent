# Companion button — unpowered fit study

[Assembly](generated/Button.FCStd) · [STEP](generated/Button.step) · [Section](generated/Section.png) · [Exploded](generated/Exploded.png)

![Button and cord](generated/Button.png)

The 21 mm diameter hub is 9.7 mm thick. Its tangent shoulders taper to a 6.6 mm wide hook with a 5.6 × 2.6 mm slot. The 1.8 mm cord bears near the outer end at (0, 29, 15.5) mm, clear of the two-pin tool cap. The web solver uses this position relative to the hub midplane. Fit and load capacity still need a physical check. The housing and bezel capture a 17 mm board and the flange of the flexible button. The CR1220 comes out from below. The cap contains a 6 × 2 mm disc behind a separately bonded cover. The 1.1 mm pitch thread is custom, not a standard fastener.

**Use the dummy cell and dummy magnet STLs for a first fit print.** This is not a child-resistant closure or a qualified magnet restraint. Keep real coin cells and magnets out of the mockup. Review the fine threads and thin walls against printer tolerances. The STL files are separate parts in assembly coordinates, not sliced or oriented for printing. The contacts, seal, antenna, IC, snap dome and cord lock are space reservations, not functional component designs. No environmental seal, RF range, force, battery contact preload or retention is established.

## Storage on the right wall

[Docked assembly](generated/Docked.step) · [Machined shell](generated/DockShell.step)

The assembly exporter cuts the tracked Workbench shell in memory before applying the two finishes. Its input remains unmodified. The exterior cutter stops at X=38.95 mm, centred on Y=0, Z=73 mm. This gives a flat spanning 10.57 × 22.20 mm, not a raised mount. The cap bears on the centre strip and overhangs the curved sides. The inside recess stops at X=37.6 mm, leaving 1.35 mm of polymer in front of an 8 × 0.35 mm concealed ferromagnetic target envelope. Check rock, shear and retention under cord pull, target bonding and the remaining wall strength on a physical sample. The storage point is separate from the Hall activation point.

## Hall activation on the long wall

Use the +Y long wall of the tracked `../assembly/Workbench.FCStd` as a first test target. A 2 × 2 × 1 mm Hall envelope centred at (12, 12.45, 83.01) mm sits on the mainboard at KiCad (112, 87.55) mm. The 2.5 mm square screen for front copper excludes zones. This is not a routed footprint. The rigid button clears the shell by 0.221 mm at the test pose, excluding the flexible cord and lock. The magnet face is 5.4 mm from the sensor centre. This is **not** a result for the separate CompactShell study.

A through-thickness magnet in the cap points along the board plane here. Start with an in-plane omnipolar Hall switch, not a conventional top-sensitive part. Test both polarities and map operate/release distance and lateral offset through the actual wall with the steel cell fitted in a secured fixture. Check adjacent storage positions and switch rearming after removal. If the field margin is poor, change the position before increasing magnet strength.

A2 J5.25 (IO7) is unconnected, a candidate for Hall interrupt only after confirming module routing, wake support and always-on supply in the chosen sleep mode. Keep the display interface unchanged. For a dynamic NFC tag, investigate sharing J5.21/23 (IO52/53, SLED_SDA/SCL); check addresses, voltage, pull-ups, bus loading and unpowered backfeed with and without the sled. Field detect needs a separate wake path if BLE is off; I²C alone does not wake the host. Check field-detect output with host power removed and tune the NFC loop on the installed enclosure away from metal. No PCB changes or powered tests are implied.

## Rebuild from this directory

```sh
/usr/bin/python3 build.py
/usr/bin/python3 ../assembly/export_web.py
/usr/bin/python3 placement.py
blender -b -t 8 --python-exit-code 1 -P render.py
blender -b --python-exit-code 1 -P export_web.py
magick generated/Button.png -resize 960 -quality 85 ../../../assets/images/companion.webp
```

`generated/views.json` is an intermediate for both Blender commands. The web export retains the CAD axes and centres the housing and slider separately; the homepage simulates the loop instead of exporting the static cord.

Uses native FreeCAD, KiCad pcbnew, Blender and ImageMagick. Edit the dimensions in `build.py` and regenerate; the saved solids are not a constrained feature tree. Build checks nominal interference, seven unscrewing poses, cell extraction and closed STL meshes. Placement checks the tracked assembly and A2 front pads/traces. Neither test covers tolerances, flexible deformation or continuous motion.
