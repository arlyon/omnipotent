import type { Bootstrap, Member } from './api.ts';

export type Catalog = Bootstrap['catalog'];
export type CoverageItem = Pick<Catalog['available'][number], 'publisher' | 'release'>;
export type AtlasSummary = NonNullable<CoverageItem['release']['summary']>;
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
    if (layerMatches(item, 'both') || (summary?.kind === 'pack' && summary.geography?.length)) return true;
    const next = new Set(path).add(key);
    // Do not memoize a false result reached inside a cycle.
    const result = summary?.members?.some(m => { const child = byKey.get(memberKey(m)); return child ? geographic(child, next) : false; }) ?? false;
    if (result) memo.set(key, true);
    return result;
  }
  return items.filter(item => geographic(item));
}

export function coverageStates(catalog: Pick<Catalog, 'available' | 'installed' | 'queue'>) {
  const byKey = new Map(coverageItems(catalog).map(value => [memberKey(memberOf(value)), value]));
  // A queued or installed digest must not color a different generation of the same ID.
  const identity = (item: CoverageItem) => `${memberKey(memberOf(item))}:${item.release.sha256}`;
  const installed = new Set(catalog.installed.map(identity));
  const queued = new Set(catalog.queue.items.map(({target}) => `${memberKey(target)}:${target.sha256}`));
  const offers = new Map(catalog.available.map(item => [identity(item), item]));
  return function state(item: CoverageItem): string {
    if (item.release.summary?.kind !== 'pack') {
      const id = identity(item);
      if (installed.has(id)) return 'Installed';
      if (queued.has(id)) return 'Queued';
      const offer = offers.get(id);
      if (offer?.blocked) return 'Unavailable';
      return offer?.staged != null ? 'Partial' : 'Available';
    }
    const states: string[] = [];
    const visited = new Set<string>();
    function visit(value: CoverageItem, path: Set<string>) {
      const key = memberKey(memberOf(value));
      if (path.has(key)) { states.push('Incomplete'); return; }
      if (visited.has(key)) return;
      visited.add(key);
      if (value.release.summary?.kind !== 'pack') { states.push(state(value)); return; }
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
  };
}

export function layerMatches(item: CoverageItem, layer: string): boolean {
  const caps = item.release.summary?.capabilities ?? [];
  return !layer || (layer !== 'map' && caps.includes('map.elevation')) || (layer !== 'terrain' && caps.includes('map.render'));
}
