# USB-C direct power base A0

Open `power-base.kicad_pro` in KiCad 10. **Unpowered engineering prototype. Not a lithium charger. No sleds or cells.** This is the dock side of [B1](../../docs/PRD-battery-tower.md), not the later dock controller. It uses the host's existing mechanical pattern without a battery between the boards. A1 mainboard J1.1 is still an isolated `BAT_RAW` target: it cannot boot from this board yet. Do not jumper it to the module or use programming USB as a second supply.

## Power path

- J1 is a GCT USB4085 sink, 5 V only. No USB data, PD, battery charging or SDA/SCL pulls. Use a compliant source advertising 3 A via Type-C. U1 [TLV75533PDBVR](https://www.ti.com/lit/ds/symlink/tlv755p.pdf) powers only the 3.3 V control circuit. Output is **switched VBUS**, not a 5 V regulator. The load sees cable, switch, trace and contact drops. A0 does not provide the 5.05 V minimum rail screened for tower charging.
- U2 [TUSB320LAIRWBR](https://www.ti.com/lit/ds/symlink/tusb320lai.pdf), §§7.2.4, 7.3.3 and UFP application: integrated dead-battery Rd, PORT and EN_N low, ADDR open, R1 887 kΩ detection. No duplicate CC resistors. R2/R3 pull the two open-drain outputs up. In OUT1/OUT2 order, HH = unattached, HL = default, LH = 1.5 A, LL = 3 A. Only LL gives `PERMIT` through U3 [SN74LVC1G02](https://www.ti.com/lit/ds/symlink/sn74lvc1g02.pdf). R4 biases the switch off when the gate is high impedance. The reserved data contacts are unrelated to the local GPIO-mode CC outputs.
- U4 [TPS259470LRPW](https://www.ti.com/lit/ds/symlink/tps25947.pdf), tables 4-1, 5-1 and §6.5: reverse blocking, adjustable overvoltage lockout, active current limit and latch-off variant. ITIMER open for fastest overcurrent response, C6 controls startup slew. R7 = 1.65 kΩ corresponds to 1.8–2.2 A at TI's test conditions before external tolerance; **not a continuous load rating**. R5/R6 set nominal rising cutoff to 5.376 V. Using threshold 1.183–1.223 V, ±0.1% resistors and ±0.1 µA leakage gives 5.288–5.491 V steady state. Verify source transients, downstream absolute limits, overshoot and restart hysteresis independently. U1 is upstream of U4, not protected by this cutoff.
- Amber IN = logic powered; green OUT = voltage on pogo output, not voltage qualification; red FAULT = U4 fault asserted. Amber alone can mean an insufficient advertisement or disabled output. Disconnect input before investigating or clearing a latched fault. There is no seat sensor: treat the pins as live whenever USB is connected.

## Registration

Two-layer 73.2 × 28 mm capsule, identical to the mainboard Edge.Cuts (14 mm end radii). Align the drill origins at (100,100) mm with no rotation, base front facing mainboard back. Only J2 mounts on the front. J1 and the power electronics mount underneath. The USB-C shell projects 2.76 mm beyond the negative drawing-Y edge at X=88 mm and extends 3.535 mm below the STEP origin; allow additional space for the cable and standoffs. Dwgs.User marks a 14 × 12 mm underside controller reservation, not a populated controller or a copper keepout. J2 is one footprint representing **four** [Mill-Max 0906-0-15-20-76-14-11-0](../../docs/cad/battery-sled/contact-source.json) pins, not one orderable part.

| J2 | X, Y mm | Mainboard J1 | Base connection |
| --- | --- | --- | --- |
| 1 | 88.7, 108.0 | BAT_RAW | DOCK_5V |
| 2 | 88.7, 110.6 | GND | GND |
| 3 | 111.3, 108.0 | SLED_SDA | NC |
| 4 | 111.3, 110.6 | SLED_SCL | NC |

`models/` contains simplified bodies, not vendor models. The pin STEP shows 3.4798 − 0.4953 = **2.9845 mm** working height from flange underside to target. The nominal direct-dock STEP check found 2.55 mm minimum clearance from non-pogo base parts to the current host model, excluding assembly tolerances, solder buildup, future components and housing. Use independent keyed stops and retention, not the pins, for mechanical loads. At nominal compression four contacts require about 2.35 N total. Before fabrication verify tolerance and alignment, the 0.55 mm finished holes, solderability of the 1.7272 mm tails through 1.6 mm PCB, shell overhang and cable access. No enclosure, alignment jig or finger guard is included. Check TI land and paste drawings RWB0012A and RPW0010A against the actual assembly vendor, especially U4's composite corner lands. Check effective MLCC capacitance under bias and connector ESD/transient protection before release.

## Verification and release holds

Run from the repository root, with KiCad 10 standard libraries installed:

```sh
b=hardware/power-base/power-base
out=$(mktemp -d)
kicad-cli sch erc --exit-code-violations -o "$out/base.erc" "$b.kicad_sch"
kicad-cli pcb drc --refill-zones --schematic-parity --exit-code-violations -o "$out/base.drc" "$b.kicad_pcb"
kicad-cli sch export pdf -o "$out/base.pdf" "$b.kicad_sch"
kicad-cli pcb export step --drill-origin --subst-models -o "$out/base.step" "$b.kicad_pcb"
```

Before power-up: independent review, approved limits and an insulated, keyed load fixture. Qualify with a current-limited Type-C test source and dummy load, not the host or cells. Check both orientations, no output on default/1.5 A/absent Rp, removal of permission on source downgrade, ramp and brownout transients, load drop, contact heating, reverse leakage with USB absent, overvoltage and current-limit response, fault indication and latch recovery. Verify no spurious enable during logic startup. First workload target is 4 W at the host input, not 3 A output. Only after the mainboard has a qualified input stage and USB isolation can it be tested for B1. The dock-only controller for a future charging stack needs its own design and qualification.
