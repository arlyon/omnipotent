import { fittedParts, togglePart } from '../power.mjs';

// Sled identity is local to the tray. The USB module always occupies the
// last slot, independent of the order in which the user fitted the parts.
export function fitted(batteries, single, usb) {
  return fittedParts({batteries, usb}, single).flatMap((present, id) => present ? [id] : []);
}

export function exchange(batteries, single, usb, id, remove) {
  const parts = fittedParts({batteries,usb}, single);
  if (remove !== parts[id]) return null;
  return togglePart(parts, id);
}
