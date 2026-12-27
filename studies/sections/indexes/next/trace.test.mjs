import test from 'node:test';
import assert from 'node:assert/strict';
import { sources } from '../examples.mjs';
import { trace } from './trace.mjs';

const [tide, relay, folio] = sources;

test('either independent atlas listing leads to the same OMNIBIN file', () => {
  const enabled = new Set(sources);
  const both = trace('coast-atlas', enabled);
  assert.equal(both.sharedFile, true);
  assert.equal(both.visible.length, 2);
  const [{ release: atlas }] = both.visible;
  assert.equal(atlas.format, 'omnibin');
  for (const remaining of [tide, folio]) {
    const { visible, sharedFile } = trace('coast-atlas', new Set([remaining]));
    assert.equal(sharedFile, true);
    assert.equal(visible.length, 1);
    assert.equal(visible[0].source, remaining);
    assert.equal(visible[0].release.sha256, atlas.sha256);
  }
});

test('turning off one radio listing does not turn a matching title into the same file', () => {
  const both = trace('radio-repair', new Set(sources));
  assert.equal(both.sharedFile, false);
  assert.notEqual(both.visible[0].release.sha256, both.visible[1].release.sha256);
  const reduced = trace('radio-repair', new Set([relay, tide]));
  assert.equal(reduced.sharedFile, false);
  assert.deepEqual(reduced.visible.map(item => item.source), [relay]);
});

test('a missing route leaves the original listing intact and can be restored', () => {
  const enabled = new Set([relay]);
  const before = trace('circuits', enabled);
  assert.equal(before.sharedFile, false);
  assert.equal(before.visible.length, 1);
  assert.deepEqual(trace('coast-atlas', enabled).visible, []);
  enabled.clear();
  const missing = trace('circuits', enabled);
  assert.deepEqual(missing.visible, []);
  assert.deepEqual(missing.listings, before.visible);
  enabled.add(relay);
  assert.deepEqual(trace('circuits', enabled), before);
});
