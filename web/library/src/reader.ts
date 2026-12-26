import { mapLink } from './geo.ts';
import { articleUrl, type ArticleRoute } from './routes.ts';
import type { ArticleResponse } from './api.ts';

type ObjectValue = Record<string, unknown>;
const text = (value: unknown) => typeof value === 'string' ? value : '';
const list = (value: unknown): unknown[] => Array.isArray(value) ? value : [];
function isObject(value: unknown): value is ObjectValue {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}
const object = (value: unknown): ObjectValue => isObject(value) ? value : {};
const integer = (value: unknown) => typeof value === 'number' && Number.isSafeInteger(value) ? value : -1;

export function externalUrl(value: unknown): string | undefined {
  if (typeof value !== 'string') return;
  try {
    const url = new URL(value);
    if (['https:', 'http:'].includes(url.protocol) && !url.username && !url.password) return url.href;
  } catch { /* Invalid source URL; leave the label as text. */ }
}

const marks = new Map<string, 'strong' | 'em' | 'code' | 'sub' | 'sup'>([
  ['strong', 'strong'], ['emphasis', 'em'], ['code', 'code'], ['subscript', 'sub'], ['superscript', 'sup'],
]);
export type Mark = NonNullable<ReturnType<typeof marks.get>>;
export type ReferenceLink = { label: string; href?: string; citation?: boolean };
export type Formatted = { pieces: { value: string; marks: Mark[]; href?: string }[]; related: ReferenceLink[] };
export type Block =
  | { kind: 'paragraph'; text: Formatted }
  | { kind: 'section' | 'infobox' | 'field'; heading: Formatted | null; children: Block[]; id: number }
  | { kind: 'list'; ordered: boolean; start: number; items: { label: Formatted | null; children: Block[] }[] }
  | { kind: 'image'; src: string; caption: string; width?: number; height?: number }
  | { kind: 'gallery'; images: Extract<Block, { kind: 'image' }>[] }
  | { kind: 'table'; id: string };
export type Cell = { text: Formatted; rows: number; columns: number };

