import { modelBytes, modelDownload, modelFiles, modelOrigin, modelPath, modelRevision, type ModelFile } from './model-assets.ts';

export type InstalledModel = {
  collection: string;
  generation: number;
  origin_uri: string | null;
  revision: string | null;
  files: { id: number; path: string; bytes: number }[];
};
const localRequest = { mode: 'same-origin', credentials: 'omit', redirect: 'error', cache: 'no-store' } as const;

async function verified(data: Uint8Array<ArrayBuffer>, hash: string) {
  const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', data));
  return Array.from(digest, byte => byte.toString(16).padStart(2, '0')).join('') === hash;
}

// Read each response with a hard bound, including servers that omit Content-Length.
async function read(response: Response, data: Uint8Array<ArrayBuffer> | FileSystemWritableFileStream, start: number, bytes: number, progress: (bytes: number) => void) {
  if (!response.body) throw new Error('The model response has no body.');
  const reader = response.body.getReader();
  let offset = 0;
  try {
    for (;;) {
      const { value, done } = await reader.read();
      if (done) break;
      if (offset + value.length > bytes) throw new Error('Unexpected model size.');
      if (data instanceof Uint8Array) data.set(value, start + offset);
      else await data.write(value);
      offset += value.length;
      progress(value.length);
    }
    if (offset !== bytes) throw new Error('The model download ended early.');
  } catch (error) {
    await reader.cancel().catch(() => {});
    throw error;
  } finally { reader.releaseLock(); }
}

export async function readModel(url: string, bytes: number, request: typeof fetch = fetch, progress: (bytes: number) => void = () => {}, signal?: AbortSignal) {
  if (!Number.isSafeInteger(bytes) || bytes <= 0) throw new Error('Invalid model size.');
  const data = new Uint8Array(bytes);
  await streamModel(url, bytes, data, request, progress, signal);
  return data;
}

export async function streamModel(url: string, bytes: number, data: Uint8Array<ArrayBuffer> | FileSystemWritableFileStream, request: typeof fetch, progress: (bytes: number) => void, signal?: AbortSignal) {
  let offset = 0;
  for (;;) {
    const start = offset;
    const response = await request(url, { ...localRequest, signal, headers: start ? { Range: `bytes=${start}-` } : {} });
    const length = response.headers.get('Content-Length');
    if (response.status !== (start ? 206 : 200) ||
        response.headers.get('Content-Range') !== (start ? `bytes ${start}-${bytes - 1}/${bytes}` : null) ||
        (length !== null && Number(length) !== bytes - start) ||
        response.headers.get('Content-Type')?.split(';')[0].trim() !== 'application/octet-stream') {
      await response.body?.cancel();
      throw new Error('The installed model response is unavailable or invalid.');
    }
    try {
      await read(response, data, start, bytes - start, n => { offset += n; progress(n); });
      return;
    } catch (cause) {
      // One retry after a network interruption, never on cancellation or a bad body.
      if (!(cause instanceof TypeError) || signal?.aborted || start || !offset || offset >= bytes) throw cause;
    }
  }
}

export function archiveKey(m: InstalledModel) {
  return `${m.collection}/${m.generation}`;
}

export function validArchive(m: InstalledModel) {
  return typeof m?.collection === 'string' && /^[a-z][a-z0-9-]{0,63}$/.test(m.collection) &&
    Number.isSafeInteger(m.generation) && m.generation > 0 && Array.isArray(m.files);
}

export function embeddingPath(name: ModelFile) {
  return name.startsWith('model_') ? `onnx/${name}` : name;
}

function embeddingFile(model: InstalledModel, name: ModelFile) {
  const matches = model.files.filter(file => file?.path === embeddingPath(name));
  const file = matches[0];
  return matches.length === 1 && file.bytes === modelFiles[name].bytes && Number.isSafeInteger(file.id) && file.id >= 0 ? file : undefined;
}

