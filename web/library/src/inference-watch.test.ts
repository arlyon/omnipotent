import assert from 'node:assert/strict';
import test from 'node:test';
import { hardwareGPU, InferenceStall, watch } from './inference-watch.ts';

test('only a non-fallback adapter enables acceleration', async () => {
  assert.equal(await hardwareGPU(), false);
  assert.equal(await hardwareGPU({ requestAdapter: async () => null }), false);
  assert.equal(await hardwareGPU({ requestAdapter: async () => { throw new Error('disabled'); } }), false);
  assert.equal(await hardwareGPU({ requestAdapter: async () => ({info:{isFallbackAdapter:true}}) }), false);
  assert.equal(await hardwareGPU({ requestAdapter: async () => ({info:{isFallbackAdapter:false}}) }), true);
});

test('worker progress resets only the inactivity deadline and retry can run', async t => {
  t.mock.timers.enable({apis:['setTimeout']});
  let pulse: () => void;
  let worker: AbortSignal;
  const signal = new AbortController().signal;
  const pending = watch(signal, (progress, active) => {
    pulse = progress;
    worker = active;
    return new Promise<never>(() => {});
  });
  t.mock.timers.tick(80_000);
  pulse!();
  t.mock.timers.tick(80_000);
  assert.equal(worker!.aborted, false);
  t.mock.timers.tick(10_000);
  await assert.rejects(pending, InferenceStall);
  assert.equal(worker!.aborted, true);
  assert.equal(await watch(signal, async () => 'recovered'), 'recovered');
});

test('Stop interrupts an unresponsive worker without waiting for its promise', async () => {
  const controller = new AbortController();
  const task = watch(controller.signal, () => new Promise<never>(() => {}));
  controller.abort();
  await assert.rejects(task, { name: 'AbortError' });
});
