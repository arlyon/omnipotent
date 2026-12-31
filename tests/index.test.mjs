import test from 'node:test';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {loadRegistry, readPage, releases} from '../index/registry.mjs';

const row = {id: 'atlas', bytes: 4096, format: 'omnibin', generation: 1, sha256: 'a'.repeat(64)};
const root = 'https://example.org/index.json';

test('inline releases and an empty index need no pages', () => {
  assert.deepEqual(releases({collections: [row]}, []), [row]);
  assert.deepEqual(releases({collections: []}, []), []);
  assert.throws(() => releases({collections: [row]}, [[row]]), /Invalid release/);
  assert.throws(() => releases({collections: [{...row, format: 'pmtiles'}]}, []), /Invalid release/);
});

test('pages must match the advertised digest and length', async t => {
  const body = JSON.stringify([row]);
  const digest = createHash('sha256').update(body).digest('hex');
  const page = {digest, bytes: body.length};
  t.mock.method(globalThis, 'fetch', async () => new Response(body));
  assert.deepEqual(await readPage(root, page), [row]);
  await assert.rejects(readPage(root, {...page, bytes: 1}), /does not match/);
  await assert.rejects(readPage(root, {...page, digest: '0'.repeat(64)}), /does not match/);
});

test('reject a forged root before following page references', async t => {
  const index = {version: 1, publisher: 'e5ce327e92c4999f6e1055351b01ae3b1721594be3fee634735bfd86ce41e1fe',
    sequence: 1, collections: [], pages: [{digest: 'a'.repeat(64)}]};
  const fetch = t.mock.method(globalThis, 'fetch', async () => Response.json({index, signature: '0'.repeat(128)}));
  await assert.rejects(loadRegistry(root), /Invalid index signature/);
  assert.equal(fetch.mock.callCount(), 1);
});
