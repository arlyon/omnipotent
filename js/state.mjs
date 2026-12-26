export const clamp = (value, min = 0, max = 1) => Math.min(max, Math.max(min, value));
export const smoothstep = (value) => { const t = clamp(value); return t * t * (3 - 2 * t); };

export function storyProgress(top, height, viewportHeight) {
  return clamp(-top / Math.max(1, height - viewportHeight));
}

export function modelPose(progress, separated = null, reduced = false) {
  const p = clamp(progress);
  let seated = reduced ? 1 : smoothstep((p - 0.04) / 0.26);
  let screen = 'blank';
  if (p >= 0.30) screen = p < 0.36 ? 'refresh' : 'ready';
  if (reduced) screen = 'ready';
  if (separated !== null) {
    seated = separated ? 0 : 1;
    screen = separated ? 'blank' : 'ready';
  }
  return { yaw: 0, roll: 0, seated, screen };
}

export const screenStates = Object.freeze({
  blank: { label: 'Blank paper, sled open' },
  refresh: { label: 'Refreshing the ink display', title: 'REFRESH' },
  ready: { label: 'Library ready, local collection available', header: 'OMNIPOTENT', title: 'ALL SET', detail: 'Library ready', footer: 'LOCAL / OPEN / OFFLINE', icon: 'books' },
  sleep: { label: 'Sleeping, local library ready', header: 'SLEEP MODE', title: 'LIGHTS OUT', detail: 'Radios asleep', icon: 'moon', battery: 87, used: 62 },
  access: { label: 'Local access, Wi-Fi online', header: 'ACCESS POINT', title: 'ON AIR', detail: 'Wi-Fi online', icon: 'radio', battery: 76, used: 62 },
  index: { label: 'Indexing the local library', header: 'MEDIA ARCHIVE', title: 'INDEXING', detail: '32 of 48 files', icon: 'books', battery: 71, used: 63 },
  mail: { label: 'LoRa inbox, one new message', header: 'LORA INBOX', title: 'MAIL DROP', detail: '1 new message', icon: 'mail', battery: 68, used: 64 },
  sun: { label: 'Solar input, charging', header: 'SOLAR INPUT', title: 'SUN UP', detail: 'Charging', icon: 'sun', battery: 83, used: 64 },
  low: { label: 'Low battery, 9 percent', header: 'POWER SAVE', title: 'LOW BAT', detail: 'Radios asleep', icon: 'battery', battery: 9, used: 64 },
  field: { label: 'Example high tide at 14:38, sunrise at 06:12 and sunset at 19:44', header: 'FIELD NOTES / EXAMPLE', title: 'HIGH TIDE', detail: '14:38 local time', footer: 'Sunrise 06:12  /  Sunset 19:44', icon: 'sun' },
});
