import {heights, regions} from './tides.mjs';

const repeat = (n, fn) => Array.from({length:n}, (_,i)=>fn(i)).join('');
const project = 'matrix(.866 -.5 .866 .5 0 0)';
const number = i => `0${i+1}`;
const bytes = n => n.toLocaleString('en-US');

function header() {
  return `<path d="M0 60H360M0 164H360M210 0V60"/>
    <g class="type"><text x="15" y="27" font-size="16">Tide tables</text>
      <text x="15" y="45" font-size="11">2 resources</text>
      <text x="14" y="134" font-family="Arial,sans-serif" font-size="63" letter-spacing="-3">OMNIBIN</text>
      <text x="316" y="93" font-size="17">v1</text></g>
    ${repeat(5,i=>`<path d="M228 ${16+i*7}q14 -10 28 0t28 0t28 0t28 0"/>`)}
    ${'4F 4D 4E 49 42 49 4E 01'.split(' ').map((hex,i)=>`<text class="type" x="${12+i*45}" y="196" font-size="17">${hex}</text>`).join('')}
    ${repeat(7,i=>`<path d="M${45*(i+1)} 164v50"/>`)}`;
}

function records() {
  return [['Water levels','text/csv'],['Tide notes','text/plain']].map(([title,type],i)=>`
    <g transform="translate(${i*180} 0)">
      <path d="M0 0v214M0 104h180M0 145h180M0 181h180"/>
      <g class="type" font-size="16">
        <text x="12" y="132">example:tides</text>
        <text x="12" y="170">${title}</text>
        <text x="12" y="203">${type}</text>
      </g>
      <text class="type" font-size="14" x="12" y="55">${i?'notes':'heights'}</text>
      <text class="type" font-size="14" x="12" y="82">${i?'Publication':'Data'}</text>
    </g>`).join('');
}

function table() {
  return `<path d="M180 0v214M0 113h360M0 165h360"/>
    ${[4554,4664].map((end,i)=>`<g transform="translate(${i*180} 0)">
      ${repeat(16,j=>`<path d="M${10+j*10} 12v90"/>`)}
      <text class="type" x="12" y="145" font-size="15">record ${number(i)}</text>
      <path d="M12 188h45m-8 -7 8 7-8 7"/>
      <text class="type" x="74" y="196" font-size="23">${end}</text>
    </g>`).join('')}`;
}

function payloads() {
  const tide = heights.map((h,i)=>`${16+i*13},${198-h*23}`).join(' ');
  return `<path d="M190 0v214"/><text class="type" x="8" y="75" font-size="12">hour,height_m</text><g opacity=".35">
    ${repeat(13,i=>`<path d="M${16+i*13} 98v100"/>`)}
    ${repeat(6,i=>`<path d="M16 ${98+i*20}h156"/>`)}</g>
    <polyline points="${tide}" stroke-width="2.5"/>
    ${heights.map((h,i)=>`<circle cx="${16+i*13}" cy="${198-h*23}" r="2.7"/>`).join('')}
    <g class="type" font-size="15"><text x="205" y="127">Tide notes</text>
      <text x="205" y="151">Sample data,</text>
      <text x="205" y="172">not for</text><text x="205" y="193">navigation.</text></g>`;
}

// Draw the faces in the same projection so the linework still meets when
// the plates close. The height of each plate is illustrative, not byte scale.
function plate(i) {
  const h = i===3 ? 35 : 14;
  return `<g class="plate" data-plate="${i}" style="--n:${i}">
    <g transform="translate(53 202)">
      <g transform="matrix(.866 .5 0 1 0 0)">
        <rect class="edge" width="214" height="${h}"/>
        <rect width="214" height="${h}" fill="url(#cut)"/>
      </g>
      <g transform="matrix(.866 -.5 0 1 185.324 107)">
        <rect class="edge" width="360" height="${h}"/>
        ${i===3?`<path d="M190 0v35"/>${repeat(6,j=>`<path d="M0 ${5+j*5}h360" opacity=".35"/>`)}`:`<path d="M0 ${h-3}h360" opacity=".5"/>`}
      </g>
      <g transform="${project}">
        <rect width="360" height="214" class="surface"/>
        ${[header,records,table,payloads][i]()}
      </g>
    </g>
  </g>`;
}

