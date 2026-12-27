import {editions,cover} from './editions.mjs';
import {machine,repeat} from './machine.mjs';
import {render} from './render.mjs';

// Each edition starts on just one machine. A transfer adds a second local copy.
export function inventory() {
  return editions.map((_,i)=>({owner:i%2, selected:i<2, shared:false}));
}
export function exchange(items) {
  return items.map(item=>item.selected ? {...item,shared:true,selected:false} : item);
}
export function local(items,side) {
  return items.filter(item=>item.shared || item.owner===side);
}

function paths() {
  return `<svg class="links" viewBox="0 0 720 630" fill="none" aria-hidden="true">
    ${[0,1].map(side=>`<g transform="${side?'translate(720 630) rotate(180)':''}">
      ${repeat(23,i=>{
        const d = (i-11)*5;
        return `<path d="M148 255 C 272 ${255+d*.6} 292 ${130+d} 404 ${130+d} S 462 365 572 375"/>`;
      })}
    </g>`).join('')}
  </svg>`;
}

export function peers(root, lab) {
  render(root, `<header><h2>Two machines.<br><span>No internet.</span></h2>
    <p>Choose what to give and what to take. We’re exploring direct sharing between nearby machines.</p></header>
    <div class="pair">
      ${paths()}
      <div class="peer yours">${machine('2 copies')}<strong>Yours</strong></div>
      <div class="peer theirs">${machine('2 copies')}<strong>Theirs</strong></div>
      ${[0,1].map(side=>editions.map((_,i)=>`<div class="volume" data-side="${side}" style="--slot:${i}">${cover(i)}</div>`).join('')).join('')}
    </div>
    <div class="inventory">
      <div class="manifest" role="group" aria-label="Choose copies to exchange">
        ${editions.map(({title,type},i)=>`<label>
          <input type="checkbox"><span class="thumbnail">${cover(i)}</span>
          <span>${title}<small>${type}</small></span><span class="direction"></span>
        </label>`).join('')}
      </div>
      <div class="actions"><button type="button" class="primary"></button><button type="button" class="again">Reset</button></div>
      <p class="summary" role="status"></p>
      <div class="copies" aria-label="Open a local copy"></div>
      <dialog class="copy"><button class="again" type="button">← Back to copies</button><div class="received"></div></dialog>
    </div>`);
  const other = root.querySelector('.theirs');
  const colours = Object.keys(lab.finishes);
  let finish;
  lab.watch(state=>{
    if (state.finish===finish) return;
    finish = state.finish;
    const [shell,trim] = lab.finishes[colours[(colours.indexOf(finish)+2)%colours.length]];
    other.style.setProperty('--shell',shell);
    other.style.setProperty('--trim',trim);
  });

  let items = inventory();
  const boxes = root.querySelectorAll('input');
  const submit = root.querySelector('.primary'), reset = root.querySelector('.again');
  const groups = root.querySelectorAll('.links g');
  const legends = root.querySelectorAll('.legend');
  const summary = root.querySelector('.summary');
  const copies=root.querySelector('.copies'),dialog=root.querySelector('.copy');
  dialog.querySelector('button').onclick=()=>dialog.close();
  const readers=editions.map((edition,i)=>{
    const button=document.createElement('button');
    button.type='button';button.textContent=edition.use+' ↗';
    button.onclick=()=>{
      const view=dialog.querySelector('.received');
      dialog.setAttribute('aria-label',edition.title);
      edition.open(view);dialog.showModal();
    };
    copies.append(button);return button;
  });
  function paint() {
    const count = items.filter(item=>item.selected).length;
    const shared = items.filter(item=>item.shared).length;
    submit.textContent = count===1 ? 'Exchange 1 copy' : count ? `Exchange ${count} copies` : 'Exchange copies';
    submit.setAttribute('aria-disabled',!count);
    reset.hidden = !shared;
    summary.textContent = shared ? `${shared} ${shared===1?'title is':'titles are'} now on both machines. Each keeps its originals.` : 'Local Wi-Fi would carry the files. LoRa is for small packets.';
    boxes.forEach((box,i)=>{
      const {owner,selected,shared} = items[i];
      readers[i].hidden=owner!==0&&!shared;
      box.checked = selected;
      box.disabled = shared;
      box.parentElement.querySelector('.direction').textContent = shared ? 'On both' : owner ? '← Receive' : 'Give →';
    });
    groups.forEach((group,side)=>{
      group.classList.toggle('active',items.some(item=>item.owner===side && item.selected));
      legends[side].textContent = `${local(items,side).length} copies`;
      root.querySelectorAll(`.volume[data-side="${side}"]`).forEach((volume,i)=>{
        const {owner,selected,shared} = items[i];
        volume.classList.toggle('incoming',owner!==side);
        volume.classList.toggle('arrived',shared);
        volume.classList.toggle('outgoing',owner===side && selected);
      });
    });
  }
  boxes.forEach((box,i)=>box.onchange=()=>{ items[i].selected=box.checked; paint(); });
  submit.onclick = () => {
    if (!items.some(item=>item.selected)) return;
    items = exchange(items);
    paint();
  };
  reset.onclick = () => { items = inventory(); paint(); submit.focus({preventScroll:true}); };
  paint();
}
