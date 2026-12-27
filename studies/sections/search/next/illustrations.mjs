import {plate} from '../plates.mjs';
import {engraving} from './plates.mjs';
import {planets,waveSpeed} from './samples.mjs';

const repeat = (count, draw) => Array.from({length:count}, (_,i) => draw(i)).join('');
const rad = Math.PI / 180;
const svg = body => `<svg viewBox="0 0 560 380" aria-hidden="true" fill="none" stroke="currentColor" stroke-linejoin="round" stroke-linecap="round">${body}</svg>`;
const sun = `<g class="sun"><circle r="38" fill="var(--shell)"/><g stroke="var(--accent)">${repeat(48,i => `<path transform="rotate(${7.5*i})" d="M0-43V-${i%3 ? 48 : 56}"/>`)}</g></g>`;
const panel = () => svg(`
  <defs>
    <pattern id="ground" width="7" height="5" patternUnits="userSpaceOnUse" patternTransform="rotate(-15)"><path d="M0 2H7" stroke-width=".8"/></pattern>
    <pattern id="silicon" width="47" height="47" patternUnits="userSpaceOnUse">
      <path fill="currentColor" d="M5 1H42L46 5V42L42 46H5L1 42V5Z"/>
      <g stroke="var(--paper)"><path opacity=".6" stroke-width=".7" d="M12 1V46M23 1V46M35 1V46"/>
      <path opacity=".6" stroke-width=".5" d="${repeat(18,i => `M${i === 0 || i === 17 ? 4 : 1} ${3.5+i*2.35}H${i === 0 || i === 17 ? 43 : 46}`)}"/></g>
    </pattern>
  </defs>
  <path d="M36 248L225 176L550 267L371 345Z" fill="url(#ground)" stroke="none" opacity=".56"/>
  <path d="M39 194A225 225 0 0 1 382 55" stroke-dasharray="3 6" opacity=".6"/>
  <g transform="translate(94 85)">${sun}</g>
  <g stroke="var(--accent)" class="rays">${repeat(8,i => `<path transform="translate(${91+i*14} ${154-i*8})" d="M0 0l80 52m-9 0 9 0-4-8" stroke-width="1.55"/>`)}</g>
  <g fill="var(--paper)" stroke-width="1.6">
    <path d="M188 185L218 172L521 260V270L493 284L188 193Z"/>
    <path d="M453 167L468 163L514 267L504 271L497 269Z"/>
    <path d="M459 168L504 271M500 269L465 190M490 268L506 260M457 178L469 173"/>
    <path d="M369 326L520 263V273L369 336ZM377 329L513 272M421 308L477 284"/>
    <circle cx="505" cy="274" r="3.5"/><circle cx="505" cy="274" r="1.4"/>
    <path d="M63 240L189 49L490 138L502 145L375 337L74 248Z"/>
    <path d="M490 138L364 329L375 337M364 329L63 240M494 141L367 332L70 244"/>
    <g transform="matrix(1 .296 -.59 .894 189 49)">
      <rect width="301" height="214"/><rect x="4" y="4" width="293" height="206" stroke-width=".8"/>
      <rect x="8" y="10" width="285" height="193" fill="var(--trim)"/>
      <g transform="translate(9.5 12.5)"><rect width="282" height="188" fill="url(#silicon)" stroke="none"/>
        <path d="M49 0H110L60 188H0ZM121 0H131L82 188H72Z" opacity=".18" stroke="none"/>
      </g>
      <path d="M0 0L8 10M301 0L293 10M0 214L8 203M301 214L293 203"/>
      ${repeat(5,i => `<circle cx="${18+66*i}" cy="207" r="1.2" fill="currentColor"/>`)}
    </g>
    ${repeat(8,i => `<path d="M${389+i*13} ${309-i*19.7}l4 2"/>`)}
    <path d="M78 251L99 257L105 253L87 247ZM337 328L357 334L363 330L343 324Z" fill="currentColor"/>
  </g>
  <g stroke-width="5">
    <path d="M441 236C441 283 547 237 526 297S367 311 411 292S496 333 426 353C368 370 271 342 223 326"/>
    <path d="M443 237C443 281 549 235 527 296S369 309 412 291S498 331 426 352C368 369 271 341 223 325" stroke="var(--paper)" stroke-width="1"/>
  </g>
  <g transform="translate(224 326) rotate(198)" stroke-width="1.8" fill="var(--paper)">
    <path d="M0 -3H14V3H0ZM13 -6H38V6H13ZM38 -3H58V3H38Z"/><path d="M13 -6H38V2H13Z" fill="currentColor"/>
    <path d="M20 -4V-1M25 -4V-1M30 -4V-1" stroke="var(--paper)"/><path d="M2 -3V3M6 -3V3M10 -3V3M54 -3V3"/>
  </g>`);

