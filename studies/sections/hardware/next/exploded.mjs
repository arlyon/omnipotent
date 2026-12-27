import {host,sled} from './rail.mjs';
import {fastenedCap,housing} from './enclosure.mjs';
import {contacts,stops,projection,withdrawal} from './mechanics.mjs';
import {definitions,motion,part,slide} from './drawing.mjs';

const project=projection(.38,.33);
const scale=-10*project(0,1,0)[1];
const stages=[
  ['Shell','The display stays in the shell. Two keyed rails guide the removable stack and prevent it going in backwards.'],
  ['Bottom cap','Two screws secure the cap to threaded inserts. Four pads inside take up the gap beneath the cartridge.'],
  ['Cell sled','With the antenna lead disconnected, the mainboard slides out with the frame. The side panel is off here to show the three cells.'],
  ['Mainboard','Lift the board off the four spring contacts to swap the power module. The contact pads still need a routing revision.'],
];

const fasteners=[[-29,13.7],[33.3,-10.7]].map(([x,z])=>project(10*x,0,10*z));
const rails=[[-28,11],[31,-9]].map(([x,z])=>project(10*x,0,10*z));
const springs=contacts.filter(([,z])=>z===-8).map(([x,z])=>project(10*x,810,10*z));
function lines(axes,y1,y2){
  return y2>y1?axes.map(([x,y])=>`M${x} ${y+y1}V${y+y2}`).join(''):'';
}

export function exploded(root,lab,source) {
  const markup=`<div class="exploded">
    <header><p class="kicker">Open hardware &nbsp; / &nbsp; Prototype</p>
      <h2>Take it apart.</h2>
      <p class="intro">Two screws open the case. Inside, a replaceable power cartridge carries the computer on a frame you can redesign.</p>
    </header>
    <div class="plate levitate">
      <svg class="drawing" role="slider" aria-label="Pull the assembly apart" aria-valuemin="0" aria-valuemax="${stops.at(-1)}" aria-describedby="gesture" tabindex="0" viewBox="-1950 -810 3190 2010">
        ${definitions}
        <g class="axis" transform="rotate(65)">
          <g class="assembly">
            <path class="guide"/>
            ${fastenedCap}${part('sled',sled)}<path class="guide pin-lines" pointer-events="none"/>${part('host',host)}${housing}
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
      <button type="button">Close</button>
    </div>
    <p id="gesture" class="sr-only">Drag along the rails or use the arrow keys to separate the parts.</p>
  </div>`;
  root.replaceChildren(document.createRange().createContextualFragment(markup));
  const get=s=>root.querySelector(s);
  const input=get('input'),buttons=root.querySelectorAll('.steps button');
  const assembly=get('.assembly'),guides=get('.guide'),pins=get('.pin-lines');
  const parts=Object.fromEntries([...root.querySelectorAll('[data-part]')].map(el=>[el.dataset.part,el]));
  let current;
  function render(distance) {
    const {bolts,cap,sled,host}=withdrawal(distance);
    for(const [name,pos] of Object.entries({bolts,cap,sled,host}))slide(parts[name],0,scale*pos);
    slide(assembly,0,scale*(stops.at(-1)-distance)*.31);
    guides.setAttribute('d',lines(fasteners,(cap+5)*scale,(bolts-3)*scale)+lines(fasteners,sled*scale,cap*scale)+
      lines(rails,0,(host-82)*scale));
    pins.setAttribute('d',lines(springs,host*scale,sled*scale));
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
  const move=motion(get('.drawing'),{
    range:input,axis:get('.axis'),scale:()=>scale,max:stops.at(-1),initial:stops.at(-1),lab,render,
    keys:(key,value)=>({ArrowLeft:value+5,ArrowDown:value+5,ArrowRight:value-5,ArrowUp:value-5,Home:0,End:stops.at(-1)})[key],
    tap:(part,value)=>({shell:value===0?stops.at(-1):0,cap:stops[1],bolts:stops[1],sled:stops[2],host:stops[3]})[part],
  });
  buttons.forEach((button,i)=>button.onclick=()=>move(stops[i]));
  get('.pull button:first-child').onclick=()=>move(stops.at(-1));
  get('.pull button:last-child').onclick=()=>move(0);
}
