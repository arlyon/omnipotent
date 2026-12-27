import {editions,cover} from './editions.mjs';
import {infrastructure,connector,laptop,reader} from './infrastructure.mjs';
import {machine} from './machine.mjs';
import {createNetwork} from './neighbourhood.mjs';
import {mapMotion} from './map.mjs';
import {render} from './render.mjs';

const number=id=>String(id+1).padStart(2,'0');
const titles=node=>[...node.files].map(i=>editions[i].title).join(' · ');

export function offline(root,lab){
  const network=createNetwork(Object.keys(lab.finishes),lab.state.finish);
  render(root,`<header>
    <h2>What if the internet <span>went away?</span></h2>
    <p>Unplug the internet. Then jump to a nearby machine to see what’s on it. In this example, neighbours can share files directly.</p>
  </header>
  <div class="network" role="group" aria-label="Nearby devices">
    <svg class="wires" aria-hidden="true"></svg><div class="traffic" aria-hidden="true"></div><div class="signal" aria-hidden="true"></div>
    <button type="button" class="station plug" role="switch" aria-label="Internet connection">${infrastructure}<span>Internet <b></b></span></button>
    <button type="button" class="cable" aria-label="Unplug internet">${connector}</button>
    <button type="button" class="station laptop">${laptop}<span>Browse locally</span></button>
    <button type="button" class="station reader">${reader}<span>Saved copy</span></button>
    ${network.nodes.map(node=>`<button type="button" class="station device" hidden data-node="${node.id}">
      ${machine('2 copies')}<span class="identity"></span><small></small></button>`).join('')}
  </div>
  <nav class="trail-nav" aria-label="Visited devices"></nav>
  <div class="collection">
    <div><h3>Local index</h3><p role="status"></p></div>
    <div class="entries">${editions.map(({title},i)=>`<button type="button" data-file="${i}"><span class="mini">${cover(i)}</span><span>${title}<small></small></span></button>`).join('')}</div>
  </div>
  <dialog class="copy"><button type="button" class="again">← Back to network</button><div class="received"></div></dialog>`);
  const get=selector=>root.querySelector(selector);
  const scene=get('.network'),nav=get('.trail-nav'),status=get('[role=status]'),dialog=get('dialog');
  const files=[...root.querySelectorAll('[data-file]')];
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
    button.querySelector('.legend').textContent=node.awake?`${node.files.size} copies`:'Sleep';
    button.querySelector('small').textContent=active?(node.awake?'Sleep':'Wake'):titles(node);
    button.setAttribute('aria-label',active?`${node.awake?'Sleep':'Wake'} ${identity}`:`Visit ${identity}: ${titles(node)}`);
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
    files.forEach((button,i)=>{
      const local=active.files.has(i),peer=network.source(i);
      button.disabled=!active.awake||(!local&&!peer);
      button.querySelector(':scope > span:last-child small').textContent=!active.awake?'Asleep':local?'Open ↗':peer?`Copy from ${number(peer.id)}`:'Out of reach';
    });
    status.textContent=message||(!active.awake?'Wake this machine to browse. Your reader still has its saved copy.':
      `${active.finish} holds ${active.files.size} of ${files.length} titles. ${network.online&&active.id===0?'The publisher lists them in an open index.':'A saved index lists them even offline.'}`);
  }
  function visit(id){
    if(id===network.current.id)return;
    network.visit(id);
    refresh();move();
    // The model arrives on the same timeline as the site-wide colour change.
    lab.set({finish:network.current.finish});
    buttons[id].focus({preventScroll:true});
  }
  buttons.forEach((button,id)=>button.onclick=()=>{
    if(id!==network.current.id)return visit(id);
    network.current.awake=!network.current.awake;refresh();traffic();
  });
  get('.plug').onclick=()=>{network.online=!network.online;refresh(network.online?'Publisher connection restored at the first machine.':'The publisher is offline. The saved index and nearby copies are still here.');};
  get('.cable').onclick=()=>get('.plug').click();
  function open(i){
    dialog.setAttribute('aria-label',editions[i].title);
    editions[i].open(get('.received'));dialog.showModal();
  }
  get('.again').onclick=()=>dialog.close();
  get('.laptop').onclick=()=>{
    if(!network.current.awake){status.textContent='Wake the central device to browse from the laptop.';return;}
    open(network.current.files.has(2)?2:network.current.files.values().next().value);
  };
  get('.reader').onclick=()=>open(3);
  files.forEach((button,i)=>button.onclick=()=>{
    if(network.current.files.has(i))return open(i);
    const source=network.source(i);
    if(network.copy(i)){
      transfer(source.id,i);
      refresh(`${editions[i].title} copied from ${name(source)}. Both machines keep a copy.`);
    }
  });
  lab.watch(({finish})=>{
    if(finish!==network.current.finish){network.current.finish=finish;refresh();}
  });
  refresh();
}
