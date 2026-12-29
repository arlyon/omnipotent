import { createRequire } from 'node:module';
import { readFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { test } from 'node:test';
import assert from 'node:assert/strict';

const {Miniflare, Response, convertV4MiniflareOptions} = createRequire(import.meta.url)(process.env.MINIFLARE || 'miniflare');
const hash = bytes => createHash('sha256').update(bytes).digest('hex');
const bytes = Buffer.from('abcdefghijklmn');
const sha = hash(bytes);
const path = `/objects/sha256/${sha.slice(0,2)}/${sha}`;
const parts = [bytes.subarray(0,5), bytes.subarray(5,10), bytes.subarray(10)];
const files = new Map([
  ['/index.json', Buffer.from('{}')],
  [path+'.json', Buffer.from(JSON.stringify({bytes:bytes.length, chunkBytes:5, chunks:parts.map(hash)}))],
  ...parts.map(p=>['/chunks/'+hash(p),p]),
]);

async function worker(t, fault, r2 = false) {
  const mf = new Miniflare(convertV4MiniflareOptions({
    cf:false, modules:true, script:await readFile(new URL('worker.mjs',import.meta.url),'utf8'),
    compatibilityDate:'2026-06-01', ...(r2 ? {r2Buckets:['BUCKET']} : {bindings:{ORIGIN:'https://store.example'}}),
    outboundService(request) {
      const key = new URL(request.url).pathname;
      const body = key === fault?.key ? fault.body : files.get(key);
      if (!body || key === fault) return new Response(null,{status:404});
      const range = request.headers.get('Range');
      if (!range) return new Response(body,{headers:{ETag:'"v1"','Content-Length':String(body.length)}});
      const [,a,b] = /^bytes=(\d+)-(\d+)$/.exec(range);
      return new Response(body.subarray(+a,+b+1),{status:206,headers:{
        'Content-Length':String(+b-a+1), 'Content-Range':`bytes ${a}-${b}/${body.length}`,
      }});
    },
  }));
  t.after(()=>mf.dispose());
  if (r2) {
    const bucket = await mf.getR2Bucket('BUCKET');
    for (const [key, body] of files) await bucket.put(key.slice(1), body);
  }
  return (headers={},method='GET',key=path)=>mf.dispatchFetch('https://registry.example'+key,{headers,method});
}

test('full, boundary, suffix, resume and invalid ranges',async t=>{
  const get = await worker(t);
  const full = await get();
  assert.equal(full.status,200);
  assert.equal(hash(new Uint8Array(await full.arrayBuffer())),sha);
  for(const [range,start,end] of [['0-0',0,0],['4-5',4,5],['5-9',5,9],['2-',2,13],['-3',11,13],['13-99',13,13]]) {
    const r = await get({Range:'bytes='+range});
    assert.equal(r.status,206);
    assert.equal(r.headers.get('Content-Range'),`bytes ${start}-${end}/14`);
    assert.equal(r.headers.get('Content-Length'),String(end-start+1));
    assert.equal(await r.text(),bytes.subarray(start,end+1).toString());
  }
  for(const range of ['14-','9-5','-0','-','0-2,4-5']) {
    const r = await get({Range:'bytes='+range});
    assert.equal(r.status,416);
    assert.equal(r.headers.get('Content-Range'),'bytes */14');
  }
});

test('R2 binding serves the same metadata, bytes and cross-chunk ranges', async t=>{
  const get = await worker(t, null, true);
  assert.equal(await (await get({},'GET','/index.json')).text(), '{}');
  assert.equal(await (await get()).text(), bytes.toString());
  const result = await get({Range:'bytes=4-12'});
  assert.equal(result.status, 206);
  assert.equal(result.headers.get('Content-Range'), 'bytes 4-12/14');
  assert.equal(await result.text(), bytes.subarray(4,13).toString());
});

test('canonical paths only, preflight, HEAD and validators',async t=>{
  const get = await worker(t);
  assert.equal((await get({},'GET','/chunks/'+hash(parts[0]))).status,404);
  assert.equal((await get({},'POST')).status,405);
  assert.equal((await get({},'OPTIONS')).headers.get('Access-Control-Allow-Origin'),'*');
  const head = await get({},'HEAD');
  assert.equal(head.headers.get('Content-Length'),'14');
  assert.equal(await head.text(),'');
  assert.equal((await get({'If-None-Match':`"${sha}"`})).status,304);
  assert.equal((await get({'If-None-Match':'"v1"'},'GET','/index.json')).status,304);
  assert.equal((await get({},'GET','/index.json')).headers.get('Cache-Control'),'no-store');
  assert.equal(await (await get({Range:'bytes=6-','If-Range':'"old"'})).text(),bytes.toString());
});

test('missing first chunk fails before response; missing later chunk aborts',async t=>{
  const get = await worker(t,'/chunks/'+hash(parts[1]));
  assert.equal((await get({Range:'bytes=5-'})).status,502);
  await assert.rejects(async()=> (await get()).arrayBuffer());
});

test('same-length tampering must be rejected by the signed digest consumer',async t=>{
  const get = await worker(t,{key:'/chunks/'+hash(parts[1]),body:Buffer.from('XXXXX')});
  const result = await get();
  assert.equal(result.status,200);
  const received = new Uint8Array(await result.arrayBuffer());
  assert.equal(received.length,bytes.length);
  assert.notEqual(hash(received),sha);
  // The ETag identifies the signed object, not proof that storage is intact.
  assert.equal(result.headers.get('ETag'),`"${sha}"`);
});
