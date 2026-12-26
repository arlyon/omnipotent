// The module order follows the physical mating faces. A second sled is a fit
// study, not an assertion of a qualified charging capacity.
const types = ['head','battery','usb'];
export function stackBuilder(configure) {
  const tray = document.getElementById('modules');
const list = document.getElementById('stack-list');
const housing = document.getElementById('housing');
const target = document.querySelector('.stage');
const labels = new Map([...tray.children].map(b=>[b.dataset.stack,b.textContent]));

  let current=['head','battery'];
  function change(id,remove) {
    const next=[...current];
    if (remove) next.splice(next.indexOf(id),1);
    else next.push(id);
    if (!next.length || next.filter(t=>t===id).length > (id==='battery'?2:1)) return;
    configure(next.sort((a,b)=>types.indexOf(a)-types.indexOf(b)));
  }
  function bind(button,id,remove) {
    let start, ghost, dragged;
    button.onclick=event=>{ if (!dragged || event.detail===0) change(id,remove); };
    button.onpointerdown=e=>{
      if (e.button!==0 || !e.isPrimary) return;
      button.setPointerCapture(e.pointerId); start=e; dragged=false;
    };
    button.onpointermove=e=>{
      if (!start || start.pointerId!==e.pointerId) return;
      if (!ghost) {
        if (Math.hypot(e.clientX-start.clientX,e.clientY-start.clientY)<6) return;
        dragged=true;
        ghost=document.createElement('div');ghost.id='drag-label';
        ghost.textContent=(remove?'Remove ':'Add ')+labels.get(id);
        document.body.append(ghost);
        target.classList.add('drop');
        if (!remove) list.classList.add('drop');
      }
      ghost.style.left=`${e.clientX}px`;ghost.style.top=`${e.clientY}px`;
    };
    function end(e) {
      if (!start || e.pointerId!==start.pointerId) return;
      start=null;
      if (!ghost) return;
      ghost.remove();ghost=null;
      const over=document.elementFromPoint(e.clientX,e.clientY)?.closest('.drop');
      target.classList.remove('drop');list.classList.remove('drop');
      if (e.type==='pointerup' && over) change(id,remove);
    }
    button.onpointerup=button.onlostpointercapture=button.onpointercancel=end;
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
      b.setAttribute('aria-pressed',String(next.includes(id)));
    }
    list.replaceChildren(...next.map(id=>{
      const b=document.createElement('button');b.textContent=labels.get(id);
      b.setAttribute('aria-label','Remove '+labels.get(id));b.disabled=next.length===1;
      b.dataset.layer=id;bind(b,id,true);return b;
    }));
    let text=next.map(id=>labels.get(id)).join(' → ');
    if (housing.checked) text='One enclosed cartridge · 80 mm';
    else if (dock && count) text+=head?' · Power and charge concept':' · Charging without the computer';
    else if (dock && head) text+=' · Direct power';
    document.getElementById('stack-info').textContent=text;
    return {count,head,dock,closed:housing.checked};
  }
  return {show,remove:id=>{if(current.includes(id))change(id,true);}};
}
