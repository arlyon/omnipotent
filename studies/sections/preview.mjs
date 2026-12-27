import {sections, keys, order, originals, finishes, items, sizes, variant, choice, bounded, stateFrom, stateTo, workbench, isRevision, recipeFrom, curated} from './catalogue.mjs';
import {estimate} from './energy/power.mjs';
import {createMachine} from './machine.mjs';
import {fonts,readType,fontSettings} from './type.mjs';
import {colourEngine} from './colour.mjs';
import {preferredFinish} from '../../js/finish.mjs';

const home=document.querySelector('main#main');
const q=new URLSearchParams(location.search);
let state=stateFrom(q);
state.finish=preferredFinish(q.get('colour'));
const colours=colourEngine(state.finish);
const names=Object.keys(finishes);
const listeners=new Set();
const hosts=new Map();
const reduced=matchMedia('(prefers-reduced-motion: reduce)');
function type(p){
  const css=document.documentElement.style;
  const t=readType(p),face=fonts[t.font];
  css.setProperty('--display',face.family);
  css.setProperty('--body',face.headingOnly?'system-ui,sans-serif':face.family);
  css.setProperty('--scale',t.scale/100);
  css.setProperty('--weight',t.weight);
  css.setProperty('--tracking',`${t.tracking}em`);
  css.setProperty('--type-width',`${t.wdth??100}%`);
  css.setProperty('--type-style',t.style??'normal');
  const {variation,optical,features}=fontSettings(t);
  css.setProperty('--variation',variation);
  css.setProperty('--optical',optical);
  css.setProperty('--features',features);
  css.setProperty('--leading',t.leading);
  css.setProperty('--word-gap',`${t.words}em`);
  document.documentElement.dataset.font=t.font;
}
type(home?new URLSearchParams():q);
function change(patch,external=false){
  const next={...state,...patch};
  if(!names.includes(next.finish)||!Array.isArray(next.items)||!next.items.every(x=>items.includes(x))||!sizes.includes(next.storage)||![0,1,2].includes(next.batteries)||typeof next.usb!=='boolean')throw new TypeError('Invalid configuration');
  if(!next.batteries) next.usb=true;
  if(!['sleep','off'].includes(next.night)||[['wake',0,1439],['duration',120,1440],['minutes',0,60],['searches',0,60]].some(([k,min,max])=>!Number.isInteger(next[k])||next[k]<min||next[k]>max))throw new RangeError('Invalid schedule');
  if(state.finish!==next.finish||!external&&patch.finish)colours.finish(next.finish);
  if(external&&JSON.stringify(state)===JSON.stringify(next))return;
  state=next;
  try{localStorage.setItem('omnipotent.finish',state.finish);}catch{/* Private storage can be disabled. */}
  stateTo(q,state);
  if(parent===window)history.replaceState(null,'',`?${q}`);
  else if(!external)parent.postMessage({type:'configuration',query:q.toString()},location.origin);
  for(const listener of listeners)listener(state);
  for(const root of hosts.values())links(root);
  if(navigation)links(navigation);
}
function links(root){
  for(const link of root.querySelectorAll('a[data-workbench]')){
    link.href=workbench(state,link.dataset.workbench);link.target='_top';
  }
}
window.addEventListener('message',e=>{
  if(parent===window||e.source!==parent||e.origin!==location.origin||e.data?.type!=='settings')return;
  const p=new URLSearchParams(e.data.query);type(p);change(stateFrom(p),true);
});
function watch(fn){listeners.add(fn);fn(state);return ()=>listeners.delete(fn);}
function swatches(node){
  node.classList.add('finish-set');node.setAttribute('role','group');node.setAttribute('aria-label','Housing finish');
  const label=document.createElement('output');
  const controls=names.map(name=>{
    const button=document.createElement('button');button.type='button';button.title=name;button.setAttribute('aria-label',name);
    button.style.setProperty('--a',finishes[name][0]);button.style.setProperty('--b',finishes[name][1]);
    button.onclick=()=>change({finish:name});return button;
  });
  node.replaceChildren(...controls,label);
  watch(s=>{controls.forEach((b,i)=>b.setAttribute('aria-pressed',String(names[i]===s.finish)));label.textContent=s.finish;});
  let drag;
  node.onpointerdown=e=>{if(e.isPrimary&&e.button===0&&controls.includes(e.target)){
    node.setPointerCapture(e.pointerId);drag={x:e.clientX,id:e.pointerId,name:e.target.title};
  }};
  node.onpointermove=e=>{
    if(!drag||drag.id!==e.pointerId||(!drag.active&&Math.abs(e.clientX-drag.x)<5))return;
    drag.active=true;
    const rect=controls[0].getBoundingClientRect(),last=controls.at(-1).getBoundingClientRect();
    const i=bounded((e.clientX-rect.left-rect.width/2)/(last.left-rect.left)*(names.length-1),0,names.length-1,0);
    drag.name=names[Math.round(i)];label.textContent=drag.name;colours.scrub(i);
  };
  node.onpointerup=node.onpointercancel=node.onlostpointercapture=e=>{
    if(!drag||drag.id!==e.pointerId)return;
    if(e.type==='pointerup'||drag.active)change({finish:e.type==='pointerup'?drag.name:state.finish});drag=null;
  };
}
function cad(host,{yaw=-.44,pitch=.18,open=false,maxZoom=1,onReady}={}){
  host.classList.add('cad');
  const drawing=host.querySelector('.cad-device');
  if(!drawing){
    const poster=new Image();poster.alt='Omnipotent hardware concept';poster.src='/assets/images/model-ready.webp';host.append(poster);
  }
  let instance;
  const observer=new IntersectionObserver(async entries=>{
    if(!entries.some(entry=>entry.isIntersecting))return;
    observer.disconnect();
    const fallback=error=>{
      console.warn('CAD preview unavailable:',error ?? 'WebGL context lost');
      if(instance)colours.remove(instance);
      instance=undefined;
      delete host.dataset.seated;host.dataset.unavailable='true';
      if(drawing){host.setAttribute('role','img');host.setAttribute('aria-label','Omnipotent · assembled hardware drawing');host.removeAttribute('aria-hidden');host.removeAttribute('aria-keyshortcuts');}
    };
    try{
      const {createModel}=await import('../../js/model.mjs');
      instance=await createModel(host,{onReady,onFailure:fallback,maxZoom,screenCanvas:drawing?.querySelector('canvas')});
      if(!instance.palette)return;
      host.removeAttribute('aria-describedby');
      colours.add(instance);instance.setView(yaw,pitch);
      instance.update({progress:open?0:1,reduced:false});
    }catch(error){fallback(error);}
  },{rootMargin:'300px'});
  observer.observe(host);
  return {
    open(value){open=!!value;instance?.update({separated:open,reduced:reduced.matches});},
    view(y,p){yaw=y;pitch=p;instance?.setView(y,p);},
    get ready(){return !!instance;}
  };
}
const composed=!!home||['page','curated'].includes(q.get('mode'));
const recipe=home?keys.map(key=>curated[key]):recipeFrom(q);
let navigation;
function stickyHeader(){
  navigation=document.createElement('header');navigation.className='product-nav';
  navigation.innerHTML=`<a class="brand" href="#top"><svg viewBox="0 0 32 32" aria-hidden="true"><path d="M4 25V7h6v12h5V7h6v12h5V7h2v18H4Z"/></svg>Omnipotent</a><div class="samples"></div><nav><a href="/docs/" target="_top">Docs</a><a data-workbench="build">Workbench ↗</a></nav>`;
  const samples=navigation.querySelector('.samples');
  swatches(samples);links(navigation);
  const toggle=document.createElement('button');
  toggle.type='button';toggle.className='finish-toggle';
  toggle.popoverTargetElement=samples;
  samples.before(toggle);
  watch(({finish})=>{
    toggle.setAttribute('aria-label',`Housing finish: ${finish}`);
    toggle.style.setProperty('--a',finishes[finish][0]);
    toggle.style.setProperty('--b',finishes[finish][1]);
  });
  const compact=matchMedia('(max-width:670px)');
  function layout(){
    toggle.hidden=!compact.matches;
    samples.popover=compact.matches?'auto':null;
  }
  compact.addEventListener('change',layout);layout();
  samples.addEventListener('click',()=>{
    if(samples.matches(':popover-open'))samples.hidePopover();
  });
  if(home)home.before(navigation);else document.body.append(navigation);
}
const machine=composed && ['hardware','device'].every(key=>recipe[keys.indexOf(key)]==='d') ? createMachine() : null;
const lab={machine,get state(){return state;},items,sizes,finishes,watch,set:change,swatches,cad,reduced,composed,estimate:()=>estimate(state),
  workbench:(mode='build')=>workbench(state,mode),
  go(key){if(hosts.has(key))hosts.get(key).getRootNode().host.scrollIntoView({behavior:reduced.matches?'instant':'smooth'});
    else if(parent!==window)parent.postMessage({type:'navigate',key},location.origin);
    else {const p=new URLSearchParams(q);p.set('section',key);p.set('v',curated[key]);location.search=p;}}
};
function legacy(host,name){
  const frame=document.createElement('iframe');frame.title=sections.hero[originals.indexOf(name)+4];
  frame.src=`../${name}/?colour=${state.finish}`;frame.style.cssText='display:block;border:0;width:100%;height:100svh';
  frame.onload=()=>{
    const doc=frame.contentDocument,css=doc.createElement('style');
    css.textContent='main>.field,main>.notes,main>.workbench,footer{display:none!important}body{min-height:0!important}';doc.head.append(css);
    for(const a of doc.links)if(!a.getAttribute('href').startsWith('#'))a.target='_top';
    const fit=()=>{const height=Math.ceil(doc.querySelector('main').getBoundingClientRect().bottom+frame.contentWindow.scrollY);if(height>0)frame.style.height=`${height}px`;};
    new ResizeObserver(fit).observe(doc.body);
    const control=doc.querySelector('#dial,.fan');
    const localFonts=doc.createElement('link');localFonts.rel='stylesheet';localFonts.href=new URL('./fonts/fonts.css',import.meta.url).href;
    const typeStyle=doc.createElement('style');doc.head.append(localFonts,typeStyle);
    const updateType=()=>{
      const vars=document.documentElement.style;
      typeStyle.textContent=`h1 {font-family:${vars.getPropertyValue('--display')}!important;letter-spacing:${vars.getPropertyValue('--tracking')}!important;font-weight:${vars.getPropertyValue('--weight')}!important;font-style:${vars.getPropertyValue('--type-style')}!important;font-stretch:${vars.getPropertyValue('--type-width')}!important;line-height:${vars.getPropertyValue('--leading')}!important;word-spacing:${vars.getPropertyValue('--word-gap')}!important;font-variation-settings:${vars.getPropertyValue('--variation')};font-optical-sizing:${vars.getPropertyValue('--optical')};font-feature-settings:${vars.getPropertyValue('--features')};font-synthesis:none;font-size:calc(${vars.getPropertyValue('--scale')} * clamp(36px,4.5vw,76px))!important}`;
    };
    updateType();
    new MutationObserver(updateType).observe(document.documentElement,{attributes:true,attributeFilter:['data-font']});
    const read=()=>control?.getAttribute('aria-valuetext')??doc.documentElement.dataset.finish;
    const sync=()=>{
      const colour=read();
      if(names.includes(colour)&&colour!==state.finish)change({finish:colour});
    };
    new MutationObserver(sync).observe(control||doc.documentElement,{attributes:true,attributeFilter:['data-finish','aria-valuetext']});
    watch(s=>{
      if(read()!==s.finish){
        const slider=control||doc.querySelector('[role=radio]');
        if(slider){for(const key of ['Home',...Array(names.indexOf(s.finish)).fill('ArrowRight')])slider.dispatchEvent(new KeyboardEvent('keydown',{key,bubbles:true}));}
      }
      for(const a of doc.querySelectorAll('a[href*="workbench.html"]'))a.href=workbench(s,a.hash.includes('mode=device')?'device':'build');
    });
  };
  host.append(frame);
}
// Independent phases avoid a fixed bounce. Pause the clock (not the pose)
// while held, so release is continuous even with focus or hover remaining.
function floatObject(root,object,floatParts){
  let time=0, last, frame;
  const held=new Set();
  function drift(now){
    time+=Math.min(.05,Math.max(0,(now-last)/1000));
    last=now;
    const y=5*Math.sin(time*.93)+3*Math.sin(time*.507)+2*Math.sin(time*1.327);
    const tilt=1.15*Math.sin(time*.61)+.56*Math.sin(time*1.083);
    object.style.transform=`translateY(${y}px) rotate(${tilt}deg)`;
    floatParts?.(time);
    frame=requestAnimationFrame(drift);
  }
  function sync(){
    cancelAnimationFrame(frame);
    if(reduced.matches){object.style.removeProperty('transform');floatParts?.(null);return;}
    if(document.hidden||held.size||!root.classList.contains('in-view'))return;
    last=performance.now();frame=requestAnimationFrame(drift);
  }
  root.addEventListener('pointerdown',event=>{
    if(event.button===0){held.add(event.pointerId);sync();}
  },true);
  function release(event){if(held.delete(event.pointerId))sync();}
  for(const event of ['pointerup','pointercancel','lostpointercapture'])window.addEventListener(event,release,true);
  window.addEventListener('blur',()=>{held.clear();sync();});
  document.addEventListener('visibilitychange',sync);
  reduced.addEventListener('change',sync);
  return sync;
}

