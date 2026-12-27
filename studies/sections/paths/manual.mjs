export const notes = [
  {
    name: 'Front hub',
    check: 'Hold the rim and rock it sideways. A knock at the hub can indicate play in the bearings.',
    detail: 'The cone sets the clearance inside the hub.'
  },
  {
    name: 'Checking the rim',
    check: 'Spin the wheel slowly. Watch the gap between the rim and the fork as it turns.',
    detail: 'A gap that varies from side to side suggests the wheel is out of true.'
  }
];

// A printed front hub: section ellipses share one axis, even in the exploded view.
const repeat = (count, draw) => Array.from({length: count}, (_, i) => draw(i)).join('');
function ring(x, radius, depth, holes = 0) {
  const r = radius * .48;
  return `<g transform="translate(${x} 0)">
    <path d="M0 ${-radius}H${depth}a${r} ${radius} 0 0 1 0 ${2*radius}H0Z" fill="url(#steel)"/>
    <ellipse rx="${r}" ry="${radius}" fill="var(--sheet)"/>
    <ellipse rx="${r-2}" ry="${radius-3}" stroke-width=".65"/>
    ${repeat(holes, i => {
      const angle = Math.PI*2*(i+.5)/holes;
      return `<ellipse cx="${.48*(radius-10)*Math.cos(angle)}" cy="${(radius-10)*Math.sin(angle)}" rx="1.8" ry="3.3" fill="var(--print)"/>`;
    })}
  </g>`;
}

function hub() {
  return `<svg class="hub" viewBox="0 0 490 310" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
    <defs>
      <linearGradient id="steel" x1="0" x2="0" y1="0" y2="1">
        ${['#999','#fff','#fff','#eee','#ddd','#fafafa','#aaa','#505050','#ddd'].map((color,i)=>`<stop offset="${i/8}" stop-color="${color}"/>`).join('')}
      </linearGradient>
    </defs>
    <g transform="translate(245 155) rotate(-23)">
      <path d="M-260 0H260" stroke-dasharray="13 3 2 3" stroke-width=".9"/>
      ${ring(204,22,12)}${ring(201,12,3)}
      ${ring(162,29,4)}${ring(160,20,2)}
      ${ring(91,39,22)}${ring(91,80,7,16)}
      <path d="M-98 -43C-54 -25 56 -25 90 -50A24 50 0 0 1 90 50C56 25 -54 25 -98 43Z" fill="url(#steel)"/>
      ${repeat(17, i=>`<path d="M-80 ${22+i}Q12 ${10+i} 60 ${20+i}" stroke-width=".55" opacity=".7"/>`)}
      ${ring(-74,80,7,16)}${ring(-87,53,13)}${ring(-107,39,20)}
      <ellipse cx="-107" rx="14" ry="30" fill="var(--print)"/>
      ${ring(-128,24,15)}
      ${repeat(10,i=>`<circle cx="${-128+9*Math.cos(i*Math.PI/5)}" cy="${18*Math.sin(i*Math.PI/5)}" r="4.6" fill="url(#steel)" stroke-width=".8"/>`)}
      ${ring(-176,27,12)}${ring(-186,16,10)}
      ${repeat(8,i=>`<ellipse cx="${-206+2*i}" rx="5" ry="10" fill="var(--sheet)" stroke-width="1"/>`)}
      ${ring(-231,20,15)}${ring(-241,11,10)}
      <ellipse cx="-241" rx="2.7" ry="6" fill="currentColor"/>
    </g>
    <g stroke-width="1" fill="currentColor"><path d="M81 211V91H31M121 190V45H179M341 166V260H399" fill="none"/>
      <circle cx="81" cy="211" r="3"/><circle cx="121" cy="190" r="3"/><circle cx="341" cy="166" r="3"/>
      <g stroke="none" font-size="14" font-family="var(--code)"><text x="31" y="85">Cone</text><text x="121" y="39">Bearing</text><text x="347" y="254">Flange</text></g>
    </g>
  </svg>`;
}

function wheel() {
  return `<svg class="wheel" viewBox="0 0 490 310" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
    <g transform="translate(245 155)">
      <circle r="149" fill="url(#steel)"/><circle r="146"/><circle r="143" fill="var(--sheet)"/><circle r="133"/>
      ${repeat(32, i=>`<g transform="rotate(${i*11.25})">
        <path d="M0 -133L${i%2 ? 15:-15} -8M-3 -135H3" stroke-width="1"/><path d="M0 -134v7" stroke-width="3"/>
      </g>`)}
      <circle r="19" fill="var(--sheet)"/><circle r="14"/><circle r="6" fill="var(--print)"/>
      ${repeat(16, i=>`<circle transform="rotate(${i*22.5})" cy="-16.5" r="1"/>`)}
    </g>
    <path d="M26 55H139L161 48M296 103L351 58H451"/>
    <circle cx="161" cy="48" r="3" fill="currentColor"/><circle cx="296" cy="103" r="3" fill="currentColor"/>
    <g stroke="none" fill="currentColor" font-size="14" font-family="var(--code)"><text x="26" y="49">Rim</text><text x="398" y="52">Spoke</text></g>
  </svg>`;
}

export function manual() {
  return `<div class="stack" aria-hidden="true">
    <div class="sheet under"></div>
    <div class="sheet cover">
      <div class="binding"></div>
      <div class="imprint"><b>Cycle workshop</b><span>Service notes</span></div>
      <div class="book-title">Wheel care</div>
      ${hub()}${wheel()}
      <div class="folio"><span>Front hub</span><span>01 / 02</span></div>
    </div>
  </div>`;
}
