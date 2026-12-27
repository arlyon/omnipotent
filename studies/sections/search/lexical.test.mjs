import test from 'node:test';
import assert from 'node:assert/strict';
import {pack, reader, words} from './lexical.mjs';
import {notes} from './notes.mjs';

const index = reader(pack(notes));

test('OMNILEX1 directory sentinel, title key, posting and position gaps', () => {
  const bytes = pack([{title:'A', body:'a bed'}]);
  const view = new DataView(bytes.buffer);
  assert.equal(new TextDecoder().decode(bytes.slice(0,8)), 'OMNILEX1');
  assert.equal(view.getUint32(8,true), 1);
  assert.equal(view.getBigUint64(16,true), 3n);
  const segment = reader(bytes);
  assert.deepEqual(segment.boundaries, [0,24,136,142,154,158]);
  for (const [i, expected] of [[136,142,154,1],[138,146,155,1],[139,150,157,1],[142,154,158,0]].entries()) {
    const at = 24 + i*28;
    assert.deepEqual([0,8,16].map(n => Number(view.getBigUint64(at+n,true))).concat(view.getUint32(at+24,true)),expected);
  }
  assert.equal(new TextDecoder().decode(bytes.slice(136,142)), '\0aabed');
  assert.deepEqual([...bytes.slice(142)], [0,1,3,1, 0,2,3,2, 0,1,3,1, 1,2,2,5]);
  // Two 64-bit key offsets + 'a' + df + posting offset + gap/tf/length.
  assert.equal(segment.search('a').bytesRead, 16 + 1 + 4 + 8 + 3);
  assert.throws(() => pack([{title:'A',body:'word '.repeat(128)}]), RangeError);
});

test('plain keywords preserve identifiers, deduplicate, rank by BM25, then by document ID', () => {
  assert.deepEqual(words(' -ESP32-S31, C# C++ v1.23. '),['esp32-s31','c#','c++','v1.23']);
  const sample = reader(pack([
    {title:'Solar',body:'battery charger'},
    {title:'Solar',body:'battery charger'},
    {title:'Solar',body:'solar power'},
  ]));
  const result = sample.search('SoLaR');
  assert.deepEqual(result.hits.map(h => h.id), [2,0,1]);
  assert.ok(Math.abs(result.hits[0].score - Math.log1p(.5/3.5)*2*2.2/3.2) < 1e-12);
  assert.deepEqual(result,sample.search('solar SOLAR'));
  assert.deepEqual(sample.search('charger power').hits.map(h => h.id), [2,0,1]);
});

test('every sample token returns exactly its documents; trace bounds halve even on misses', () => {
  const source = notes.map(({title,body}) => new Set(words(`${title} ${body}`)));
  const vocabulary = new Set(source.flatMap(tokens => [...tokens]));
  assert.equal(index.count, vocabulary.size + notes.length);
  for (const term of [...vocabulary,'satellite','zzz','000']) {
    const {steps,hits} = index.search(term);
    const expected = source.flatMap((tokens,i) => tokens.has(term) ? [i] : []);
    assert.deepEqual(hits.map(h=>h.id).sort((a,b)=>a-b),expected,term);
    let lo = 0, hi = index.count;
    for (const step of steps) {
      assert.deepEqual([step.lo,step.hi,step.mid], [lo,hi,Math.floor((lo+hi)/2)]);
      if (step.word < term) lo = step.mid+1;
      if (step.word > term) hi = step.mid;
    }
    if (expected.length) assert.equal(steps.at(-1).df,expected.length);
    else assert.equal(lo,hi);
  }
  for (const empty of ['','  ','...']) assert.deepEqual(index.search(empty).steps,[]);
});
