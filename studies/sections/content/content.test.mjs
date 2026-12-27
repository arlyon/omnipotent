import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync, statSync} from 'node:fs';
import {items} from '../catalogue.mjs';
import {examples, measure, amount} from './measure.mjs';
import {transmission} from './gears.mjs';
import {toggle, resistance} from './samples.mjs';
import {object} from './objects.mjs';

test('the illustrated drawer covers the shared catalogue', () => {
  assert.equal(new Set(items.map(object)).size, items.length);
});

test('sample bytes match the model manifest and bundled files', () => {
  for (const [item, {source, bytes}] of Object.entries(examples)) {
    const file = new URL('../../../' + source, import.meta.url);
    if (item === 'AI models') {
      const manifest = readFileSync(file, 'utf8');
      const total = [...manifest.matchAll(/bytes: (\d+),/g)].reduce((sum, [,n]) => sum + Number(n), 0);
      assert.equal(bytes, total);
    } else assert.equal(bytes, statSync(file).size);
  }
});

test('only known samples count, in decimal units, and a partial set cannot fit', () => {
  const state = {items: ['Apps','Maps','Your files'], storage: 32};
  const result = measure(state, undefined, 5_000_000);
  assert.deepEqual(result.unknown, ['Maps','Your files']);
  assert.equal(result.total, examples.Apps.bytes * result.limit);
  assert.ok(result.total <= result.capacity && result.total + examples.Apps.bytes > result.capacity);
  assert.equal(result.sets, result.limit);
  assert.equal(amount(result.capacity), '32 GB');
  assert.equal(amount(12_093), '12.09 kB');
});

test('local files can be empty, fill a card exactly, or exceed its capacity', () => {
  const state = {items: ['Your files'], storage: 64};
  assert.deepEqual(measure(state, 0).unknown, []);
  assert.equal(measure(state, 0).limit, 0);
  assert.equal(measure(state, 32e9, 2).fraction, 1);
  const tooLarge = measure(state, 64e9 + 1);
  assert.ok(tooLarge.fraction > 1);
  assert.equal(tooLarge.total, 64e9 + 1);
  assert.equal(tooLarge.limit, 0);
});

test('meshed gears turn in opposite directions and preserve tooth travel', () => {
  for (const teeth of [16,20,24]) {
    const {outputTeeth, output} = transmission(teeth, 1);
    assert.equal(output * outputTeeth, -teeth);
    assert.equal(outputTeeth + teeth, 48);
  }
});

test('lights flip orthogonal neighbours, never wrap rows, and moves undo themselves', () => {
  assert.equal(toggle(0,4), 2**3 + 2**4 + 2**9);
  assert.equal(toggle(0,12), [7,11,12,13,17].reduce((s,i) => s + 2**i, 0));
  const moves = [1, 9, 15, 17, 12, 20, 24];
  assert.equal([...moves, ...moves].reduce(toggle, 0), 0);
});

test('four-band decoding covers fractional multipliers and the full unit range', () => {
  assert.equal(resistance(4,7,2,10), '4.7 kΩ ±5%');
  assert.equal(resistance(1,0,11,11), '0.1 Ω ±10%');
  assert.equal(resistance(9,9,9,8), '99 GΩ ±0.05%');
});
