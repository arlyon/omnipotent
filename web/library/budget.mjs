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
// Reading and catalogue management are separate lazy routes. Charge all
// shared chunks (and any unrecognised output) to both journeys.
const settings = total.filter(path => /^assets\/(Settings|Catalogue|Storage|DeviceInfo|Downloads|Sources)-/.test(path));
const reader = total.filter(path => /^assets\/(ArticleReader|reader)-/.test(path));
if (!settings.length || !reader.length || [...settings, ...reader].some(file => initial.has(file))) throw new Error('Expected lazy reader and settings routes.');
measure('UI including the article reader', total.filter(file => !settings.includes(file)), 56);
const shell = total.filter(file => !reader.includes(file) && !/^assets\/(Storage|DeviceInfo|Downloads|Catalogue|Sources)-/.test(file));
for (const screen of ['Storage','DeviceInfo','Downloads','Catalogue','Sources','Models']) {
  const assets = files.filter(file => file.startsWith(`assets/${screen}-`) || (screen==='Models' && file.startsWith('assets/model-library-')));
  if (!assets.length || assets.some(file => initial.has(file))) throw new Error(`Expected lazy ${screen} screen.`);
  measure(`UI including Settings and ${screen}`, [...shell,...assets], 56);
}
const inference = readdirSync('dist/inference').map(name => join('inference', name));
measure('Embedding worker including tokenizer and Q4 kernel', inference, 32);
measure('MapLibre, map UI, styles and worker', maps, 512);
measure('On-demand chat and inference glue', chat.filter(file => !file.endsWith('.wasm') && !file.startsWith('assets/Models-')), 64);
measure('On-demand llama.cpp WASM', chat.filter(file => file.endsWith('.wasm')), 3072);
