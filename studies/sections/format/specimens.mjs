// Original cover illustrations for the three illustrative resources.
const repeat = (n, fn) => Array.from({length:n}, (_,i)=>fn(i)).join('');

function chart() {
  const shore = 'M-40 280 Q33 242 48 189 T100 139 C132 127 130 120 154 108 L179 98 190 106 210 92 205 83 218 77 209 58 185 62 170 52 190 32 207 24 198 11 249 -36 H-40Z M540 -27 L484 8 Q478 43 447 56 C392 79 430 119 371 124 S284 125 271 153 215 181 206 222 C198 254 168 253 153 262 L100 320 H540Z M307 49 Q278 73 257 64 T279 37 Q335 14 307 49Z';
  return `<defs>
    <pattern id="sea" width="4" height="4" patternUnits="userSpaceOnUse"><path d="M0 0h4" opacity=".32"/></pattern>
    <path id="coast" d="${shore}"/>
  </defs>
  <rect width="500" height="300" fill="url(#sea)" stroke="none"/>
  ${repeat(6,i=>`<use href="#coast" stroke-width="${66-i*11}" stroke-linejoin="round" stroke="${i%2?'#faf8ed':'#bab9ad'}" fill="none"/>`)}
  <use href="#coast" fill="#faf8ed" stroke-width="1.6"/>
  <g stroke-width=".95" opacity=".8">
    ${repeat(18,i=>`<path transform="translate(${-i*5} ${-i*4})" d="M-8 218C20 189 20 148 49 132S117 105 129 74S134 15 206 -24"/>`)}
    ${repeat(27,i=>`<path transform="translate(${i*5} ${i*4})" d="M183 289 C274 255 220 180 322 149 S433 156 461 84 Q472 60 516 42"/>`)}
  </g>
  <g transform="rotate(-29 137 78)" fill="currentColor" stroke="none">
    ${repeat(4,j=>repeat(6,i=>`<rect x="${138+i*8+(j%2)*3}" y="${64+j*10}" width="${3+i%3}" height="${7-j%2*2}"/>`))}
    <path d="M132 32h3v68h-3zM136 96h67v2h-67zM144 115h3v22h-3zM154 115h2v17h-2zM164 115h3v25h-3z"/>
  </g>
  <g opacity=".5" stroke-dasharray="2 4"><path d="M0 70H500M0 204H500M88 0V300M250 0V300M412 0V300"/></g>
  <g stroke="var(--printing)" stroke-width="2.5">
    <path d="M56 285 127 199 245 114 354 78 419 -8" stroke-dasharray="7 5"/>
    <circle cx="127" cy="199" r="5" fill="#faf8ed"/><circle cx="245" cy="114" r="5" fill="#faf8ed"/><circle cx="354" cy="78" r="5" fill="#faf8ed"/>
  </g>
  <g class="chart-label"><text x="291" y="221">East bank</text><text x="23" y="41">North quay</text></g>`;
}

function bearing() {
  return `<defs>
    <pattern id="machined" width="5" height="5" patternUnits="userSpaceOnUse"><path d="M0 5 5 0" stroke-width="1"/></pattern>
    <g id="race"><circle r="16" fill="#faf8ed"/><path d="M-11 -2q2 -8 10 -9M-11 3a11 11 0 0 0 21 1M-7 3a7 7 0 0 0 13 0"/></g>
  </defs>
  <g transform="translate(146 144)">
    <path d="M-142 0h284M0-144v288" stroke-dasharray="10 3 2 3"/>
    ${[122,119,112,104,97,90,69,63,56,47,43].map(r=>`<circle r="${r}"/>`).join('')}
    ${repeat(14,i=>`<g transform="rotate(${i*360/14})"><use href="#race" y="-80"/><path d="M15 -81h6m-6 3h6"/></g>`)}
    <path d="M25 -36 111 -122h59 M72 -38l42 -42h56 M116 11h54" stroke="var(--printing)" stroke-width="2"/>
    <g fill="var(--printing)" stroke="none">${[[25,-36],[72,-38],[116,11]].map(([x,y])=>`<circle cx="${x}" cy="${y}" r="4"/>`).join('')}</g>
  </g>
  <g transform="translate(350 22)">
    ${[0,1].map(i=>`<g transform="translate(0 ${i*244}) scale(1 ${i?-1:1})">
      <path fill="url(#machined)" d="M0 0h116v39H77a20 20 0 0 0 -38 0H0ZM0 56h39a20 20 0 0 0 38 0h39v23H0Z"/>
      <use href="#race" x="58" y="47"/><path d="M4 0v39m108 -39v39M4 56v23m108 -23v23M14 39v17m88 -17v17"/>
    </g>`).join('')}
    <path d="M-16 122h146M58 -13v270" stroke-dasharray="10 3 2 3"/>
  </g>`;
}

function sound() {
  return `<path d="M0 140h500" stroke-dasharray="2 3"/>
    ${repeat(62,i=>`<path stroke="${i%5===0?'var(--printing)':'currentColor'}" stroke-width="1.1" d="M-12 140 C50 ${60+i*3} 72 ${275-i*4} 122 140 S198 ${-70+i*4} 259 138 S345 ${240-i*5} 407 120 S460 ${230-i*2} 512 140"/>`)}
    ${repeat(81,i=>`<path d="M${10+i*6} 257v${i%10===0?-15:-5}"/>`)}`;
}

