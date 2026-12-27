type GPU = { requestAdapter(options: { powerPreference: 'high-performance' }): Promise<{
  info?: { isFallbackAdapter?: boolean }; isFallbackAdapter?: boolean;
} | null> };

// Some browsers expose navigator.gpu without a usable adapter. Prefer WASM
// over a software adapter or a driver that doesn't respond to discovery.
export async function hardwareGPU(gpu?: GPU) {
  if (!gpu) return false;
  try {
    const adapter = await watch(AbortSignal.timeout(5000), () => gpu.requestAdapter({ powerPreference: 'high-performance' }));
    return !!adapter && !(adapter.info?.isFallbackAdapter ?? adapter.isFallbackAdapter);
  } catch { return false; }
}

export class InferenceStall extends Error {
  constructor() { super('Local inference stopped responding. Retry to restart the model.'); }
}

// An unresponsive worker may never settle its promise, even after abort.
// Race it explicitly so the next request can acquire the inference slot.
export async function watch<T>(signal: AbortSignal, run: (pulse: () => void, active: AbortSignal) => Promise<T>, idleMs = 90_000): Promise<T> {
  signal.throwIfAborted();
  const timeout = new AbortController();
  const active = AbortSignal.any([signal, timeout.signal]);
  let timer: ReturnType<typeof setTimeout>;
  function pulse() {
    clearTimeout(timer);
    if (!active.aborted) timer = setTimeout(() => timeout.abort(new InferenceStall()), idleMs);
  }
  let rejectStop: (reason: unknown) => void;
  const stop = new Promise<never>((_, reject) => { rejectStop = reject; });
  const abort = () => rejectStop(active.reason);
  active.addEventListener('abort', abort, { once: true });
  pulse();
  try { return await Promise.race([stop, run(pulse, active)]); }
  finally {
    clearTimeout(timer!);
    active.removeEventListener('abort', abort);
  }
}
