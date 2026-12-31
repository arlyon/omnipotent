import {test} from 'node:test';
import assert from 'node:assert/strict';
import {registry} from '../web/workbench/registry.mjs';

const url='https://example.org/objects/test';
const total=700001;
const bytes=Uint8Array.from({length:total},(_,i)=>i%251);

test('unplugging interrupts remote reads but leaves local signed files available',async t=>{
  const local='https://local.invalid/test';
  const source=registry(new Map([[local,new Blob([bytes])]]),false);
  const fetch=t.mock.method(globalThis,'fetch',async()=>new Response(bytes));
  await assert.rejects(source.read(url,0,total),/Internet disconnected/);
  assert.equal(fetch.mock.callCount(),0);
  assert.deepEqual(await source.read(local,0,total),bytes.subarray(0,262144));
  source.setInternet(true);
  await source.read(url,0,total);
  source.setInternet(false);
  assert.ok(fetch.mock.calls[0].arguments[1].signal.aborted);
  await assert.rejects(source.read(url,262144,total),/Internet disconnected/);
  source.setInternet(true);
  assert.deepEqual(await source.read(url,0,total),bytes.subarray(0,262144));
  source.close();
});

test('a large inline catalogue needs only one request and also opens offline',async t=>{
  const local='https://local.invalid/index.json';
  const source=registry(new Map([[local,new Blob([bytes])]]));
  const fetch=t.mock.method(globalThis,'fetch',async()=>new Response(bytes));
  assert.deepEqual(await source.read('https://example.org/index.json',0,0),bytes);
  source.setInternet(false);
  assert.deepEqual(await source.read(local,0,0),bytes);
  assert.equal(fetch.mock.callCount(),1);
});

test('one fetch spans arbitrary network boundaries and several WASM reads', async t=>{
  const fetch=t.mock.method(globalThis,'fetch',async()=>new Response(new ReadableStream({
    start(c){
      for (let i=0;i<total;i+=170003) c.enqueue(bytes.subarray(i,i+170003));
      c.close();
    },
  })));
  const source=registry(new Map());
  for(let i=0;i<total;i+=262144) assert.deepEqual(await source.read(url,i,total),bytes.subarray(i,i+262144));
  assert.equal(fetch.mock.callCount(),1);
  assert.deepEqual(fetch.mock.calls[0].arguments[1].headers,{});
});

test('resume requests the entire remaining suffix and rejects ignored or incorrect ranges',async t=>{
  const fetch=t.mock.method(globalThis,'fetch',async()=>new Response(bytes.subarray(524288),{
    status:206,headers:{'Content-Range':`bytes 524288-${total-1}/${total}`},
  }));
  const source=registry(new Map());
  assert.deepEqual(await source.read(url,524288,total),bytes.subarray(524288));
  assert.equal(fetch.mock.calls[0].arguments[1].headers.Range,'bytes=524288-');
  await assert.rejects(source.read(url,262144,total),/requested object/);
  fetch.mock.mockImplementation(async()=>new Response(bytes));
  await assert.rejects(source.read(url,524288,total),/requested object/);
});

test('invalid lengths and cancellation discard the reader',async t=>{
  const source=registry(new Map());
  const fetch=t.mock.method(globalThis,'fetch',async()=>new Response(bytes.slice(0,7)));
  await assert.rejects(source.read(url,0,8),/Incomplete/);
  await assert.rejects(source.read(url,0,6),/Oversized/);
  let cancelled=false;
  fetch.mock.mockImplementation(async()=>new Response(new ReadableStream({cancel(){cancelled=true;}})));
  const waiting=source.read(url,0,total);
  await new Promise(resolve=>setImmediate(resolve));
  source.close();
  await assert.rejects(waiting,{name:'AbortError'});
  assert.ok(cancelled);
});

test('active slow streams outlive 60 seconds; a stalled suffix resumes at the same URL',async t=>{
  t.mock.timers.enable({apis:['setTimeout']});
  let controller;
  const fetch=t.mock.method(globalThis,'fetch',async(_url,{signal})=>new Response(new ReadableStream({
    start(c){
      controller=c;
      signal.addEventListener('abort',()=>c.error(signal.reason),{once:true});
    },
  })));
  const source=registry(new Map());
  t.after(()=>source.close());
  const waiting=source.read(url,0,total);
  await new Promise(resolve=>setImmediate(resolve));
  for(let i=0;i<4;i++) {
    t.mock.timers.tick(30000);
    controller.enqueue(bytes.subarray(i*65536,(i+1)*65536));
    await new Promise(resolve=>setImmediate(resolve));
  }
  assert.deepEqual(await waiting,bytes.subarray(0,262144));
  const stalled=source.read(url,262144,total);
  const rejected=assert.rejects(stalled,{name:'AbortError'});
  await new Promise(resolve=>setImmediate(resolve));
  // Empty network chunks must not count as progress.
  t.mock.timers.tick(30000);
  controller.enqueue(new Uint8Array());
  await new Promise(resolve=>setImmediate(resolve));
  t.mock.timers.tick(30000);
  await rejected;
  fetch.mock.mockImplementation(async()=>new Response(bytes.subarray(262144),{
    status:206,headers:{'Content-Range':`bytes 262144-${total-1}/${total}`},
  }));
  assert.deepEqual(await source.read(url,262144,total),bytes.subarray(262144,524288));
  assert.equal(fetch.mock.calls[1].arguments[0],url);
  assert.equal(fetch.mock.calls[1].arguments[1].headers.Range,'bytes=262144-');
});
