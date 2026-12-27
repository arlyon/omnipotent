import {network} from './network.mjs';
import {pass} from './handoff.mjs';
import {transports} from './channels.mjs';

export function mount(root, v, _lab) {
  ({a: network, b: pass, c: transports})[v](root);
}