async function show(key,v){
  const section=document.createElement('section');section.dataset.key=key;section.dataset.variant=v;section.setAttribute('aria-label',sections[key][0]);(home||document.body).append(section);
  const shadow=section.attachShadow({mode:'open'}),root=document.createElement('div');root.className='root';hosts.set(key,root);
  if(key==='hero'&&'def'.includes(v)){shadow.append(root);legacy(root,originals['def'.indexOf(v)]);return;}
  const folder=isRevision(key,v)?`${key}/next`:key;
  for(const file of ['base.css',`${folder}/style.css`]){
    const link=document.createElement('link');link.rel='stylesheet';link.href=new URL(file,import.meta.url).href;shadow.append(link);
  }
  shadow.append(root);
  try{
    const {mount}=await import(`./${folder}/index.mjs`);
    const sectionMotion=await mount(root,v,lab);
    links(root);section.dataset.ready='true';
    if(home&&key==='hero')home.querySelector('.static-intro')?.remove();
    const object=root.querySelector('.levitate');
    if(object||root.querySelector('.network')){
      const sync=object&&floatObject(root,object,sectionMotion?.floatParts);
      new IntersectionObserver(([entry])=>{
        root.classList.toggle('in-view',entry.isIntersecting);
        sync?.();
      }).observe(root);
    }
  }catch(error){console.error(key,error);root.textContent=`${sections[key][0]} could not load. Reload to retry.`;section.dataset.error='true';}
}
const selected=choice(keys,q.get('section'));
const single=variant(selected,q.get('v'));
if(composed?recipe[0]==='g':selected==='hero'&&single==='g')stickyHeader();
if(composed)await Promise.all(order.map(k=>show(k,recipe[keys.indexOf(k)])));
else await show(selected,single);
