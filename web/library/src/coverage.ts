import type { Bootstrap, Member } from './api.ts';

export type Catalog = Bootstrap['catalog'];
export type CoverageItem = Pick<Catalog['available'][number], 'publisher' | 'release'>;
export type AtlasSummary = NonNullable<CoverageItem['release']['summary']> & { geography?: string[]; subjects?: string[] };
export const memberKey = (m: Member) => `${m.publisher}:${m.id}`;
export const memberOf = (item: CoverageItem): Member => ({ publisher: item.publisher, id: item.release.id });
export const summaryOf = (item: CoverageItem): AtlasSummary | undefined => item.release.summary ?? undefined;

// Only catalogue records are navigable. Pack curation never introduces trust.
export function coverageItems(catalog: Pick<Catalog, 'available' | 'installed'>): CoverageItem[] {
  const items = new Map<string, CoverageItem>();
  for (const item of [...catalog.available, ...catalog.installed]) {
    const key = memberKey(memberOf(item));
    if (!items.has(key) || items.get(key)!.release.generation < item.release.generation) items.set(key, item);
  }
  return [...items.values()];
}

export function geographicItems(items: CoverageItem[]): CoverageItem[] {
  const byKey = new Map(items.map(item => [memberKey(memberOf(item)), item]));
  const memo = new Map<string, boolean>();
  function geographic(item: CoverageItem, path = new Set<string>()): boolean {
    const key = memberKey(memberOf(item));
    if (path.has(key)) return false;
    if (memo.has(key)) return memo.get(key)!;
    const summary = summaryOf(item);
    if (summary?.maps?.length || summary?.geography?.length || summary?.kind === 'map' || summary?.kind === 'terrain') return true;
    const next = new Set(path).add(key);
    // Do not memoize a false result reached inside a cycle.
    const result = summary?.members?.some(m => { const child = byKey.get(memberKey(m)); return child ? geographic(child, next) : false; }) ?? false;
    if (result) memo.set(key, true);
    return result;
  }
  return items.filter(item => geographic(item));
}

export function coverageState(item: CoverageItem, catalog: Pick<Catalog, 'available' | 'installed' | 'queue'>): string {
  if (item.release.summary?.kind === 'pack') {
    const items = coverageItems(catalog);
    const byKey = new Map(items.map(value => [memberKey(memberOf(value)), value]));
    const states: string[] = [];
    const visited = new Set<string>();
    function visit(value: CoverageItem, path: Set<string>) {
      const key = memberKey(memberOf(value));
      if (path.has(key)) { states.push('Incomplete'); return; }
      if (visited.has(key)) return;
      visited.add(key);
      if (value.release.summary?.kind !== 'pack') { states.push(coverageState(value, catalog)); return; }
      const next = new Set(path).add(key);
      for (const member of value.release.summary.members ?? []) {
        const child = byKey.get(memberKey(member));
        if (child) visit(child, next); else states.push('Incomplete');
      }
    }
    visit(item, new Set());
    if (!states.length || states.includes('Incomplete')) return 'Incomplete';
    if (states.every(state => state === 'Installed')) return 'Installed';
    if (states.includes('Installed') || states.includes('Partial')) return 'Incomplete';
    if (states.includes('Unavailable')) return 'Unavailable';
    if (states.includes('Queued')) return 'Queued';
    return 'Available';
  }
  const same = (other: CoverageItem) => memberKey(memberOf(other)) === memberKey(memberOf(item)) && other.release.sha256 === item.release.sha256;
  if (catalog.installed.some(same)) return 'Installed';
  if (catalog.queue.items.some(entry => entry.target.publisher === item.publisher && entry.target.id === item.release.id && entry.target.sha256 === item.release.sha256)) return 'Queued';
  const offer = catalog.available.find(same);
  if (offer?.blocked) return 'Unavailable';
  if (offer?.staged != null) return 'Partial';
  return 'Available';
}

export function layerMatches(item: CoverageItem, layer: string): boolean {
  return !layer || (item.release.summary?.capabilities ?? []).includes(layer === 'terrain' ? 'map.elevation' : 'map.render');
}
