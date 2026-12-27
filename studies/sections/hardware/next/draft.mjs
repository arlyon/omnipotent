import {compression,contacts} from './mechanics.mjs';

const stages=[
  ['Mechanical envelope','Three 21700 cells sit on 22.6 mm centres. The shoulders of the frame take the load, leaving the cell terminals clear.','Cut the rail slots'],
  ['Keyed profile','Cut two different slots at opposite corners. They follow the rails inside the shell, so the cartridge can only slide in one way.','Place the contacts'],
  ['Electrical interface','Set two pins 2.6 mm apart in each rear channel. One pair carries power and ground. The other carries I²C data and clock.','Check the fit'],
  ['Nominal fit only',`At the modelled fit, the pins compress by ${compression} mm. Mainboard routing, solder clearance and cell protection are unresolved. Use inert cells only.`,'Start again'],
];

// End section and open face share one scale (10 drawing units/mm). Profile
// reliefs follow the assembly, not the earlier unkeyed FreeCAD holder.
const blank='M-226-145H226a145 145 0 0 1 0 290H-226a145 145 0 0 1 0-290Z';
const keyed=`M-226-145H226a145 145 0 0 1 74.8 20.8l-11.9 11.8 49.5 49.5 11.8-11.9A145 145 0 0 1 226 145H-226
  a145 145 0 0 1-35.2-4.34l7.7-16.7-49.8-23.2-7.8 16.6A145 145 0 0 1-226-145Z`;
const centres=[-226,0,226];
const valleys=[-113,113];
const cellPlans=centres.map(x=>`<g transform="translate(${x} 0)">
  <circle r="108" fill="var(--paper)"/><circle r="105" fill="var(--wash)"/>
  <circle r="96"/><circle r="86" fill="var(--paper)"/>
  <circle r="54" fill="var(--paint)"/><circle r="47"/>
  <path class="datum" d="M0-121V121M-115 0H115"/>
</g>`).join('');
const cells=centres.map(x=>`<g transform="translate(${x} 0)">
  <path fill="var(--paper)" d="M-54 54v-4H54v4"/>
  <rect x="-105" y="54" width="210" height="696" rx="9" fill="url(#jacket)"/>
  <path d="M-103 61h206m-206 6h206m-207 674h208M-93 79v651M94 79v651"/>
  <path class="datum" d="M0 24v752"/>
</g>`).join('');
const pins=contacts.map(([x,z])=>`<g transform="translate(${x*10} ${z*10})">
  <circle r="9.5" fill="var(--paper)"/><circle r="5.33" fill="var(--paint)"/>
</g>`).join('');
const wires=valleys.map(x=>`<g transform="translate(${x} 0)">
  <path class="wire" d="M0 34l-8 12v709l8 20M0 34l8 12v709l-8 20"/>
  <path fill="var(--paper)" d="M-20 20h40v8h-40zM-20 782h40v8h-40z"/>
  <path fill="var(--paint)" d="M-8-5H8v21h1v4H-9v-4h1ZM-11 790h22v2h-22Z"/>
  <path class="tip" fill="var(--paint)" d="M-5.3-15H5.3v10h-10.6Z"/>
</g>`).join('');
const drawing=`<svg class="plans" viewBox="-477 -260 970 1340" role="img" aria-label="Cell frame, 74.2 millimetres wide, 29 deep and 80 high. End section above open face.">
  <defs>
    <pattern id="section" width="10" height="10" patternUnits="userSpaceOnUse" patternTransform="rotate(42)"><path d="M0 0v10"/></pattern>
    <marker id="arrow" viewBox="0 0 12 8" refX="12" refY="4" markerWidth="13" markerHeight="9" orient="auto-start-reverse" markerUnits="userSpaceOnUse"><path stroke="none" fill="var(--ink)" d="M0 0 12 4 0 8Z"/></marker>
    <linearGradient id="jacket">
      <stop stop-color="var(--edge)"/><stop offset=".22" stop-color="var(--paper)"/>
      <stop offset=".54" stop-color="var(--paper)"/><stop offset="1" stop-color="var(--edge)"/>
    </linearGradient>
  </defs>
  <g class="dimensions">
    <path d="M-371-38v-194m742 0v194M261-145h202M261 145h202M-380 240h-80m0 800h80"/>
    <path class="measure" d="M-371-210H371"/><text y="-210">74.2 mm</text>
    <path class="measure" d="M446-145V145"/><text transform="translate(446 0) rotate(-90)">29 mm</text>
    <path class="measure" d="M-441 240v800"/><text transform="translate(-441 640) rotate(-90)">80 mm</text>
    <path class="datum" d="M-371 6v234m742 0V6M-226 120v130M0 120v130M226 120v130"/>
  </g>
  <path class="profile" fill="url(#section)" d="${blank}"/>
  ${cellPlans}
  <g data-layer="1" class="keys">
    <path fill="var(--paint)" d="M-306.7 126.6l4.6-22.5 45.3 21.1-11.7 18.8a25 25 0 0 1-38.2-17.4ZM311-124l-19 12 46 46 13-18a33 33 0 0 0-40-40Z"/>
    <circle cx="-290" cy="137" r="17" fill="var(--paper)"/><circle cx="333" cy="-107" r="17" fill="var(--paper)"/>
    <path d="M-311 117.4V989M350-74.8V989" class="datum"/>
  </g>
  <g data-layer="2">
    <path d="M-193-145h386v92h-386Z" fill="var(--coating)"/>
    <circle cx="-173" cy="-99" r="11"/><circle cx="173" cy="-99" r="11"/>
    ${pins}
    <path class="datum" d="M-113-155V248M113-155V248"/>
  </g>
  <g transform="translate(0 240)">
    <path d="M-371 0H371V800H-371Z" class="profile" fill="var(--wash)"/>
    <path d="M-371 30H371M-371 770H371M-337 30V770M337 30V770"/>
    ${[-353,353].map(x=>`<circle cx="${x}" cy="180" r="8"/><circle cx="${x}" cy="620" r="8"/>`).join('')}
    ${cells}
    <g data-layer="1" class="keys">
      <path fill="url(#section)" d="M-311 0h57v30h-57zM-311 770h57v30h-57z"/>
      <path d="M-311 30V770M-254 30V770M289 0V800M338 0V800" class="datum"/>
    </g>
    <g data-layer="2">${wires}</g>
    <g data-layer="3" class="mated">
      <path fill="var(--paint)" d="M-353-25H353v15H-353Z"/>
      <path d="M-126-10h26m200 0h26"/>
    </g>
  </g>
</svg>`;