export function supportsSearch(m: InstalledModel) {
  return validArchive(m) && m.revision === modelRevision && m.origin_uri === modelOrigin &&
    (Object.keys(modelFiles) as ModelFile[]).every(name => embeddingFile(m, name));
}

export function createModelLoader(options: {
  origin: string;
  source?: string;
  offline: boolean;
  embedded?: boolean;
  cache?: Pick<Cache, 'match' | 'delete' | 'put'>;
  request?: typeof fetch;
  progress: (loaded: number, total: number) => void;
}) {
  const request = options.request ?? fetch;
  let loaded = 0;
  let source: Promise<InstalledModel | boolean> | undefined;
  let reported = 0;
  function progress(bytes: number) {
    loaded += bytes;
    if (loaded - reported >= 4 * 1024 * 1024 || loaded === modelBytes) {
      options.progress(loaded, modelBytes);
      reported = loaded;
    }
  }
  async function discover(): Promise<InstalledModel | boolean> {
    const response = await request('/models', localRequest);
    if (response.ok && response.headers.get('Content-Type')?.startsWith('application/json')) {
      const models: unknown = await response.json();
      if (!Array.isArray(models)) throw new Error('Invalid installed model manifest.');
      const candidates = models.filter((item): item is InstalledModel => item?.revision === modelRevision && item?.origin_uri === modelOrigin && validArchive(item));
      const model = options.source ? candidates.find(m => archiveKey(m) === options.source) : candidates.find(supportsSearch) ?? candidates[0];
      if (model) return model;
    } else if (!response.ok && response.status !== 404) throw new Error('The model host is unavailable.');
    if (options.source) throw new Error('The selected search model is unavailable. Choose another in Settings → Models.');
    if (options.embedded) return false;
    const legacy = await request(`${modelPath}/manifest.json`, localRequest);
    if (!legacy.ok && legacy.status !== 404) throw new Error('The model host is unavailable.');
    return legacy.ok && legacy.headers.get('Content-Type')?.startsWith('application/json')
      ? (await legacy.json()).hosted === true : false;
  }
  return async function asset(name: ModelFile): Promise<Uint8Array<ArrayBuffer>> {
    const expected = modelFiles[name];
    const url = new URL(`${modelPath}/${name}`, options.origin);
    const hit = await options.cache?.match(url);
    if (hit) {
      const data = new Uint8Array(await hit.arrayBuffer());
      if (data.byteLength === expected.bytes) {
        progress(data.length);
        options.progress(loaded, modelBytes);
        return data;
      }
      await options.cache?.delete(url);
    }
    const selected = await (source ??= discover());
    let data: Uint8Array<ArrayBuffer>;
    if (typeof selected !== 'boolean') {
      const file = embeddingFile(selected, name);
      if (!file) throw new Error(`The installed model is missing a matching ${embeddingPath(name)}.`);
      // Manifest paths are identities, never URLs. Only resource IDs reach the transport.
      data = await readModel(`/models/${encodeURIComponent(selected.collection)}/${selected.generation}/${file.id}`, expected.bytes, request, progress);
    } else {
      if (options.offline && !selected) throw new Error('Search is not cached. Turn off Offline only in Settings to download it.');
      const response = selected
        ? await request(options.offline ? `${url.href}?cached` : url, localRequest)
        : await request(modelDownload(name), { mode: 'cors', credentials: 'omit', referrerPolicy: 'no-referrer' });
      if (!response.ok) throw new Error('The host has not made the browser model available.');
      data = new Uint8Array(expected.bytes);
      await read(response, data, 0, expected.bytes, progress);
      // Direct downloads bypass the device's signed installation transaction.
      if (!selected && !await verified(data, expected.sha256)) throw new Error('The browser model failed its integrity check.');
    }
    if (options.cache) await options.cache.put(url, new Response(data)).catch(() => console.warn('Search model could not be cached.'));
    return data;
  };
}
