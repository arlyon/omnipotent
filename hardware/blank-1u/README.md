# Blank-1U · two spare slots in the standard shell

![Black mask, numbered gold contacts and a five-row patch field](board.png)

**Unpowered fit study.** The standard stack reserves 16 mm above the 80 mm sled for the host and carriers, then two 6 mm slots. Replace either blank with a module of equal pitch without reprinting. Use zero slots for the shortest body. A2 has no mating expansion port. Do not order or energise this combination.

## Make the enclosure

Run from this directory with CadQuery 2.7 and KiCad 10.

```sh
python -m unittest -v
python shell.py out/medium
python shell.py out/compact --slots 0 --draft 0
python shell.py out/field --slots 4 --packs 2 --unit 6 --gap 0.5
```

Print shell.stl and its matching cap.stl. Start with an empty fit trial, crown on the bed with support at the rounded perimeter and window as needed. Slide the assembly in from the bottom. The cap has two transverse 2.3 mm bores for trial 2 mm pins below the sled. Pin retention, sealing, optical cover and preload are unresolved. The opening follows the assembly study's 50 mm display aperture. Check the flat panel and flex against the tapered face.

Use blank.step for tool review. The asymmetric rails follow [RailStudy B](../../docs/cad/assembly/rail_study.py) with 5 mm at 245° and 6.5 mm at 45° on opposite end centres. Each notch has 0.25 mm nominal clearance. The rails extend to the mouth through the cap rim. The rail faces currently have zero draft. Review drag and sink at their roots before tooling. A single axial pull exits through the broad open end. The 2.4 mm nominal wall wraps the crown with 1 and 3.4 mm radii. Default draft is one degree per side. Machine the display opening, antenna hole and pin bores after moulding as shown in shell.step. Match-drill the cap. Draft increases mouth diameter by twice the cavity depth times tan(draft), so regenerate the cap with every height change. Review resin shrinkage, ejection, gates, surface finish and long-core deflection with the toolmaker.

Use riser1.stl (4.4 mm) or riser2.stl (10.4 mm) above a 1.6 mm board for the default 6 or 12 mm pitch. A double-height module consumes two slots and needs a matching header. The shell alone keys the board and ring. The riser bears on the PCB perimeter, so keep this land clear. The end stops, seats and screw retention of RailStudy are outside this pin-cap experiment.

fit.step shows envelopes only. The host starts 1 mm above the sled. The SMA axis moves from X −22 to −29 mm with an 11 mm clearance hole through the blanks. Recheck nut and coax access. The tests cover empty solids, insertion of the basic capsule, cap interference and spacer laminates. They do not certify component or cable clearance.

## Wire a blank

Open [the board](blank-1u.kicad_pcb) or regenerate from board.py. J1 is the inner pair of rows, a proposed 2 × 20 through-stack header on 2 mm pitch. Each bus position routes to its matching outer pad. Both faces show physical pin numbers. The 18 × 5 field has isolated plated holes on 2.54 mm centres. Link by wire from the numbered pads. No rails are assigned. Pin 1 has a square pad. A bare board needs a stacking header for continuity.

Select a real keyed header and matching host adapter before fixing the 0.8 mm drills, 6 mm pitch or pin assignments. With 1.6 mm laminate only 4.4 mm remains between faces, including joints and leads. Check the largest stack for loading and signal integrity. Keep USB, RF and SD off the shared header.

```sh
python board.py
kicad-cli pcb drc --exit-code-violations -o /tmp/blank.rpt blank-1u.kicad_pcb
kicad-cli pcb render --zoom 1.85 --width 1050 --height 450 --use-board-stackup-colors -o board.png blank-1u.kicad_pcb
```

## A2 layout review

![A2 component side](top.png)
![A2 sled side](bottom.png)

The [existing host](../README.md) is a four-layer 73.2 × 28 mm capsule. J2 and J3 are opposed radio and display contacts. J4 opens to the right, converters occupy the top centre and J5 sits left of centre. Preserve the underside J1 wipe area and bottom withdrawal path. The nominal 1 mm sled gap is not spare component height.

Keep one removable S31 brain for bring-up. At the provisional 0.8 mm J5 separation the inverted module hits the laminate. Measure the populated module, USB overhang, antenna keepout and switch access before choosing a raised interposer or new carrier. Moving passives to the back cannot clear that collision. Keep A2 intact for comparison. A future dedicated brain can carry MCU, memory, USB and local SD. The base can retain protection, switched supplies, battery telemetry and expansion distribution. Passive spacers need no second MCU.

Measure at the same battery voltage with zero and two empty blanks, then repeat with one peripheral asleep and active. Compare sleep current and energy per transfer. Bare copper adds contact loss and switched capacitance. Include pull-ups held low, reverse feeding, LEDs and regulator quiescent current in the populated budget.
