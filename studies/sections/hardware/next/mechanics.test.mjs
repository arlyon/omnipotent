import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {compression,contacts,contactTravel,floatingPoses,projection,stops,withdrawal} from './mechanics.mjs';

const holder=JSON.parse(readFileSync(new URL('../../../../docs/cad/battery-sled/parameters.json',import.meta.url)));

test('withdrawal releases the screws, cap and entire sled before separating the board',()=>{
  assert.deepEqual(withdrawal(-1),{bolts:0,cap:0,sled:0,host:0});
  assert.deepEqual(withdrawal(19),{bolts:19,cap:0,sled:0,host:0});
  assert.deepEqual(withdrawal(stops[1]),{bolts:41,cap:22,sled:0,host:0});
  for(let distance=0;distance<=stops.at(-1);distance+=.25){
    const {bolts,cap,sled,host}=withdrawal(distance);
    if(cap>0)assert.equal(bolts-cap,19);
    if(sled>0)assert.equal(cap-sled,22);
    if(sled!==host)assert.ok(host>90,'the highest carrier must have cleared the shell');
    assert.ok(sled>=host);
  }
  assert.deepEqual(withdrawal(200),{bolts:188,cap:169,sled:147,host:121});
});

test('floating follows the parent until clear and blends continuously on reassembly',()=>{
  for(const time of [0,1.7,5,12]){
    const at=distance=>floatingPoses(withdrawal(distance),time);
    const seated=at(0),open=at(stops.at(-1));
    for(const pose of Object.values(seated))assert.deepEqual(pose,seated.shell);
    assert.equal(new Set(Object.values(open).map(p=>p.lift)).size,5);
    assert.deepEqual(at(9.2).bolts,seated.cap);
    assert.deepEqual(at(41+82).sled,seated.shell);
    assert.deepEqual(at(stops[2]).host,open.sled);
    for(const [part,parent,mid] of [['bolts','shell',14.1],['cap','shell',30],
      ['sled','shell',142.5],['host','sled',175]]){
      for(const key of ['lift','tilt']){
        const expected=(open[part][key]+open[parent][key])/2;
        assert.ok(Math.abs(at(mid)[part][key]-expected)<1e-10,`${part} ${key}`);
      }
    }
    assert.deepEqual(floatingPoses(withdrawal(stops.at(-1)),null),seated);
  }
});

test('contacts occupy the two rear valleys of the FreeCAD cell frame',()=>{
  const x=holder.cell_pitch/2;
  const expected=[-x,x].flatMap(offset=>holder.contact_pair_y.map(y=>[offset,-y]));
  assert.deepEqual(contacts.toSorted(),expected.toSorted());
});

test('contactTravel closes the air gap before the spring compresses, never past nominal',()=>{
  assert.equal(compression,holder.pogo_compression);
  assert.deepEqual(contactTravel(40),{travel:0,clearance:40-compression});
  assert.deepEqual(contactTravel(compression),{travel:0,clearance:0});
  assert.deepEqual(contactTravel(compression/2),{travel:compression/2,clearance:0});
  assert.deepEqual(contactTravel(-1),{travel:compression,clearance:0});
  assert.ok(compression<holder.pogo_max_stroke);
});

test('projection preserves alignment along the rail for every pin at both viewing angles',()=>{
  for(const project of [projection(.38,.33),projection(.565,.59)]){
    const [dx,dy]=project(0,40,0);
    assert.equal(dx,0);assert.ok(dy<0);
    for(const [x,z] of contacts){
      const [a,b]=project(x,0,z),[u,v]=project(x,40,z);
      assert.equal(a,u);assert.ok(Math.abs((v-b)-dy)<1e-10);
    }
  }
});
