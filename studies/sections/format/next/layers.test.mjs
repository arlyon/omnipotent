import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {inspectTides} from '../tides.mjs';
import {layers, layerAt} from './layers.mjs';

const bytes = readFileSync(new URL('../tides.omnibin', import.meta.url));
const fields = inspectTides(bytes);
const directoryEnd = bytes.readUInt32LE(48);
const entries = directoryEnd - 16*bytes.readUInt32LE(52);

test('each numbered plate opens on its own first field in the downloadable file',()=>{
  assert.deepEqual(layers.map(({number,start})=>[number,start,fields.find(f=>f.start===start)?.name]),[
    ['01',0,'Signature'], ['02',4096,'Records'], ['03',entries,'Entries'], ['04',directoryEnd,'CSV']
  ]);
  assert.deepEqual(fields.filter(f=>!f.skip).map(f=>layerAt(f.start).name),[
    'First page','First page','First page','Resource records','Entry table','Native payloads','Native payloads'
  ]);
});

test('range labels use inclusive byte numbers while the bands tile the entire file',()=>{
  const boundaries = [0,4096,entries,directoryEnd,bytes.length];
  for (const [i,layer] of layers.entries()) {
    const start = boundaries[i], end = boundaries[i+1];
    assert.equal(layer.range,`Bytes ${start}–${end-1}`);
    assert.equal(Math.round(parseFloat(layer.left)*bytes.length/100),start);
    assert.equal(Math.round(parseFloat(layer.width)*bytes.length/100),end-start);
    // A window with one byte left still belongs to its original layer.
    assert.equal(layerAt(end-1),layer);
    assert.equal(layerAt(end),layers[i+1]);
  }
});

test('the illustrated payload ranges follow both little-endian, exclusive entry ends',()=>{
  const note = Number(bytes.readBigUInt64LE(entries+8));
  const end = Number(bytes.readBigUInt64LE(entries+24));
  const label = offset=>offset.toLocaleString('en-US');
  assert.ok(layerAt(entries).detail.includes(`${label(directoryEnd)}–${label(note-1)}`));
  assert.ok(layerAt(entries).detail.includes(`${label(note)} to ${label(end-1)}`));
  assert.equal(bytes.toString('ascii',directoryEnd,directoryEnd+8),'hour,hei');
  assert.equal(bytes.toString('ascii',note,note+8),'Tide not');
});
