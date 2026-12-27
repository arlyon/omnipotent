import {paintPreview} from '../../../../js/preview-ink.mjs';
import {cover} from './editions.mjs';
import {publications} from '../../search/next/samples.mjs';
import {preview} from '../../search/next/index.mjs';
import {infrastructure,connector,laptop,reader} from './infrastructure.mjs';
import {machine} from './machine.mjs';
import {createNetwork} from './neighbourhood.mjs';
import {mapMotion} from './map.mjs';
import {render} from './render.mjs';

const number=id=>String(id+1).padStart(2,'0');
const titles=node=>`${node.files.size} titles`;

export function offline(root,lab){
  const network=createNetwork(Object.keys(lab.finishes),lab.state.finish);
  render(root,`<header>
    <h2>What if the internet <span>went away?</span></h2>
    <p>Once someone has a copy, their neighbours can get it directly from them. Try unplugging the internet in this demo, then visit a nearby machine to see what you can still open and share.</p>
  </header>
  <div class="network" role="group" aria-label="Nearby devices">
    <svg class="wires" aria-hidden="true"></svg><div class="traffic" aria-hidden="true"></div><div class="signal" aria-hidden="true"></div>
    <button type="button" class="station plug" role="switch" aria-label="Internet connection">${infrastructure}<span>Internet <b></b></span></button>
    <button type="button" class="cable" aria-label="Unplug internet">${connector}</button>
    <button type="button" class="station laptop">${laptop}<span>Browse locally</span></button>
    <button type="button" class="station reader">${reader}<span>Saved copy</span></button>
    ${network.nodes.map(node=>`<button type="button" class="station device" hidden data-node="${node.id}">
      ${machine(null)}<span class="identity"></span><small></small></button>`).join('')}
  </div>
  <nav class="trail-nav" aria-label="Visited devices"></nav>
  <div class="collection">
    <div><h3>Local index</h3><p role="status"></p></div>
    <div class="shelf"><div class="entries"></div>
      <div class="pages"><button type="button" aria-label="Previous titles">←</button><output></output><button type="button" aria-label="Next titles">→</button></div>
    </div>
  </div>
  <dialog class="copy"><button type="button" class="again">← Back to network</button><div class="received"></div></dialog>`);
  const get=selector=>root.querySelector(selector);
  const scene=get('.network'),nav=get('.trail-nav'),status=get('[role=status]'),dialog=get('dialog');
  const [back,next]=root.querySelectorAll('.pages button');
  const entries=get('.entries');
  const read=preview(get('.copy .received'));
  let page=0;
  function shelf(){
    const active=network.current;
    const reachable=publications.flatMap((_,i)=>active.files.has(i)||network.source(i)?[i]:[]);
    const count=Math.ceil(reachable.length/4);
    page=Math.min(page,count-1);
    const slice=reachable.slice(page*4,page*4+4);
    render(entries,slice.map(i=>{
      const label=!active.awake?'Asleep':active.files.has(i)?'Open ↗':`Copy from ${number(network.source(i).id)}`;
      return `<button type="button" data-file="${i}" ${active.awake?'':'disabled'}><span class="mini">${cover(i,publications[i])}</span><span>${publications[i].title}<small>${label}</small></span></button>`;
    }).join(''));
    get('.pages output').textContent=`${page*4+1}–${page*4+slice.length} of ${reachable.length} in reach`;
    back.disabled=page===0;next.disabled=page===count-1;
  }
  back.onclick=()=>{page--;shelf();};next.onclick=()=>{page++;shelf();};
  const buttons=[...root.querySelectorAll('[data-node]')];
  const elements=new Map([['uplink',get('.plug')],['laptop',get('.laptop')],['reader',get('.reader')],...buttons.entries()]);
  const {move,traffic,transfer}=mapMotion(scene,elements,network,lab.reduced);
  const name=node=>`${number(node.id)} · ${node.finish}`;

  function paintDevice(node){
    const button=buttons[node.id],active=node===network.current;
    const [shell,trim]=lab.finishes[node.finish];
    button.style.setProperty('--device-shell',shell);
    button.style.setProperty('--device-trim',trim);
    const identity=name(node);
    button.querySelector('.identity').textContent=identity;
    paintPreview(button.querySelector('.cad-device canvas'),node.finish,node.awake?'library':'sleep',node.awake?node.files.size:undefined);
    const action=node.id===0 && lab.machine ? (node.awake?'Take apart':'Assemble') : (node.awake?'Sleep':'Wake');
    button.querySelector('small').textContent=active?action:titles(node);
    button.setAttribute('aria-label',active?`${action} ${identity}`:`Visit ${identity}: ${titles(node)}`);
    button.setAttribute('aria-current',String(active));
    button.classList.toggle('sleeping',!node.awake);
  }
  function refresh(message){
    const active=network.current;
    root.classList.toggle('unplugged',!network.online);
    root.classList.toggle('asleep',!active.awake);
    get('.plug').setAttribute('aria-checked',String(network.online));
    get('.plug b').textContent=network.online?'On':'Off';
    get('.cable').setAttribute('aria-label',network.online?'Unplug internet':'Reconnect internet');
    get('.laptop').setAttribute('aria-disabled',String(!active.awake));
    for(const node of network.nodes)paintDevice(node);
    nav.replaceChildren(...network.trail.map(id=>{
      const button=document.createElement('button');button.type='button';
      button.textContent=name(network.nodes[id]);button.dataset.hop=id;
      if(id===active.id)button.setAttribute('aria-current','page');
      button.onclick=()=>visit(id);return button;
    }));
    shelf();
    const wake=active.id===0 && lab.machine?'Assemble':'Wake';
    status.textContent=message||(!active.awake?`${wake} this machine to browse. Your reader still has its saved copy.`:
      `${active.finish} holds ${active.files.size} of ${publications.length} titles. ${network.online&&active.id===0?'The publisher lists them in an open index.':'A saved index lists them even offline.'}`);
  }
  function visit(id){
    if(id===network.current.id)return;
    network.visit(id);page=0;
    refresh();move();
    // The model arrives on the same timeline as the site-wide colour change.
    lab.set({finish:network.current.finish});
    buttons[id].focus({preventScroll:true});
  }
  buttons.forEach((button,id)=>button.onclick=()=>{
    if(id!==network.current.id)return visit(id);
    if(id===0 && lab.machine)return lab.machine.assemble(!network.current.awake);
    network.current.awake=!network.current.awake;refresh();traffic();
  });
  get('.plug').onclick=()=>{
    network.online=!network.online;
    lab.machine?.setInternet(network.online);
    refresh(network.online?'Publisher connection restored at the first machine.':'The publisher is offline. The saved index and nearby copies are still here.');
  };
  get('.cable').onclick=()=>get('.plug').click();
  function open(i){
    dialog.setAttribute('aria-label',publications[i].title);
    read(publications[i]);dialog.showModal();
  }
  get('.again').onclick=()=>dialog.close();
  get('.laptop').onclick=()=>{
    if(!network.current.awake){status.textContent='Wake the central device to browse from the laptop.';return;}
    open(network.current.files.has(2)?2:network.current.files.values().next().value);
  };
  get('.reader').onclick=()=>open(3);
  entries.onclick=event=>{
    const button=event.target.closest('[data-file]');
    if(!button||button.disabled)return;
    const i=Number(button.dataset.file);
    if(network.current.files.has(i))return open(i);
    const source=network.source(i);
    if(network.copy(i)){
      transfer(source.id,i);
      refresh(`${publications[i].title} copied from ${name(source)}. Both machines keep a copy.`);
      get(`[data-file="${i}"]`).focus({preventScroll:true});
    }
  };
  lab.machine?.watch(({powered})=>{
    if(network.nodes[0].awake===powered)return;
    network.nodes[0].awake=powered;
    refresh();traffic();
  });
  lab.watch(({finish})=>{
    if(finish!==network.current.finish){network.current.finish=finish;refresh();}
  });
  refresh();
}
