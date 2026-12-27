import {anatomy} from './anatomy.mjs';
import {microscope} from './microscope.mjs';
import {originals} from './specimens.mjs';

export function mount(root, v, lab) {
  return {a:anatomy, b:microscope, c:originals}[v](root, lab);
}
