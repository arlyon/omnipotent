import {enclosureDefs, enclosure} from '../../hardware/next/enclosure.mjs';

export const repeat = (count, draw) => Array.from({length: count}, (_, i) => draw(i)).join('');
export const inks = `${enclosureDefs}<svg width="0" height="0" aria-hidden="true" style="position:absolute"><defs>
  <pattern id="hatch" width="3.4" height="3.4" patternUnits="userSpaceOnUse" patternTransform="rotate(34)">
    <path d="M0 0V4" stroke="var(--ink)" stroke-width="1.3"/>
  </pattern>
</defs></svg>`;
export const machine = legend => enclosure(legend);