export function articleView(article: ArticleResponse, route?: ArticleRoute) {
  const title = text(article.title);
  if (!title || !Array.isArray(article.parts)) throw new Error('The host did not return a structured article.');
  const links = new Map(list(article.links).map((v) => { const link = object(v); return [text(link.id), link]; }));
  const assets = new Map(list(article.assets).map(object).map(asset => [text(asset.id), asset]));
  const refs = list(article.references).map(object);
  const refIndices = new Map(refs.map((ref, n) => [text(ref.id), n + 1]));

  const anchors = new Map<string, string>();
  function headings(nodes: unknown, depth = 0) {
    if (depth > 48) return;
    for (const entry of list(nodes)) {
      const node = object(entry), content = object(node.content), data = object(content.data);
      const heading = text(object(data.heading).value).trim().replaceAll(' ', '_');
      if (heading && integer(node.id) >= 0 && !anchors.has(heading)) anchors.set(heading, `node-${node.id}`);
      headings(data.children, depth + 1);
    }
  }
  headings(article.parts);
  function anchor(fragment: string) {
    let key: string;
    try { key = decodeURIComponent(fragment).replaceAll(' ', '_'); } catch { return ''; }
    const ref = refIndices.get(key);
    return ref ? `reference-${ref}` : anchors.get(key) ?? key;
  }
  function destination(link: ObjectValue) {
    const map = mapLink(text(link.original_target));
    if (map) return map;
    const target = object(link.target), value = object(target.data), data = object(value.data);
    if (target.kind === 'blocked') return;
    if (target.kind === 'fragment') {
      if (value.kind === 'resolved') return `#node-${integer(data.node)}`;
      if (value.kind === 'absent') return '#article-title';
      const key = anchor(text(data.source));
      return /^(node|reference)-\d+$/.test(key) ? `#${key}` : externalUrl(link.original_target);
    }
    const document = integer(link.document);
    if (target.kind === 'article' && route && document >= 0 && document <= 0xffffffff) {
      const fragment = text(data.source_fragment);
      return articleUrl({ ...route, document }) + (fragment ? `#${fragment}` : '');
    }
    return externalUrl(link.original_target);
  }

  function linkFor(target: ObjectValue): ReferenceLink | undefined {
    if (target.kind === 'link') {
      const link = links.get(text(target.data));
      if (!link) return;
      const href = destination(link);
      const label = text(link.label) || href;
      if (label) return { label, href };
    }
    if (target.kind === 'citation') {
      const data = object(target.data);
      const number = refIndices.get(text(typeof target.data === 'string' ? target.data : data.reference));
      if (number) return { label: String(number), href: `#reference-${number}`, citation: true };
    }
  }

  function formatted(value: unknown): Formatted {
    const data = object(value);
    const valueText = text(data.value);
    const related = list(data.associated).map((target) => linkFor(object(target))).filter((link) => link !== undefined);
    const spans = list(data.spans).map((span) => {
      const s = object(span);
      return { start: integer(s.start), end: integer(s.end), target: object(s.target) };
    });
    if (!spans.length) {
      // A passage association is not a position. Only link a unique whole label
      // with one destination, and discard overlapping candidates.
      const matches = related.flatMap(({ label, href, citation }) => {
        if (!href || citation || !label) return [];
        const start = valueText.indexOf(label);
        const end = start + label.length;
        if (start < 0 || start !== valueText.lastIndexOf(label)) return [];
        if (/[\p{L}\p{N}]$/u.test(valueText.slice(0, start)) || /^[\p{L}\p{N}]/u.test(valueText.slice(end))) return [];
        return [{ start, end, href }];
      }).sort((a, b) => a.start - b.start);
      const pieces: Formatted['pieces'] = [];
      let cursor = 0, furthest = 0;
      for (const [i, m] of matches.entries()) {
        const overlaps = m.start < furthest || matches[i + 1]?.start < m.end;
        furthest = Math.max(furthest, m.end);
        if (overlaps) continue;
        if (cursor < m.start) pieces.push({ value: valueText.slice(cursor, m.start), marks: [] });
        pieces.push({ value: valueText.slice(m.start, m.end), marks: [], href: m.href });
        cursor = m.end;
      }
      if (cursor < valueText.length) pieces.push({ value: valueText.slice(cursor), marks: [] });
      return { pieces, related };
    }
    const bytes = new TextEncoder().encode(valueText);
    const boundary = (i: number) => i === bytes.length || (i >= 0 && i < bytes.length && (bytes[i] & 0xc0) !== 0x80);
    const valid = spans.filter((span) => span.start < span.end && boundary(span.start) && boundary(span.end));
    const cuts = [...new Set([0, bytes.length, ...valid.flatMap(({ start, end }) => [start, end])])].sort((a, b) => a - b);
    const decoder = new TextDecoder();
    const pieces = cuts.slice(1).map((end, i) => {
      const start = cuts[i];
      const active = valid.filter((span) => span.start <= start && span.end >= end);
      return {
        value: decoder.decode(bytes.subarray(start, end)),
        marks: [...new Set(active.map(({ target }) => marks.get(text(target.kind))).filter((m) => m !== undefined))],
        href: active.map(({ target }) => linkFor(target)?.href).find((href) => href !== undefined),
      };
    });
    return { pieces, related };
  }
  const optional = (value: unknown) => isObject(value) ? formatted(value) : null;
  const factImages = new Set<string>();
  function blocks(values: unknown, depth = 0, inFacts = false): Block[] {
    if (depth > 48) throw new Error('The article exceeds the reading depth limit.');
    const siblings = list(values).flatMap((value): Block[] => {
      const node = object(value);
      const content = object(node.content);
      const data = object(content.data);
      switch (content.kind) {
        case 'paragraph': return [{ kind: 'paragraph', text: formatted(data) }];
        case 'section': case 'infobox': case 'field':
          return [{ kind: content.kind, id: integer(node.id), heading: optional(data.heading ?? data.label), children: blocks(data.children, depth + 1, inFacts || content.kind === 'infobox') }];
        case 'list': {
          const style = object(data.style);
          return [{ kind: 'list', ordered: style.kind === 'ordered', start: Math.max(1, integer(object(style.data).start)), items: list(data.items).map((item) => {
            const it = object(item);
            return { label: optional(it.label), children: blocks(it.children, depth + 1, inFacts) };
          }) }];
        }
        case 'image': {
          const asset = assets.get(text(content.data));
          const src = externalUrl(asset?.origin_uri);
          if (!src || !src.startsWith('https://upload.wikimedia.org/wikipedia/')) return [];
          const width = integer(asset?.width), height = integer(asset?.height);
          if (inFacts && factImages.has(src)) return [];
          if (inFacts) factImages.add(src);
          // Wikimedia rejects many older thumbnail widths (e.g. 300px) with HTTP 400.
          const thumbnail = src.includes('/thumb/') ? src.replace(/\/(\d+)px-(?=[^/]+$)/, (_, size) => {
            const width = [20, 40, 60, 120, 250, 330, 500, 960, 1280].find(w => w >= Number(size));
            return `/${width ?? 1280}px-`;
          }) : src;
          return [{ kind: 'image', src: thumbnail, caption: text(object(asset?.caption).value) || text(asset?.caption),
            width: width > 0 ? width : undefined, height: height > 0 ? height : undefined }];
        }
        case 'table': return [{ kind: 'table', id: text(content.data) }];
        default: return [];
      }
    });
    if (inFacts) return siblings;
    const grouped: Block[] = [];
    for (const block of siblings) {
      const previous = grouped.at(-1);
      if (block.kind === 'image' && previous?.kind === 'image') {
        grouped[grouped.length - 1] = { kind: 'gallery', images: [previous, block] };
      } else if (block.kind === 'image' && previous?.kind === 'gallery') previous.images.push(block);
      else grouped.push(block);
    }
    return grouped;
  }
  const cells = (rows: unknown) => list(rows).map((row) => list(row).map((value): Cell => {
    const cell = object(value);
    return { text: formatted(cell.text), rows: Math.max(1, Math.min(1000, integer(cell.row_span))), columns: Math.max(1, Math.min(1000, integer(cell.column_span))) };
  }));
  const tables = new Map(list(article.tables).map((value) => {
    const table = object(value);
    return [text(table.id), { caption: optional(table.caption), headers: cells(table.headers), rows: cells(table.rows) }];
  }));
  const facts: Block[] = [], seeAlso: Block[] = [], parts: Block[] = [];
  function collectFacts(children: Block[]): Block[] {
    return children.filter(part => {
      if (part.kind !== 'section') return true;
      const label = part.heading?.pieces.map(p => p.value).join('').trim();
      if (label === title || label === title.replace(/ \([^()]+\)$/, '')) part.heading = null;
      if (label?.toLowerCase() === 'see also') {
        seeAlso.push(part);
        return false;
      }
      part.children = collectFacts(part.children);
      return true;
    });
  }
  let hasAbstract = false;
  for (const part of blocks(article.parts)) {
    if (part.kind === 'infobox') facts.push(...collectFacts(part.children));
    else if (part.kind === 'section' && part.heading?.pieces.map(p => p.value).join('') === 'Abstract' && part.children.length) {
      hasAbstract = true;
      parts.unshift(...part.children);
    }
    else parts.push(part);
  }
  return {
    title, lead: optional(article.abstract_text), parts, facts, seeAlso, tables, hasAbstract, anchor,
    references: refs.map((ref) => formatted(ref.text)), source: externalUrl(object(article.provenance).origin_uri),
  };
}
export type ArticleView = ReturnType<typeof articleView>;