export function draft(root,source) {
  const markup=`<div class="draft">
    <header><p class="kicker">Open hardware &nbsp; / &nbsp; Prototype</p>
      <h2>Design a module.</h2>
      <p class="intro">Start with the open cell frame. Give it a profile that fits the case and contacts that line up with the computer.</p>
    </header>
    ${drawing}
    <div class="operations">
      <div class="layer-list" role="group" aria-label="Drawing layers">${stages.map(([title],i)=>`<button type="button"><span>0${i+1}</span>${title}<svg viewBox="0 0 20 20" aria-hidden="true"><path d="m3 10 5 5 9-10"/></svg></button>`).join('')}</div>
      <p class="instruction" aria-live="polite"></p>
      <div class="actions"><button type="button" class="action"><span></span><svg viewBox="0 0 20 20" aria-hidden="true"><path d="M1 10h17m-7-7 7 7-7 7"/></svg></button>${source}</div>
      <p class="legend">The FreeCAD file is the original frame, before the rail cuts.</p>
    </div>
  </div>`;
  root.replaceChildren(document.createRange().createContextualFragment(markup));
  const next=root.querySelector('.action');
  const buttons=root.querySelectorAll('.layer-list button');
  let layer=0;
  function set(index) {
    layer=index;
    root.querySelector('path.profile').setAttribute('d',layer===0?blank:keyed);
    root.querySelectorAll('[data-layer]').forEach(el=>el.toggleAttribute('hidden',+el.dataset.layer>layer));
    root.querySelector('.plans').classList.toggle('checked',layer===3);
    buttons.forEach((b,i)=>{
      b.setAttribute('aria-pressed',i===layer);
      b.classList.toggle('done',i<layer);
    });
    root.querySelector('.instruction').textContent=stages[layer][1];
    next.querySelector('span').textContent=stages[layer][2];
  }
  next.onclick=()=>set((layer+1)%stages.length);
  buttons.forEach((b,i)=>b.onclick=()=>set(i));
  set(0);
}
