import {powerChoice} from './mechanics.mjs';

const bench = `<a class="bench" data-workbench="build">Open workbench<svg viewBox="0 0 18 18" aria-hidden="true"><path d="M3 15 15 3M4 3h11v11"/></svg></a>`;
const parts = [
  { title:'Mainboard', point:[715,148], note:'The board lifts off the sled. Its hinged J4 socket holds the microSD card beside the radio carrier.' },
  { title:'Cell frame', point:[769,300], note:'The frame takes the load instead of the three 21700 cells. Two pairs of spring contacts sit in the rear valleys.' },
  { title:'Retaining panel', point:[540,620], note:'Four socket screws hold the panel against the frame. With the panel off, the cells can leave through the side.' },
];

function manual(root) {
  const markup = `<div class="manual">
    <header><p class="spec">Repair manual &nbsp; / &nbsp; Prototype</p><h2>Inside the sled.</h2></header>
    <figure>
      <div class="plate" tabindex="0" role="group" aria-label="Exploded drawing of the mainboard, three-cell frame and side panel" aria-describedby="inspect">
        <div class="print"></div>
        <svg viewBox="0 0 1000 1000" aria-hidden="true">
          <path class="axes" d="M155 472 211 445M155 726 211 699M479 651 550 617M479 905 550 871M480 153v62m378 26v65"/>
          <path class="leader"/>
          <circle class="target" r="43"/><circle class="pin" r="6"/>
        </svg>
        <div class="lens"><div class="print"></div></div>
      </div>
      <figcaption id="inspect"><svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="10" cy="10" r="7"/><path d="m15 15 6 6M6 10h8m-4-4v8"/></svg> Drag or use arrow keys to inspect</figcaption>
    </figure>
    <div class="entries">${parts.map((part,i)=>`<div class="entry">
      <h3><button type="button" aria-controls="detail-${i}"><span class="num">0${i+1}</span>${part.title}<span class="plus" aria-hidden="true"></span></button></h3>
      <p id="detail-${i}">${part.note}</p></div>`).join('')}
      ${bench}
    </div>
  </div>`;
  root.replaceChildren(document.createRange().createContextualFragment(markup));
  const plate=root.querySelector('.plate');
  const entries=[...root.querySelectorAll('.entry button')];
  let x,y;
  function inspect(px,py) {
    x=Math.min(970,Math.max(30,px)); y=Math.min(970,Math.max(30,py));
    for(const marker of plate.querySelectorAll('circle')){
      marker.setAttribute('cx',x);marker.setAttribute('cy',y);
    }
    plate.querySelector('.leader').setAttribute('d',`M218 165L${x} ${y}`);
    plate.style.setProperty('--x',`${x/10}%`);plate.style.setProperty('--y',`${y/10}%`);
  }
  function select(index) {
    entries.forEach((button,i)=>{
      button.setAttribute('aria-expanded',String(i===index));
      root.querySelector(`#detail-${i}`).hidden=i!==index;
    });
    if(index!==-1)inspect(...parts[index].point);
  }
  entries.forEach((b,i)=>b.onclick=()=>select(b.getAttribute('aria-expanded')==='true'?-1:i));
  select(0);
  function point(e) {
    const r=plate.getBoundingClientRect();
    inspect((e.clientX-r.left)*1000/r.width,(e.clientY-r.top)*1000/r.height);
  }
  plate.onpointerdown=e=>{
    if(e.isPrimary&&e.button===0){plate.setPointerCapture(e.pointerId);point(e);}
  };
  plate.onpointermove=e=>{if(plate.hasPointerCapture(e.pointerId))point(e);};
  plate.onkeydown=e=>{
    if(e.altKey||e.ctrlKey||e.metaKey)return;
    const delta={ArrowUp:[0,-1],ArrowDown:[0,1],ArrowRight:[1,0],ArrowLeft:[-1,0]}[e.key];
    if(!delta)return;
    e.preventDefault();inspect(x+delta[0]*15,y+delta[1]*15);
  };
}

const steps = [
  ['Closed','Keyed enclosure','The shell holds the display and antenna. Two threaded inserts anchor the base.'],
  ['Screws','Two fasteners','The screws sit at opposite corners of the cap, clear of the sled.'],
  ['Cap','Bottom cap','Four pads inside the cap take up the small gap beneath the sled.'],
  ['Sled','Out on rails','With the radio lead unplugged, the mainboard slides out with the sled. The display stays put.'],
];
const view = `<div class="studio">
  <div class="object"><svg aria-hidden="true"><path/></svg><img alt=""></div>
  <button type="button" class="reset"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 15c-3-.7-5-2-5-3.6C2 9 6 7 12 7s10 2 10 4.4-4 4.6-10 4.6m3-3-3 3 3 3"/></svg>Reset view</button>
  <span class="static" hidden>Still view · Original finish</span></div>`;

function lazyViewer(root,lab,{stack=false,pull}={}) {
  const host=root.querySelector('.object');
  const image=host.querySelector('img');
  let render,value,src;
  function fail(){
    host.dataset.rendered='still';
    image.src=src;
    root.querySelector('.reset').hidden=true;
    root.querySelector('.static').hidden=false;
    render=null;
  }
  const observer=new IntersectionObserver(async entries=>{
    if(!entries.some(e=>e.isIntersecting))return;
    observer.disconnect();
    try{
      const {viewer}=await import('./viewer.mjs');
      render=await viewer(host,lab,fail,stack,pull);
      render(value);
    }catch{fail();}
  },{rootMargin:'250px'});
  observer.observe(host);
  return (next,poster,description)=>{
    value=next;
    src=`./hardware/${poster}.webp`;
    image.alt=description;
    render?.(value);
    if(host.dataset.rendered!=='live'&&image.getAttribute('src')!==src)image.src=src;
  };
}

