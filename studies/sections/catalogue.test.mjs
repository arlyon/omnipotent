import {test} from 'node:test';
import assert from 'node:assert/strict';
import {choices,curated,keys,order,recipeFrom,stateFrom,stateTo,variant} from './catalogue.mjs';
import {estimate} from './energy/power.mjs';

test('reordered page preserves recipe positions and original studies',()=>{
  assert.deepEqual(new Set(order),new Set(keys));
  assert.equal(order.length,10);
  assert.equal(keys.reduce((n,k)=>n+choices(k).length,0),51);
  assert.deepEqual(recipeFrom(new URLSearchParams('p=babcbaabca')),[...'babcbaabca']);
  const page=recipeFrom(new URLSearchParams('mode=curated'));
  assert.deepEqual(page,keys.map(key=>curated[key]));
  assert.equal(variant('hero','g'),'g');
  assert.equal(variant('search','g'),'a');
});

test('schedule round trip including an overnight interval and zero workloads',()=>{
  const state=stateFrom(new URLSearchParams('wake=1320&duration=480&searches=0&minutes=0&night=off'));
  const q=new URLSearchParams();stateTo(q,state);
  assert.deepEqual(stateFrom(q),state);
  assert.equal(estimate(state).total,66);
  assert.equal(estimate({...state,wake:540}).days,estimate(state).days);
  assert.equal(estimate({...state,batteries:0}).days,null);
});

test('only user choices can change the estimate, not current assumptions',()=>{
  const standard=stateFrom(new URLSearchParams('idleMA=0&searchMA=0&transferMA=0'));
  assert.equal(estimate(standard).days,407);
  const smallest=stateFrom(new URLSearchParams('duration=-1&searches=200&minutes=90'));
  assert.equal(smallest.duration,120);
  assert.ok(estimate(smallest).mWh.idle>0);
  assert.equal(estimate({...standard,duration:1440}).mWh.night,0);
});
