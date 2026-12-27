import {notes} from './manual.mjs';

// Orthographic projection of a graticule, tilted to show the parallels as ellipses.
function earth() {
  const tilt = .33;
  const line = (point, steps = 72) => Array.from({length: steps + 1}, (_, i) => {
    const [u, v] = point(i / steps);
    const x = Math.cos(v) * Math.sin(u);
    const y = Math.cos(v) * Math.cos(u) * Math.sin(tilt) - Math.sin(v) * Math.cos(tilt);
    return `${i ? 'L' : 'M'}${(80 * x).toFixed(2)} ${(80 * y).toFixed(2)}`;
  }).join('');
  const grid = Array.from({length: 11}, (_, i) =>
    line(t => [2 * Math.PI * t, (i - 5) * Math.PI / 12]) +
    line(t => [(i - 5) * Math.PI / 6, (t - .5) * Math.PI])
  ).join('');
  return `<svg viewBox="0 0 222 198" class="drawing globe" aria-hidden="true">
    <g transform="translate(111 99) rotate(22)">
      <circle r="80" fill="var(--paper)"/>
      <path d="${grid}" stroke-width=".85"/>
      <ellipse rx="80" ry="26"/><circle r="80" stroke-width="1.5"/>
      <g transform="rotate(-49)">
        <path d="M-74 -22C-25 -36 119 -32 119 0S-119 36 -119 0Q-119 -13 -74 -22" stroke="var(--accent)" stroke-dasharray="2 4"/>
        <path d="M-119 0C-119 38 119 38 119 0" stroke="var(--paper)" stroke-width="6"/>
        <path d="M-119 0C-119 38 119 38 119 0" stroke-width="1.8" stroke="var(--accent)"/>
        <circle cx="-86" cy="20" r="5" fill="var(--accent)" stroke="var(--paper)" stroke-width="2"/>
      </g>
    </g>
  </svg>`;
}

const machine = `<svg viewBox="0 0 205 288" class="drawing" aria-hidden="true">
  <defs>
    <pattern id="shade" width="3" height="3" patternUnits="userSpaceOnUse" patternTransform="rotate(30)"><path d="M0 0V3" stroke="currentColor"/></pattern>
    <linearGradient id="edge"><stop stop-color="#fff" stop-opacity=".38"/><stop offset=".17" stop-color="#fff" stop-opacity="0"/><stop offset=".86" stop-color="#111" stop-opacity="0"/><stop offset="1" stop-color="#171619" stop-opacity=".15"/></linearGradient>
  </defs>
  <path d="M18 221l128 52 48-24-128-52z" fill="url(#shade)" stroke="none" opacity=".5"/>
  <g stroke-width="1.45">
    <path d="M30 83Q30 69 43 63L78 46Q85 43 95 47L169 76Q183 82 183 98V254Q183 259 177 261L145 276L30 220Z" fill="var(--trim)"/>
    <path d="M35 72Q37 65 45 62L78 46Q85 43 95 47L124 58L83 83Z" fill="var(--shell)" stroke="none"/>
    <g transform="matrix(1 .39 0 1 30 61)">
      <path d="M0 148H119V165Q119 170 114 170H6Q0 170 0 165Z" fill="var(--shell)"/>
      <path d="M0 110H119V159H0Z" fill="var(--trim)"/>
      <path d="M0 122V21Q0 0 17 0H100Q119 0 119 20V122Z" fill="var(--trim)"/>
      <path d="M.8 121V21Q.8 .7 17 .7H61C42 22 94 40 76 60S18 91 45 121Z" fill="var(--shell)" stroke="none"/>
      <path d="M6 119V18Q6 4 18 4H98" opacity=".42" stroke="white" stroke-width="2.5"/>
      <path d="M0 122V21Q0 0 17 0H100Q119 0 119 20V122Z" stroke="none" fill="url(#edge)"/>
      <rect x="18" y="21" width="86" height="43" rx="2" fill="#1f1e20"/>
      <rect x="21" y="25" width="80" height="35" fill="#f9f6e9" stroke="none"/>
      <path d="M26 30H54M26 34H44M84 32H94M26 54H94" stroke="#23221e" stroke-width="1"/>
      <text x="26" y="49" fill="#171619" stroke="none" font-size="12" font-weight="bold" class="display-on">LIBRARY</text>
      <text x="26" y="49" fill="#171619" stroke="none" font-size="12" font-weight="bold" class="display-off">SLEEP</text>
      <path d="M72 87H103M72 101H103" stroke-linecap="round" stroke-width="8"/>
      <path d="M72 86H103M72 100H103" stroke="var(--trim)" stroke-linecap="round" stroke-width="6"/>
      <path d="M72 85H103M72 99H103" stroke="white" opacity=".75"/>
      <path d="M8 122V159M111 122V159" opacity=".45"/>
      <circle cx="6" cy="139" r="1.6"/><circle cx="113" cy="139" r="1.6"/>
    </g>
    <path d="M147 114Q147 98 134 93L169 76Q183 82 183 98V254Q183 259 177 261L147 276Z" fill="url(#shade)" opacity=".53" stroke="none"/>
    <path d="M149 229L183 212M149 266L183 249"/>
    <path d="M149 266L183 249V254Q183 259 177 261L145 276Q149 274 149 266" fill="var(--shell)"/>
    <path d="M176 216V253M157 225V262" opacity=".6"/>
    <path d="M59 53v10c0 6 20 6 20 0V53" fill="var(--paper)"/>
    <path d="M61 45L63 8C63 4 75 4 75 8L77 45L79 48V54C79 60 59 60 59 54V48Z" fill="#27262a"/>
    <path d="M65 10L64 43M63 48V53" stroke="#fff" opacity=".35"/>
  </g>
</svg>`;

