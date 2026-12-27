import {test} from 'node:test';
import assert from 'node:assert/strict';
import {railPosition, layerOffsets, powerChoice} from './mechanics.mjs';

test('railPosition releases fasteners and cap before starting the sled',()=>{
  assert.deepEqual([0,1,2].map(railPosition),[
    {progress:0,clearance:0}, {progress:.13,clearance:0}, {progress:.26,clearance:0},
  ]);
  let previous=railPosition(0);
  for(let n=1;n<=300;n++){
    const point=railPosition(n/100);
    assert.ok(point.progress>=previous.progress && point.progress<=.78);
    assert.ok(point.clearance>=previous.clearance);
    if(point.clearance>0)assert.equal(point.progress,.78);
    previous=point;
  }
  assert.ok(Math.abs(previous.clearance-.025)<1e-9);
});

test('layerOffsets closes both interfaces at the same 80 mm shoulder spacing',()=>{
  assert.deepEqual(layerOffsets(1,0),[0,0]);
  assert.deepEqual(layerOffsets(2,0),[0,0,-.08]);
  const [head,first,second]=layerOffsets(2,.5);
  assert.equal(head-first,.012);
  assert.ok(Math.abs((first-second)-(.08+.012))<1e-9);
});

test('powerChoice swaps in A0 alone and leaves the library and finish untouched',()=>{
  const source={finish:'Carbon',storage:512,items:['Maps']};
  const direct={...source,...powerChoice(2),...powerChoice(0)};
  assert.deepEqual(direct,{...source,batteries:0,usb:true});
  assert.deepEqual(layerOffsets(direct.batteries,0),[0,.081-.0045795]);
  for(const count of [1,2]){
    assert.deepEqual({...direct,...powerChoice(count)},{...source,batteries:count,usb:false});
  }
});
