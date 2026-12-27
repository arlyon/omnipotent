import {engraving} from '../../search/next/plates.mjs';
import {manual, notes} from '../manual.mjs';
import {repeat} from './machine.mjs';
import {render} from './render.mjs';

export const editions = [
  {type:'Game', title:'Orbit', source:'A game designer releases Orbit, a puzzle you’re free to share.', use:'Play the game', open:orbit},
  {type:'Map', title:'Orion', source:'An amateur astronomer shares a chart of Orion’s brightest stars.', use:'Explore the stars', open:chart},
  {type:'Tool', title:'Exposure', source:'A photographer publishes Exposure, a shutter speed calculator.', use:'Try the tool', open:camera},
  {type:'Manual', title:'Wheel care', source:'A bike workshop publishes Wheel care, an illustrated repair guide.', use:'Read the manual', open:wheel}
];

// The dots move clockwise in quarter turns. Moving one ring carries the next one with it.
export function turn(angles, ring) {
  return angles.map((angle,i) => angle + (i === ring || i === (ring+1)%3 ? 90 : 0));
}

export const startingAngles = [90,180,270];
function rings() {
  return `<g transform="translate(150 150)">
    ${startingAngles.map((angle,i)=>`<g class="ring" style="transform:rotate(${angle}deg)">
      <circle r="${124-i*40}" stroke="${['#202022','#f4efe0','#202022'][i]}" stroke-width="39" fill="none"/>
      ${repeat(4,k=>`<circle transform="rotate(${90*k})" cy="${i*40-124}" r="12.5" fill="${k ? 'none':'#f4efe0'}" stroke="${i===1?'#202022':'#f4efe0'}" stroke-width="1.2"/>`)}
      <circle cy="${i*40-124}" r="${i===1?12.5:6}" fill="${i===1?'#202022':'#ea482a'}"/>
    </g>`).join('')}
    <circle r="25" fill="#ea482a"/><circle r="6" fill="#f4efe0"/>
  </g>`;
}

function orbit(node) {
  render(node, `<div class="puzzle"><svg viewBox="0 0 300 300" aria-hidden="true">${rings()}</svg>
    ${['outer','middle','inner'].map(name=>`<button type="button" aria-label="Turn ${name} ring"></button>`).join('')}
    </div><p>Line up the solid dots at the top. Each ring turns two.</p><div class="tools"><output></output><button type="button">Reset</button></div>`);
  let angles = startingAngles, moves = 0;
  const buttons = node.querySelectorAll('.puzzle button');
  const dots = node.querySelectorAll('.ring');
  function draw() {
    const solved = angles.every(angle=>angle%360 === 0);
    buttons.forEach((button,i)=>{
      dots[i].style.transform = `rotate(${angles[i]}deg)`;
      button.setAttribute('aria-description', `Dot at ${[12,3,6,9][angles[i]/90%4]} o’clock`);
    });
    node.querySelector('output').textContent = `${solved?'Aligned! · ':''}${moves} ${moves===1?'move':'moves'}`;
  }
  buttons.forEach((button,i)=>button.onclick = () => { angles = turn(angles,i); moves++; draw(); });
  node.querySelector('.tools button').onclick = () => { angles = startingAngles; moves = 0; draw(); };
  draw();
}

// Orion, J2000. Right ascension (hours), declination (degrees), approximate visual magnitude.
const stars = [
  ['Betelgeuse',5.9195,7.407,.5], ['Bellatrix',5.4189,6.35,1.64], ['Mintaka',5.5334,-.299,2.23],
  ['Alnilam',5.6036,-1.202,1.69], ['Alnitak',5.6793,-1.943,1.77], ['Saiph',5.7959,-9.67,2.06],
  ['Rigel',5.2423,-8.202,.13], ['Meissa',5.5856,9.934,3.33]
];
const sky = stars.map(([,ra,dec])=>[150+(5.58-ra)*165,150-dec*11]);
function constellation() {
  return `<g stroke="#fffaec" fill="none">
    ${repeat(6,i=>`<circle cx="150" cy="150" r="${25+i*25}" opacity=".38" stroke-width=".7"/>`)}
    ${repeat(12,i=>`<path d="M150 0V300" transform="rotate(${i*15} 150 150)" opacity=".33" stroke-width=".7"/>`)}
    <polyline points="${[0,7,1,2,6,5,4,0,1].map(index=>sky[index]).join(' ')}"/>
    <polyline points="${sky.slice(2,5).join(' ')}"/>
    ${sky.map(([x,y],i)=>`<circle cx="${x}" cy="${y}" r="${7-stars[i][3]}" fill="${i===0?'#ffab7e':'#fffaec'}"/>`).join('')}
    </g>`;
}
function chart(node) {
  render(node, `<div class="sky"><svg viewBox="0 0 300 300" aria-hidden="true">${constellation()}<circle class="target" r="12" fill="none" stroke="#ffd472" stroke-width="2"/></svg></div>
    <label>Star <select>${stars.map(([name])=>`<option>${name}</option>`).join('')}</select></label><output></output>`);
  const select = node.querySelector('select');
  select.onchange = () => {
    const i = select.selectedIndex;
    const [,ra,dec] = stars[i];
    node.querySelector('.target').setAttribute('transform',`translate(${sky[i]})`);
    node.querySelector('output').textContent = `J2000 · RA ${ra.toFixed(4)} h · Dec ${dec>0?'+':''}${dec.toFixed(2)}°`;
  };
  select.onchange();
}

