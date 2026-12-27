import test from 'node:test';
import assert from 'node:assert/strict';
import { leafPose } from './library.mjs';

test('the open library leaves a clear central opening for the machine', () => {
  for (let i = 0; i < 42; i++) {
    const left = leafPose(i, -1);
    const right = leafPose(i, 1);
    assert.equal(left.x + right.x, 1600);
    assert.equal(left.y, right.y);
    assert.equal(left.angle, -right.angle);
    // Project the corners of a 200 by 260 leaf onto the spread.
    const angle = right.angle * Math.PI / 180;
    const dx = 100 * Math.cos(angle) + 130 * Math.sin(angle);
    const dy = 100 * Math.sin(angle) + 130 * Math.cos(angle);
    assert.ok(right.x - dx > 920, `leaf ${i} crosses into the device opening`);
    assert.ok(right.y - dy > 0 && right.y + dy < 475);
  }
});

test('each illustrated cover gets a wide reveal rather than a page-edge sliver', () => {
  const topics = new Set();
  for (const side of [-1, 1]) {
    let previous;
    for (let i = 0; i < 42; i++) {
      const leaf = leafPose(i, side);
      if (previous) {
        const advance = (leaf.x - previous.x) * side;
        assert.ok(advance > 0);
        assert.equal(advance > 120, leaf.topic !== null);
      }
      if (leaf.topic !== null) topics.add(leaf.topic);
      previous = leaf;
    }
  }
  assert.equal(topics.size, 6);
});
