// The module order follows the physical mating faces. A second sled is a fit
// study, not an assertion of a qualified charging capacity.
import {bindModule,powerModules} from './module-tray.mjs';
const types = ['head','battery','usb'];
export const moduleNames = Object.fromEntries([['head','Computer'], ...powerModules.map(p=>[p.id,p.name])]);
export function stackBuilder(configure) {
  const tray = document.getElementById('modules');
  const list = document.getElementById('stack-list');
  const housing = document.getElementById('housing');
  const target = document.querySelector('.stage');
  let held = false;

  let current=['head','battery'];
  function change(id,remove) {
    const next=[...current];
    if (remove) next.splice(next.indexOf(id),1);
    else next.push(id);
    if (!next.length || next.filter(t=>t===id).length > (id==='battery'?2:1)) return;
    configure(next.sort((a,b)=>types.indexOf(a)-types.indexOf(b)));
  }
  function bind(button,id,remove) {
    let ghost;
    bindModule(button, {
      begin(){if(held)return false;held=true;return true;},
      move(e,first){
        if(first){
          ghost=document.createElement('div');ghost.id='drag-label';
          ghost.textContent=(remove?'Remove ':'Add ')+moduleNames[id];
          document.body.append(ghost);
          target.classList.add('drop');
          (remove?tray:list).classList.add('drop');
        }
        ghost.style.left=`${e.clientX}px`;ghost.style.top=`${e.clientY}px`;
      },
      end(tap,e){
        held=false;
        ghost?.remove();
        const over=!tap && document.elementFromPoint(e.clientX,e.clientY)?.closest('.drop');
        target.classList.remove('drop');(remove?tray:list).classList.remove('drop');
        if(!e || (e.type==='pointerup' && (tap || over))) change(id,remove);
      }
    });
  }
  for(const b of tray.children) bind(b,b.dataset.stack,false);
  housing.onchange=()=>configure(current);
  function show(next) {
    current=next;
    const count=next.filter(id=>id==='battery').length;
    const head=next.includes('head'), dock=next.includes('usb');
    const canClose=head && count===1 && !dock;
    if (!canClose) housing.checked=false;
    document.getElementById('case-option').hidden=!canClose;
    for (const b of tray.children) {
      const id=b.dataset.stack;
      b.disabled=id==='battery'?count>=2:next.includes(id);
      b.hidden=id==='head' && head;
      b.setAttribute('aria-label',b.disabled?`${moduleNames[id]} fitted`:`Add ${moduleNames[id]}`);
      b.setAttribute('aria-pressed',String(next.includes(id)));
    }
    list.replaceChildren(...next.map(id=>{
      const b=document.createElement('button');b.textContent=moduleNames[id];
      b.setAttribute('aria-label','Remove '+moduleNames[id]);b.disabled=next.length===1;
      b.dataset.layer=id;bind(b,id,true);return b;
    }));
    let text=next.map(id=>moduleNames[id]).join(' → ');
    if (housing.checked) text='One enclosed cartridge · 80 mm';
    else if (dock && count) text+=head?' · Power and charge concept':' · Charging without the computer';
    else if (dock && head) text+=' · Direct power';
    document.getElementById('stack-info').textContent=text;
    return {count,head,dock,closed:housing.checked};
  }
  return {show,remove:id=>{if(current.includes(id))change(id,true);}};
}
