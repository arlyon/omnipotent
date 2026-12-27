import { Wllama, type WllamaLogger } from '@wllama/wllama';
import { hardwareGPU, watch } from './inference-watch.ts';
import wasm from '@wllama/wllama/esm/wasm/wllama.wasm?url';
import { weights } from './model-library.ts';
import { inference, preferences } from './preferences.svelte.ts';

type Report = (text: string) => void;
type Runtime = { engine: Wllama; backend: string; gpu: boolean };
let gpuFailed = false;

async function start(blob: Blob, gpu: boolean, signal: AbortSignal, status: Report): Promise<Runtime> {
  let layers = 0;
  const logger = (level: keyof WllamaLogger) => (...args: unknown[]) => {
    const line = String(args[0]);
    const match = /offloaded (\d+)\/\d+ layers to GPU/.exec(line);
    if (match) layers = Number(match[1]);
    // In CPU mode the runtime deliberately returns null from requestAdapter.
    if (!gpu && line.includes('ggml_webgpu: Failed to get an adapter')) return;
    console[level](...args);
  };
  const engine = new Wllama({ default: wasm }, { logger: {
    log: logger('log'), debug: logger('debug'), warn: logger('warn'), error: logger('error'),
  } });
  const threads = crossOriginIsolated ? Math.min(4, navigator.hardwareConcurrency || 1) : 1;
  status(gpu ? 'Starting WebGPU…' : 'Starting WebAssembly…');
  try {
    await watch(signal, () => engine.loadModel([blob], {
      n_ctx: 4096, n_parallel: 1, n_threads: threads, n_gpu_layers: gpu ? 99999 : 0,
    }));
    const backend = layers ? 'WebGPU' : `CPU · ${engine.getNumThreads()} threads`;
    return { engine, backend, gpu: layers > 0 };
  } catch (error) {
    await engine.exit();
    throw error;
  }
}

async function loadChatModel(selection: string, signal: AbortSignal, status: Report) {
  if (!isSecureContext) throw new Error('Local chat needs HTTPS or localhost.');
  const gpu = (navigator as Navigator & { gpu?: Parameters<typeof hardwareGPU>[0] }).gpu;
  const available = !gpuFailed && hardwareGPU(gpu);
  const blob = await watch(signal, (pulse, active) => weights(selection, active, message => {
    pulse();
    status(message);
  }));
  signal.throwIfAborted();
  if (await available) {
    try { return await start(blob, true, signal, status); }
    catch (error) {
      signal.throwIfAborted();
      gpuFailed = true;
      console.warn('WebGPU initialization failed; using CPU.', error);
    }
  }
  return start(blob, false, signal, status);
}

// Search and chat share startup, but only one generation may run at once.
let runtime: Runtime | undefined;
let loading: Promise<Runtime> | undefined;
let notify: Report | undefined;
let phase = '';
let queue = Promise.resolve();
let loadedSelection = '';
function ready(signal: AbortSignal) {
  const selection = preferences.chat;
  if (runtime && loadedSelection === selection) return Promise.resolve(runtime);
  if (loading) return loading;
  inference.busy = true;
  loading = (async () => {
    if (runtime) {
      await runtime.engine.exit();
      runtime = undefined;
      inference.backend = '';
    }
    const value = await loadChatModel(selection, signal, text => { phase = text; notify?.(text); });
    loadedSelection = selection;
    inference.backend = value.backend;
    return runtime = value;
  })().finally(() => { loading = undefined; phase = ''; inference.busy = false; });
  return loading;
}

export function preload(signal: AbortSignal) {
  // A search must still return its ordinary results without an installed model.
  if (!signal.aborted && !inference.busy) void ready(signal).catch(() => {});
}

export function generate(prompt: string, signal: AbortSignal, status: Report, update: Report, started = performance.now()) {
  status('Waiting for local inference…');
  const task = queue.then(async () => {
    signal.throwIfAborted();
    const report = (text: string) => { if (!signal.aborted) status(text); };
    notify = report;
    if (phase) report(phase);
    let local: Runtime;
    try { local = await ready(signal); }
    finally { notify = undefined; }
    signal.throwIfAborted();
    try {
      inference.busy = true;
      return await watch(signal, (pulse, active) => complete(local, prompt, active, report, update, started, pulse));
    } catch (error) {
      if (!(error instanceof RangeError)) {
        if (!signal.aborted && local.gpu) gpuFailed = true;
        runtime = undefined;
        inference.backend = '';
        await local.engine.exit();
      }
      throw error;
    } finally { inference.busy = false; }
  });
  queue = task.then(() => {}, () => {});
  return task;
}

async function complete({engine, backend}: Runtime, prompt: string, signal: AbortSignal, status: Report, update: Report, started: number, pulse: () => void) {
  status(`Processing context · ${backend}`);
  const tokens = await engine.tokenize(prompt);
  signal.throwIfAborted();
  if (tokens.length > 3800) throw new RangeError('Too much context. Start a new chat or ask a shorter question.');
  pulse();
  let first = 0;
  let processed = -1;
  let rate = 0;
  let stage = 'Processing context';
  const report = () => status(`${stage} · ${backend} · ${Math.floor((performance.now() - started) / 1000)}s`);
  report();
  const timer = setInterval(report, 1000);
  const stopTimer = () => clearInterval(timer);
  signal.addEventListener('abort', stopTimer, { once: true });
  let text = '';
  // llama.cpp suppresses LFM's special call tokens. Stop at the complete list
  // before the model can invent a tool result; validate every call separately.
  const finished = new AbortController();
  const abortSignal = AbortSignal.any([signal, finished.signal]);
  try {
    await engine.createCompletion({ prompt, temperature: 0, max_tokens: 256, stream: true, abortSignal, return_progress: true,
      stop: ['<|im_end|>'], onData(chunk) {
        if (abortSignal.aborted) return;
        if (chunk.timings?.predicted_per_second) rate = chunk.timings.predicted_per_second;
        const progress = chunk.prompt_progress;
        if (!first && progress && progress.processed > processed && progress.total > 0) {
          processed = progress.processed;
          stage = `Processing context ${Math.min(100, Math.floor(100 * (processed + progress.cache) / progress.total))}%`;
          report();
          pulse();
        }
        const delta = chunk.choices?.[0]?.text;
        if (!delta) return;
        pulse();
        if (!first) {
          first = performance.now();
          stage = 'Generating';
          report();
        }
        text += delta;
        const value = text.trim();
        if (/^\[(?:[a-z_]\w*(?:\(.*)?)?$/is.test(value)) {
          if (/^\[\w+\(/.test(value) && value.endsWith(')]')) finished.abort();
        } else update(text);
      } });
  } catch (error) {
    if (!finished.signal.aborted) throw error;
  } finally {
    stopTimer();
    signal.removeEventListener('abort', stopTimer);
  }
  signal.throwIfAborted();
  if (first) performance.measure('local-generation', { start: started, detail: {
    backend, firstTokenMs: Math.round(first - started), tokensPerSecond: rate || null,
  } });
  return finished.signal.aborted ? `<|tool_call_start|>${text.trim()}<|tool_call_end|>` : text.trim();
}
