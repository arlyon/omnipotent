// The shelf stores identities only. Each card's bytes live in its own OPFS file.
import {temporary} from './device.mjs';
const key='omnipotent.card-shelf';
export function loadShelf() {
  try {
    const saved=temporary?null:localStorage.getItem(key);
    if(saved===null) return {cards:[{id:'first',mib:512}],selected:0,inserted:true};
    const shelf=JSON.parse(saved);
    if(!Array.isArray(shelf.cards) || !shelf.cards.every(c=>typeof c.id==='string' && /^[-a-z0-9]+$/.test(c.id) && Number.isSafeInteger(c.mib) && c.mib>=1 && c.mib<=3072) ||
       !Number.isSafeInteger(shelf.selected) || !shelf.cards[shelf.selected] || typeof shelf.inserted!=='boolean') throw Error('Invalid shelf');
    return shelf;
  } catch {return null;}
}
export function saveShelf(shelf) {
  if(!temporary)localStorage.setItem(key,JSON.stringify(shelf));
  return shelf;
}
export function cardName(card,index) {
  return `Card ${index+1} · ${card.mib%1024?`${card.mib} MiB`:`${card.mib/1024} GiB`}`;
}
