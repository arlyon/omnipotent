# Omnipotent hardware — A2 mainboard and radio, A1 display
[Blank-1U and the parametric shell](blank-1u/README.md) explore a future expansion interface. The coupon does not plug into A2.


Open each `.kicad_pro` in **KiCad 10** with `lib/` beside the project directories. The A2 mainboard and A0 direct power base are routed electrical studies. The inverted S31 does not clear the host in the provisional assembly. Both peripheral carriers are unrouted. **Do not fabricate or power them.** Disconnect power before changing modules. The A0 24-way display interface is incompatible with A1.

| Project | PCB envelope | Contents |
| --- | --- | --- |
| [`mainboard`](mainboard/mainboard.kicad_pro) | 73.2 × 28 mm capsule | Provisional S31 connector, protected input, two converters, native four-bit microSD (J4), passive top targets for radio and display, underside targets for the battery sled. No panel drive circuitry. |
| [`lora-carrier`](lora-carrier/lora-carrier.kicad_pro) | 23.5 × 23.65 mm | Core1262, 74LVC1G04 for complementary RF switch control, bypass capacitors and radio port. |
| [`display-pogo`](display-pogo/display-pogo.kicad_pro) | 34 × 26 mm | Display port, local Waveshare reference boost/charge pump and 24-way panel FPC (J1). |

The [USB-C direct power base A0](power-base/README.md) mates directly to J1 without a battery. It is **not** a charger. Its independent checks are documented separately. The host input is untested.

## A2 radio fit study

The [A1 layout](lora-carrier/lora-carrier-a1.kicad_pcb) was 23.5 × 29 mm. A2 rotates U1 by 90°, puts U2/C1/C2 underneath and preserves J1 and all 35 pad assignments. KiCad reports 22 unconnected items. The A1 electrical contract is unchanged.

`docs/cad/assembly/detail.py` checks continuous withdrawal through the original shell with conservative swept boxes for the populated radio, spring bank and four proposed clips (minimum 0.35 mm nominal). A separate 0.8 mm U.FL lift leaves 0.30 mm to the shell. The fitted cable clears by 1.33 mm. These are not tolerance allowances. Verify actual connector release, access, cable flex, clip preload and populated S31 clearance before considering fabrication.

## A1 peripheral contract

Mainboard J2 mates with radio J1. Mainboard J3 mates with display J2. Viewed from the mainboard top, J2 is at (80,90) mm, with pins 1–5 left to right above pins 6–10. J3 is at (120,110) mm, rotated 180°: 10–6 left to right above 5–1. The arrays are point-symmetric about (100,100). Both carriers present their back to the mainboard front. Do not mirror the array again. `Port_10_Target` has 1.5 mm diameter exposed copper targets without paste; `Port_10_Spring_Reserve` places underside spring centers in the same 2 × 5 pattern on 2.54 mm pitch. It is **not** an orderable spring footprint. Select the carrier-side SMT parts, solder lands, finish, retention, keying, working stroke, total load and hard stops before release.

| Pin | Radio | Display |
| ---: | --- | --- |
| 1 | 3V3_SYS | 3V3_SYS |
| 2 | GND | GND |
| 3 | SPI_SCK | SPI_SCK |
| 4 | SPI_MOSI | SPI_MOSI |
| 5 | SPI_MISO | SPI_MISO (NC on this write-only carrier) |
| 6 | RADIO_CS | DISP_CS |
| 7 | RADIO_RST | DISP_RST |
| 8 | RADIO_BUSY | DISP_BUSY |
| 9 | RADIO_DIO1 (input to host) | DISP_DC (output from host) |
| 10 | GND | GND |

**Key the two slots separately.** Pin 9 directions differ. A new screen must bring its own driver, panel rails and connector, meet the host power and timing limits, and leave MISO open or high-impedance when deselected. Confirm inactive CS levels during reset and select the correct firmware driver. No hot swap or automatic detection.

## Placement and assembly

The drill/placement origin is (100,100 mm) on each PCB. STEP reverses KiCad drawing Y. Place both carriers above the mainboard with components up. Rotate only the radio carrier 180° about its drill origin. Translate the display by (+12, +10) mm and the radio by (−20, +1.85) mm in **drawing** coordinates. Both spring footprints are at 180° relative to their carriers. These are contact registration poses, not a validated enclosure fit. The display carrier extends 9 mm beyond the lower mainboard bounding edge; the radio overlaps the S31 in plan. Recalculate the required facing-surface gap with actual module heights and insertion paths; do not reuse the underside stack. Check the frame, flex exit, USB access, antenna, coax, sled, compression and tolerance stack together. Local STEP models are simplified, not vendor-qualified.