const laptop = `<svg class="drawing" viewBox="0 0 246 164" aria-hidden="true">
  <path d="M9 131L83 160L238 120L160 84Z" fill="url(#shade)" stroke="none" opacity=".55"/>
  <g stroke-width="1.5">
    <path d="M73 94L84 7Q85 2 90 3L230 34Q235 35 234 41L221 123Z" fill="var(--paper)"/>
    <g transform="matrix(1 .22 -.14 1 84 7)">
      <rect width="148" height="87" rx="4" fill="var(--panel)"/>
      <rect x="5" y="5" width="138" height="77" fill="var(--paper)"/>
      <g class="display-on">
        <path d="M5 14H143M12 10H17M20 10H23M41 14V82M12 23H34M12 29H27M12 35H30M12 41H32M48 49H85M48 54H79M48 59H85M48 64H76M48 69H70" stroke-width="1"/>
        <path d="M48 25H81M48 33H68" stroke-width="4"/>
        <g transform="translate(111 49)"><circle r="21"/><circle r="13"/><circle r="6"/>
          ${Array.from({length: 12}, (_, i) => `<path d="M0 -13L9 -19" transform="rotate(${i*30})"/>`).join('')}
        </g>
      </g>
    </g>
    <path d="M5 121L72 90L221 123V129L154 158Q150 160 144 159L9 128Q5 127 5 121Z" fill="var(--paper)"/>
    <path d="M5 121L149 154L221 123M149 154V159"/>
  </g>
  <g transform="matrix(1 .225 -1 .45 73 95)">
    <rect width="129" height="33" rx="2" fill="var(--panel)"/>
    <path d="M0 8H129M0 16H129M0 24H129M38 39H90V55H38Z"/>
    ${Array.from({length: 12}, (_, i) => `<path d="M${9+i*10} 0v8h3v8h-6v8${i<3 || i>8?'v9':''}"/>`).join('')}
  </g>
</svg>`;

const reader = `<svg class="drawing" viewBox="0 0 180 150" aria-hidden="true">
  <path d="M3 106L65 146L176 49L116 15Z" fill="url(#shade)" stroke="none"/>
  <g transform="matrix(.81 .49 -.73 .63 102 3)">
    <rect y="5" width="89" height="128" rx="9" fill="var(--panel)" stroke-width="2"/>
    <rect width="89" height="128" rx="9" fill="var(--paper)" stroke-width="2"/>
    <rect x="7" y="8" width="75" height="104" rx="1" fill="var(--panel)" stroke-width="1.4"/>
    <path d="M36 120H53M14 19H62M14 26H35" stroke-width="3"/>
    <path d="M13 35H75M13 40H72M13 45H75M13 50H42M13 56H75M13 61H73M13 66H61M13 75H75M13 80H74M13 85H59M13 90H72M13 95H63"/>
    <path d="M64 8V29L68 24L72 29V8Z" fill="var(--accent)" stroke="none"/>
  </g>
</svg>`;

