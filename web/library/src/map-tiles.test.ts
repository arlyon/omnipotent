import { test } from 'node:test';
import assert from 'node:assert/strict';
import { covered, coverageBounds, coverageCenter, ranked, resolveTile, terrainImage, vectorTiers } from './map-tiles.ts';
import { mapStyle, type Archive } from './map-style.ts';

const archive = (id: string, bounds: number[] = [-180,-85,180,85], max_zoom = 15, generation = 1): Archive =>
  ({id,title:id,licenses:[],bounds,max_zoom,generation,min_zoom:0,terrarium:false});
const signal = new AbortController().signal;
const origin = 'http://offline.test';

test('neighbouring country and subdivision tiles resolve without archive switching', async () => {
  const west = archive('west',[-90,0,0,85]), east = archive('east',[0,0,90,85]);
  const requests: string[] = [];
  const fetchTile = async (url: string) => { requests.push(url); return new Response('tile'); };
  assert.equal((await resolveTile([east,west],{z:2,x:1,y:1},fetchTile,origin,signal))?.archive.id,'west');
  assert.equal((await resolveTile([east,west],{z:2,x:2,y:1},fetchTile,origin,signal))?.archive.id,'east');
  assert.deepEqual(requests, [`${origin}/tiles/west/1/2/1/1`,`${origin}/tiles/east/1/2/2/1`]);
});

test('islands intersecting a tile are considered even outside its centre', async () => {
  const result = await resolveTile([archive('island',[2,2,3,3])],{z:2,x:2,y:1},async () => new Response('island'),origin,signal);
  assert.equal(result?.archive.id,'island');
});

test('overlap selection is deterministic by detail, generation and ID, not mount order', () => {
  const inputs = [archive('b'),archive('low',undefined,8,99),archive('a'),archive('new',undefined,15,2)];
  assert.deepEqual(ranked(inputs).map(a=>a.id),['new','a','b','low']);
  assert.deepEqual(ranked(inputs.reverse()).map(a=>a.id),['new','a','b','low']);
});

test('sparse overlap falls back only on absent tile', async () => {
  const requests: string[] = [];
  const result = await resolveTile([archive('b'),archive('a')],{z:3,x:4,y:3},async url => {
    requests.push(url); return new Response('tile',{status:url.includes('/a/') ? 404 : 200});
  },origin,signal);
  assert.equal(result?.archive.id,'b'); assert.equal(requests.length,2);
});

for (const status of [400,403,409,422,500,503]) test(`HTTP ${status} is an error, never an integrity-masking fallback`, async () => {
  let requests = 0;
  await assert.rejects(resolveTile([archive('a'),archive('b')],{z:2,x:2,y:1},async () => {
    requests++; return new Response(null,{status});
  },origin,signal),new RegExp(String(status)));
  assert.equal(requests,1);
});

test('transport failure and cancellation never fall back', async () => {
  for (const error of [Error('I/O failure'),new DOMException('Aborted','AbortError')]) {
    let requests = 0;
    await assert.rejects(resolveTile([archive('a'),archive('b')],{z:2,x:2,y:1},async () => { requests++; throw error; },origin,signal),error);
    assert.equal(requests,1);
  }
});

test('uninstalled gaps and out-of-range zooms do not fetch unrelated tiles', async () => {
  let requests = 0;
  const fetchTile = async () => {requests++; return new Response(null,{status:404});};
  assert.equal(await resolveTile([archive('island',[2,2,3,3])],{z:2,x:0,y:0},fetchTile,origin,signal),undefined);
  assert.equal(await resolveTile([archive('low',undefined,2)],{z:3,x:4,y:3},fetchTile,origin,signal),undefined);
  assert.equal(requests,0);
  assert.equal(await resolveTile([archive('a')],{z:2,x:2,y:1},fetchTile,origin,signal),undefined);
  assert.equal(requests,1);
});

test('antimeridian archives resolve east, west and wrapped world copies', async () => {
  const alaska = archive('alaska',[170,40,-130,72]);
  assert.deepEqual(coverageCenter(alaska),[-160,56]);
  assert.deepEqual(coverageBounds(alaska),[[170,40],[230,72]]);
  assert.ok(covered([alaska],[181,50])); assert.ok(covered([alaska],[-179,50]));
  assert.ok(!covered([alaska],[0,50]));
  const requests: string[] = [];
  for (const x of [0,7,8,-1]) {
    assert.ok(await resolveTile([alaska],{z:3,x,y:2},async url=>{requests.push(url);return new Response('tile');},origin,signal));
  }
  assert.ok(requests[0].endsWith('/3/0/2')); assert.ok(requests[2].endsWith('/3/0/2'));
  assert.ok(requests[3].endsWith('/3/7/2'));
});

