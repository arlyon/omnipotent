import test from 'node:test';
import assert from 'node:assert/strict';
import {createPublicKey, verify} from 'node:crypto';
import {readFileSync} from 'node:fs';
import {sheet} from './guides.mjs';
import {registry} from '../../../../web/workbench/registry.mjs';

const read = name => readFileSync(new URL(name, import.meta.url));
const {index,signature} = JSON.parse(read('index.json'));
const bytesOf = release => read(`${release.id}.omnibin`);

test('the signed v1 index resolves locally through the Workbench registry', async () => {
  assert.equal(index.publisher, '5897017172e5cede251b218a98f8e5cb4f2979dc0bf65833487cfe7deef461e2');
  const key = createPublicKey({format:'jwk', key:{kty:'OKP', crv:'Ed25519', x:Buffer.from(index.publisher, 'hex').toString('base64url')}});
  const message = Buffer.from(`omnipotent-index-v1\n${JSON.stringify(index)}`);
  assert.ok(verify(null, message, key, Buffer.from(signature,'hex')));
  assert.equal(index.version, 1);
  assert.equal(new Set(index.collections.map(r => r.id)).size, 3);
  const root = `https://local.invalid/${index.publisher}`;
  const local = new Map([[`${root}/index.json`,new Blob([read('index.json')])]]);
  const reader = registry(local);
  assert.deepEqual(await reader.read(`${root}/index.json`,0,0),new Uint8Array(read('index.json')));
  for (const release of index.collections) {
    const {proof, ...unsigned} = release;
    assert.equal(proof.publisher, index.publisher);
    assert.equal(proof.redistributable, false);
    assert.equal('model_tag' in unsigned, false);
    assert.equal('search' in release.summary, false);
    const claim = Buffer.concat([Buffer.from('omnipotent-release-v1\n'), Buffer.from(proof.publisher, 'hex'),
      Buffer.from([Number(proof.redistributable)]), Buffer.from(JSON.stringify(unsigned))]);
    assert.ok(verify(null, claim, key, Buffer.from(proof.signature, 'hex')));
    const hash = release.sha256;
    const url = `${root}/objects/sha256/${hash.slice(0,2)}/${hash}`;
    await assert.rejects(reader.read(url,0,release.bytes), /local registry files/);
    local.set(url,new Blob([bytesOf(release)]));
    const actual = await reader.read(url,0,release.bytes);
    assert.deepEqual(actual,new Uint8Array(bytesOf(release)));
  }
});

test('each local guide is a single OMNIBIN publication with the indexed title', async () => {
  for (const release of index.collections) {
    const file = bytesOf(release);
    const offset = at => file.readUInt32LE(at);
    const text = (at, base = 0) => file.toString('utf8',base + offset(at),base + offset(at) + offset(at+4));
    const manifest = 68 + offset(64) - 7*8;
    assert.equal(text(manifest,68), release.id);
    assert.equal(text(manifest+8,68), release.summary.title);
    assert.equal(text(manifest+24,68), release.summary.kind);
    const start = offset(48);
    const record = offset(start-16);
    assert.equal(offset(start-12),6);
    assert.equal(offset(offset(record+8)),1); // ResourceKind::Publication
    assert.equal(text(record+16), release.summary.title);
    assert.equal(text(record+24), 'image/svg+xml');
    assert.equal(file.readBigUInt64LE(offset(record+40)+8),BigInt(file.length-start));
    const preview = new TextDecoder().decode(await sheet(Uint8Array.from(file).buffer, release));
    assert.deepEqual(Buffer.from(preview), file.subarray(start));
    assert.ok(preview.includes(`<title>${release.summary.title}</title>`));
    assert.doesNotMatch(preview, /<script|<foreignObject|\bhref=/i);
  }
});

test('the sheet reader rejects mismatched, truncated and modified originals', async () => {
  const [release,other] = index.collections;
  const file = Uint8Array.from(bytesOf(release));
  await assert.rejects(sheet(file.buffer, other));
  await assert.rejects(sheet(file.slice(0,-1).buffer,release));
  for (const at of [0,48,52,56,file.length-1]) {
    const changed = file.slice();
    changed[at] ^= 1;
    await assert.rejects(sheet(changed.buffer, release));
  }
});