// The reader already has a copy. Only the browser depends on an awake host.
export function access(internet, awake) {
  return { updates: internet && awake, browser: awake };
}

function wires(compact) {
  const [wide, tall, hubX, hubY, rx, ry] = compact ? [360, 422, 253, 146, 111, 64] : [1200, 444, 574, 246, 317, 128];
  const uplink = compact ? 'M75 106H247' : 'M144 193H564';
  const wifi = compact ? 'M253 146C253 253 88 170 88 299' : 'M570 193C804 193 722 81 1016 81';
  const copy = compact ? 'M253 146C253 242 271 196 271 313' : 'M570 193C804 193 722 321 1016 321';
  return `<svg class="routes ${compact?'narrow':'wide'}" viewBox="0 0 ${wide} ${tall}" fill="none" aria-hidden="true">
    <g class="coverage" transform="translate(${hubX} ${hubY})" stroke="var(--accent)">
      ${[1,.85,.7,.55,.4].map((s,i)=>`<ellipse rx="${s*rx}" ry="${s*ry}" opacity="${.17+.055*i}" stroke-width=".85"/>`).join('')}
    </g>
    <path class="trail" d="${uplink} ${wifi}"/>
    <path class="uplink" d="${uplink}"/>
    <path class="uplink flow" d="${uplink}"/>
    <path class="wifi" d="${wifi}"/>
    <path class="wifi flow" d="${wifi}"/>
    <path class="copy" d="${copy}"/>
  </svg>`;
}

export function network(root) {
  root.replaceChildren(document.createRange().createContextualFragment(`<div class="network">
    <header>
      <h2>The internet is <em>one</em> way to get things.</h2>
      <p>Omnipotent is designed to serve a library over local Wi-Fi. Cut the internet link in this model, then try the laptop.</p>
    </header>
    <div class="map" role="group" aria-label="Library access model">
      ${wires(false)}${wires(true)}
      <button class="earth" role="switch" aria-label="Internet link">
        ${earth()}<span>Internet <i></i><b></b></span>
      </button>
      <button class="machine" role="switch" aria-label="Omnipotent awake">
        ${machine}<span>Omnipotent <i></i><b></b></span>
      </button>
      <button class="browser">${laptop}<span>Browse on laptop ↓</span></button>
      <button class="reader">${reader}<span>Open on reader ↓</span></button>
    </div>
    <div class="result" role="status"><strong></strong><p></p></div>
  </div>`));
  const get = selector => root.querySelector(selector);
  let online = true, awake = true;
  function show(title, note, selected) {
    for (const action of root.querySelectorAll('.browser,.reader')) {
      action.classList.toggle('reading', action === selected);
    }
    get('.result strong').textContent = title;
    get('.result p').textContent = note;
  }
  function update() {
    const {updates, browser} = access(online, awake);
    get('.map').classList.toggle('offline', !updates);
    get('.map').classList.toggle('asleep', !browser);
    get('.earth').setAttribute('aria-checked', online);
    get('.earth b').textContent = online ? 'On' : 'Off';
    get('.machine').setAttribute('aria-checked', awake);
    get('.machine b').textContent = awake ? 'Awake' : 'Asleep';
    if (!awake) show('Library asleep', 'Local Wi-Fi is off. Open the reader to see what you kept.');
    else if (online) show('Internet + local Wi-Fi', 'New editions can come from a publisher. The laptop reads from the copy on Omnipotent.');
    else show('Local Wi-Fi only', 'No publisher updates. The laptop can still open the manual on Omnipotent.');
  }
  get('.earth').onclick = () => { online = !online; update(); };
  get('.machine').onclick = () => { awake = !awake; update(); };
  get('.browser').onclick = () => {
    if (access(online, awake).browser) show('Laptop · Local Wi-Fi', `Wheel care / 02 · ${notes[1].check}`, get('.browser'));
    else show('Laptop · No local Wi-Fi', 'Wake Omnipotent to browse the library, or open the saved copy on the reader.', get('.browser'));
  };
  get('.reader').onclick = () => show('Reader · Saved copy', `Wheel care / 01 · ${notes[0].check}`, get('.reader'));
  update();
}
