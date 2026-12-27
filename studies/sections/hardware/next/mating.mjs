import {host,sled,base} from './interface.mjs';
import {powerChoice} from '../mechanics.mjs';
import {contacts,contactTravel,compression,projection} from './mechanics.mjs';
import {definitions,part,slide,motion} from './drawing.mjs';

const project=projection(.565,.59);
const gap=40; // drawing separation, mm
const travel=-10*project(0,gap,0)[1];
const points=contacts.map(([x,z])=>project(10*x,0,10*z));
const [leftX,leftY]=project(-113,0,-93);
const [slotX,slotY]=project(-280,-810,112);
const projectionLines=points.map(([x,y])=>`<path class="guide" d="M${x} ${y}v${travel}"/>
  <ellipse cx="${x}" cy="${y}" rx="10" ry="5.9" class="land"/>`).join('');

// Section through a 2.6 mm pair. Only the empty space above the tips is
// shortened to keep the joint in view throughout the motion.
const detail=`<defs><clipPath id="lens"><circle r="185"/></clipPath></defs>
  <circle r="185" fill="var(--paper)"/>
  <g clip-path="url(#lens)" class="cut">
    <g class="target">
      <path fill="var(--wash)" d="M-195 0v-70h390V0Z"/>
      <path fill="url(#hatch)" d="M-195 0v-70h390V0Z"/>
      <path fill="var(--paint)" d="M-113 0h96v7h-96zM17 0h96v7h-96z"/>
    </g>
    ${[-65,65].map(x=>`<g transform="translate(${x} 0)">
      <path class="plunger" fill="var(--paint)" d="M-26.67 81V5L-22 0h44l4.67 5v76Z"/>
      <path fill="var(--paper)" d="M-40.64 174V56l4-6h73l4 6v118Z"/>
      <path d="M-40.64 62h81.28M-40.64 68h81.28M-32 78v92M31 78v92M25 78v92"/>
      <path fill="var(--edge)" d="M-45.72 154h91.44v20.32h-91.44z"/>
      <path class="centre" d="M0-160V180"/>
    </g>`).join('')}
  </g>
  <circle class="contour" r="185"/>
  <text y="235">2.6 mm pitch</text>`;

// Front-left rail and insert seen from the cartridge end. The second cut
// at the opposite corner has a different angle and width.
const keySection=`<defs><clipPath id="key"><circle r="134"/></clipPath></defs>
  <circle r="134" fill="var(--paper)"/>
  <g clip-path="url(#key)" class="cut">
    <g transform="scale(3.4) translate(284 -121)">
      <path fill="var(--wash)" d="M-340 40h120v105q-15 0-41.2-4.34l7.7-16.7-49.8-23.2-7.8 16.6Q-336 98-340 70Z"/>
      <path fill="var(--paint)" d="M-350 84Q-338 106-308.9 125.1L-302.1 104.1-256.8 125.2-268.6 144Q-250 150-225 150V178Q-303 176-350 130Z"/>
      <circle cx="-290" cy="137" r="17" fill="var(--paper)"/>
      <circle cx="-290" cy="137" r="10"/>
      <path d="M-290 112v50m-25-25h50" class="centre"/>
    </g>
  </g>
  <circle class="contour" r="134"/>
  <text y="184">Keyed rail</text>`;

const options=[
  ['Cell cartridge','M3 8q3-3 8 0v20q-4 3-8 0zM11 8q4-3 8 0v20q-4 3-8 0M19 8q4-3 8 0v20q-4 3-8 0M3 8q4 3 8 0 4 3 8 0 4 3 8 0'],
  ['USB-C base','M8 11h14a6 6 0 0 1 0 12H8a6 6 0 0 1 0-12Zm1 6h12'],
];

