export const stacks = [
  { batteries: 0, usb: true },
  { batteries: 1, usb: false },
  { batteries: 2, usb: false },
  { batteries: 1, usb: true },
  { batteries: 2, usb: true },
];

export function powerLabel({ batteries, usb }) {
  if (!batteries) return 'USB-C base only';
  return `${batteries} battery cartridge${batteries === 1 ? '' : 's'}${usb ? ' + USB-C base' : ''}`;
}

// Identical cartridges can be dragged independently. Only the count is shared.
export function fittedParts({ batteries, usb }, single) {
  return [batteries === 2 || batteries === 1 && single === 0,
          batteries === 2 || batteries === 1 && single === 1, usb];
}

export function togglePart(parts, index) {
  if (parts[index] && parts.filter(Boolean).length === 1) return null;
  const next = parts.map((fitted, i) => i === index ? !fitted : fitted);
  return {
    single: next[0] ? 0 : 1,
    power: { batteries: Number(next[0]) + Number(next[1]), usb: next[2] },
  };
}
