// Same central publisher as omnipotent-sync/src/catalog.rs.
const publisher = 'e5ce327e92c4999f6e1055351b01ae3b1721594be3fee634735bfd86ce41e1fe';
const hash = /^[a-f0-9]{64}$/;
const bytes = hex => Uint8Array.from(hex.match(/../g), pair => parseInt(pair, 16));

async function get(url, signal) {
  const response = await fetch(url, {signal});
  if (!response.ok) throw Error(`Registry returned ${response.status}`);
  return response;
}

export async function readPage(root, page, signal) {
  if (!hash.test(page.digest)) throw Error('Invalid page digest');
  const url = new URL(`pages/${page.digest}.json`, root);
  const data = await (await get(url, signal)).arrayBuffer();
  const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', data));
  if (data.byteLength !== page.bytes || !bytes(page.digest).every((n, i) => digest[i] === n)) {
    throw Error('Registry page does not match index');
  }
  return JSON.parse(new TextDecoder().decode(data));
}

export function releases(index, pages) {
  const rows = index.collections.concat(...pages);
  const ids = new Set();
  for (const row of rows) {
    if (typeof row.id !== 'string' || !/^[a-z][a-z0-9-]{0,63}$/.test(row.id) ||
        ids.has(row.id) || row.format !== 'omnibin' ||
        !hash.test(row.sha256) || !Number.isSafeInteger(row.bytes) || row.bytes <= 0 ||
        !Number.isSafeInteger(row.generation) || row.generation <= 0) throw Error('Invalid release');
    ids.add(row.id);
  }
  return rows;
}

export async function loadRegistry(root, progress) {
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), 60000);
  try {
    // Verify the exact signed bytes, not a re-serialization of parsed numbers.
    const wire = (await (await get(root, controller.signal)).text()).trim();
    const {index, signature} = JSON.parse(wire);
    const prefix = '{"index":', suffix = `,"signature":"${signature}"}`;
    if (index.publisher !== publisher || index.version !== 1 || !/^[a-f0-9]{128}$/.test(signature) ||
        !wire.startsWith(prefix) || !wire.endsWith(suffix)) throw Error('Unexpected registry');
    const key = await crypto.subtle.importKey('raw', bytes(publisher), 'Ed25519', false, ['verify']);
    const message = 'omnipotent-index-v1\n' + wire.slice(prefix.length, -suffix.length);
    if (!await crypto.subtle.verify('Ed25519', key, bytes(signature), new TextEncoder().encode(message))) {
      throw Error('Invalid index signature');
    }
    const pages = index.pages ?? [];
    const results = [];
    let next = 0, completed = 0;
    async function worker() {
      while (next < pages.length) {
        const i = next++;
        results[i] = await readPage(root, pages[i], controller.signal);
        progress(++completed, pages.length);
      }
    }
    await Promise.all(Array.from({length: Math.min(6, pages.length)}, worker));
    return {sequence: index.sequence, publisher, rows: releases(index, results)};
  } finally {
    clearTimeout(timeout);
    controller.abort();
  }
}
