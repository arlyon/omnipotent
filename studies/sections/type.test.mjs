import test from 'node:test';
import assert from 'node:assert/strict';
import {readType,writeType,fontSettings} from './type.mjs';

const parse=query=>readType(new URLSearchParams(query));
test('clamp only to the supported variation range of the selected face',()=>{
  for(const [font,lo,hi] of [['work',100,900],['schibsted',400,900],['libre',400,700],['plex',100,700]]){
    assert.equal(parse(`font=${font}&weight=0`).weight,lo);
    assert.equal(parse(`font=${font}&weight=999`).weight,hi);
    assert.equal(parse(`font=${font}`).weight,400);
    assert.equal(parse(`font=${font}&style=italic`).style,'italic');
    assert.equal(parse(`font=${font}&wdth=2`).wdth,font==='plex'?75:undefined);
  }
});
test('static faces have discrete weights, no synthetic axes or italic',()=>{
  for(const [font,normal] of [['industrial',400],['original',500]]){
    const values=parse(`font=${font}&style=italic&wdth=80&weight=437`);
    assert.equal(values.weight,normal);assert.equal(values.wdth,undefined);assert.equal(values.style,undefined);
    assert.equal(parse(`font=${font}&weight=600`).weight,font==='original'?600:400);
  }
});
test('Allo uses real ROND, opsz and stylistic settings only on the variable face',()=>{
  const defaults=parse('font=allo');
  assert.deepEqual(fontSettings(defaults),{variation:'"ROND" 50',optical:'auto',features:'normal'});
  const settings=parse('font=allo&weight=901&rond=0&opsz=11.5&ss01=1&cv05=1&style=italic');
  assert.equal(settings.weight,900);assert.equal(settings.style,undefined);
  assert.deepEqual(fontSettings(settings),{variation:'"ROND" 0, "opsz" 11.5',optical:'none',features:'"ss01" 1, "cv05" 1'});
  const q=new URLSearchParams();writeType(q,settings);assert.deepEqual(readType(q),settings);
  assert.equal(parse('font=allo&rond=101').rond,100);
  assert.equal(parse('font=allo&opsz=99').opsz,32);
  assert.equal(parse('font=allo&opsz=7').opsz,9);
  assert.equal(parse('font=plex&ss01=1&rond=10').rond,undefined);
});
test('fractional axis and spacing settings round trip through a share link',()=>{
  const source=parse('font=plex&weight=437.5&wdth=87.5&style=italic&scale=97&leading=1.12&tracking=-31&words=0.065');
  const q=new URLSearchParams();writeType(q,source);
  assert.equal(q.get('tracking'),'-31');assert.equal(q.get('weight'),'437.5');assert.equal(q.get('wdth'),'87.5');
  assert.deepEqual(readType(q),source);
});
