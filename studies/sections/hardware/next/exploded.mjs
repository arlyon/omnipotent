import {host,sled,shell,cap,bolts} from './rail.mjs';
import {fastenedCap,housing,panel} from './enclosure.mjs';
import {contacts,stops,projection,withdrawal,floatingPoses} from './mechanics.mjs';
import {definitions,motion,part} from './drawing.mjs';

const project=projection(.38,.33);
const scale=-10*project(0,1,0)[1];
const stages=[
  ['Shell','The display stays in the shell. Two keyed rails guide the removable stack and prevent it going in backwards.'],
  ['Bottom cap','Two flush screws hold the cap against a perimeter O-ring. Smaller seals sit under both screw heads. Water resistance is untested.'],
  ['Cell sled','With the antenna lead disconnected, the mainboard slides out with the frame. The side panel is off here to show the three cells.'],
  ['Mainboard','Lift the board off the four spring contacts to swap the power module. The contact pads still need a routing revision.'],
];

const fasteners=[[-28.79,13.28],[32.96,-10.36]].map(([x,z])=>project(10*x,0,10*z));
const rails=[[-28,11],[31,-9]].map(([x,z])=>project(10*x,0,10*z));
const springs=contacts.filter(([,z])=>z===-8).map(([x,z])=>project(10*x,810,10*z));
// Convert vertical drift into the drawing's rotated rail coordinates.
const angle=65, radians=angle*Math.PI/180;
const sin=Math.sin(radians),cos=Math.cos(radians);
// The exported silhouettes are straight segments at 40 units/mm. Cache their
// rotated extents once, independently of the floating SVG transforms.
const bounds=Object.entries({shell,cap,bolts,sled,host}).map(([name,art])=>{
  const coords=art.outline.match(/-?\d+/g).map(Number);
  const xs=[],ys=[];
  for(let i=0;i<coords.length;i+=2){
    const x=coords[i]/4,y=coords[i+1]/4;
    xs.push(x*cos-y*sin);
    ys.push(x*sin+y*cos);
  }
  return {name,left:Math.min(...xs),right:Math.max(...xs),top:Math.min(...ys),bottom:Math.max(...ys)};
});
function assemblyViewBox(travel){
  let left=Infinity,top=Infinity,right=-Infinity,bottom=-Infinity;
  for(const box of bounds){
    const distance=box.name==='shell'?0:scale*travel[box.name];
    const dx=-sin*distance,dy=cos*distance;
    left=Math.min(left,box.left+dx);right=Math.max(right,box.right+dx);
    top=Math.min(top,box.top+dy);bottom=Math.max(bottom,box.bottom+dy);
  }
  // Preserve the plate's aspect ratio and reserve 6% on each side for drift.
  const ratio=3190/2010;
  const height=Math.max((right-left)/ratio,bottom-top)/.88,width=height*ratio;
  return [(left+right-width)/2,(top+bottom-height)/2,width,height];
}
function placement({lift,tilt},travel){
  return new DOMMatrix().translate(lift*sin,lift*cos)
    .rotate(tilt).translate(0,travel*scale);
}
function lines(axes,from,to,start=0,end=0){
  return axes.map(([x,y])=>{
    const a=from.transformPoint({x,y:y+start*scale});
    const b=to.transformPoint({x,y:y+end*scale});
    return `M${a.x} ${a.y}L${b.x} ${b.y}`;
  }).join('');
}

