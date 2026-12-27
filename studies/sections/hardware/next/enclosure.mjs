import {shell,cap,bolts} from './rail.mjs';
import {part} from './drawing.mjs';

// Keep the finish in the same projected coordinate space as the CAD outlines.
// The rounded front grips leave almost no sharp edges in the projection.
const finish=`<clipPath id="housing"><path d="${shell.case}"/></clipPath>
  <g clip-path="url(#housing)">
    <path d="M-1650-4100H260C-1100-3000 1450-2230-340-1250C-1150-795 40-145-180 450H-1650Z" fill="var(--paint)"/>
    <path class="edge" d="M-1441-2727C-1431-2850-1300-2890-1298-2666M-1436-641Q-1372-545-1325-622"/>
    <g transform="matrix(.925 .1254 0 -.944 -270 217)">
      <rect class="edge" x="66" y="456" width="1210" height="212" rx="106"/>
      <rect class="edge" x="66" y="852" width="1210" height="212" rx="106"/>
    </g>
  </g>`;

export const fastenedCap=part('bolts',bolts)+part('cap',cap);
export const housing=part('shell',shell,finish);

// One copy of the visible geometry per shadow root. The opaque shell hides
// the sled and board. Each instance inherits its own two material colours.
export const enclosureDefs=`<svg width="0" height="0" aria-hidden="true" style="position:absolute"><defs>
  <g id="assembled" class="equipment">${fastenedCap}${housing}</g>
</defs></svg>`;

export function enclosure(legend='Omnipotent',viewBox='-425 -1310 850 1490') {
  return `<svg class="cad-device" viewBox="${viewBox}" aria-hidden="true">
    <use href="#assembled"/>
    <g transform="matrix(1 .136 0 1 -271 -656)" fill="var(--ink)">
      <path d="M15 24h16v21h9V24h16v21h9V24h16v36H15z"/>
      <path d="M104 34H406M15 155H419" stroke="currentColor" stroke-width="4"/>
      <text class="legend" x="15" y="129" font-family="var(--body)" font-weight="600" font-size="59">${legend}</text>
      <path d="M15 175H309m48 0h62" stroke="currentColor" stroke-width="8"/>
    </g>
  </svg>`;
}
