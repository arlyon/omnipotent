import test from 'node:test';
import assert from 'node:assert/strict';
import {angle, bounds, close, dialMinute, editTime, move, turn} from './schedule.mjs';
import {estimate} from '../power.mjs';

const overnight = {wake: 1380, duration: 240};

test('dial angles: 09:00 on the left, 15:00 at the top, midnight on the lower right', () => {
  assert.equal(dialMinute(-211, 0), 540);
  assert.equal(dialMinute(0, -211), 900);
  assert.equal(dialMinute(211, 211), 0);
  for (let time = 0; time < 1440; time++) {
    const a = angle(time);
    assert.ok(Math.abs(turn(time, dialMinute(-Math.cos(a), -Math.sin(a)))) < 1e-9);
  }
});

test('incremental turns track both directions through midnight, including a full revolution', () => {
  assert.equal(turn(1435, 5), 10);
  assert.equal(turn(5, 1435), -10);
  const stops = [1435, 5, 540, 900, 1435];
  const delta = stops.slice(1).reduce((sum, time, i) => sum + turn(stops[i], time), 0);
  assert.equal(delta, 1440);
  assert.deepEqual(move(overnight, 'arc', delta), overnight);
});

test('turning the arc preserves exact duration and daily cost, including at 24 hours', () => {
  for (const duration of [120, 791, 1440]) {
    const state = {...overnight, duration, batteries: 1, searches: 24, minutes: 2, night: 'sleep'};
    const shifted = move(state, 'arc', 97);
    assert.deepEqual(shifted, {wake: 37, duration});
    assert.deepEqual(estimate({...state, ...shifted}), estimate(state));
    assert.deepEqual(move(shifted, 'arc', -97), {wake: state.wake, duration});
  }
});

test('moving a handle always fixes the other endpoint; Home and End reach both limits', () => {
  for (const part of ['wake', 'sleep']) {
    const {min, now, max} = bounds(overnight, part);
    const start = move(overnight, part, min - now);
    const end = move(overnight, part, max - now);
    assert.equal(start.duration, part === 'wake' ? 1440 : 120);
    assert.equal(end.duration, part === 'wake' ? 120 : 1440);
    assert.deepEqual(move(start, part, -60), start);
    assert.deepEqual(move(end, part, 60), end);
    for (const delta of [-1500, -97, -1, 1, 100, 1500]) {
      const result = move(overnight, part, delta);
      if (part === 'wake') assert.equal(close(result), 180);
      else assert.equal(result.wake, 1380);
    }
  }
});

test('precise times wrap, equal times mean always open, short edits clamp only the edited endpoint', () => {
  assert.deepEqual(editTime(overnight, 'wake', 13), {wake: 13, duration: 167});
  assert.deepEqual(editTime(overnight, 'sleep', 121), {wake: 1380, duration: 181});
  const full = editTime(overnight, 'sleep', 1380);
  assert.deepEqual(full, {wake: 1380, duration: 1440});
  assert.deepEqual(editTime(overnight, 'wake', 180), {wake: 180, duration: 1440});
  assert.deepEqual(move(full, 'wake', 1), {wake: 1381, duration: 1439});
  assert.deepEqual(move(full, 'sleep', -1), {wake: 1380, duration: 1439});
  assert.deepEqual(editTime(overnight, 'wake', 130), {wake: 60, duration: 120});
  assert.deepEqual(editTime(overnight, 'sleep', 35), {wake: 1380, duration: 120});
});
