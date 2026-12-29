import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { gzipSync } from 'node:zlib';

function buildManifest() {
  try { return JSON.parse(readFileSync('dist/.vite/manifest.json', 'utf8')); }
  catch (cause) { throw new Error('Cannot read the Vite manifest. Run the production build first.', { cause }); }
}
const manifest = buildManifest();
const entry = Object.keys(manifest).find((name) => manifest[name].isEntry);
if (!entry) throw new Error('Expected a production entry point.');
const initial = new Set(['index.html']);
function visit(name) {
  const { file, css, imports } = manifest[name];
  if (initial.has(file)) return;
  initial.add(file);
  for (const asset of css ?? []) initial.add(asset);
  for (const dependency of imports ?? []) visit(dependency);
}
visit(entry);
const files = readdirSync('dist', { recursive: true });
const maps = files.filter(path => /^assets\/(MapView-|maplibre-gl-)/.test(path));
if (!maps.length || maps.some(path => initial.has(path))) throw new Error('Expected a separate map renderer.');
const chat = files.filter(path => /^assets\/(Chat-|Models-|model-library-|wllama-)/.test(path));
if (!chat.some(file => file.endsWith('.wasm')) || chat.some(file => initial.has(file))) throw new Error('Expected a separate chat runtime.');
const total = files.filter(name => /\.(html|js|css)$/.test(name) && !name.startsWith('inference/') && !maps.includes(name) && !chat.includes(name));
if ([...initial].some((file) => file.startsWith('inference/'))) throw new Error('Inference must not load with the UI shell.');
function measure(label, files, budgetKiB) {
  const size = [...files].reduce((sum, path) => sum + gzipSync(readFileSync(join('dist', path))).byteLength, 0);
  console.log(`${label}: ${(size / 1024).toFixed(2)} KiB gzip / ${budgetKiB} KiB budget`);
  if (size > budgetKiB * 1024) process.exitCode = 1;
}
measure('Initial UI including feTS', initial, 48);
// Follow static dependencies for each actual journey. Lazy children are charged
// only when visited; filenames alone must not charge Places to the reader.
function journey(source, parent) {
  const assets = new Set(initial);
  function add(name) {
    const item = manifest[name];
    if (!item) throw new Error(`Missing journey entry: ${name}`);
    if (assets.has(item.file)) return;
    assets.add(item.file);
    for (const css of item.css ?? []) assets.add(css);
    for (const dependency of item.imports ?? []) add(dependency);
  }
  if (parent) add(parent);
  add(source);
  return assets;
}
measure('UI including the article reader', journey('src/ArticleReader.svelte'), 56);
for (const screen of ['Storage','DeviceInfo','Downloads','Catalogue','Sources','Models']) {
  const assets = journey(`src/${screen}.svelte`, 'src/Settings.svelte');
  if (initial.has(manifest[`src/${screen}.svelte`].file)) throw new Error(`Expected lazy ${screen} screen.`);
  measure(`UI including Settings and ${screen}`, assets, 56);
}
// Geography is an explicit lazy destination, not part of opening Settings or
// ordinary Browse. Its 64 KiB ceiling includes all Catalogue dependencies.
measure('UI including geographic catalogue', journey('src/CoverageBrowser.svelte', 'src/Settings.svelte'), 64);
const inference = readdirSync('dist/inference').map(name => join('inference', name));
measure('Embedding worker including tokenizer and Q4 kernel', inference, 32);
measure('MapLibre, map UI, styles and worker', maps, 512);
measure('On-demand chat and inference glue', chat.filter(file => !file.endsWith('.wasm') && !file.startsWith('assets/Models-')), 64);
measure('On-demand llama.cpp WASM', chat.filter(file => file.endsWith('.wasm')), 3072);
