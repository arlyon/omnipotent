import * as T from 'three';
import {companion} from './viewer.mjs';
import {timestep} from './rope.mjs';

// The 9.7 mm hub seats on the machined face in assembly.glb, not the Hall sensor.
export async function dock(){
  const root=new T.Group();
  root.name='companionDock';
  root.position.set((38.95+4.85)/1000,.073,0);
  root.scale.setScalar(.001);
  // Keep the cord outboard of the panel while it hangs alongside the case.
  const normal=new T.Vector3(),up=new T.Vector3(),front=new T.Vector3();
  const button=await companion((point,padding)=>{
    const y=point.dot(up)+73;
    if(y < -padding || y > 96+padding || Math.abs(point.dot(front))>18+padding)return;
    const distance=point.dot(normal)+5;
    if(distance<padding)point.addScaledVector(normal,padding-distance);
  });
  root.add(button.root);
  const mounting=new T.Quaternion().setFromEuler(new T.Euler(0,Math.PI/2,Math.PI));
  const rotation=new T.Quaternion(),previous=new T.Quaternion();
  const motion=matchMedia('(prefers-reduced-motion: reduce)');
  const origin=new T.Vector3(),prior=new T.Vector3(),shift=new T.Vector3();
  let last,quiet=0,elapsed=0,wasReduced;
  function update(now,reduced){
    reduced ||= motion.matches;
    root.getWorldQuaternion(rotation);
    root.getWorldPosition(origin).multiplyScalar(1000);
    const changed=!previous.equals(rotation)||!origin.equals(prior)||reduced!==wasReduced;
    if(changed)quiet=0;
    if(quiet>=18)return false;
    previous.copy(rotation);wasReduced=reduced;
    // The solver's axes are world-aligned, even while the parent is inspected.
    button.root.quaternion.copy(rotation).invert();
    button.body.quaternion.multiplyQuaternions(rotation,mounting);
    normal.set(1,0,0).applyQuaternion(rotation);
    up.set(0,1,0).applyQuaternion(rotation);
    front.set(0,0,1).applyQuaternion(rotation);
    if(last===undefined||reduced){
      button.line.reset(button.body.quaternion);
      prior.copy(origin);
      if(reduced)quiet=18;
    }else{
      elapsed+=Math.min((now-last)/1000,.05);
      const ticks=Math.floor(elapsed/timestep);
      if(ticks){
        shift.subVectors(origin,prior).divideScalar(ticks).clampLength(0,3);
        prior.copy(origin);
        for(let i=0;i<ticks;i++){
          quiet=button.line.step(button.body.quaternion,shift)?0:quiet+1;
        }
        elapsed-=ticks*timestep;
      }
    }
    last=now;
    button.dress();
    return quiet<18;
  }
  return {root,update,palette:button.palette};
}
