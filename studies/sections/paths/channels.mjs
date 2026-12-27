const channels = [
  {
    name: 'Wi-Fi', use: 'Local browsing', stage: 'HTTP prototype',
    description: 'Read a manual in a browser or save a file to a reader. The plan is to serve both over local Wi-Fi, even without internet access.',
    icon: '<path d="M3 14Q20 -1 37 14M8 20Q20 9 32 20M13 26Q20 19 27 26"/><circle cx="20" cy="32" r="1.5"/>'
  },
  {
    name: 'microSD', use: 'Whole collections', stage: 'Planned storage',
    description: 'Carry a prepared collection on a card. Loading it into Omnipotent would bring the files and their index along together, without a network.',
    icon: '<path d="M7 36V15L15 5H32V36ZM15 11V17M19 9V17M23 9V15M27 9V17"/>'
  },
  {
    name: 'Bluetooth LE', use: 'Setup and status', stage: 'Planned controls',
    description: 'Set up Omnipotent from a nearby phone or check its status while it’s awake. File browsing belongs on Wi-Fi.',
    icon: '<path d="M10 11L30 28L19 37V3L30 12L10 29"/>'
  },
  {
    name: 'LoRa', use: 'Small packets', stage: 'Under exploration',
    description: 'The external antenna is for a low-bandwidth radio. A short message could fit. A book or a web page would be a job for a different link.',
    icon: '<circle cx="20" cy="17" r="2"/><path d="M20 19V36M13 10Q6 17 13 24M27 10Q34 17 27 24M8 5Q-4 17 8 29M32 5Q44 17 32 29"/>'
  }
];

// One family of engraved curves per role. These are symbolic, not radio traces.
function ribbon(index) {
  const count = [31, 15, 13, 7][index];
  const end = 60 + 120*index;
  return Array.from({length: count}, (_, i) => {
    const s = 2*i/(count-1) - 1;
    const start = 180 + 40*index + 11*s;
    const bulge = [84, 36, 49, 29][index] * s;
    const twist = index === 1 ? -1 : 1;
    const d = `M0 ${start}C152 ${start} 158 ${end+bulge} 311 ${end+bulge*.4}S476 ${end+twist*bulge*.74} 610 ${end}`;
    const hit = s === 0 ? `<path d="${d}" stroke="transparent" stroke-width="42"/>` : '';
    return `${hit}<path d="${d}"/>`;
  }).join('');
}

function receiver() {
  return `<svg class="receiver" viewBox="0 0 240 480" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
    <defs>
      <pattern id="knurl" width="3" height="4" patternUnits="userSpaceOnUse"><path d="M1 0V4" stroke="currentColor"/></pattern>
      <pattern id="grain" width="5" height="5" patternUnits="userSpaceOnUse"><circle cx="2" cy="2" r=".95" stroke="none" fill="currentColor"/></pattern>
    </defs>
    <path d="M37 104V75L40 9Q40 5 44 5H54Q58 5 58 9L61 75V104ZM37 75H61M37 87H61M39 90H59M39 101H59"/>
    <path d="M43 10L41 73M55 10L57 73M58 10L60 73" opacity=".6"/>
    <path d="M36 75H62V87H36Z" fill="url(#knurl)"/>
    <path d="M3 368V141Q3 104 38 104H83Q94 104 102 108H202Q237 108 237 143V368ZM13 368V141Q13 112 38 112H202Q227 112 227 143V368"/>
    <path d="M8 363V139Q8 109 39 109M232 364V141Q232 120 216 115M17 363V141Q17 117 39 117H200Q223 117 223 141V363" opacity=".6"/>
    <path d="M142 118C108 171 182 189 179 226C175 279 27 294 89 367H17V142Q17 117 39 117Z" fill="url(#grain)" stroke="none" opacity=".7"/>
    <rect x="24" y="164" width="8" height="153" rx="4" fill="var(--ink)"/>
    <rect x="43" y="152" width="162" height="94" rx="4" fill="var(--ink)"/>
    <rect x="48" y="157" width="152" height="84" fill="var(--signal)" stroke="none"/>
    <g transform="translate(124 199) scale(1.55) translate(-20 -20)" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" stroke="var(--ink)">
      ${channels.map(c=>`<g class="glyph">${c.icon}</g>`).join('')}
    </g>
    ${[289,318].map(y=>`<g transform="translate(122 ${y})"><rect width="93" height="17" rx="8.5"/><rect x="3" y="3" width="87" height="11" rx="5.5" opacity=".6"/><path d="M11 12H81" opacity=".55"/></g>`).join('')}
    <path d="M10 368V455H230V368M17 368V455M25 368V455M215 368V455M223 368V455M31 368V455M209 368V455"/>
    <path d="M10 373H230M10 450H230M15 465H225" opacity=".55"/>
    <path d="M10 455H230V463Q230 471 222 471H18Q10 471 10 463Z"/>
    ${[16,224].map(x=>`<circle cx="${x}" cy="410" r="4" fill="var(--ink)"/><path d="M${x-2} 412l4 -4"/>`).join('')}
  </svg>`;
}

export function transports(root) {
  root.classList.add('transports');
  root.replaceChildren(document.createRange().createContextualFragment(`
    <h2>What travels where?</h2>
    <div class="channel-note" role="status"><div class="kicker"></div><p></p></div>
    <div class="switchboard">
      ${receiver()}
      <svg class="bands" viewBox="0 0 610 480" preserveAspectRatio="none" aria-hidden="true">
        ${channels.map((_,i)=>`<g>${ribbon(i)}</g>`).join('')}
      </svg>
      <div class="choices" role="group" aria-label="Explore a transport">
        ${channels.map((item,i)=>`<label>
          <input type="radio" name="transport" value="${i}" ${i===0?'checked':''}>
          <span>${item.name}</span><small>${item.use}</small>
        </label>`).join('')}
      </div>
    </div>`));
  const waves = root.querySelectorAll('.bands g');
  const symbols = root.querySelectorAll('.glyph');
  function choose(index) {
    const {name, stage, description} = channels[index];
    root.querySelector('.kicker').textContent = `${name} / ${stage}`;
    root.querySelector('.channel-note p').textContent = description;
    symbols.forEach((group, i) => group.classList.toggle('selected', index === i));
    waves.forEach((group, i) => group.classList.toggle('selected', index === i));
  }
  root.querySelectorAll('input').forEach((input, i) => {
    input.onchange = () => {
      root.querySelector('.bands').classList.add('moved');
      choose(i);
    };
    waves[i].onclick = () => input.click();
  });
  choose(0);
}
