import {test} from 'node:test';
import assert from 'node:assert/strict';
import {calendarAt, targetDays, cartridgeWh, dailyPower, endurance, estimate} from './power.mjs';
import {scheduleDefaults} from '../catalogue.mjs';

test('endurance compares usable joules and follows the battery schedule', () => {
  const {total,days} = estimate({...scheduleDefaults,batteries:1});
  const {pi,device} = endurance(1,total);
  assert.equal(pi.stored,266400);
  assert.equal(pi.usable,213120);
  assert.equal(Math.round(pi.seconds/60),1161);
  assert.equal(device.stored,252720);
  assert.equal(device.usable,202176);
  assert.equal(Math.floor(device.seconds/86400),days);
  assert.equal(endurance(2,total).device.seconds,2*device.seconds);
  assert.equal(endurance(1,total*2).device.seconds,device.seconds/2);
  assert.equal(endurance(0,total).device,null);
});

function near(actual, expected) {
  assert.ok(Math.abs(actual - expected) < 1e-9, `${actual} ≠ ${expected}`);
}
const usage = {
  batteries: 1, idleMA: 2.5, searches: 24, seconds: 5,
  searchMA: 120, minutes: 2, transferMA: 220, nightMA: .05
};

test('the one-year standby timeline runs from April 1 to the next April 1', () => {
  assert.equal(calendarAt(10), 'April 1, 10:00');
  assert.equal(calendarAt(30 * 24), 'May 1, 00:00');
  assert.equal(targetDays, 365);
  assert.equal(calendarAt(targetDays * 24 - 1), 'March 31, 23:00');
  assert.equal(calendarAt(targetDays * 24), 'April 1, 00:00');
});

test('one cartridge: 80% usable, active periods replace exactly four idle minutes', () => {
  const day = dailyPower(usage);
  near(cartridgeWh, 56.16);
  near(day.budget, 56160 / 365);
  near(day.mWh.idle, 98.45);
  near(day.mWh.search, 13.2);
  near(day.mWh.transfer, 24.2);
  near(day.mWh.night, 1.98);
  near(day.total, 137.83);
  near(day.remaining, 56160 / 365 - 137.83);
  assert.equal(day.days, 407);
});

test('idle limits and overnight off; two cartridges double budget, not load', () => {
  for (const idleMA of [2, 3.5]) {
    const day = dailyPower({...usage, idleMA, searches: 0, minutes: 0, nightMA: 0, batteries: 2});
    near(day.total, idleMA * 3.3 * 12);
    near(day.budget, 112320 / 365);
    assert.equal(day.days, Math.floor(112320 / day.total));
  }
});

test('over-budget runs are not clamped; USB-only keeps daily energy but has no battery estimate', () => {
  const peak = {...usage, searches: 60, seconds: 30, minutes: 60};
  const day = dailyPower(peak);
  near(day.mWh.idle, 10.5 * 3.3 * 2.5);
  assert.ok(day.remaining < 0);
  const usb = dailyPower({...peak, batteries: 0});
  near(usb.total, day.total);
  for (const field of ['days', 'budget', 'remaining']) assert.equal(usb[field], null);
});