export function mating(root,lab,source) {
  const markup=`<div class="mating">
    <header><p class="kicker">Open hardware &nbsp; / &nbsp; Prototype</p>
      <h2>Keep the board.<br>Swap the power.</h2>
      <p class="intro">Keyed rails guide the cartridge into the case. Two pairs of spring pins line up with contact points planned under the mainboard.</p>
    </header>
    <div class="illustration">
      <svg class="drawing" viewBox="0 0 1020 1380" role="slider" tabindex="0" aria-orientation="vertical" data-snap="true"
        aria-valuemin="0" aria-valuemax="100" aria-label="Fit the power module" aria-describedby="gesture">
        ${definitions}
        <g class="lower">${part('sled',sled)}${part('base',base)}</g>
        <g class="upper">${part('host',host)}<g class="paths" pointer-events="none">${projectionLines}</g></g>
        <g class="leader" pointer-events="none"><path/><ellipse rx="33" ry="25"/></g>
        <g class="detail" pointer-events="none">${detail}</g>
        <g class="key" pointer-events="none">
          <g class="leader"><path/><ellipse rx="35" ry="25"/></g>
          <g transform="translate(159 1085)">${keySection}</g>
        </g>
      </svg>
      <p id="gesture"><svg viewBox="0 0 20 24" aria-hidden="true"><path d="M10 2v20m-6-14 6-6 6 6M4 16l6 6 6-6"/></svg>Drag the board or use arrow keys</p>
    </div>
    <div class="controls">
      <div role="group" aria-label="Power module" class="sources">${options.map(([label,path])=>`<button type="button"><svg viewBox="0 0 30 34" aria-hidden="true"><path d="${path}"/></svg>${label}</button>`).join('')}</div>
      <p class="fit-note" aria-live="polite"></p>
      <div class="actions"><button class="action" type="button"><span></span><svg viewBox="0 0 24 24" aria-hidden="true"><path d="m6 2 6 6 6-6M6 22l6-6 6 6M2 12h20"/></svg></button>${source}</div>
    </div>
  </div>`;
  root.replaceChildren(document.createRange().createContextualFragment(markup));
  const get=s=>root.querySelector(s);
  const svg=get('.drawing'),upper=get('.upper'),lower=get('.lower'),lens=get('.detail');
  const keyLens=get('.key'),slot=get('.key ellipse'),keyLine=get('.key path');
  const leader=get('.leader path'),ring=get('.leader ellipse'),target=get('.target');
  const paths=get('.paths');
  const plungers=root.querySelectorAll('.plunger'),lines=root.querySelectorAll('.guide');
  const sources=root.querySelectorAll('.sources button'),join=get('.action');
  let battery,joined=false;
  function narrate() {
    const {batteries,usb}=lab.state;
    const context=batteries===2?'One of two shown. Two need a longer case. ':usb&&battery?'Planned dock omitted. ':'';
    const note=battery?
      (joined?`The frame carries the load. The pins compress by ${compression} mm in the model. The mainboard still needs new contact routing.`:
        'The side panel comes off to expose three 21700 cells. Download the original frame to edit it in FreeCAD.'):
      (joined?'The four pins align in the model. Case fit and mainboard routing are unresolved. A0 is direct power only. Never connect it to cells.':
        'The A0 board replaces the cartridge and powers the computer directly. It is not a charger. Never connect A0 to cells.');
    get('.fit-note').textContent=context+note;
    join.querySelector('span').textContent=joined?'Separate':'Fit module';
    join.classList.toggle('joined',joined);
  }
  function render(percent) {
    const fit=percent/100,offset=battery?0:280;
    const boardY=218+offset+fit*travel*.32, moduleY=boardY+(1-fit)*travel;
    slide(lower,653,moduleY);slide(upper,653,boardY);
    lines.forEach((line,i)=>line.setAttribute('d',`M${points[i].join(' ')}v${(1-fit)*travel}`));
    paths.style.opacity=Math.min(1,(1-fit)*9);
    const x=653+leftX,y=moduleY+leftY,cy=605+offset*.86;
    slide(lens,194,cy);
    if(battery){
      slide(slot,653+slotX,moduleY+slotY);
      keyLine.setAttribute('d',`M159 1085L${653+slotX} ${moduleY+slotY}`);
    }
    ring.setAttribute('cx',x);ring.setAttribute('cy',y);
    leader.setAttribute('d',`M194 ${cy}L${x} ${y}`);
    const spring=contactTravel((1-fit)*gap);
    const tip=50*(spring.travel-compression);
    for(const plunger of plungers)slide(plunger,0,tip);
    slide(target,0,tip-7-Math.min(85,spring.clearance*50));
    if(joined!==(percent===100)) {joined=percent===100;narrate();}
    return joined?'Fitted':percent===0?'Separated':`${Math.round(percent)}% fitted`;
  }
  const move=motion(svg,{
    axis:svg,scale:part=>(part==='host'?1:-1)*travel/100,max:100,initial:0,lab,render,
    tap:(_,value)=>value<50?100:0,
    keys:(key,value)=>({ArrowUp:value+10,ArrowRight:value+10,ArrowDown:value-10,ArrowLeft:value-10,
      Home:0,End:100,Enter:joined?0:100,' ':joined?0:100})[key],
  });
  join.onclick=()=>move(joined?0:100);
  sources.forEach((button,i)=>button.onclick=()=>{
    if(battery!==(i===0))lab.set(powerChoice(i===0?1:0));
  });
  let previous;
  lab.watch(({batteries,usb})=>{
    const key=`${batteries}:${usb}`;
    if(key===previous)return;
    previous=key;
    if(battery!==(batteries>0)){
      battery=batteries>0;
      sources.forEach((b,i)=>b.setAttribute('aria-pressed',battery===(i===0)));
      get('[data-part="sled"]').toggleAttribute('hidden',!battery);
      get('[data-part="base"]').toggleAttribute('hidden',battery);
      keyLens.toggleAttribute('hidden',!battery);
      move(0,false);
    }
    narrate();
  });
}
