// Packaged examples, not estimates of entire categories. The model manifest
// describes the three pinned browser files; the model itself isn't fetched.
export const examples = {
  'AI models': {label: 'EmbeddingGemma 2 · Q4', source: 'web/library/src/model-assets.ts', bytes: 206_200_909},
  Education: {label: '3D enclosure · GLB', source: 'assets/models/omnipotent/omnipotent-2k.glb', bytes: 12_790_196},
  Reference: {label: 'File formats · JSON', source: 'assets/data/xberg-formats.json', bytes: 62_172},
  Apps: {label: 'Almanac · WASM', source: 'assets/almanac.wasm', bytes: 12_093}
};

export function measure({items, storage}, localBytes, copies = 1) {
  const capacity = storage * 1e9;
  let unit = 0;
  const unknown = [];
  for (const item of items) {
    const bytes = item === 'Your files' ? localBytes : examples[item]?.bytes;
    if (bytes == null) unknown.push(item);
    else unit += bytes;
  }
  const limit = unit ? Math.floor(capacity / unit) : 0;
  const sets = Math.max(1, Math.min(copies, limit));
  const total = sets * unit;
  return {unknown, limit, sets, total, capacity, fraction: total / capacity};
}

export function amount(bytes) {
  const exponent = Math.min(4, Math.floor(Math.log10(Math.max(1, bytes)) / 3));
  const number = (bytes / 1000 ** exponent).toLocaleString('en', {maximumFractionDigits: 2});
  return `${number} ${['B','kB','MB','GB','TB'][exponent]}`;
}
