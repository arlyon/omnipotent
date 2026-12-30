import {Quaternion,Vector3} from 'three';

// Millimetres. The cord bears against the outer end of the slot.
const eye=new Vector3(0,29,15.5-4.85);
export const timestep=1/120;
// Thread one continuous cord through the tip and both lock channels. These
// coordinates define the unloaded lengths and bends, not the animated shape.
const side=[[3.7,0],[5.7,1.6],[6,4.3],[4.7,7],[3.1,9.5],[1.32,12.4],
  [1.32,15.1],[1.32,17.8],[1.32,20.5],[2.4,23.2],[3.5,25.9],[4.5,28.6],
  [5.2,31.3],[5.6,34],[5.8,36.7],[5.8,39.4],[5.6,42.1],[4.8,44.7],[2.8,46.7]];
const rest=[[0,0],...side.map(([x,y])=>[-x,y]),[0,47.5],...side.slice().reverse(),[0,0]];
const end=rest.length-1;
export const slider=[6,9,end-6,end-9];
const radius=.9;

export function rope(contact){
  const nodes=rest.map(([x,y])=>new Vector3(x,-y,0));
  const previous=nodes.map(p=>p.clone());
  const orientation=new Quaternion(),turn=new Quaternion();
  const weights=nodes.map((_,i)=>{
    const j=Math.min(i,end-i);
    return j<2?0:j>=6&&j<=9?.22:1;
  });
  const lengths=nodes.slice(1).map((p,i)=>p.distanceTo(nodes[i]));
  const total=lengths.reduce((a,b)=>a+b,0);
  const directions=lengths.map(()=>new Vector3());
  const first=1,last=end-2;
  const rhs=new Float64Array(end),upper=new Float64Array(end);
  const delta=new Vector3(),axis=new Vector3(),across=new Vector3();
  const hook=[new Vector3(0,12,1),new Vector3(0,17,1),new Vector3(0,21,1.6),
    new Vector3(0,24,3.5),new Vector3(0,27,7)];
  const centres=hook.map(()=>new Vector3());
  const constraints=[];
  function link(i,j,compliance){
    constraints.push({i,j,span:nodes[i].distanceTo(nodes[j]),alpha:compliance/timestep**2,lambda:0});
  }
  for(let i=1;i<end;i++){
    // More compliant at the exits, stiffer where the cord runs inside the lock.
    const j=Math.min(i,end-i);
    link(i-1,i+1,j===7||j===8?0:j<3?.001:.000045);
  }
  // Longer bending spans preserve the rounded bight under its own weight.
  for(let i=10;i<=end-14;i++)link(i,i+4,.00001);
  // Cross-brace the two channels so the heavier slider can rotate independently.
  for(let i=6;i<=9;i++){
    link(i,end-i,0);
    if(i<9){link(i,end-i-1,0);link(i+1,end-i,0);}
  }
  function pin(rotation){
    const anchor=nodes[0].copy(eye).applyQuaternion(rotation);
    nodes[end].copy(anchor);
    across.set(1,0,0).applyQuaternion(rotation);
    nodes[1].copy(anchor).addScaledVector(across,-side[0][0]);
    nodes[end-1].copy(anchor).addScaledVector(across,side[0][0]);
    axis.set(0,0,1).applyQuaternion(rotation);
    for(let i=0;i<hook.length;i++)centres[i].copy(hook[i]).applyQuaternion(rotation);
  }
  // Solve the linearised XPBD stretch constraints together. Neighbouring
  // segments share one particle, so the matrix is tridiagonal. This carries
  // tension along the entire loop without hundreds of relaxation passes.
  function stretch(){
    const alpha=1e-6/timestep**2;
    let off=0;
    for(let i=first;i<=last;i++){
      const d=directions[i].subVectors(nodes[i+1],nodes[i]);
      const length=d.length();
      d.divideScalar(length||1);
      const lower=off;
      const diag=weights[i]+weights[i+1]+alpha-lower*upper[i-1];
      rhs[i]=(lengths[i]-length-lower*rhs[i-1])/diag;
      if(i<last){
        const next=delta.subVectors(nodes[i+2],nodes[i+1]).normalize();
        off=-weights[i+1]*d.dot(next);
        upper[i]=off/diag;
      }
    }
    for(let i=last;i>=first;i--){
      rhs[i]-=upper[i]*rhs[i+1];
      nodes[i].addScaledVector(directions[i],-weights[i]*rhs[i]);
      nodes[i+1].addScaledVector(directions[i],weights[i+1]*rhs[i]);
    }
  }
  function bend(){
    for(const c of constraints){
      const {i,j,span,alpha}=c;
      delta.subVectors(nodes[j],nodes[i]);
      const distance=delta.length();
      if(!distance)continue;
      const change=(span-distance-alpha*c.lambda)/(weights[i]+weights[j]+alpha);
      c.lambda+=change;
      nodes[i].addScaledVector(delta,-weights[i]*change/distance);
      nodes[j].addScaledVector(delta,weights[j]*change/distance);
    }
  }
  function collide(){
    for(let i=2;i<end-1;i++){
      const p=nodes[i],padding=weights[i]<1?3:radius;
      for(const centre of centres){
        delta.subVectors(p,centre);
        const clearance=2.7+padding;
        if(delta.lengthSq()<clearance**2)p.copy(centre).add(delta.setLength(clearance));
      }
      contact?.(p,padding);
      const height=p.dot(axis),face=4.85+padding-Math.abs(height);
      if(face<=0)continue;
      delta.copy(p).addScaledVector(axis,-height);
      const rim=10.5+padding-delta.length();
      if(rim>0){
        if(rim<face&&delta.lengthSq()>0)p.add(delta.setLength(rim));
        else p.addScaledVector(axis,Math.sign(height||1)*face);
      }
    }
  }
  // Closest points on non-neighbouring segments, rather than just the nodes:
  // the 1.8 mm braid is thinner than the distance between samples.
  const a=new Vector3(),b=new Vector3(),gap=new Vector3();
  function contacts(){
    for(let i=1;i<last;i++){
      a.subVectors(nodes[i+1],nodes[i]);
      const aa=a.lengthSq();
      for(let j=i+2;j<=last;j++){
        gap.subVectors(nodes[i],nodes[j]);
        if(gap.lengthSq()>81)continue;
        b.subVectors(nodes[j+1],nodes[j]);
        const bb=b.lengthSq(),ab=a.dot(b),ag=a.dot(gap),bg=b.dot(gap);
        const det=aa*bb-ab*ab;
        let s=det>1e-8?clamp((ab*bg-bb*ag)/det):0;
        const t=clamp((ab*s+bg)/(bb||1));
        s=clamp((ab*t-ag)/(aa||1));
        gap.addScaledVector(a,s).addScaledVector(b,-t);
        const distance=gap.length();
        if(distance>=2*radius||distance<1e-7)continue;
        const w=weights[i]*(1-s)**2+weights[i+1]*s*s+weights[j]*(1-t)**2+weights[j+1]*t*t;
        if(!w)continue;
        gap.multiplyScalar((2*radius-distance)/(distance*w));
        nodes[i].addScaledVector(gap,weights[i]*(1-s));
        nodes[i+1].addScaledVector(gap,weights[i+1]*s);
        nodes[j].addScaledVector(gap,-weights[j]*(1-t));
        nodes[j+1].addScaledVector(gap,-weights[j+1]*t);
      }
    }
  }
  function solve(){
    for(const c of constraints)c.lambda=0;
    for(let k=0;k<5;k++){
      bend();collide();
      if(k%2===0)contacts();
      stretch();
      stretch(); // Refine once with the projected segment directions.
    }
  }
  function reset(rotation){
    orientation.copy(rotation);
    pin(rotation);
    // Start the free portion perpendicular to gravity, even for a vertical bore.
    const lateral=new Vector3(across.x,0,across.z);
    if(lateral.lengthSq()<.001)lateral.set(1,0,0);
    lateral.normalize();
    for(let i=2;i<end-1;i++){
      const [x,y]=rest[i];
      nodes[i].copy(nodes[0]).addScaledVector(lateral,x);
      nodes[i].y-=y;
    }
    solve();
    previous.forEach((p,i)=>p.copy(nodes[i]));
  }
  function step(rotation,originShift){
    // A coalesced drag can turn the hook several centimetres in one tick.
    // Carry excess rotation with the hub instead of teleporting the pins.
    const angle=orientation.angleTo(rotation);
    if(angle>.14){
      turn.copy(rotation).slerp(orientation,.14/angle).multiply(orientation.invert());
      for(let i=2;i<end-1;i++){
        nodes[i].applyQuaternion(turn);
        previous[i].applyQuaternion(turn);
      }
    }
    orientation.copy(rotation);
    pin(rotation);
    for(let i=2;i<end-1;i++){
      delta.subVectors(nodes[i],previous[i]).clampLength(0,3);
      // Preserve world-space momentum when the dock orbits the device pivot.
      if(originShift)nodes[i].sub(originShift);
      previous[i].copy(nodes[i]);
      nodes[i].addScaledVector(delta,.965);
      nodes[i].y-=.18;
    }
    solve();
    // Internal friction damps relative velocity without freezing the swing.
    previous[1].copy(nodes[1]);previous[end-1].copy(nodes[end-1]);
    for(let i=2;i<end-1;i++){
      delta.copy(nodes[i-1]).sub(previous[i-1]).add(nodes[i+1]).sub(previous[i+1]);
      previous[i].lerp(delta.multiplyScalar(-.5).add(nodes[i]),.32);
    }
    return nodes.some((p,i)=>weights[i]&&p.distanceToSquared(previous[i])>1e-5);
  }
  return {nodes,reset,step,lengths,total};
}

function clamp(value){return Math.max(0,Math.min(1,value));}
