import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {heights, inspectTides, regions} from './tides.mjs';

const bytes = readFileSync(new URL('tides.omnibin', import.meta.url));
const u32 = at => bytes.readUInt32LE(at);
const u64 = at => Number(bytes.readBigUInt64LE(at));
const text = (at,base=0) => bytes.toString('utf8',base+u32(at),base+u32(at)+u32(at+4));

test('anatomy and microscope agree on one v1 resource directory',()=>{
  const fields = inspectTides(bytes);
  assert.deepEqual(fields.map(f=>f.start), [0,8,48,56,64,209,4096,4417,4449,4554]);
  assert.deepEqual(regions.map(r=>r.start), [0,4096,u32(48)-16*u32(52),u32(48)]);
  assert.deepEqual(regions.map(r=>r.end), [...regions.slice(1).map(r=>r.start),u64(56)]);
  assert.equal(bytes.subarray(8,48).some(Boolean),false);
  const end = 68 + u32(64);
  assert.equal(bytes.subarray(end,4096).some(Boolean),false);
  // Manifest field references are relative to byte 68, unlike resource references.
  const root = end-7*8;
  assert.deepEqual([0,1,3].map(i=>text(root+8*i,68)), ['tides','Tide tables','data']);
  assert.equal(text(68+u32(root+16),68), 'Illustrative data');
});

test('entry references and exclusive ends recover both original payloads',()=>{
  let start = u32(48);
  // Inputs to resources::encode_directory; object ID = key, default provenance.
  const expected = [
    ['heights',4,'Water levels','text/csv',`hour,height_m\n${heights.map((m,i)=>`${String(i).padStart(2,'0')},${m.toFixed(1)}\n`).join('')}`],
    ['notes',1,'Tide notes','text/plain','Tide notes\n\nSample data, not for navigation. The tide rises three metres from midnight to six in the morning.\n'],
  ];
  expected.forEach(([key,kind,title,media,data],i)=>{
    const entry = regions[2].start+16*i;
    const record = u32(entry), end = u64(entry+8);
    assert.equal(u32(entry+4),6);
    assert.equal(text(u32(record)),'example:tides');
    assert.equal(text(u32(record)+8),key);
    assert.equal(u32(u32(record+8)),kind);
    assert.equal(text(record+16),title);
    assert.equal(text(record+24),media);
    assert.equal(text(u32(record+40)),key);
    assert.equal(u64(u32(record+40)+8),end-start);
    assert.equal(bytes.toString('utf8',start,end),data);
    start=end;
  });
  assert.equal(start,bytes.length);
});

test('do not present a truncated sample or impossible entry offsets',()=>{
  assert.throws(()=>inspectTides(bytes.subarray(0,-1)));
  for(const at of [7,48,52,56,regions[2].start+8,regions[2].start+24]) {
    const bad = Buffer.from(bytes);
    bad.writeUInt32LE(0,at);
    assert.throws(()=>inspectTides(bad));
  }
});
