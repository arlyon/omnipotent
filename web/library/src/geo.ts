// Display and geo: URIs use latitude first. MapLibre uses longitude first.
export type Position = [number, number];

export function coordinates(input: string): Position | undefined {
  const pair = /^(?:geo:)?([+-]?\d+(?:\.\d+)?)\s*,\s*([+-]?\d+(?:\.\d+)?)$/i.exec(input.trim());
  if (!pair) return;
  const lat = Number(pair[1]), lon = Number(pair[2]);
  if (Math.abs(lat) <= 90 && Math.abs(lon) <= 180) return [lon,lat];
}

export function geoUri([lon, lat]: Position) {
  return `geo:${lat.toFixed(5)},${lon.toFixed(5)}`;
}

export function mapLink(value: string) {
  if (!/^geo:/i.test(value)) return;
  const point = coordinates(value);
  if (point) return `/map?at=${point[1]},${point[0]}`;
}

export function contains(bounds: number[], [x,y]: Position) {
  const [w,s,e,n] = bounds;
  return y >= s && y <= n && (w <= e ? x >= w && x <= e : x >= w || x <= e);
}

export function normalize(value: string) {
  return value.normalize('NFD').replace(/\p{Mark}/gu, '').toLowerCase().trim();
}
