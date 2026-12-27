import {cover} from '../../energy/takeaway.mjs';

const series = (length, draw) => Array.from({length}, (_, i) => draw(i)).join('');
const paper = 'var(--paper)';
const accent = 'var(--accent)';

function map() {
  const river = 'M-10 96C150 35 174 291 335 214S433 123 618 239S831 343 963 235 1168 197 1330 356';
  const rail = 'M40 382C140 348 310 110 446 109S693 321 873 306 1102 337 1284 79';
  const route = 'M312 283 377 247 341 180 436 129 464 180 572 121 705 262 841 213 894 279 1009 192 967 137 1012 102';
  return `<defs>
    <pattern id="streets" patternUnits="userSpaceOnUse" width="108" height="76">
      <g fill="var(--panel)" stroke="var(--muted)" stroke-width=".65">
        <path d="M4 4h41v19H4zM4 28h41v43H4ZM53 4h50v41H72V25H53ZM53 31h14v14H53ZM53 50h50v21H53Z"/>
        <path d="M10 34h29v10H21v20H10ZM58 10h38v30H79V16H58Z" fill="var(--line)" stroke="none"/>
      </g>
    </pattern>
    <clipPath id="land"><path d="M-20 120 75 18 177 82 226 48 474 20 576 166 694 72 953 93 1054 25 1158 81 1344 0V393L1196 352 1038 446 848 364 688 440 378 380 235 459 126 395 0 445Z"/></clipPath>
    <pattern id="parks" width="7" height="7" patternUnits="userSpaceOnUse"><circle cx="3.5" cy="3.5" r=".8" fill="currentColor" opacity=".6" stroke="none"/></pattern>
  </defs>
  <g clip-path="url(#land)">
    <g opacity=".75" stroke="none" fill="url(#streets)">
      <rect width="960" height="920" transform="translate(-236 -35) rotate(-28)"/>
      <rect width="840" height="830" transform="translate(518 217) rotate(-37)"/>
    </g>
    <path d="M0 340 127 271 165 343 96 434H0ZM1084 202l160-120 53 67-160 121Z" fill="${paper}"/>
    <path d="M0 340 127 271 165 343 96 434H0ZM1084 202l160-120 53 67-160 121Z" fill="url(#parks)"/>
    <path d="${river}" stroke-width="70"/><path d="${river}" stroke="${paper}" stroke-width="67"/>
    ${series(13,i=>`<path d="${river}" transform="translate(0 ${i*5-30})" opacity=".42" stroke-width=".78"/>`)}
    <path d="${rail}" stroke="${paper}" stroke-width="14"/>
    <path d="${rail}" stroke-width="5"/><path d="${rail}" stroke="${paper}" stroke-width="2.8" stroke-dasharray="9 3"/>
    <path d="${route}" stroke-width="15"/><path d="${route}" stroke-width="13" stroke="${paper}"/>
  </g>
  <path d="${route}" stroke="${accent}" stroke-width="5" class="feature" pathLength="1"/>
  ${[[312,283],[1012,102]].map(([x,y])=>`<g transform="translate(${x} ${y})" stroke="${accent}">
    <circle r="24" stroke-width="2" fill="${paper}"/><circle r="13" fill="${accent}"/>
    <path d="M-34 0h15m38 0h15M0-34v15m0 38v15" stroke-width="2"/>
  </g>`).join('')}`;
}

// Split the actual Bends cover at its centre seam. The lit bends retain the
// route from the first puzzle; displaying the cover never loads the game.
function bends() {
  const arcs = ['M0 -50A50 50 0 0 0 50 0', 'M0 50A50 50 0 0 0 -50 0'];
  return series(2, side => `<g transform="${side ? 'matrix(1 -.31 .46 .68 854 125)' : 'matrix(1 .31 -.46 .68 271 62)'}">
    ${series(15,i=>{
      const index = Math.floor(i/3)*6 + i%3 + side*3;
      const x = i%3*101, y = Math.floor(i/3)*101;
      return `<g transform="translate(${x} ${y})">
        <rect x="-50" y="-36" width="100" height="100" rx="5" fill="var(--line)"/>
        <rect x="-50" y="-44" width="100" height="100" rx="5" fill="var(--panel)"/>
        <rect x="-50" y="-50" width="100" height="100" rx="5" fill="${paper}"/>
        <g transform="rotate(${cover.tiles[index]==='1'?-90:0})">${arcs.map((arc,n)=>{
          const lit = cover.route.includes(2*index+n);
          return `<path d="${arc}" stroke-width="19"/><path d="${arc}" stroke-width="16" stroke="${lit?accent:'var(--wash)'}"/>`;
        }).join('')}</g>
      </g>`;
    })}
    <circle cx="${side?283:-81}" cy="202" r="15" fill="${side?paper:accent}" stroke="${accent}" stroke-width="5"/>
  </g>`);
}

function almanac() {
  const degreeScale = series(180, i=>`<path transform="rotate(${i*2})" d="M0-174v${i%15===0?20:i%5===0?12:5}"/>`);
  return `<g transform="translate(322 232)">
    <circle r="184"/><circle r="175"/><circle r="139"/>${degreeScale}
    ${series(18,i=>`<path transform="rotate(${20*i})" d="M0-138V0" opacity=".4" stroke-dasharray="2 3"/>`)}
    <g transform="rotate(-23.4)">
      ${series(11,i=>`<ellipse rx="108" ry="${i*10}"/>`)}
      <circle r="108"/><path d="M-150 0H150M0-190V190"/>
      <circle r="40" fill="${accent}"/>
      ${series(36,i=>`<path transform="rotate(${i*10})" d="M0-44v-15" stroke="${accent}" stroke-width="2"/>`)}
    </g></g>
    <g transform="translate(1000 232)">
      <circle r="153" stroke-dasharray="6 6"/><circle r="83"/>
      ${series(8,i=>`<g transform="rotate(${i*45}) translate(0 -153) rotate(${-i*45})">
        <circle r="39" fill="${i===0?accent:paper}"/>
        ${i ? `<path fill="${accent}" d="M0-39A39 39 0 0 ${i<4?0:1} 0 39A${Math.abs(Math.cos(i*Math.PI/4)*39).toFixed(1)} 39 0 0 ${i%4===1?0:1} 0-39Z"/>`:''}
      </g>`)}
      <g transform="rotate(23.4)"><circle r="68" fill="${paper}"/>
        ${series(5,i=>`<ellipse rx="${i*13}" ry="68"/>`)}
        ${series(9,i=>{const y=(i-4)*14,x=Math.sqrt(68**2-y**2);return `<path d="M${-x} ${y}Q0 ${y+10} ${x} ${y}"/>`;})}
        <path d="M0-103V103" stroke-width="2"/>
      </g></g>`;
}

function model() {
  return series(2, side=>`<g transform="${side?'translate(1320) scale(-1 1)':''}">
    ${series(6,i=>`<g transform="translate(${100+i*56} ${162-i*14}) skewY(26)">
      <path d="M0 0l9-8h200l-9 8Z M200 0l9-8v200l-9 8Z" fill="var(--panel)"/>
      <rect width="200" height="200" fill="${paper}"/>
      ${series(10,j=>`<path d="M${j*20} 0v200M0 ${j*20}h200" opacity=".6"/>`)}
      ${series(10,j=>`<rect x="${(i===5?(j*7+side)%10:j%2)*20+2}" y="${j*20+2}" width="16" height="16" fill="${accent}" stroke="none"/>`)}
    </g>`)}
  </g>`);
}

export const plates = {Maps: map, Games: bends, Apps: almanac, 'AI models': model};