export function exploded(root,lab,source) {
  const markup=`<div class="exploded">
    <header><p class="kicker">Open hardware</p>
      <h2>Take it apart.</h2>
      <p class="intro">Two screws hold the case together. The computer lifts off the power cartridge, and the frame is yours to redesign. Explore the parts and download the open hardware files.</p>
    </header>
    <div class="plate levitate">
      <svg class="drawing" role="slider" aria-label="Pull the assembly apart" aria-valuemin="0" aria-valuemax="${stops.at(-1)}" aria-describedby="gesture" tabindex="0" viewBox="-1950 -810 3190 2010">
        ${definitions}
        <g class="axis" transform="rotate(${angle})">
          <g class="assembly">
            <path class="guide"/>
            ${fastenedCap}${part('sled',sled)}<path class="guide pin-lines" pointer-events="none"/>${part('host',host)}${housing}${panel}
          </g>
        </g>
      </svg>
    </div>
    <div class="inspect">
      <div role="group" class="steps" aria-label="Inspect a part">${stages.map(([title],i)=>`<button type="button" title="${title}">${['Shell','Cap','Sled','Board'][i]}</button>`).join('')}</div>
      <div aria-live="polite"><h3></h3><p></p></div>
      ${source}
    </div>
    <div class="pull">
      <button type="button">Separate</button>
      <input type="range" aria-label="Assembly separation" min="0" max="${stops.at(-1)}" step="1" dir="rtl" value="${stops.at(-1)}">
      <button type="button">Assemble</button>
    </div>
    <p id="gesture" class="sr-only">Drag along the rails or use the arrow keys to separate the parts.</p>
  </div>`;
  root.replaceChildren(document.createRange().createContextualFragment(markup));
  const get=s=>root.querySelector(s);
  const input=get('input'),buttons=root.querySelectorAll('.steps button');
  const drawing=get('.drawing'),guides=get('.guide'),pins=get('.pin-lines');
  const parts=Object.fromEntries([...root.querySelectorAll('[data-part]')].map(el=>[el.dataset.part,el]));
  let current,travel,time=null;
  function positionParts(){
    const poses=floatingPoses(travel,time);
    const matrices={shell:new DOMMatrix()};
    for(const [name,pos] of Object.entries(travel)){
      const matrix=placement(poses[name],pos);
      matrices[name]=matrix;
      parts[name].setAttribute('transform',matrix.toString());
    }
    const {bolts,cap,sled,host}=matrices;
    guides.setAttribute('d',
      (travel.bolts-travel.cap>9.2?lines(fasteners,cap,bolts,5,-4.2):'')+
      (travel.cap>travel.sled?lines(fasteners,sled,cap):'')+
      (travel.host>82?lines(rails,matrices.shell,host,0,-82):''));
    pins.setAttribute('d',travel.sled>travel.host?lines(springs,host,sled):'');
  }
  function render(distance) {
    travel=withdrawal(distance);
    const {sled,host}=travel;
    drawing.setAttribute('viewBox',assemblyViewBox(travel).join(' '));
    positionParts();
    // Commit the whole pose before subscribers measure layout or redraw ink.
    // The board meets the battery before it slides into the display shell.
    lab.machine?.setContacts(sled===host,host===0);
    input.value=distance;
    const index=distance===0?0:!sled?1:sled===host?2:3;
    const [title,note]=stages[index];
    if(current!==index){
      current=index;
      buttons.forEach((button,i)=>button.setAttribute('aria-pressed',index===i));
      get('.inspect h3').textContent=title;get('.inspect p').textContent=note;
    }
    const text=`${title}, ${Math.round(distance/stops.at(-1)*100)}% open`;
    input.setAttribute('aria-valuetext',text);return text;
  }
  const move=motion(drawing,{
    range:input,axis:get('.axis'),scale:()=>scale,max:stops.at(-1),initial:stops.at(-1),lab,render,
    keys:(key,value)=>({ArrowLeft:value+5,ArrowDown:value+5,ArrowRight:value-5,ArrowUp:value-5,Home:0,End:stops.at(-1)})[key],
    tap:(part,value)=>({shell:value===0?stops.at(-1):0,cap:stops[1],bolts:stops[1],sled:stops[2],host:stops[3]})[part],
  });
  lab.machine?.addScreen(drawing.querySelector('canvas'));
  lab.machine?.bindAssembly(closed=>move(closed?0:stops.at(-1)));
  buttons.forEach((button,i)=>button.onclick=()=>move(stops[i]));
  get('.pull button:first-child').onclick=()=>move(stops.at(-1));
  get('.pull button:last-child').onclick=()=>move(0);
  return {floatParts(now){
    time=now;
    if(travel.bolts>0)positionParts();
  }};
}
