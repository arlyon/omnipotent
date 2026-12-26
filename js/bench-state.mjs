// Withdrawal comes before parking on the bench. All offsets are in CAD millimetres
// converted to the web assembly's Y-up axes. The list is also the keyboard path.
export const components = {
  cap: ['Bottom cap', [], [0,-15,0], [96,-36,0]],
  sled: ['Sled + mainboard', ['cap'], [0,-94,0], [-105,0,0]],
  cover: ['Retaining panel', ['sled'], [0,0,32], [-95,0,0]],
  cell1: ['21700 · left', ['cover'], [0,0,32], [-7,-91,0]],
  cell2: ['21700 · centre', ['cover'], [0,0,32], [0,-91,0]],
  cell3: ['21700 · right', ['cover'], [0,0,32], [7,-91,0]],
  board: ['Mainboard', ['sled'], [0,15,0], [0,52,0]],
  sdLid: ['J4 · hinged retainer', ['sled'], [0,0,0], [0,0,0]],
  sdCard: ['microSD card', [], [0,20,0], [-180,20,0]],
  radioClips: ['Radio clips', ['sled'], [0,0,0], [0,0,0]],
  lora: ['LoRa · Core126X', ['radioClips'], [0,14,0], [-60,25,0]],
  radioPort: ['Radio spring bank', ['lora'], [0,10,0], [-60,5,0]],
  displayPort: ['Display spring bank', ['sled'], [0,15,0], [30,28,0]],
  coax: ['U.FL pigtail'], jack: ['Bulkhead jack'],
  contacts: ['Spring contacts', ['board'], [0,15,0], [0,24,0]],
  screen: ['E-paper module', ['sled'], [0,0,28], [100,0,0]],
  antenna: ['Antenna', [], [0,17,0], [95,0,0]],
  shell: ['Keyed enclosure'],
};
export const boards = {
  host: ['Mainboard A2','Original KiCad outline before the rail study reliefs. The inverted S31 still intersects the host.'],
  power: ['USB-C base A0','The charging dock is designed to power the host and charge sleds. This A0 board is a direct-power prototype only. Do not connect A0 to cells.'],
  radio: ['LoRa carrier A2','23.5 × 23.65 mm. The Core126X is rotated 90°; the inverter and bypass capacitors are underneath. Unrouted. S31 placement and spring selection remain provisional.'],
  driver: ['Display carrier A1','Unrouted. The current mounting pose overhangs the host by 9 mm.'],
  processor: ['S31 Zero','Simplified module envelope, not a verified vendor model. USB and underside clearance are unresolved.'],
};
export const removable = Object.keys(components).filter(id => components[id][1]);
export function blocker(id, removed) {
  // Opening J4 is required for movement, not for leaving a socket empty.
  if (id==='sdCard') return removed.has('sdLid') ? undefined : 'sdLid';
  if (removed.has(id)) return removable.find(key => removed.has(key) && components[key][1].includes(id));
  return components[id][1]?.find(key => !removed.has(key));
}

export function togglePart(id, removed) {
  if (!removable.includes(id) || blocker(id, removed)) return removed;
  const next = new Set(removed);
  if (next.has(id)) next.delete(id); else next.add(id);
  return next;
}

export function parseScenario(value) {
  const fail = () => { throw new Error('Expected a named v1 scenario with 1–32 frames, 1–300 seconds each.'); };
  if (value?.version !== 1 || typeof value.name !== 'string' || !value.name.trim() || value.name.length > 64 ||
      !Array.isArray(value.frames) || !value.frames.length || value.frames.length > 32) fail();
  const frames = value.frames.map(frame => {
    if (!Number.isInteger(frame?.seconds) || frame.seconds < 1 || frame.seconds > 300) fail();
    const result = {seconds:frame.seconds};
    for (const key of ['title','detail','header','footer','icon']) {
      if (typeof frame[key] !== 'string' || new TextEncoder().encode(frame[key]).length > 63 || frame[key].includes('\0')) fail();
      result[key] = frame[key];
    }
    if (!['moon','radio','books','mail','sun','battery'].includes(frame.icon)) fail();
    for (const key of ['battery','used']) {
      const n = frame[key];
      if (n !== null && (!Number.isInteger(n) || n < 0 || n > 100)) fail();
      result[key] = n;
    }
    return result;
  });
  return {version:1, name:value.name.trim(), frames};
}
