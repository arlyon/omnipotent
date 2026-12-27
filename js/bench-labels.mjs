import { components, boards } from './bench-state.mjs';
export { label, finishes, description };
const label = id => (components[id] ?? boards[id])[0];
const finishes = {
  Original:['#e13927','#edece9'], Expedition:['#fac035','#353437'], Marine:['#1956bf','#f3f0e8'],
  Alpine:['#f7f5ed','#b3b1aa'], Forest:['#656a46','#e6cfaa'], Carbon:['#45444a','#1b1d1e'],
};
const details = {
  screen:'The panel retains its last image while disconnected. Explore the live framebuffer in Scenarios.',
  sled:'Pull the cartridge and mainboard out together along the rails. Lift the mainboard off the extracted stack to reach the contacts.',
  contacts:'Nominal compression: 0.4953 mm. Wire and pin-tail envelopes overlap by 0.193 mm³; solder joints remain unresolved.',
  shell:'The enclosure carries the axial load. Rotate to the base to see the two threaded inserts.',
  cap:'Both screws release with the cap. Four compliant pads take up clearance.',
  board:'J3 faces the display. Upper traces follow KiCad. Rear battery targets require a routing revision. See Board studies for both routed faces.',
  sdLid:'Molex 47219-2001 footprint. Extract the stack before opening the retainer. Hinge and latch travel are provisional.',
  sdCard:'Nominal 15 × 11 × 1 mm microSD. Open J4 to lift it out or insert it. Choose a card while it is out. Removing it unmounts its collections and interrupts any download to that card.',
  lora:'The A2 carrier preserves all ten host contacts. Its rotated Core126X moves the U.FL socket inboard, clear of the crown in the nominal fit study.',
  radioClips:'Four provisional edge clips hold the carrier above the host without loading the spring contacts structurally. Release them in opposing pairs after extraction.',
  displayPort:'Two rows of five provisional springs register with J3 toward the screen. The full A1 display carrier still overhangs the case.',
  radioPort:'Ten provisional springs aligned to J2 at the rear of the computer.',
  coax:'Reference pigtail from the fixed jack to the Core126X U.FL socket. The stack motion assumes disconnection; tool access and bend radius remain unresolved.',
  jack:'Shell-mounted threaded bulkhead, nut, dielectric and centre contact. Nominal SMA study, not a selected connector.',
  cover:'Four socket screws retain this side panel. Cells leave through the side opening.',
  antenna:'Unscrew from the bulkhead. The jack and pigtail stay with the shell.',
};
function description(id) {
  if (boards[id]) return boards[id][1];
  if (id.startsWith('cell')) return 'Glossy sleeve, steel can, insulating washer and nickel terminal. Nominal 21 × 70 mm reference, not a qualified cell.';
  return details[id];
}