function assembly(root,lab) {
  const markup=`<div class="exploded">
    <div class="stage">
      <header><p class="spec">Hardware prototype</p><h2>Made to <br>come apart.</h2>${bench}</header>
      ${view}
      <div class="caption" aria-live="polite" aria-atomic="true"><h3></h3><p></p></div>
    </div>
    <div class="rail">
      <input type="range" min="0" max="3" step=".01" value="3" aria-label="Pull the assembly apart">
      <div class="ticks">${steps.map(([stop],i)=>`<button type="button"><span class="num">0${i}</span>${stop}</button>`).join('')}</div>
    </div>
  </div>`;
  root.replaceChildren(document.createRange().createContextualFragment(markup));
  const render=lazyViewer(root,lab,{pull:value=>{cancelAnimationFrame(frame);set(value);}});
  const rail=root.querySelector('input');
  const stops=[...root.querySelectorAll('.ticks button')];
  let frame,selected;
  function set(value){
    rail.value=value;
    const index=Math.round(value);
    const [label,title,detail]=steps[index];
    render(value,`assembly-${index}`,`Prototype · ${title}`);
    if(selected===index)return;
    selected=index;
    root.querySelector('h3').textContent=title;
    root.querySelector('.caption p').textContent=detail;
    rail.setAttribute('aria-valuetext',label);
    stops.forEach((b,i)=>b.setAttribute('aria-pressed',String(i===index)));
  }
  function move(to){
    cancelAnimationFrame(frame);
    const from=rail.valueAsNumber,start=performance.now();
    if(lab.reduced.matches||from===to){set(to);return;}
    const duration=250+Math.abs(to-from)*270;
    function tick(now){
      const t=Math.min(1,Math.max(0,(now-start)/duration));
      set(from+(to-from)*t*t*(3-2*t));
      if(t<1)frame=requestAnimationFrame(tick);
    }
    frame=requestAnimationFrame(tick);
  }
  stops.forEach((b,i)=>b.onclick=()=>move(i));
  rail.oninput=()=>{cancelAnimationFrame(frame);set(rail.valueAsNumber);};
  rail.onkeydown=e=>{
    if(e.altKey||e.ctrlKey||e.metaKey)return;
    const d={ArrowLeft:-1,ArrowDown:-1,ArrowRight:1,ArrowUp:1}[e.key];
    if(!d)return;
    e.preventDefault();set(Math.min(3,Math.max(0,selected+d)));cancelAnimationFrame(frame);
  };
  set(3);
}

const modules = [
  [1,'Single cartridge','Three 21700 cells','M6 9h28v23H6zM15 9v23m10-23v23M8 6h24'],
  [2,'Double cartridge','Six 21700 cells','M12 3h16v16H12zM12 21h16v16H12zM17 3v16m6-16v16m-6 2v16m6-16v16'],
  [0,'USB-C base','Direct power only','M10 14h20a6 6 0 0 1 0 12H10a6 6 0 0 1 0-12Zm1 6h18'],
];

function modular(root,lab) {
  const markup=`<div class="power"><div class="module-layout">
    <header><p class="spec">Modular power &nbsp; / &nbsp; Prototype</p>
      <h2>One board. <br>Three bases.</h2>
      <p>Keep the mainboard. Change what sits beneath it, from a USB-C supply to a pair of battery cartridges.</p>
      ${bench}
    </header>
    <div class="stack">
      ${view}
      <button type="button" class="join"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="m7 3 5 5 5-5M7 21l5-5 5 5M1 12h22"/></svg><span></span></button>
    </div>
    <div class="choices" role="group" aria-label="Choose a power source">
      ${modules.map(([,title,hint,path])=>`<button type="button"><svg viewBox="0 0 40 40" aria-hidden="true"><path d="${path}"/></svg><span>${title}<small>${hint}</small></span></button>`).join('')}
      <p aria-live="polite"></p>
    </div>
  </div></div>`;
  root.replaceChildren(document.createRange().createContextualFragment(markup));
  const join=root.querySelector('.join');
  const buttons=[...root.querySelectorAll('.choices button')];
  const render=lazyViewer(root,lab,{stack:true});
  let fitted=false;
  function update({batteries,usb}){
    const combined=batteries>0&&usb;
    buttons.forEach((b,i)=>b.setAttribute('aria-pressed',String(modules[i][0]===batteries)));
    join.querySelector('span').textContent=fitted?'Separate modules':'Fit modules';
    join.classList.toggle('fitted',fitted);
    const note=combined?'Your planned USB-C dock is not shown. The A0 prototype must not connect to cells.':
      batteries===0?'The A0 prototype powers the board directly. Do not connect it to cells.':
      batteries===1?'The single cartridge fits the prototype shell. Side panel hidden to show the cells.':
      'A two-cartridge fit study, shown without side panels. It needs a longer enclosure.';
    const output=root.querySelector('.choices p');
    if(output.textContent!==note)output.textContent=note;
    const name=modules.find(([n])=>n===batteries)[1];
    render({batteries,fitted},`stack-${batteries}-${Number(fitted)}`,`${name} and mainboard, ${fitted?'fitted':'separated'}`);
  }
  buttons.forEach((b,i)=>b.onclick=()=>{
    fitted=false;
    lab.set(powerChoice(modules[i][0]));
  });
  join.onclick=()=>{fitted=!fitted;update(lab.state);};
  lab.watch(update);
}

export function mount(root,v,lab) {
  if(v==='b')return manual(root);
  if(v==='a')return assembly(root,lab);
  return modular(root,lab);
}