function drawing() {
  return `<svg class="exploded" viewBox="0 0 672 710" aria-hidden="true">
    <defs>
      <pattern id="cut" width="4" height="4" patternUnits="userSpaceOnUse"><path d="M0 4 4 0" stroke="currentColor" opacity=".55"/></pattern>
      <filter id="soft"><feGaussianBlur stdDeviation="13"/></filter>
    </defs>
    <path class="guides" stroke-dasharray="3 6"/>
    <g class="shadow">
      <g transform="translate(59 587)" filter="url(#soft)"><rect transform="${project}" width="360" height="214" fill="currentColor" stroke="none" opacity=".17"/></g>
    </g>
    ${[3,2,1,0].map(plate).join('')}
    ${repeat(4,i=>`<g class="leader" data-plate="${i}" style="--n:${i}">
      <path d="M532 149h71"/><circle cx="532" cy="149" r="3"/>
      <circle cx="623" cy="149" r="33" fill-opacity="0" stroke="none"/>
      <circle class="marker" cx="623" cy="149" r="19"/>
      <text class="type" x="623" y="155" text-anchor="middle" font-size="17">${number(i)}</text>
    </g>`)}
  </svg>`;
}

export function anatomy(root) {
  root.replaceChildren(document.createRange().createContextualFragment(`<div class="spread anatomy">
    <header><p class="eyebrow">OMNIBIN v1 &nbsp; / &nbsp; Resource layout</p>
      <h2>Inside <br>OMNIBIN<span>.</span></h2>
      <p class="lede">An open format for a whole collection. Read the directory once, then go straight to the bytes of any file.</p>
    </header>
    <figure>${drawing()}
      <div class="separation"><button>Stack</button><input id="gap" type="range" min="0" max="100" value="100" aria-label="Layer separation"><button>Separate</button></div>
      <figcaption>Example · tides.omnibin</figcaption>
    </figure>
    <div class="parts">${regions.map((r,i)=>`<div class="part">
      <button aria-expanded="${i===0}" aria-controls="detail-${i}">
        <span class="no">${number(i)}</span>${r.name}<span class="size">${bytes(r.end-r.start)} B</span>
      </button><div class="fold" id="detail-${i}"><p>${r.detail}</p></div>
    </div>`).join('')}</div>
  </div>`));
  const controls = [...root.querySelectorAll('.part button')];
  const figure = root.querySelector('figure');
  const range = root.querySelector('#gap');
  const pieces = root.querySelectorAll('[data-plate]');
  const guides = root.querySelector('.guides');
  function space() {
    const t = range.valueAsNumber / 100;
    const gap = 14 + t*100;
    figure.style.setProperty('--gap', `${gap}px`);
    figure.style.setProperty('--raise', `${(1-t)*150}px`);
    guides.setAttribute('d',`M53 202v${3*gap}M238 309v${3*gap}M550 129v${3*gap}`);
    figure.classList.toggle('closed', t<.42);
  }
  function select(i) {
    controls.forEach((control,j)=>{
      control.setAttribute('aria-expanded',i===j);
      control.parentElement.querySelector('.fold').inert = i!==j;
    });
    pieces.forEach(p=>p.classList.toggle('selected',+p.dataset.plate===i));
    if (range.valueAsNumber<65) {range.value=100; space();}
  }
  controls.forEach((button,i)=>{button.onclick=()=>select(i);});
  pieces.forEach(p=>{p.onclick=()=>select(+p.dataset.plate);});
  root.querySelectorAll('.separation button').forEach((button,i)=>{
    button.onclick=()=>{range.value=i*100; space();};
  });
  range.oninput=space;
  space();select(0);
}
