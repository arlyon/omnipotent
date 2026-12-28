import { chatFolder } from './model-assets.ts';
import { deviceFetch } from '../../shared/device.ts';
import { archiveKey, readModel, streamModel, validArchive, type InstalledModel } from './model-loader.ts';

const revision = '8ed288026e23958ad9dfa92d53ed773a8eee7125';
const origin = `https://huggingface.co/LiquidAI/LFM2.5-1.2B-Instruct-GGUF/tree/${revision}`;
const filename = /^LFM2\.5-1\.2B-Instruct-([A-Z0-9_-]+)\.gguf$/;
const defaultFile = 'LFM2.5-1.2B-Instruct-Q4_K_M.gguf';
const defaultSize = 730895168;

export function chatChoices(model: InstalledModel) {
  if (!validArchive(model) || model.revision !== revision || model.origin_uri !== origin) return [];
  return model.files.flatMap(file => {
    const quantization = filename.exec(file?.path)?.[1];
    if (!quantization || !Number.isSafeInteger(file.bytes) || file.bytes <= 0 ||
        !Number.isSafeInteger(file.id) || file.id < 0 || (file.path === defaultFile && file.bytes !== defaultSize) ||
        model.files.filter(other => other?.path === file.path).length !== 1) return [];
    return [{ value: `${archiveKey(model)}/${file.path}/${file.bytes}`, quantization, model, file }];
  });
}

// The file ID is resolved again on a cache miss; never fetch a URL from a preference.
export function chatSpec(selection: string) {
  if (!selection) return { fileName: defaultFile, size: defaultSize, quantization: 'Q4_K_M' };
  const [collection, generation, fileName, bytes, ...extra] = selection.split('/');
  const quantization = filename.exec(fileName)?.[1];
  const size = Number(bytes);
  if (!quantization || extra.length || !/^[a-z][a-z0-9-]{0,63}$/.test(collection) || !/^[1-9]\d*$/.test(generation) ||
      !Number.isSafeInteger(size) || size <= 0 || (fileName === defaultFile && size !== defaultSize)) {
    throw new Error('Invalid model selection. Choose another model in Settings.');
  }
  return { fileName, size, quantization };
}

export async function installedModels(signal?: AbortSignal): Promise<InstalledModel[]> {
  const response = await deviceFetch('/models', { redirect: 'error', signal });
  if (!response.ok) throw new Error('Could not read the installed models.');
  const models: unknown = await response.json();
  if (!Array.isArray(models)) throw new Error('Invalid model catalog.');
  return models.filter(validArchive);
}

export async function chatDirectory(create = false) {
  const root = await navigator.storage?.getDirectory?.().catch(() => undefined);
  try { return await root?.getDirectoryHandle(chatFolder, { create }); }
  catch (e) { if (e instanceof DOMException && e.name === 'NotFoundError') return; throw e; }
}

export function cacheKey(selection: string) {
  return `${revision}-${chatSpec(selection).fileName}`;
}

export async function weights(selection: string, signal: AbortSignal, status: (text: string) => void) {
  const { fileName, size } = chatSpec(selection);
  const directory = await chatDirectory(true);
  const handle = await directory?.getFileHandle(cacheKey(selection), { create: true });
  const cached = await handle?.getFile();
  if (cached?.size === size) return cached;
  signal.throwIfAborted();
  status('Looking for LFM2.5 in your library…');
  const candidates = (await installedModels(signal)).flatMap(chatChoices);
  const found = candidates.find(item => selection ? item.value === selection : item.file.path === fileName);
  if (!found) throw new Error(`The selected ${fileName} is unavailable. Check Settings → Models.`);
  const url = `/models/${archiveKey(found.model)}/${found.file.id}`;
  let loaded = 0;
  function progress(count: number) {
    loaded += count;
    status(`Loading local model · ${Math.floor(loaded / size * 100)}%`);
  }
  if (!handle) return new Blob([await readModel(url, size, deviceFetch, progress, signal)]);
  // OPFS publishes the new file only on close; a failed stream is never a cache hit.
  const writer = await handle.createWritable();
  try {
    await streamModel(url, size, writer, deviceFetch, progress, signal);
    signal.throwIfAborted();
    await writer.close();
    return await handle.getFile();
  } catch (error) {
    await writer.abort().catch(() => {});
    throw error;
  }
}