function iris() {
  return `<g transform="translate(150 150)" fill="#222121">
    <circle r="149"/>
    ${repeat(80,i=>`<path transform="rotate(${i*4.5})" d="M0-141v${i%5===0?12:5}" stroke="#ffeabb" stroke-width="1.5"/>`)}
    <circle r="121" fill="none" stroke="#f9efdd"/>
    ${repeat(8,i=>`<path class="blade" d="M-24-115Q14-93 42-18" stroke="#f9efdd" fill="none" stroke-width="1.8" transform="rotate(${i*45})"/>`)}
    <circle class="aperture" r="45" fill="#ffca42"/>
  </g>`;
}

const stops = [2,2.8,4,5.6,8,11,16];
// Nominal full stops, starting at f/8 and 1/125 s. ISO and light stay fixed.
const shutters = [2000,1000,500,250,125,60,30];
function camera(node) {
  render(node, `<div class="lens"><svg viewBox="0 0 300 300" aria-hidden="true">${iris()}</svg></div>
    <p>Match f/8 at 1/125 s. Keep ISO and light fixed.</p>
    <div class="tools"><label>Aperture <select>${stops.map(value=>`<option>f/${value}</option>`).join('')}</select></label><output></output></div>`);
  const select = node.querySelector('select');
  select.selectedIndex = 4;
  select.onchange = () => {
    const radius = 184/stops[select.selectedIndex];
    node.querySelector('.aperture').setAttribute('r', radius);
    for (const blade of node.querySelectorAll('.blade')) {
      blade.setAttribute('d',`M-24-115Q14-93 ${radius*.91} ${-radius*.4}`);
    }
    node.querySelector('output').textContent = `≈ 1/${shutters[select.selectedIndex]} s`;
  };
  select.onchange();
}

function wheel(node) {
  render(node, `${manual()}<p aria-live="polite"></p><button class="turn" type="button"></button>`);
  let page = 0;
  const button = node.querySelector('button');
  function draw() {
    node.querySelector('.cover').classList.toggle('second', page===1);
    node.querySelector('p').textContent = `${notes[page].name}. ${notes[page].check}`;
    button.textContent = `${notes[1-page].name} →`;
  }
  button.onclick = () => { page = 1-page; draw(); };
  draw();
}

function spokes() {
  return `<g transform="translate(150 150)" fill="none" stroke="currentColor">
    <circle r="144" stroke-width="8"/><circle r="136"/><circle r="128" stroke-width="2.4"/>
    ${repeat(32,i=>`<g transform="rotate(${11.25*i})">
      <path d="M0-128L${i%2?21:-21} -4" stroke-width="1.5"/><path d="M0-131V-117" stroke-width="3.5"/>
    </g>`)}
    <circle r="23" fill="var(--sheet)" stroke-width="2"/><circle r="17"/><circle r="8" fill="currentColor"/>
    ${repeat(16,i=>`<circle transform="rotate(${22.5*i})" cy="-20" r="1"/>`)}
  </g>`;
}

const papers=[['#fae6bd','#422e28'],['#b7d4ed','#162f49'],['#25493a','#fff5d8'],['#ef9476','#3b2322'],['#d2cded','#292341'],['#272b33','#f8ebc9'],['#e1ebaf','#283725']];
export function cover(index,item=editions[index]) {
  const {title, type=item.kind} = item;

  const [paper,ink,caption,detail] = [
    ['#ee5037','#241e1b','Logic puzzle','3 rings'],
    ['#17489b','#fff9e9','Star chart','J2000'],
    ['#ffcb45','#28231e','Shutter guide','ƒ/2 – ƒ/16'],
    ['#f6f1de','#23352f','Service notes','32 spokes'],
  ][index] ?? [...papers[index%papers.length],item.subject,type];
  const plate=index<editions.length?[rings,constellation,iris,spokes][index]():engraving({...item,plate:item.plate??1+index%6});
  const size=[76,76,65,61][index]??Math.min(62,530/title.length);
  return `<div class="print ${type}" aria-hidden="true" style="--sheet:${paper};color:${ink}">
    <svg viewBox="0 0 360 474" width="100%" fill="currentColor" font-family="'Schibsted Grotesk',sans-serif">
      <rect width="360" height="474" fill="${paper}"/>
      <g stroke="currentColor" fill="none">
        <path d="M14 0V474 M30 45H339 M30 123H339 M30 427H339" stroke-width="1.6"/>
        <path d="M30 137h14m-7-7v14m287-7h14m-7-7v14M30 413h14m-7-7v14m287-7h14m-7-7v14M184 123v304M30 275h309" opacity=".45" stroke-dasharray="3 4"/>
      </g>
      <path d="M31 30V14h5v11h5V14h5v11h5V14h5v16Z"/>
      <g font-size="16" font-family="monospace">
        <text x="68" y="29">${type.toUpperCase()}</text><text x="338" y="29" text-anchor="end">Nº ${String(index+1).padStart(2,'0')}</text>
        <text x="31" y="457">${caption}</text><text x="338" y="457" text-anchor="end">${detail}</text>
      </g>
      <text x="28" y="108" font-size="${size}" font-weight="550" letter-spacing="${-size*.042}">${title}</text>
      <g transform="translate(184 275)">
        ${repeat(72,i=>`<path transform="rotate(${i*5})" d="M0-144v${i%6?4:9}" stroke="currentColor" stroke-width="${i%6?1:2}"/>`)}
        <g transform="scale(.85) translate(-150 -150)">${plate}</g>
      </g>
    </svg>
  </div>`;
}
