import type { Archive } from './map-style.ts';
import { contains, type Position } from './geo.ts';

export type TileAddress = { z: number; x: number; y: number };
export type ResolvedTile = TileAddress & { archive: Archive; data: ArrayBuffer };
export type TileFetch = (url: string, init: { signal: AbortSignal }) => Promise<Response>;

export function longitude(value: number) { return ((value + 180) % 360 + 360) % 360 - 180; }
export function covered(archives: Archive[], point: Position) {
  return archives.some(a => contains(a.bounds, [longitude(point[0]), point[1]]));
}
export function coverageCenter(archive: Archive): Position {
  const [w,s,e,n] = archive.bounds;
  return [longitude((w + (e < w ? e + 360 : e)) / 2), (s+n)/2];
}
export function coverageBounds(archive: Archive): [[number, number], [number, number]] {
  const [w,s,e,n] = archive.bounds;
  return [[w,s],[e < w ? e+360 : e,n]];
}

// Native overzoom is per source, so each vector detail level has its own tile manager.
// Coarse geometry stays underneath sparse finer tiles; cross-source symbol collision
// prevents duplicate labels. Dropping a coarse tile based on bounds would create holes.
export function vectorTiers(archives: Archive[]) {
  return [...new Set(archives.map(a => a.max_zoom))].sort((a,b) => a-b).map(max => ({
    id: `local-${max}`, max, min: Math.min(...archives.filter(a => a.max_zoom === max).map(a => a.min_zoom)),
  }));
}

function intersects(archive: Archive, {z,x,y}: TileAddress) {
  const count = 2 ** z;
  const west = x / count * 360 - 180, east = (x+1) / count * 360 - 180;
  const latitude = (row: number) => Math.atan(Math.sinh(Math.PI * (1 - 2*row/count))) * 180 / Math.PI;
  const [w,s,e,n] = archive.bounds;
  return latitude(y) > s && latitude(y+1) < n &&
    (w <= e ? east > w && west < e : east > w || west < e);
}

// Stable regardless of mount enumeration order: detail, generation, then archive ID.
export function ranked(archives: Archive[]) {
  return [...archives].sort((a,b) => b.max_zoom-a.max_zoom || b.generation-a.generation || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
}

export async function resolveTile(archives: Archive[], tile: TileAddress, fetchTile: TileFetch, origin: string,
  signal: AbortSignal, terrain = false): Promise<ResolvedTile | undefined> {
  const count = 2 ** tile.z;
  if (!Number.isInteger(tile.z) || tile.z < 0 || tile.z > 26 || !Number.isInteger(tile.x) ||
      !Number.isInteger(tile.y) || tile.y < 0 || tile.y >= count) throw Error('Invalid tile address');
  const normalized = {...tile, x: ((tile.x % count) + count) % count};
  for (const archive of ranked(archives)) {
    if (normalized.z < archive.min_zoom || (!terrain && normalized.z > archive.max_zoom) || !intersects(archive,normalized)) continue;
    const z = Math.min(normalized.z, archive.max_zoom), scale = 2 ** (normalized.z-z);
    const x = Math.floor(normalized.x/scale), y = Math.floor(normalized.y/scale);
    const response = await fetchTile(`${origin}/tiles/${encodeURIComponent(archive.id)}/${archive.generation}/${z}/${x}/${y}`, {signal});
    // Only a genuine absent tile allows fallback. Corruption, I/O and cancellation
    // remain visible errors, never silently replaced by another archive's data.
    if (response.status === 404) continue;
    if (!response.ok) throw Error(`Map data failed (${response.status}): ${archive.id}`);
    return {archive,z,x,y,data:await response.arrayBuffer()};
  }
}

// DEM tiles can be resampled, unlike vector protobuf coordinates. Keep one terrain
// source/mesh across all extents and use an ancestor when a leaf has less detail.
export async function terrainImage(tile: TileAddress, resolved?: ResolvedTile): Promise<ArrayBuffer> {
  if (resolved && tile.z === resolved.z) return resolved.data;
  const canvas = document.createElement('canvas'); canvas.width=canvas.height=512;
  const context = canvas.getContext('2d');
  if (!context) throw Error('Terrain canvas unavailable');
  if (resolved) {
    const bitmap = await createImageBitmap(new Blob([resolved.data]));
    try {
      const scale = 2 ** (tile.z-resolved.z), count = 2 ** tile.z;
      const x = ((tile.x % count)+count)%count;
      const size = bitmap.width/scale;
      context.imageSmoothingEnabled = false;
      context.drawImage(bitmap,(x%scale)*size,(tile.y%scale)*size,size,size,0,0,512,512);
    } finally { bitmap.close(); }
  } else {
    // Neutral sea-level DEM for an uninstalled gap, not an integrity fallback.
    context.fillStyle='rgb(128,0,0)'; context.fillRect(0,0,512,512);
  }
  const blob = await new Promise<Blob>((resolve,reject) => canvas.toBlob(value => value ? resolve(value) : reject(Error('Terrain encoding failed')), 'image/png'));
  return blob.arrayBuffer();
}
