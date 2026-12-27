import { test } from 'node:test';
import assert from 'node:assert/strict';
import { workbench } from '../../catalogue.mjs';
import { exchange, fitted } from './stack.mjs';

test('USB stays beneath the selected sleds when changing the stack', () => {
  assert.deepEqual(exchange(2,0,false,2,false).power,{batteries:2,usb:true});
  for (const id of [0,1]) {
    const left=exchange(2,0,true,id,true);
    assert.deepEqual(fitted(left.power.batteries,left.single,left.power.usb),[1-id,2]);
    assert.deepEqual(exchange(1,left.single,true,id,false).power,{batteries:2,usb:true});
  }
  assert.deepEqual(exchange(1,0,true,0,true).power,{batteries:0,usb:true});
  assert.deepEqual(exchange(0,0,true,0,false).power,{batteries:1,usb:true});
});

test('no drop removes the last power source or misorders the Workbench handoff', () => {
  for(const count of [0,1,2])for(const usb of [true,false])for(const single of [0,1]){
    if(!count&&!usb)continue;
    for(const id of [0,1,2])for(const remove of [false,true]){
      const before=fitted(count,single,usb);
      const next=exchange(count,single,usb,id,remove);
      if(before.includes(id)!==remove || remove&&before.length===1){assert.equal(next,null);continue;}
      const after=fitted(next.power.batteries,next.single,next.power.usb);
      assert.equal(after.length,before.length+(remove?-1:1));
      const url=workbench({...next.power,finish:'Camo'});
      const q=new URLSearchParams(url.split('#')[1]);
      assert.equal(q.get('stack'),['head',...after.map(i=>i===2?'usb':'battery')].join(','));
    }
  }
});
