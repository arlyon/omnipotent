import test from 'node:test';
import assert from 'node:assert/strict';
import { workbench } from '../catalogue.mjs';
import { fittedParts, powerLabel, stacks, togglePart } from './power.mjs';

test('the five choices describe the exact Workbench stacks, including the USB-only build', () => {
  assert.deepEqual(stacks.map(powerLabel), [
    'USB-C base only', '1 battery cartridge', '2 battery cartridges',
    '1 battery cartridge + USB-C base', '2 battery cartridges + USB-C base',
  ]);
  for (const option of stacks) {
    const url = workbench({ finish: 'Camo', ...option }, 'device');
    const params = new URLSearchParams(url.split('#')[1]);
    const parts = fittedParts(option, 0);
    const labels = ['battery', 'battery', 'usb'];
    assert.deepEqual(params.get('stack').split(','), ['head', ...labels.filter((_, i) => parts[i])]);
  }
});

test('either cartridge can be fitted or removed independently; the final power source stays put', () => {
  for (const option of stacks) {
    for (const single of [0, 1]) {
      const parts = fittedParts(option, single);
      for (const i of [0, 1, 2]) {
        const expected = parts.slice();
        expected[i] = !parts[i];
        const result = togglePart(parts, i);
        if (!expected.includes(true)) {
          assert.equal(result, null);
          continue;
        }
        assert.deepEqual(fittedParts(result.power, result.single), expected);
        assert.ok(stacks.some(stack => stack.usb === result.power.usb && stack.batteries === result.power.batteries));
        const undo = togglePart(expected, i);
        assert.deepEqual(fittedParts(undo.power, undo.single), parts);
      }
    }
  }
});