Mainboard J1 is unchanged: align its center datum to [sled](../docs/cad/battery-sled/README.md) X=22.6 mm, with the wiring side toward positive drawing Y. Contacts are X=±11.3 mm, Y=+8.0/+10.6 mm relative to center. Match `BAT_RAW`, GND, SDA and SCL by **net**. Spring pins belong to the sled.

## Release holds

- **S31:** Mainboard J5 maps the Waveshare module's J2, not the mainboard radio port. J5 uses the provisional [G-Switch plug land pattern](https://www.dg-switch.com/uploads/soft/260810/GT-B0401MSV07-XXXXX01.pdf) for `GT-B0401MSV07-40B1101` at (91.2,103.5) mm, 90°, pin 1 at (90.325,107.3). Verify availability, mating with `GT-B0401FSV08-40B1101`, pin 1 and actual offsets. At 0.8 mm face separation the simplified inverted S31 USB shell and component block intersect the host laminate. The proxy is not accurate enough to dimension cutouts. Measure the populated board, resolve USB access, antenna clearance, switch access and independent retention, then revise routing. No cutouts yet. Do not substitute the obsolete A0 castellated footprint. Verify GPIO routing, reset and USB access before layout. Leave USB GPIO33/34 and strap GPIO36 alone. J5 pins 29/31/33/35/37/39 are SD DAT0/1/2/3, CLK and CMD, independent of peripheral SPI. R10–R14 pull CMD and DAT0–3 high. Check decoupling, power transients and clock integrity before release.
- **Power:** J1.1 `BAT_RAW` → [TPS259470L](https://www.ti.com/lit/ds/symlink/tps25947.pdf) eFuse → R29 measurement link → [TPS63802](https://www.ti.com/lit/ds/symlink/tps63802.pdf) U2 (~4.93 V nominal) → D1 → `5V_SYS` at J5.2/4 and U3 → `3V3_SYS` (~3.31 V). J5.1 stays isolated. D1 is a Schottky, not a zero-leakage disconnect. Module USB can feed the peripheral converter through J5. No simultaneous sources until reverse current, startup and sharing are qualified. Respect 300 mA per J5 contact; the ~2 A input limit does not protect those contacts. TP1–5: raw, linked input, module supply, peripheral supply, ground. No charging or cell protection.
- **Input limits:** 3.0–5.25 V source target, not a guaranteed operating range. Nominal UVLO rise/fall ~2.84/2.58 V; the eFuse requires ≥2.7 V, so resolve falling threshold and loaded-spine sag. Nominal OVLO rise ~5.38 V; check tolerances and transients against the converter’s 5.5 V operating ceiling. Validate current budget, thermal limits, capacitor DC bias, inductor saturation, D1 loss/leakage, layout and source coordination before any powered test.
- **Display:** The [296 × 128 Waveshare G panel](https://www.waveshare.net/shop/2.9inch-e-Paper-G.htm) is 79.0 × 36.7 mm overall. Verify SKU 33215's actual flex, pin 1, pitch, contact side, panel rails and component ratings against the [reference HAT schematic](https://www.waveshare.net/w/upload/8/87/E-Paper-Driver-HAT-Schematic.pdf). R1/R2 are mutually exclusive DNP options. No panel bias rails cross the host interface.
- **Radio:** DIO2 drives TXEN directly and RXEN through the inverter. Confirm the [Core1262](https://www.waveshare.net/wiki/Core1262-868M) variant, firmware RF switch control, antenna and cable bend clearance. RF stays on the carrier; ANT castellation is intentionally unused.
- **Routing:** A2 uses F.Cu / ground / 3V3_SYS / B.Cu, 0.13 mm minimum clearance, 0.50/0.25 mm vias. Confirm stackup, fine-pitch assembly, switch loops, return paths, SDMMC transitions and pull-up stubs, and shared SPI branches. ERC and DRC do not establish fit or signal integrity. The two peripheral carriers still have open connections.

## Checks and STEP export

From the repository root with KiCad 10 and standard libraries:

```sh
out=$(mktemp -d)
for name in mainboard lora-carrier display-pogo; do
  base="hardware/$name/$name"
  kicad-cli sch erc --format json -o "$out/$name.erc.json" "$base.kicad_sch"
  kicad-cli pcb drc --refill-zones --schematic-parity --format json -o "$out/$name.drc.json" "$base.kicad_pcb"
  kicad-cli sch export netlist --format kicadxml -o "$out/$name.xml" "$base.kicad_sch"
  kicad-cli pcb export step --drill-origin --subst-models -o "$out/$name.step" "$base.kicad_pcb"
done
```

[Waveshare S31-Zero pinout and dimensions](https://docs.waveshare.com/ESP32-S31-Zero) · [module-side connector drawing](https://files.waveshare.net/wiki/ESP32-S31-Zero/GT-B0401FSV08-40B1101.pdf)