test('terrain uses its own extents and falls back to a lower detail ancestor', async () => {
  const detail = {...archive('terrain-detail',[0,0,90,85],12),terrarium:true};
  const broad = {...archive('terrain-broad',[-90,0,90,85],8),terrarium:true};
  const requests: string[] = [];
  const tile = await resolveTile([broad,detail],{z:10,x:512,y:511},async url => {
    requests.push(url);return new Response('dem',{status:url.includes('detail') ? 404 : 200});
  },origin,signal,true);
  assert.equal(tile?.archive.id,'terrain-broad');
  assert.deepEqual([tile?.z,tile?.x,tile?.y],[8,128,127]);
  assert.deepEqual(requests,[`${origin}/tiles/terrain-detail/1/10/512/511`,`${origin}/tiles/terrain-broad/1/8/128/127`]);
});

test('style retains native overzoom tiers and coarse geometry underneath finer detail', () => {
  const archives = [archive('coarse',undefined,8),archive('fine',undefined,15)];
  assert.deepEqual(vectorTiers(archives),[{id:'local-8',min:0,max:8},{id:'local-15',min:0,max:15}]);
  const style = mapStyle(archives,[]);
  assert.equal(style.sources['local-8'].maxzoom,8); assert.equal(style.sources['local-15'].maxzoom,15);
  assert.ok(!style.sources.elevation);
  assert.ok(style.layers.findIndex(l=>l.id==='water-8') < style.layers.findIndex(l=>l.id==='water-15'));
  assert.ok(style.layers.findIndex(l=>l.id==='points-15') < style.layers.findIndex(l=>l.id==='points-8'));
  assert.equal(new Set(style.layers.map(l=>l.id)).size,style.layers.length);
});

test('terrain-only style supplies independent hillshade and mesh without vector layers', () => {
  const style = mapStyle([],[{...archive('terrain',undefined,12),terrarium:true}]);
  assert.ok(style.sources.elevation); assert.ok(style.sources.shade);
  assert.deepEqual(style.layers.map(l=>l.id),['paper','shade']);
});

test('many installed leaves resolve only geographic candidates', async () => {
  const archives = Array.from({length:1000},(_,i)=>archive(`leaf-${i}`,[i/100,0,(i+1)/100,1]));
  let requests = 0;
  const result = await resolveTile(archives,{z:15,x:16384,y:16383},async () => {requests++;return new Response('tile');},origin,signal);
  assert.ok(result); assert.equal(requests,1);
});

test('terrain ancestor crop preserves Terrarium channels, wraps x and releases decoded image', async t => {
  const calls: unknown[][] = [];
  const context = {imageSmoothingEnabled:true, drawImage:(...args: unknown[])=>calls.push(args)};
  const bitmap = {width:512,close:()=>calls.push(['close'])};
  Object.defineProperty(globalThis,'createImageBitmap',{configurable:true,value:async()=>bitmap});
  Object.defineProperty(globalThis,'document',{configurable:true,value:{createElement:()=>({getContext:()=>context,toBlob:(done: (blob: Blob)=>void)=>done(new Blob(['png']))})}});
  t.after(()=>{Reflect.deleteProperty(globalThis,'document');Reflect.deleteProperty(globalThis,'createImageBitmap');});
  const resolved = {archive:archive('dem'),z:2,x:0,y:1,data:new ArrayBuffer(1)};
  assert.equal(new TextDecoder().decode(await terrainImage({z:4,x:17,y:5},resolved)),'png');
  assert.equal(context.imageSmoothingEnabled,false);
  assert.deepEqual(calls,[[bitmap,128,128,128,128,0,0,512,512],['close']]);
});

test('terrain gaps encode neutral sea level, while native tiles pass through unchanged', async t => {
  const calls: unknown[][] = [];
  const context = {fillStyle:'',fillRect:(...args: unknown[])=>calls.push(args)};
  Object.defineProperty(globalThis,'document',{configurable:true,value:{createElement:()=>({getContext:()=>context,toBlob:(done: (blob: Blob)=>void)=>done(new Blob(['neutral']))})}});
  t.after(()=>{Reflect.deleteProperty(globalThis,'document');});
  await terrainImage({z:2,x:0,y:1});
  assert.equal(context.fillStyle,'rgb(128,0,0)'); assert.deepEqual(calls,[[0,0,512,512]]);
  const data = new ArrayBuffer(5);
  assert.equal(await terrainImage({z:2,x:0,y:1},{archive:archive('dem'),z:2,x:0,y:1,data}),data);
});
