// The local Q4 export uses the identical tokenizer and query prompt as the bundle.
export const modelPath = '/model/embeddinggemma2-q4-daa72c51';
export const modelRevision = 'daa72c51243991dfcaf9f9137d2c573d8f7790c0';
const repository = 'https://huggingface.co/onnx-community/embeddinggemma-2-ONNX';
export const modelOrigin = `${repository}/tree/${modelRevision}`;
const upstream = `${repository}/resolve/${modelRevision}`;
export function modelDownload(name: ModelFile) {
  return `${upstream}${name.startsWith('model_') ? '/onnx' : ''}/${name}`;
}
export const modelFiles = {
  'model_q4.onnx_data': { bytes: 174028800, sha256: 'c3975f2d1ab7a1878ae31a7d7a9b7804a827aff3800b60dfceafce21cac3df49' },
  'tokenizer.json': { bytes: 32170510, sha256: '4d777ef5bdc1aa36227abdfb77c3e49e7b9c892d16e1b6bda41c393504828be4' },
  'tokenizer_config.json': { bytes: 1599, sha256: '17bd5d6e9364ca49a534e1502076593317c298d4a663623091ed45388f004874' },
} as const;

// Literal so the UI can show the total without bundling the worker's file table.
export const modelBytes = 206_200_909;
export type ModelFile = keyof typeof modelFiles;

export const modelCache = 'omnipotent-embeddinggemma2-q4-daa72c51';
export type Request = { kind: 'load'; offline: boolean; source: string; port?: MessagePort } | { kind: 'embed'; text: string };
export type Reply =
  | { kind: 'progress'; loaded: number; total: number }
  | { kind: 'ready'; backend: 'WebGPU' | 'WebAssembly' }
  | { kind: 'vector'; values: number[] }
  | { kind: 'error'; message: string };
