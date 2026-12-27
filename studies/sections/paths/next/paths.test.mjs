import test from 'node:test';
import assert from 'node:assert/strict';
import {startingAngles, turn} from './editions.mjs';
import {inventory,exchange,local} from './exchange.mjs';
import {createNetwork} from './neighbourhood.mjs';
import {publications} from '../../search/next/samples.mjs';
import {cover} from './editions.mjs';

test('every shelf title has a local original and a renderable cover',()=>{
  const network=example();
  const ids=new Set(network.nodes.flatMap(node=>[...node.files]));
  assert.equal(ids.size,publications.length);
  for(const id of ids){
    const book=publications[id];
    assert.ok(cover(id,book).includes(book.title));
    assert.ok(book.body.length>0);
  }
});

const example=()=>createNetwork(['A','B','C','D','E','F'],'C',()=>.4);

test('each neighbourhood starts with four distinct finishes and reciprocal links',()=>{
  const network=example();
  assert.equal(network.current.finish,'C');
  for(const node of network.nodes){
    const peers=node.neighbours.map(id=>network.nodes[id]);
    assert.equal(new Set([node,...peers].map(n=>n.finish)).size,4);
    assert.ok(peers.every(peer=>peer.neighbours.includes(node.id)));
  }
});

test('offline copies survive backtracking, but sleeping machines cannot share',()=>{
  const network=example();
  network.online=false;
  assert.throws(()=>network.visit(3),RangeError);
  const source=network.source(1);
  assert.ok(network.copy(1));
  assert.ok(source.files.has(1));
  assert.equal(network.copy(1),false);
  network.visit(1);network.current.awake=false;
  assert.equal(network.copy(0),false);
  network.visit(2);network.visit(3);network.visit(0);
  assert.deepEqual(network.trail,[0]);
  assert.ok(network.current.files.has(1));
  assert.equal(network.online,false);
  network.nodes[5].awake=false;
  assert.equal(network.copy(3),false);
  network.visit(1);
  assert.equal(network.current.awake,false);
});

test('Orbit: the outer ring carries its neighbour; the inner ring wraps around', () => {
  const start = startingAngles;
  assert.deepEqual(turn(start,0), [180,270,270]);
  assert.deepEqual(turn(start,1), [90,270,360]);
  assert.deepEqual(turn(start,2), [180,180,360]);
  const solved = [0,0,2].reduce(turn,start);
  assert.deepEqual(solved, [360,360,360]);
  assert.deepEqual(start, [90,180,270]);
});

test('an exchange keeps both originals and only copies selected titles', () => {
  const items = inventory();
  assert.deepEqual(local(items,0),[items[0],items[2]]);
  assert.deepEqual(local(items,1),[items[1],items[3]]);
  const next = exchange(items);
  assert.deepEqual(local(next,0),[next[0],next[1],next[2]]);
  assert.deepEqual(local(next,1),[next[0],next[1],next[3]]);
  assert.equal(items.some(item=>item.shared), false);
  assert.equal(next.some(item=>item.selected), false);
  assert.deepEqual(exchange(next),next);
});

test('either peer can give without receiving; further exchanges add to the destination', () => {
  for (const side of [0,1]) {
    const oneWay = inventory().map(item=>({...item,selected:item.owner===side}));
    const next = exchange(oneWay);
    assert.equal(local(next,side).length,2);
    assert.deepEqual(local(next,1-side),next);
    const rest = exchange(next.map(item=>({...item, selected:!item.shared})));
    assert.deepEqual(local(rest,side),rest);
    assert.deepEqual(local(rest,1-side),rest);
  }
});
