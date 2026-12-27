import {publications} from '../../search/next/samples.mjs';
import {cover} from './editions.mjs';
import {finishDuration} from '../../catalogue.mjs';

// Positions are centres of the drawings, not their captions. A single set of
// coordinates drives both the moving machines and their attached paths.
function positions(network,w,h){
  const points=new Map();
  const phone=w<700;
  const point=(id,x,y,height)=>points.set(id,{x:w*x,y:h*y,size:height,alpha:1});
  const upstream=network.trail.slice(0,-1).slice(-2);
  const branches=network.nearby;
  const center=network.current.id;
  if(phone){
    point('uplink',upstream.length ? .16 : .5,.095,82);
    point('laptop',.146,.434,Math.min(w*.22,90));
    point('reader',.854,.434,Math.min(w*.19,75));
    point(center,.5,.418,Math.min(221,w*.56));
    upstream.forEach((id,i)=>point(id,upstream.length===1?.75:.5+i*.34,.097,74));
    branches.forEach((id,i)=>point(id,.5+(i-(branches.length-1)/2)*.33,.81,Math.min(124,w*.315)));
  }else{
    point('uplink',.082,.466,Math.min(w*.133,174));
    point('laptop',.263,.165,h*.25);
    point('reader',.263,.785,h*.207);
    point(center,.482,.459,h*.62);
    upstream.forEach((id,i)=>point(id,upstream.length===1?.275:.214+i*.13,.466,h*.172));
    branches.forEach((id,i)=>{
      const offset=i-(branches.length-1)/2;
      point(id,Math.abs(offset)===1?.751:.876,.45+offset*(branches.length===3?.313:.49),h*.248);
    });
  }
  return points;
}

function connections(network){
  const edges=new Map();
  function join(a,b,kind){
    const id=[a,b].sort().join('-');
    edges.set(id,{a,b,kind,alpha:1});
  }
  const path=['uplink',...network.trail.slice(-3)];
  for(let i=1;i<path.length;i++)join(path[i-1],path[i],i===1?'remote-link':'trail-link');
  const center=network.current.id;
  for(const id of network.nearby)join(center,id,'near-link');
  join(center,'laptop','client-link');join(center,'reader','client-link');
  return edges;
}

const ease=t=>{t=Math.max(0,Math.min(1,t));return t*t*(3-2*t);};
const mix=(a,b,t)=>a+(b-a)*t;
function curve(a,b){
  const dx=b.x-a.x,dy=b.y-a.y;
  const horizontal=Math.abs(dx)>Math.abs(dy);
  const x=horizontal ? .55 : .085,y=horizontal ? .085 : .55;
  return `M${a.x} ${a.y}C${a.x+dx*x} ${a.y+dy*y},${b.x-dx*x} ${b.y-dy*y},${b.x} ${b.y}`;
}

