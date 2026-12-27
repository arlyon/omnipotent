import test from 'node:test';
import assert from 'node:assert/strict';
import {statSync} from 'node:fs';
import {items, sizes, stateFrom, stateTo} from '../../catalogue.mjs';
import {examples} from '../measure.mjs';
import {toggleItem} from './index.mjs';
import {comparison} from './capacity.mjs';
import {plates} from './plates.mjs';

const compare = (items, localBytes, storage = 128) => comparison({items, storage}, localBytes, sizes.at(-1));

test('each scene can be added and removed without losing other picks in shared URLs', () => {
  for (const item of Object.keys(plates)) {
    const state = stateFrom(new URLSearchParams('items=Wikipedia,Your+files&gb=512'));
    const query = new URLSearchParams();
    stateTo(query, {...state, items: toggleItem(state.items, item)});
    const restored = stateFrom(query);
    assert.deepEqual(restored.items, ['Wikipedia', item, 'Your files']);
    assert.deepEqual({...restored, items: toggleItem(restored.items, item)}, state);
    assert.deepEqual(state.items, ['Wikipedia', 'Your files']);
  }
});

test('the unselected example uses the actual almanac without adding it to the build', () => {
  const almanac = new URL('../../../../assets/almanac.wasm', import.meta.url);
  const bytes = statSync(almanac).size;
  assert.equal(bytes, examples.Apps.bytes);
  for (const picks of [[], ['Maps', 'Your files']]) {
    const before = [...picks];
    const preview = compare(picks);
    assert.equal(preview.preview, true);
    assert.equal(preview.limit, Math.floor(128e9 / bytes));
    assert.deepEqual(preview.unknown, before);
    assert.deepEqual(picks, before);
  }
});

test('only complete measured sets count; unknown editions and absent local files stay separate', () => {
  const sample = Object.values(examples).reduce((sum, {bytes}) => sum + bytes, 0);
  const unknown = items.filter(item => !examples[item]);
  assert.deepEqual(compare(items).unknown, unknown);
  const local = compare(items, 346);
  assert.equal(local.preview, false);
  assert.deepEqual(local.unknown, unknown.filter(item => item !== 'Your files'));
  assert.equal(local.total, sample + 346);
  assert.equal(local.limit, Math.floor(128e9 / local.total));
});

test('paper density keeps the same grouping across all card positions and accounts for a partial last sheet', () => {
  for (const bytes of [1, examples.Apps.bytes, 62_172, 206_200_909, 30e9, 32e9]) {
    const picks = ['Your files'];
    const {unit} = compare(picks, bytes);
    assert.ok(Number.isSafeInteger(unit) && unit >= 1);
    for (const size of sizes) {
      const result = compare(picks, bytes, size);
      assert.equal(result.unit, unit);
      assert.equal(result.limit, Math.floor(size * 1e9 / bytes));
      assert.ok((result.sheets - 1) * unit < result.limit);
      assert.ok(result.sheets * unit >= result.limit);
      assert.ok(result.sheets <= 360);
    }
  }
});

test('zero-byte, exact-fit and oversized local inputs do not fall back to an example', () => {
  for (const bytes of [0, 128e9, 128e9 + 1]) {
    const result = compare(['Your files'], bytes);
    assert.equal(result.preview, false);
    assert.deepEqual(result.unknown, []);
    assert.equal(result.total, bytes);
    assert.equal(result.limit, bytes === 128e9 ? 1 : 0);
    assert.equal(result.sheets, result.limit);
  }
});