export const specimens = [
  {type:'PMTiles', title:'Estuary chart', kind:'Map', media:'application/vnd.pmtiles', art:chart,
    caption:'A map reader can follow the archive’s own tile directory inside the payload.'},
  {type:'PDF', title:'Bearing assembly', kind:'Publication', media:'application/pdf', art:bearing,
    caption:'The manual keeps its pages, diagrams and embedded fonts together in the PDF.'},
  {type:'WAV', title:'Incoming tide', kind:'Media', media:'audio/wav', art:sound,
    caption:'The recording keeps its original audio samples. Wrapping the file doesn’t resample it.'},
];

function sheet(s) {
  return `<g class="insert">
    <rect width="500" height="400" fill="#faf8ed" stroke="#cdcabc"/>
    <text x="18" y="42" font-size="34" letter-spacing="-1.2">${s.title}</text>
    <text x="482" y="39" font-size="17" text-anchor="end" font-family="var(--mono)">${s.type}</text>
    <path d="M0 60H500" stroke="currentColor"/>
    <svg y="61" width="500" height="300" stroke="currentColor" fill="none">${s.art()}</svg>
  </g>`;
}

function sleeve() {
  return `<svg viewBox="0 0 630 625" aria-hidden="true" class="sleeve">
    <defs>
      <linearGradient id="face" x2=".8" y2="1"><stop stop-color="white" stop-opacity=".08"/><stop offset=".4" stop-color="white" stop-opacity="0"/><stop offset="1" stop-color="black" stop-opacity=".025"/></linearGradient>
      <linearGradient id="crease" x2="1" y2="0"><stop stop-color="black" stop-opacity=".14"/><stop offset=".14" stop-color="white" stop-opacity=".13"/><stop offset="1" stop-color="white" stop-opacity="0"/></linearGradient>
      <path id="pocket" d="M0 0H209C216 0 218 2 222 8A52 52 0 0 0 310 8C314 2 316 0 323 0H532V202Q532 209 525 209H7Q0 209 0 202Z"/>
    </defs>
    <g transform="rotate(-6 315 312) translate(49 42)">
      <rect x="0" y="306" width="532" height="222" rx="6" fill="var(--edge)"/>
      <g transform="translate(16 0)">${specimens.map(sheet).join('')}</g>
      <g transform="translate(0 318)">
        <use href="#pocket" fill="var(--paint)"/>
        <use href="#pocket" fill="url(#face)" stroke="white" stroke-opacity=".23"/>
        <rect width="14" height="205" fill="url(#crease)"/>
        <rect width="14" height="205" fill="url(#crease)" transform="translate(532) scale(-1 1)"/>
        <g fill="var(--on-shell)">
          <text x="31" y="173" font-size="87" letter-spacing="-4">OMNIBIN</text>
          <text x="496" y="170" text-anchor="end" font-size="24" font-family="var(--mono)">v1</text>
        </g>
      </g>
    </g>
  </svg>`;
}

export function originals(root, lab) {
  root.replaceChildren(document.createRange().createContextualFragment(`<div class="spread originals">
    <header><p class="eyebrow">OMNIBIN &nbsp; / &nbsp; Open file format</p>
      <h2>Keep the <br>original<span>.</span></h2>
      <p class="lede">Each index entry points to an OMNIBIN collection. The files inside keep their native formats, down to the last byte.</p>
    </header>
    <figure><button aria-label="Show next payload" class="sample">${sleeve()}</button></figure>
    <div class="types">
      <div class="choose" role="group" aria-label="Native payload format">
        ${specimens.map(s=>`<button>${s.type}</button>`).join('')}
      </div>
      <div class="resource" aria-live="polite" aria-atomic="true">
        <p></p><dl><dt>Title</dt><dd></dd><dt>Kind</dt><dd></dd><dt>Media type</dt><dd></dd></dl>
      </div>
      <small>Illustrative resource metadata</small>
    </div>
  </div>`));
  const sheets = root.querySelectorAll('.insert');
  const choices = root.querySelectorAll('.choose button');
  const labels = root.querySelectorAll('dd');
  let current;
  function choose(i) {
    if (i===current) return;
    const {title, kind, media, caption} = specimens[i];
    choices.forEach((button,j)=>{
      button.setAttribute('aria-pressed',i===j);
      sheets[j].style.visibility = j===i?'visible':'hidden';
    });
    if (current!==undefined && !lab.reduced.matches) {
      sheets[i].animate([{transform:'translateY(95px)',opacity:.4},{}],
        {duration:430,easing:'cubic-bezier(.16,.87,.28,1)'});
    }
    [title,kind,media].forEach((value,j)=>labels[j].textContent=value);
    root.querySelector('.resource p').textContent = caption;
    current=i;
  }
  choices.forEach((button,i)=>button.onclick=()=>choose(i));
  root.querySelector('.sample').onclick=()=>choose((current+1)%specimens.length);
  choose(0);
}
