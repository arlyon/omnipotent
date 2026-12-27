import { template } from './template.mjs';
import { sources } from './examples.mjs';

const tide = sources[0];
const atlas = tide.collections[0];
const steps = [
  ['Wrap the map', 'The map tiles stay in their native PMTiles archive. OMNIBIN wraps it with a directory and a description of the collection.'],
  ['Publish an index', 'Anyone can publish an open index. Here, Tide Press signs a list with the file’s size and fingerprint. The map stays separate.'],
  ['Discover the atlas', 'The reader checks the signature with a trusted key. They can now find Coast atlas without downloading the map.']
];

// An illustrative harbour, drawn in the flat coordinate system of the map layer.
function harbour() {
  const coast = 'M-8 -8H343V39L302 57 279 56 255 83 230 77 208 93 196 84 197 75 169 83 156 102 179 116 188 107 190 113 180 123 198 135 190 147 176 143 176 136 153 126 148 133 173 152 164 163 140 141 134 147 155 170 143 175 136 167 115 157 105 175 85 183 68 167 49 172 27 204 27 220 8 247H-8Z';
  return `<defs>
    <clipPath id="map-frame"><rect width="332" height="254" rx="6"/></clipPath>
    <clipPath id="land"><path d="${coast}"/></clipPath>
    <pattern id="blocks" width="45" height="34" patternUnits="userSpaceOnUse" patternTransform="rotate(32)">
      <path d="M0 0H45V34H0Z" fill="none" stroke="var(--paper)" stroke-width="4"/>
      <path d="M5 5h9v14H5zM18 5h8v14h-8zM30 5h10v22H30zM5 23h21v5H5z" fill="var(--ink)" opacity=".42"/>
    </pattern>
    <pattern id="water" width="8" height="8" patternUnits="userSpaceOnUse"><circle cx="2" cy="2" r=".75" fill="var(--accent)"/></pattern>
  </defs>
  <g id="harbour" clip-path="url(#map-frame)">
    <rect width="332" height="254" fill="var(--wash)"/>
    <rect width="332" height="254" fill="url(#water)" opacity=".43"/>
    <g fill="none" stroke="var(--accent)" opacity=".68">
      ${Array.from({ length: 8 }, (_, k) => `<path transform="translate(${k * 5} ${k * 9})" d="M-24 274C49 271 15 176 94 187S176 205 204 158 150 112 263 95 261 79 344 65"/>`).join('')}
    </g>
    <path d="${coast}" fill="var(--panel)"/>
    <g clip-path="url(#land)">
      <path d="M-10 -10H341V269H-10Z" fill="url(#blocks)"/>
      <path d="M52 -8 187 85 114 179 88 159 123 111 69 64 39 69 -15 37" fill="var(--paper)" opacity=".72"/>
      <g fill="none" stroke="var(--ink)">
        <path d="M-2 34 101 95 172-5M-2 168 76 54 176 128M-2 119 111 178M134 90 189 16 271 76" stroke-width="1.4"/>
        <path d="M-2 221 60 135Q102 79 150 76L340-5" stroke="var(--paper)" stroke-width="12"/>
        <path d="M-2 221 60 135Q102 79 150 76L340-5" stroke="var(--accent)" stroke-width="5"/>
      </g>
    </g>
    <path d="${coast} M234 148l15-18 34-10 7 6-29 10-23 18z M270 205l19-13 16 1-4 12-17 10z" stroke="var(--ink)" fill="none" stroke-width="2"/>
    <path d="M138 215Q166 258 217 173T340 97" stroke="var(--ink)" stroke-dasharray="6 4" stroke-width="1.5" fill="none"/>
    <g fill="var(--accent)"><circle cx="217" cy="173" r="5"/><circle cx="183" cy="218" r="5"/><circle cx="253" cy="129" r="5"/></g>
  </g>`;
}

