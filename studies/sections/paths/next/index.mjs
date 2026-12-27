import {offline} from './offline.mjs';
import {journey} from './journey.mjs';
import {peers} from './exchange.mjs';
import {inks} from './machine.mjs';
import {render} from './render.mjs';

export function mount(root, v, lab) {
  const name = {d:'offline',e:'journey',f:'peers'}[v];
  render(root,`${inks}<div class="${name}"></div>`);
  ({offline,journey,peers})[name](root.lastElementChild,lab);
}