const cells = () => svg(`${repeat(3,i => `<g transform="matrix(1 .45 -1 .45 ${167+i*119} ${68+i*54})" stroke-width="1.8">
    <path d="M-8 110H337V138H-8Z" fill="var(--paper)" transform="translate(${-i*119} 0)" opacity="${i===0?1:0}"/>
    <path d="M0 0H110V110H0Z" fill="var(--paper)"/><path d="M10 3H100L107 10V100L100 107H10L3 100V10Z" fill="currentColor"/>
    <path stroke="var(--paper)" stroke-width=".62" d="${repeat(32,j => `M6 ${8+3*j}H104`)}"/>
    <path stroke="var(--paper)" stroke-width="3" d="M30 3V107M78 3V107"/>
    <path d="M110 0L119-7V104L110 110ZM0 110V117H110V110" fill="var(--panel)"/>
    ${i<2 ? '<path stroke="var(--accent)" stroke-width="4" d="M89 46H136M89 65H136"/>':''}
  </g>`)}
  <g stroke="var(--accent)" stroke-width="2">${repeat(5,i => `<path transform="translate(${170+i*34} ${19+i*15})" d="M0 0L-40 75l-1 -12M-40 75l10-6"/>`)}</g>
  <path d="M292 30L514 130V286L292 184Z" fill="currentColor" opacity=".16"/>
  <path d="M292 30V184L514 286" stroke-dasharray="4 5"/>`);

const compass = () => svg(`
  <ellipse class="ring" cx="280" cy="239" rx="230" ry="100" stroke-dasharray="4 4" stroke-width="1.6"/>
  <path class="east" d="M78 275H486l-11-7m11 7-11 7" stroke="var(--accent)" stroke-width="2"/>
  <path class="shadow" d="M281 235L66 275L280 245Z" fill="currentColor"/>
  <path d="M275 41V238Q280 242 285 238V41Z" fill="var(--paper)" stroke-width="1.6"/><ellipse cx="280" cy="41" rx="5" ry="2"/>
  <path d="M282 44V239M284 44V239"/>
  <path d="M66 275L280 41L494 275" stroke-dasharray="5 4" opacity=".5"/>
  <circle cx="66" cy="275" r="7" fill="var(--shell)"/><circle class="east" cx="494" cy="275" r="7" fill="var(--shell)"/>`);

const orbits = () => svg(`<g transform="translate(280 190) scale(1 .66)">
  ${repeat(120,i => `<path transform="rotate(${i*3})" stroke-width="${i%5?1:2}" d="M0-266V-${i%5?270:277}"/>`)}
  ${planets.map(([,distance]) => `<circle r="${distance*167}" stroke-width="1.5"/>`).join('')}
  <path d="M0 -253V254M-254 0H254" opacity=".45" stroke-dasharray="4 6"/>
  <g transform="scale(.7 1.06)">${sun}</g>
  ${planets.map((_,i) => `<g class="planet"><g transform="scale(1 1.515)">
    <circle r="${[7,10,12,9][i]}" fill="${i===2?'var(--shell)':'var(--paper)'}" stroke-width="1.8"/>
    <path d="M0 -${[7,10,12,9][i]}a1 1 0 0 0 0 ${[14,20,24,18][i]}" fill="currentColor" stroke="none"/>
  </g></g>`).join('')}
</g>`);

// 225 m of water. The interval between crests changes as wavelength = speed × period.
const wave = () => svg(`<path class="surface" stroke-width=".85"/><path class="crest" stroke="var(--accent)" stroke-width="3"/>
  <path class="distance" stroke="var(--accent)" stroke-width="1.5"/>
  <text x="16" y="32" stroke="none" fill="currentColor" font-family="var(--body)" font-size="20"></text>`);