export function mapMotion(scene,elements,network,reduced){
  const lines=scene.querySelector('.wires');
  const centre=scene.querySelector('.signal');
  const cable=scene.querySelector('.cable');
  const flow=scene.querySelector('.traffic');
  function publication(edge,file,requested=false){
    const packet=document.createElement('div');
    packet.className='mini';
    packet.append(document.createRange().createContextualFragment(cover(file,publications[file])));
    packet.classList.add(requested?'requested':'downstream');
    packet.style.offsetPath=`path('${edge.path.getAttribute('d')}')`;
    if(requested){
      if(edge.a===network.current.id)packet.style.animationDirection='reverse';
      packet.onanimationend=()=>packet.remove();
    }
    flow.append(packet);
  }
  function traffic(){
    flow.replaceChildren();
    const origin=network.current;
    for(const edge of paths.values()){
      const blocked=[edge.a,edge.b].some(id=>network.nodes[id]?.awake===false);
      edge.path.classList.toggle('blocked',blocked);
      if(edge.kind==='remote-link'){
        cable.style.offsetPath=`path('${edge.path.getAttribute('d')}')`;
        cable.style.width=`${Math.min(156,edge.path.getTotalLength()*.38)}px`;
      }
    }
    if(reduced.matches||!origin.awake)return;
    const outlets=[...paths.values()].filter(e=>e.kind==='near-link'&&network.nodes[e.b].awake);
    outlets.forEach((edge,i)=>{
      const file=[...origin.files][i%origin.files.size];
      publication(edge,file);
      flow.lastElementChild.style.animationDelay=`${i*3.6}s`;
    });
  }
  function transfer(id,file){
    if(reduced.matches||scene.classList.contains('moving'))return;
    const edge=paths.get([network.current.id,id].sort().join('-'));
    if(edge)publication(edge,file,true);
  }
  let visible=new Map(),paths=new Map(),frame;
  function paint(points,edges){
    visible=points;paths=edges;
    for(const [id,p] of points){
      const node=elements.get(id);
      node.style.transform=`translate(${p.x}px,${p.y}px)`;
      node.style.setProperty('--height',`${p.size}px`);
      node.style.opacity=p.alpha;
      node.hidden=false;
    }
    const focus=points.get(network.current.id);
    centre.style.transform=`translate(${focus.x}px,${focus.y+focus.size*.35}px)`;
    for(const e of edges.values()){
      e.path.setAttribute('d',curve(points.get(e.a),points.get(e.b)));
      e.path.style.opacity=e.alpha;
    }
  }
  function update(animate=false){
    cancelAnimationFrame(frame);
    const target=positions(network,scene.clientWidth,scene.clientHeight);
    const next=connections(network);
    flow.replaceChildren();
    scene.classList.toggle('phone',scene.clientWidth<700);
    scene.classList.toggle('at-origin',network.trail.length===1);
    const start=visible,previous=paths;
    for(const [id,el] of elements){
      el.inert=!target.has(id);
      el.hidden=!target.has(id)&&!start.has(id);
      if(typeof id==='number')el.dataset.role=id===network.current.id?'main':network.trail.includes(id)?'past':'near';
    }
    for(const [id,e] of next){
      e.path=previous.get(id)?.path??document.createElementNS(lines.namespaceURI,'path');
      e.path.setAttribute('class',e.kind);
      if(!e.path.parentNode)lines.append(e.path);
    }
    function settle(){
      for(const [id,e] of previous)if(!next.has(id))e.path.remove();
      for(const [id,el] of elements)el.hidden=!target.has(id);
      paint(target,next);
      scene.classList.remove('moving');
      traffic();
    }
    if(!animate||reduced.matches||!start.size){settle();return;}
    scene.classList.add('moving');
    const began=performance.now();
    function tick(now){
      const ms=Math.max(0,now-began);
      if(ms>=finishDuration+240||reduced.matches){settle();return;}
      const t=ease(ms/finishDuration),leave=1-ease(ms/180),enter=ease((ms-finishDuration*.67)/415);
      const points=new Map(),edges=new Map();
      for(const [id,a] of start)if(!target.has(id))points.set(id,{...a,alpha:a.alpha*leave});
      for(const [id,b] of target){
        const a=start.get(id);
        if(!a){points.set(id,{...b,alpha:enter});continue;}
        const lift=(id===network.current.id?Math.min(32,b.size*.11):0)*Math.sin(t*Math.PI);
        points.set(id,{x:mix(a.x,b.x,t),y:mix(a.y,b.y,t)-lift,size:mix(a.size,b.size,t),alpha:mix(a.alpha,1,t)});
      }
      for(const [id,e] of previous)if(!next.has(id))edges.set(id,{...e,alpha:e.alpha*leave});
      for(const [id,e] of next)edges.set(id,{...e,alpha:previous.has(id)?mix(previous.get(id).alpha,1,t):enter});
      paint(points,edges);
      frame=requestAnimationFrame(tick);
    }
    tick(began);
  }
  new ResizeObserver(()=>update()).observe(scene);
  update();
  reduced.addEventListener('change',()=>update());
  return {move:()=>update(true),traffic,transfer};
}
