import test from 'node:test';
import assert from 'node:assert/strict';
import { catalogue, sources } from './examples.mjs';

const [tide, relay, folio] = sources;

test('the example indexes list OMNIBIN releases, including the wrapped atlas', () => {
  for (const { publisher, collections } of sources) {
    assert.match(publisher, /^[0-9a-f]{64}$/);
    assert.equal(new Set(collections.map(item => item.id)).size, collections.length);
    for (const release of collections) {
      assert.equal(release.format, 'omnibin');
      assert.match(release.id, /^[a-z][a-z0-9-]{0,63}$/);
      assert.match(release.sha256, /^[0-9a-f]{64}$/);
      assert.ok(release.generation > 0 && release.bytes > 0);
    }
  }
});

test('identical content keeps both publishers and their independent generations', () => {
  const combined = catalogue([tide, folio]);
  assert.equal(combined.size, 4);
  const [first, second] = combined.get('coast-atlas');
  assert.equal(first.release.sha256, second.release.sha256);
  assert.equal(first.release.bytes, second.release.bytes);
  assert.equal(first.source.publisher, tide.publisher);
  assert.equal(second.source.publisher, folio.publisher);
  assert.notEqual(first.release.generation, second.release.generation);
});

test('different files under the same id are both discoverable, not ranked across publishers', () => {
  const [first, second] = catalogue([folio, relay]).get('radio-repair');
  assert.notEqual(first.release.sha256, second.release.sha256);
  assert.equal(first.source.publisher, folio.publisher);
  assert.equal(second.source.publisher, relay.publisher);
});

test('deselecting a source only removes its listings and can empty the catalogue', () => {
  const combined = catalogue(sources);
  const reduced = catalogue([tide, relay]);
  assert.equal(reduced.get('coast-atlas').length, 1);
  assert.equal(reduced.has('type'), false);
  assert.equal(catalogue([]).size, 0);
  assert.equal(combined.get('coast-atlas').length, 2);
  assert.deepEqual(catalogue(sources), combined);
});