function diagram() {
  const hash = atlas.sha256.slice(0, 10);
  const fields = [
    ['id', atlas.id], ['format', atlas.format], ['bytes', atlas.bytes.toLocaleString('en-US')],
    ['sha256', hash + '…'], ['generation', atlas.generation]
  ];
  return `<svg aria-hidden="true" viewBox="0 0 660 600" class="exploded" fill="var(--ink)">
    <defs>
      <linearGradient id="edge"><stop stop-color="var(--paper)"/><stop offset=".56" stop-color="var(--panel)"/><stop offset="1" stop-color="var(--line)"/></linearGradient>
      <linearGradient id="base-side"><stop offset=".56" stop-color="var(--accent)"/><stop offset="1" stop-color="var(--shell)"/></linearGradient>
      <filter id="soft"><feGaussianBlur stdDeviation="12"/></filter>
      <rect id="leaf" width="332" height="254" rx="6" stroke="var(--ink)" stroke-width="1.4" fill="var(--paper)"/>
    </defs>
    <g class="package">
      <path d="M71 402 307 282 614 438 378 558Z" fill="#151311" opacity=".22" filter="url(#soft)"/>
      <g transform="translate(0 204)">
        <path d="M74 157v28q0 5 6 8l290 147q6 3 12 0l220-111q5-3 5-8v-29" fill="url(#base-side)" stroke="var(--ink)" stroke-width="1.4"/>
        <path d="M376 311v30l226-112q5-3 5-8v-29" fill="var(--ink)" opacity=".56"/>
        <g transform="matrix(.91 .46 -.91 .46 305 40)">
          <use href="#leaf"/><rect width="332" height="254" rx="6" fill="var(--accent)"/>
          <rect x="9" y="9" width="314" height="236" rx="3" stroke="var(--paper)" opacity=".8" stroke-width="2" fill="none"/>
          <path d="M120 166V87h20v59h17V87h20v59h17V87h20v79Z" fill="var(--paper)"/>
        </g>
        <g transform="matrix(1 .505 0 1 82 164)">
          <rect width="138" height="23" rx="2" fill="var(--paper)"/>
          <text x="9" y="18" font-size="19" letter-spacing="3" font-weight="600">OMNIBIN</text>
          <text class="digest" x="151" y="17" font-size="15" fill="var(--paper)">${hash}…</text>
        </g>
      </g>
      <path class="guides" d="M75 158v102M305 40v204M606 193v204M376 310v204" stroke="var(--ink)" stroke-dasharray="3 5" opacity=".5"/>
      <g class="directory">
        <path d="M74 157v9l302 153 231-117v-9" fill="url(#edge)" stroke="var(--ink)"/>
        <g transform="matrix(.91 .46 -.91 .46 305 40)">
          <use href="#leaf"/>
          <path d="M15 174H317M15 216H317M15 240H317M93 180v60m105 0v-60m48 0v60" stroke="var(--ink)" fill="none"/>
          <text x="16" y="207" font-size="22">Map</text><text x="102" y="207" font-size="22">PMTiles</text>
          <path d="M18 228h56m25 0h34m72 0h25m22 0h61" stroke="var(--muted)" stroke-width="5"/>
        </g>
      </g>
      <g class="tiles">
        <path d="M74 157v9l302 153 231-117v-9" fill="url(#edge)" stroke="var(--ink)"/>
        <g transform="matrix(.91 .46 -.91 .46 305 40)">
          ${harbour()}
          <rect width="332" height="254" rx="6" fill="none" stroke="var(--ink)" stroke-width="1.8"/>
        </g>
      </g>
    </g>
    <g class="callouts" font-size="20">
      <path d="M189 124l-59-64H20M160 282l-35 42H13M384 531l-47 43H176" fill="none" stroke="var(--ink)"/>
      <circle cx="189" cy="124" r="4"/><circle cx="160" cy="282" r="4"/><circle cx="384" cy="531" r="4"/>
      <text x="20" y="50">Map tiles</text><text x="13" y="316">Directory</text><text x="176" y="564">Container</text>
    </g>
    <g class="record">
      <rect x="6" y="8" width="350" height="384" fill="#151311" opacity=".14" filter="url(#soft)"/>
      <rect width="350" height="384" fill="var(--paper)" stroke="var(--ink)" rx="4"/>
      <path d="M0 63H350M22 132H328M22 314H328" stroke="var(--ink)"/>
      <text x="22" y="39" font-size="22">${tide.name}</text>
      <text class="digest" x="328" y="39" font-size="16" text-anchor="end">index.json</text>
      <rect class="match" x="14" y="78" width="322" height="44" fill="var(--wash)"/>
      <text x="22" y="110" font-size="29" fill="var(--accent)">${atlas.summary.title}</text>
      <g class="digest" font-size="17">${fields.map(([key, value], i) => `<text x="22" y="${163 + i * 33}">${key}</text><text x="328" y="${163 + i * 33}" text-anchor="end">${value}</text>`).join('')}</g>
      <text x="22" y="356" font-size="19">Publisher key</text>
      <text class="digest" x="328" y="356" font-size="17" text-anchor="end">${tide.publisher.slice(0, 8)}…</text>
      <g class="match" transform="translate(301 100)"><circle r="14" fill="var(--accent)"/><path d="m-7 0 5 5 9-10" stroke="var(--paper)" stroke-width="2.5" fill="none"/></g>
    </g>
    <g class="reader">
      <path d="M417 405v58" stroke="var(--accent)" stroke-width="1.5" stroke-dasharray="4 4"/>
      <rect x="159" y="460" width="342" height="61" fill="var(--ink)" rx="4"/>
      <text x="180" y="498" fill="var(--paper)" font-size="20">Trusted key</text>
      <text class="digest" x="479" y="498" fill="var(--paper)" font-size="20" text-anchor="end">${tide.publisher.slice(0, 8)}…</text>
    </g>
  </svg>`;
}

export function walkthrough(root) {
  root.replaceChildren(template`<div class="walk" data-step="0">
    <div class="prefix"><h2>From map<br> to catalogue.</h2></div>
    <figure>${diagram()}<figcaption>Local walkthrough · Nothing is published</figcaption></figure>
    <div class="steps">
      ${steps.map(([heading, copy], i) => `<div>
        <button class="step" aria-controls="step-${i}"><span>0${i + 1}</span>${heading}</button>
        <p id="step-${i}" hidden>${copy}</p></div>`).join('')}
      <button class="next"><span></span><svg aria-hidden="true" width="24" height="16" viewBox="0 0 24 16" fill="none" stroke="currentColor" stroke-width="1.6"><path d="M1 8H22M15 1l7 7-7 7"/></svg></button>
      <span class="sr-only" aria-live="polite"></span>
    </div>
  </div>`);
  const walk = root.querySelector('.walk');
  const next = root.querySelector('.next');
  const buttons = root.querySelectorAll('.step');
  function show(step) {
    walk.dataset.step = step;
    buttons.forEach((button, i) => {
      button.setAttribute('aria-expanded', String(i === step));
      button.nextElementSibling.hidden = i !== step;
    });
    next.querySelector('span').textContent = ['See the index', 'See what readers find', 'Start again'][step];
    next.onclick = () => show((step + 1) % steps.length);
    root.querySelector('.sr-only').textContent = steps[step].join('. ');
  }
  buttons.forEach((button, i) => button.onclick = () => show(i));
  show(0);
}
