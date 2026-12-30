import { test } from 'node:test';
import assert from 'node:assert/strict';
import { coverageItems, geographicItems, coverageStates, layerMatches, summaryOf, type Catalog, type CoverageItem } from './coverage.ts';

function item(id: string, kind = 'map', members: {publisher:string;id:string}[] = [], publisher = 'atlas'): CoverageItem {
  return {publisher, release:{id, generation:1, sha256:id, bytes:100, summary:{title:id, kind, members, capabilities:kind==='map'?['map.render']:[]}}} as CoverageItem;
}
function catalog(available: CoverageItem[], installed: CoverageItem[] = []): Catalog {
  return {available:available.map(value=>({...value,staged:null})), installed, queue:{items:[]}} as unknown as Catalog;
}
const ref = (id:string,publisher='atlas')=>({id,publisher});
const coverageState = (row: CoverageItem, state: Catalog) => coverageStates(state)(row);

test('large plans distinguish equal IDs across publishers and old queue pins',()=>{
  const rows=Array.from({length:1900},(_,i)=>item('leaf-'+i));
  const foreign=item('leaf-0','map',[],'other');
  const state=catalog([...rows,foreign],[foreign]);
  state.queue.items=[{target:{...ref('leaf-0'),sha256:'old'}}] as Catalog['queue']['items'];
  const status=coverageStates(state);
  assert.equal(status(foreign),'Installed');
  assert.equal(status(item('all','pack',rows.map(row=>ref(row.release.id)))),'Available');
});

test('coverageItems deduplicates distributors and chooses the current generation',()=>{
  const old=item('ontario'), current={...old,release:{...old.release,generation:2,sha256:'new'}};
  const rows=coverageItems(catalog([old,old,current],[old]));
  assert.equal(rows.length,1);assert.equal(rows[0].release.sha256,'new');
});
test('geographicItems follows nested packs without granting curator trust or looping',()=>{
  const leaf=item('ontario'); const canada=item('canada','pack',[ref('ontario'),ref('north-america')]);
  const continent=item('north-america','pack',[ref('canada')]);
  const unknown=item('unknown','pack',[ref('private','stranger')]);
  assert.deepEqual(geographicItems([continent,canada,leaf,unknown,item('reading','book')]).map(v=>v.release.id),['north-america','canada','ontario']);
});
test('coverageState distinguishes exact installed, update, queued, partial and blocked objects',()=>{
  const leaf=item('ontario'), state=catalog([leaf]);
  assert.equal(coverageState(leaf,state),'Available');
  state.available[0].staged=40;assert.equal(coverageState(leaf,state),'Partial');
  state.queue.items=[{target:{publisher:'atlas',id:'ontario',sha256:'ontario'}}] as Catalog['queue']['items'];
  assert.equal(coverageState(leaf,state),'Queued');
  state.installed=[leaf] as Catalog['installed'];assert.equal(coverageState(leaf,state),'Installed');
  state.installed=[{...leaf,release:{...leaf.release,sha256:'old'}}] as Catalog['installed'];
  state.queue.items=[];state.available[0].blocked=true;assert.equal(coverageState(leaf,state),'Unavailable');
});
test('nested pack coverage deduplicates overlaps and reports missing, cycles and incomplete installations',()=>{
  const west=item('west'),east=item('east'),region=item('region','pack',[ref('west'),ref('east')]);
  const continent=item('continent','pack',[ref('region'),ref('west')]);
  let state=catalog([west,east,region,continent],[west]);
  assert.equal(coverageState(continent,state),'Incomplete');
  state=catalog([west,east,region,continent],[west,east]);assert.equal(coverageState(continent,state),'Installed');
  assert.equal(coverageState(item('missing','pack',[ref('west','unknown')]),state),'Incomplete');
  const cycle=item('cycle','pack',[ref('cycle')]);assert.equal(coverageState(cycle,catalog([cycle])),'Incomplete');
});
test('layers use payload-derived capabilities, never IDs or kind alone',()=>{
  const map=item('terrain');assert.equal(layerMatches(map,'map'),true);assert.equal(layerMatches(map,'terrain'),false);
  const terrain=item('vector');terrain.release.summary!.capabilities=['map.elevation'];
  assert.equal(layerMatches(terrain,'terrain'),true);assert.equal(layerMatches(terrain,'map'),false);assert.equal(layerMatches(terrain,''),true);
});
test('the atlas excludes non-map resources even when their subject or geography matches',()=>{
  const tides=item('tides','dataset');
  Object.assign(tides.release.summary!,{geography:['Global'],subjects:['Geography']});
  const map=item('coast');
  const pack=item('mixed','pack',[ref('coast'),ref('tides')]);
  assert.deepEqual(geographicItems([tides,pack,map]),[pack,map]);
  assert.deepEqual([tides,map].filter(i=>layerMatches(i,'both')),[map]);
});
test('optional M9 geography and subjects remain independent',()=>{
  const leaf=item('ontario');Object.assign(leaf.release.summary!,{geography:['North America','Canada','Ontario'],subjects:['geography']});
  assert.deepEqual(summaryOf(leaf)?.geography,['North America','Canada','Ontario']);
  assert.deepEqual(summaryOf(leaf)?.subjects,['geography']);
});
