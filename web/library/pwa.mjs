import { createHash } from 'node:crypto';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';

// Use the unseeded build template, never HTML containing a live device snapshot.
const template = readFileSync('dist/index.html', 'utf8');
if (!template.includes('id="bootstrap">null</script>')) throw new Error('Expected an empty bootstrap');
const shell = template.replace('<html ', '<html data-offline ');
const assets = readdirSync('dist', { recursive: true }).filter(file =>
  /^(assets|inference)\//.test(file) || /\.(woff2|webmanifest|png)$/.test(file)
).sort().map(file => `/${file}`);
const worker = readFileSync('service-worker.js', 'utf8');
writeFileSync('dist/maplibre-LICENSE.txt', readFileSync('node_modules/maplibre-gl/LICENSE.txt'));
const hash = createHash('sha256').update(worker).update(shell);
for (const file of assets) hash.update(file).update(readFileSync(`dist${file}`));
writeFileSync('dist/wllama-LICENSE.txt', readFileSync('node_modules/@wllama/wllama/LICENCE'));
const lazy = assets.filter(path => /^\/assets\/(MapView-|maplibre-gl-|Chat-|Models-|model-library-|wllama-)/.test(path));
const config = { assets, lazy, shell, version: hash.digest('hex').slice(0, 20) };
writeFileSync('dist/sw.js', `const config = ${JSON.stringify(config)};\n${worker}`);