function drawWave(figure,period) {
  const length = waveSpeed(period) * period, gap = 400 * length / 225;
  const point = (x,z) => {
    const y = 138 + .21*x + z*.82 - 56*Math.cos(2*Math.PI*x/gap);
    return `${(18 + x + z).toFixed(1)},${y.toFixed(1)} `;
  };
  const trace = z => 'M'+repeat(161,i => point(2.5*i,z));
  const ribs = repeat(81,i => `M${point(5*i,0)}L${point(5*i,120)}`);
  figure.querySelector('.surface').setAttribute('d',repeat(31,i => trace(4*i))+ribs);
  figure.querySelector('.crest').setAttribute('d',trace(120));
  figure.querySelector('.distance').setAttribute('d',`M18 56H${18+gap}m-8-5 8 5-8 5M26 51l-8 5 8 5M18 48V77M${18+gap} 48V${77+gap*.21}`);
  figure.querySelector('text').textContent = `${Math.round(length)} m`;
  figure.setAttribute('aria-label',`Wavelength: about ${Math.round(length)} metres`);
}
const globe = () => svg(`<g transform="translate(280 190) rotate(-23)">
  <circle r="165" stroke-width="2"/>
  ${repeat(12,i => `<ellipse rx="${165*Math.sin(i*7.5*rad)}" ry="165"/>`)}
  ${repeat(23,i => {const angle=(i-11)*7.5*rad; const x=165*Math.cos(angle), y=165*Math.sin(angle);return `<path d="M${-x} ${y}H${x}"/>`;})}
  <path d="M0-185V185M-175 0H175" stroke-width="2"/>
  <path class="longitude" stroke="var(--accent)" stroke-width="4"/>
</g>`);

export function illustration(item) {
  if(item.plate)return `<svg viewBox="-50 0 400 300" aria-hidden="true">${engraving(item)}</svg>`;
  if(item.subject==='Electricity'){
    const resistor='<path d="M0 0h12l6 -10 12 20 12 -20 12 20 12 -20 6 10h12"/>';
    return `<svg viewBox="0 0 420 256" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" aria-hidden="true">
      <path d="M54 113V48H169m83 0h114v160H54v-74"/>
      <g transform="translate(169 48)">${resistor}</g><path d="M30 113h48m-37 20h26" stroke-width="4"/>
      <g fill="var(--accent)" stroke="none">${[54,366].map(x=>[48,208].map(y=>`<circle cx="${x}" cy="${y}" r="5"/>`).join('')).join('')}</g>
      <circle cx="210" cy="128" r="44" stroke="var(--accent)"/>
      <text x="210" y="135" text-anchor="middle" stroke="none" fill="currentColor" font-size="22">${item.kind==='Tool'?'P = VI':'V = IR'}</text></svg>`;
  }
  return item.art ? {panel,cells,compass,orbits,globe,wave}[item.art]() : plate(item.subject);
}
export function updateDrawing(figure,art,values) {
  if (art === 'wave') drawWave(figure,values[0]);
  if (art === 'panel') {
    const hours = values[1];
    figure.querySelector('.rays').style.opacity = hours/8;
    figure.querySelector('.sun').setAttribute('transform',`scale(${.65 + hours*.0875})`);
  }
  if (art === 'orbits') {
    figure.querySelectorAll('.planet').forEach((el,i) => {
      const [,distance,period] = planets[i], angle = 2*Math.PI*values[0]/period;
      el.setAttribute('transform',`translate(${167*distance*Math.cos(angle)} ${-167*distance*Math.sin(angle)})`);
      el.querySelector('path').setAttribute('transform',`rotate(${180 - angle/rad})`);
    });
  }
  if (art === 'globe') {
    const x = 165*Math.sin(values[0]*rad);
    const meridian = figure.querySelector('.longitude');
    meridian.setAttribute('d',`M0 -165A${Math.abs(x)} 165 0 0 ${x>0?1:0} 0 165`);
    meridian.setAttribute('stroke-dasharray',Math.abs(values[0])>90?'6 8':'none');
  }
}

// Small associated object for the longitude clock, using the shared object materials.
export const clock = `<svg aria-hidden="true" viewBox="0 0 240 190" stroke="#292829" stroke-linejoin="round" style="--turn:8deg">
  <circle cx="122" cy="99" r="83" fill="url(#graphite)" stroke-width="2"/>
  <circle cx="117" cy="92" r="83" fill="url(#steel)" stroke-width="2"/>
  <circle cx="117" cy="92" r="76" fill="url(#porcelain)" stroke-width="2"/>
  <g transform="translate(117 92)">
    ${repeat(60,i => `<path transform="rotate(${i*6})" stroke-width="${i%5?1:4}" d="M0-70V-${i%5?66:56}"/>`)}
    <path d="M-36-21L0 0L22-48" stroke-width="6" fill="none" stroke-linecap="round"/>
    <path d="M-12-13L42 43" stroke="#e13927" stroke-width="3"/><circle r="5" fill="url(#orange)"/>
  </g>
</svg>`;
