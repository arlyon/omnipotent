import test from 'node:test';
import assert from 'node:assert/strict';
import { nextFit, readings } from './runtime.mjs';

const builds = [
  {batteries:1,usb:false}, {batteries:2,usb:false},
  {batteries:0,usb:true}, {batteries:1,usb:true}, {batteries:2,usb:true},
];
const unplugged = {batteries:0,usb:false};
function fit(build) {
  return {...build, closed:build.batteries === 1 && !build.usb};
}

test('every powered transition preserves power, and every build disconnects and refits', () => {
  const changes = {
    '[data-stack="battery"]': s => s.batteries++,
    '[data-layer="battery"]': s => s.batteries--,
    '[data-stack="usb"]': s => s.usb=true,
    '[data-layer="usb"]': s => s.usb=false,
    '#housing': s => s.closed=true,
  };
  for (const a of [...builds, unplugged]) for (const b of [...builds, unplugged]) {
    const current = fit(a);
    for (let i=0; i<5; i++) {
      const control = nextFit(current, b);
      if (!control) break;
      changes[control](current);
      if (current.batteries !== 1 || current.usb) current.closed = false;
      assert.ok(current.batteries >= 0 && current.batteries <= 2);
      if (b !== unplugged) assert.ok(current.batteries || current.usb);
    }
    assert.deepEqual(current, fit(b));
    assert.equal(nextFit(current,b),null);
  }
});

test('step evidence requires a selected card and real disclosure values, even for an empty catalogue', () => {
  const doc = {querySelector:selector => controls[selector]};
  const controls = {};
  assert.deepEqual(readings(doc), [null,null,null]);
  const select = controls['.media-choice select'] = {selectedIndex:0};
  assert.deepEqual(readings(doc), [null,null,null]);
  select.selectedIndex = 1;
  select.selectedOptions = [{textContent:'microSD · Card 2 · 1 GiB'}];
  controls['#storage:not([hidden]) > dl:last-of-type dd:last-child'] = {textContent:'1 GiB'};
  controls['#collections:not([hidden]) #offers:not([hidden]) .count small'] = {textContent:'0 available'};
  assert.deepEqual(readings(doc), ['microSD · Card 2 · 1 GiB','1 GiB total','0 available']);
});
