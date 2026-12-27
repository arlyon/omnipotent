import { test } from 'node:test';
import assert from 'node:assert/strict';
import { workbench, sizes } from '../../catalogue.mjs';
import { initialCart, cardCount, estimate } from '../../../build-lab/order.mjs';
import { exchange, fitted } from './stack.mjs';

test('Studio receives one matching shell and card for each homepage build', () => {
  for(const batteries of [0,1,2])for(const usb of [false,true])for(const storage of sizes){
    if(!batteries&&!usb)continue;
    const url=new URL(workbench({batteries,usb,storage,finish:'Marine',items:['Maps']}),'https://example.org');
    const cart=initialCart(url.searchParams);
    assert.equal(url.pathname,'/build/');
    assert.equal(url.searchParams.get('finish'),'Marine');
    assert.equal(url.searchParams.get('items'),'Maps');
    assert.equal(cart.battery,batteries);
    assert.equal(cart.usb,Number(usb));
    assert.equal(cart.shell+cart.large,1);
    assert.equal(cart.large,Number(batteries===2));
    assert.equal(cardCount(cart),1);
    assert.equal(cart[`sd${storage}`],1);
    if(storage===128)assert.equal(estimate(cart),189+40*batteries+25*Number(usb)+12*cart.large);
  }
});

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
      const url=workbench({...next.power,finish:'Camo'},'device');
      const q=new URLSearchParams(url.split('#')[1]);
      assert.equal(q.get('stack'),['head',...after.map(i=>i===2?'usb':'battery')].join(','));
    }
  }
});
