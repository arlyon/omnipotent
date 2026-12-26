import assert from 'node:assert/strict';
import test from 'node:test';
import { parseEmbedding } from './search.ts';
import { contains, coordinates, geoUri, mapLink, normalize } from './geo.ts';
import { articleView, externalUrl } from './reader.ts';
import { articleUrl, parseArticlePath } from './routes.ts';
import { modelBytes, modelFiles } from './model-assets.ts';

test('a copied pin reopens in library search at the displayed precision', () => {
  const uri = geoUri([-0.000012, 51.507219]);
  assert.equal(uri, 'geo:51.50722,-0.00001');
  assert.deepEqual(coordinates(uri), [-0.00001, 51.50722]);
  assert.equal(mapLink(uri), '/map?at=51.50722,-0.00001');
});

test('map search preserves latitude order, WGS84 limits and scoped local links', () => {
  assert.deepEqual(coordinates('geo:43.78,11.25'), [11.25, 43.78]);
  assert.deepEqual(coordinates(' -90, 180 '), [180,-90]);
  for (const input of ['geo:91,0','0,-181','0,NaN','geo:1,2?x','1,2,3']) assert.equal(coordinates(input),undefined);
  assert.equal(mapLink('geo:43.78,11.25'),'/map?at=43.78,11.25');
  assert.equal(mapLink('43.78,11.25'),undefined);
  assert.equal(contains([11.22,43.74,11.29,43.79],[11.25,43.78]),true);
  assert.equal(contains([11.22,43.74,11.29,43.79],[43.78,11.25]),false);
  assert.equal(normalize('  Caffè '),'caffe');
});

test('query vectors match the actual device contract', () => {
  const wanted = Array.from({ length: 256 }, (_, i) => i % 255 - 127);
  assert.deepEqual(parseEmbedding(JSON.stringify(wanted)), wanted);
  for (const invalid of ['', '{}', '[1]', JSON.stringify(Array(256).fill(0)), JSON.stringify(Array(256).fill(-128)), JSON.stringify(Array(256).fill('1')), JSON.stringify(Array(256).fill(1.5))]) {
    assert.throws(() => parseEmbedding(invalid));
  }
});

test('article URLs identify an immutable collection generation and document', () => {
  const route = { collection: 'wikipedia-en-preview', generation: 1, document: 1467412 };
  assert.deepEqual(parseArticlePath(articleUrl(route)), route);
  assert.equal(parseArticlePath('/collections/wikipedia/0/articles/2'), undefined);
  assert.equal(parseArticlePath('/collections/wikipedia/1/articles/4294967296'), undefined);
});

test('reader keeps mounted destinations and section fragments local, including document zero', () => {
  const route = { collection: 'wiki', generation: 7, document: 42 };
  function href(target: object, document?: number) {
    const doc = articleView({ title: 'Example', parts: [{ id: 12, content: { kind: 'section', data: { heading: { value: 'See also' } } } }],
      links: [{ id: 'a', label: 'France', original_target: 'https://example.org/France', document, target }],
      abstract_text: { value: 'France', associated: [{ kind: 'link', data: 'a' }] },
    }, route);
    return doc.lead?.pieces[0].href;
  }
  const article = { kind: 'article', data: { kind: 'not_installed', data: { source_fragment: 'History' } } };
  assert.equal(href(article, 0), '/collections/wiki/7/articles/0#History');
  assert.equal(href(article), 'https://example.org/France');
  assert.equal(href({ kind: 'fragment', data: { kind: 'unresolved', data: { source: 'See_also' } } }), '#node-12');
  assert.equal(href({ kind: 'external' }, 1), 'https://example.org/France');
  assert.equal(href({ kind: 'blocked' }), undefined);
});

test('reader links only unambiguous whole labels within associated passages', () => {
  const link = { id: 'a', label: 'France', original_target: 'https://example.org/France' };
  const read = (value: string) => articleView({ title: 'Example', parts: [], links: [link], abstract_text: {
    value, associated: [{ kind: 'link', data: 'a' }],
  } }).lead?.pieces;
  assert.equal(read('1865 in France.')?.[1].href, link.original_target);
  for (const value of ['France and France', 'Frances', 'No match']) assert.equal(read(value)?.some(p => p.href), false);
});

test('only consecutive sibling images form a gallery, preserving source captions', () => {
  const assets = ['a', 'b', 'c', 'd'].map(id => ({ id, origin_uri: `https://upload.wikimedia.org/wikipedia/commons/${id}.jpg`,
    caption: id === 'b' ? { value: 'The coast' } : null }));
  const image = (data: string) => ({ content: { kind: 'image', data } });
  const doc = articleView({ title: 'Ireland', assets, parts: [image('a'), image('b'), image('c'),
    { content: { kind: 'paragraph', data: { value: 'Tourism' } } }, image('d')] });
  assert.deepEqual(doc.parts.map(p => p.kind), ['gallery', 'paragraph', 'image']);
  assert.ok(doc.parts[0].kind === 'gallery');
  assert.deepEqual(doc.parts[0].images.map(image => image.caption), ['', 'The coast', '']);
});

test('reader preserves nested bullets, lifts See also and restricts automatic image loads', () => {
  const image = (data: string) => ({ content: { kind: 'image', data } });
  const list = (children: unknown[]) => ({ content: { kind: 'list', data: { items: [{ children }] } } });
  const doc = articleView({ title: 'Example', assets: [
    { id: 'a', origin_uri: 'https://upload.wikimedia.org/wikipedia/commons/thumb/a/aa/X.jpg/300px-X.jpg' },
    { id: 'b', origin_uri: 'https://upload.wikimedia.org.example.org/wikipedia/x' },
  ], parts: [list([list([])]), { content: { kind: 'infobox', data: { children: [image('a'), image('b'),
    { content: { kind: 'section', data: { heading: { value: 'See also' }, children: [list([])] } } },
  ] } } }] });
  assert.equal(doc.facts.length, 1);
  assert.ok(doc.facts[0].kind === 'image' && doc.facts[0].src.endsWith('/330px-X.jpg'));
  assert.equal(doc.seeAlso.length, 1);
  assert.ok(doc.parts[0].kind === 'list' && doc.parts[0].items[0].children[0].kind === 'list');
});

test('reader preserves UTF-8 marks, lists and references and blocks unsafe URLs', () => {
  const doc = articleView({ title: 'Test article', abstract_text: {
    value: 'café', spans: [{ start: 3, end: 5, target: { kind: 'emphasis' } }],
    associated: [{ kind: 'citation', data: { reference: 'r1' } }],
  }, parts: [{ id: 1, content: { kind: 'list', data: { style: { kind: 'ordered', data: { start: 3 } }, items: [{ label: { value: 'Item' } }] } } }],
    references: [{ id: 'r1', text: { value: 'Reference text' } }], provenance: { origin_uri: 'javascript:alert(1)' },
  });
  assert.deepEqual(doc.lead?.pieces.map(({ value, marks }) => [value, marks]), [['caf', []], ['é', ['em']]]);
  assert.equal(doc.lead?.related[0]?.href, '#reference-1');
  assert.equal(doc.parts[0]?.kind, 'list');
  assert.equal(doc.source, undefined);
  assert.equal(externalUrl('https://example.com/example'), 'https://example.com/example');
  assert.equal(modelBytes, Object.values(modelFiles).reduce((sum, file) => sum + file.bytes, 0));
});
