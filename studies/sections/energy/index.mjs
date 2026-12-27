import {targetDays, months, calendarAt, dailyPower, cartridgeAssumption, cartridgeWh} from './power.mjs';

export async function mount(root, v, lab) {
  root.classList.add('energy', {a: 'almanac', b: 'day', c: 'takeaway'}[v]);
  if (v === 'a') calendar(root);
  if (v === 'b') schedule(root, lab);
  if (v === 'c') {
    const {takeaway} = await import('./takeaway.mjs');
    await takeaway(root);
  }
}

const pad = n => String(n).padStart(2, '0');
function calendar(root) {
  const end = targetDays * 24;
  root.replaceChildren(document.createRange().createContextualFragment(`
    <header>
      <h2>Months. <span>Not hours.</span></h2>
      <p>From one April to the next on one cartridge. That’s our standby goal for Omnipotent, not a measured runtime.</p>
    </header>
    <div class="sheet" aria-hidden="true">
      <div class="month dates"><span></span>${Array.from({length:31}, (_, i) => `<span>${pad(i + 1)}</span>`).join('')}</div>
      ${months.map(([name, length]) => `<div class="month"><span>${name.slice(0, 3)}<span>${name.slice(3)}</span></span>${'<i></i>'.repeat(length)}</div>`).join('')}
    </div>
    <div class="compare">
      <button class="example" type="button" aria-label="Show the end of a hypothetical 10-hour battery"><i></i><span>10 hours<small>Hypothetical battery</small></span></button>
      <div class="scrub">
        <input type="range" aria-label="Time since April 1 at midnight" min="0" max="${end}" value="${end}">
        <output></output>
      </div>
      <button class="goal" type="button" aria-label="Show the one-year standby goal"><i></i><span>${targetDays} days<small>Standby goal</small></span></button>
    </div>
    <p class="note">Pick a day or drag the timeline. The ten-hour example shows elapsed time, not relative efficiency.</p>`));
  const input = root.querySelector('input');
  const sheet = root.querySelector('.sheet');
  const days = [...sheet.querySelectorAll('i')];
  const output = root.querySelector('output');
  function scrub(hours) {
    input.value = hours;
    input.style.setProperty('--progress', `${100 * hours / end}%`);
    const date = calendarAt(hours);
    input.setAttribute('aria-valuetext', `${date}, ${hours} hours elapsed`);
    output.textContent = `${date}  /  ${hours.toLocaleString('en-US')} h`;
    days.forEach((el, i) => {
      const fraction = hours / 24 - i;
      el.className = fraction >= 1 ? 'elapsed' : fraction < 0 ? '' : 'cursor';
      if (el.className === 'cursor') el.style.setProperty('--angle', `${fraction * 360}deg`);
    });
    days[0].style.setProperty('--example', `${15 * Math.min(10, hours)}deg`);
  }
  input.oninput = () => scrub(input.valueAsNumber);
  root.querySelector('.example').onclick = () => scrub(10);
  root.querySelector('.goal').onclick = () => scrub(end);
  function pick(e) {
    const tree = root.getRootNode();
    const day = tree.elementFromPoint(e.clientX, e.clientY);
    const i = days.indexOf(day);
    if (i !== -1) scrub(i === 0 ? 10 : i * 24 + 12);
  }
  sheet.onpointerdown = e => {
    if (!e.isPrimary || e.button || !days.includes(e.target)) return;
    sheet.setPointerCapture(e.pointerId);
    pick(e);
  };
  sheet.onpointermove = e => { if (sheet.hasPointerCapture(e.pointerId)) pick(e); };
  scrub(end);
}

// Nine o’clock sits on the left. Half a turn is the twelve-hour service window.
function clockFace() {
  const ticks = Array.from({length: 288}, (_, i) => {
    const hour = i / 12;
    const label = (hour + 9) % 24;
    const angle = hour * 15;
    const length = i % 12 === 0 ? 17 : i % 6 === 0 ? 10 : 5;
    return `<g transform="rotate(${angle})">
      <path d="M-244 0h-${length}" stroke-width="${i % 12 === 0 ? 1.7 : 1}"/>
      ${Number.isInteger(hour) ? `<text transform="translate(-280 0) rotate(${-angle})" dy=".34em">${pad(label)}</text>` : ''}
    </g>`;
  });
  return `<svg class="dial" viewBox="-300 -300 600 600" aria-hidden="true">
    <defs>
      <pattern id="sleep" width="5" height="5" patternTransform="rotate(36)" patternUnits="userSpaceOnUse">
        <path d="M0 0v5" stroke="var(--muted)" stroke-width="1.5"/>
      </pattern>
    </defs>
    <g fill="none">
      <path d="M-211 0a211 211 0 0 1 422 0" stroke="var(--paint)" stroke-width="50"/>
      <path class="sleep-band" d="M-211 0a211 211 0 0 0 422 0" stroke="url(#sleep)" stroke-width="50"/>
      <path class="transfer-band" d="M-211 0a211 211 0 0 1 422 0" pathLength="720" stroke="var(--ink)" stroke-width="50"/>
      <path class="events" stroke="var(--ink)" stroke-width="2"/>
      <g stroke="var(--ink)">${ticks.join('')}</g>
      <g class="sun" stroke="currentColor" stroke-width="2" transform="translate(0 -118)">
        <circle r="10"/>${Array.from({length: 12}, (_, i) => `<path transform="rotate(${30 * i})" d="M0 -15v-6"/>`).join('')}
      </g>
      <path stroke="currentColor" stroke-width="2" d="M2 105a15 15 0 1 0 12 21 15 15 0 0 1 -12 -21Z"/>
    </g>
  </svg>`;
}

function slider(name, label, value, min, max, step, units) {
  return `<label class="setting ${name}">${label}<span aria-hidden="true"></span>
    <input name="${name}" type="range" min="${min}" max="${max}" step="${step}" value="${value}" aria-label="${label}" data-units="${units}">
  </label>`;
}

function schedule(root, lab) {
  root.replaceChildren(document.createRange().createContextualFragment(`
    <header>
      <h2>Open from 9 to 9.</h2>
      <p>Try a day of searches and file transfers. In this model, Omnipotent stays connected to a router between visits and goes quiet at night.</p>
    </header>
    <figure>
      <div class="clock">
        ${clockFace()}
        <div class="reading" aria-live="polite" aria-atomic="true">
          <div class="estimate-label">Estimated runtime</div>
          <div class="estimate"></div>
          <div class="cost"></div>
        </div>
      </div>
      <figcaption>
        <div class="balance"></div>
        <p class="note capacity"></p>
      </figcaption>
    </figure>
    <div class="controls">
      ${slider('idleMA', 'Connected idle', 2.5, 2, 3.5, .1, 'mA')}
      ${slider('searches', 'Short searches', 24, 0, 60, 1, 'per day')}
      ${slider('minutes', 'File transfers', 2, 0, 60, 1, 'min')}
      <div class="switches">
        <label>Overnight<select name="nightMA"><option value="0.05">Deep sleep</option><option value="0">Off</option></select></label>
        <label>Cartridges<select name="batteries"><option value="0">0 · USB</option><option value="1">1</option><option value="2">2</option></select></label>
      </div>
      <p class="note">Estimates, not measurements. Idle assumes 2–3.5 mA at 3.3 V in Wi-Fi station mode with modem sleep and automatic light sleep. This doesn’t predict hotspot use.</p>
      <details>
        <summary>Active power and calculations</summary>
        <div class="options">
          ${slider('seconds', 'Time per search', 5, 1, 30, 1, 'sec')}
          ${slider('searchMA', 'Search current', 120, 40, 400, 5, 'mA')}
          ${slider('transferMA', 'Transfer current', 220, 40, 500, 5, 'mA')}
        </div>
        <p class="note">All loads use 3.3 V. From 09:00 to 21:00, inner ticks mark searches and the solid bar marks a bulk transfer centred on 15:00. Both replace idle time. Overnight, deep sleep assumes 0.05 mA and off assumes zero.</p>
        <dl class="ledger">${['Connected idle', 'Searches', 'Transfers', 'Overnight'].map(name => `<dt>${name}</dt><dd></dd>`).join('')}</dl>
        <p class="note">Per cartridge we assume ${cartridgeAssumption}, 80% usable (${cartridgeWh.toFixed(2)} Wh). Divide usable energy by ${targetDays} days for the daily limit. No USB input or other loads included.</p>
      </details>
    </div>`));
  const select = selector => root.querySelector(selector);
  const ranges = [...root.querySelectorAll('input')];
  const batteries = select('[name=batteries]');
  const night = select('[name=nightMA]');
  function update() {
    const values = {batteries: lab.state.batteries, nightMA: +night.value};
    for (const input of ranges) {
      const n = input.valueAsNumber;
      values[input.name] = n;
      const value = `${input.value} ${input.dataset.units}`;
      input.setAttribute('aria-valuetext', value);
      input.previousElementSibling.textContent = value;
      input.style.setProperty('--progress', `${100 * (n - input.min) / (input.max - input.min)}%`);
    }
    const {mWh, total, days, remaining, budget} = dailyPower(values);
    const {searches, minutes} = values;
    const ticks = [];
    const before = Math.ceil(searches / 2);
    for (let i = 0; i < searches; i++) {
      const t = i < before ? (i + .5) / before : (i + .5 - before) / (searches - before);
      const theta = Math.PI * (t * (360 - minutes / 2) + (i < before ? 0 : 360 + minutes / 2)) / 720;
      const x = -Math.cos(theta), y = -Math.sin(theta);
      ticks.push(`M${x * 171} ${y * 171}L${x * 197} ${y * 197}`);
    }
    select('.events').setAttribute('d', ticks.join(''));
    select('.transfer-band').setAttribute('stroke-dasharray', `0 ${360 - minutes / 2} ${minutes} 720`);
    select('.sleep-band').setAttribute('opacity', values.nightMA ? '1' : '0');
    select('.estimate-label').textContent = days === null ? 'Power source' : 'Estimated runtime';
    select('.estimate').textContent = days === null ? 'USB only' : `${days} days`;
    select('.cost').textContent = `${total.toFixed(1)} mWh / day`;
    select('.balance').textContent = days === null ? 'No battery runtime to estimate'
      : `${Math.abs(remaining).toFixed(1)} mWh ${remaining < 0 ? 'over budget' : 'left'} per day`;
    select('.capacity').textContent = days === null ? 'Add a cartridge to compare with the one-year goal.'
      : `${targetDays}-day goal · ${budget.toFixed(1)} mWh/day${lab.state.usb ? ' · On battery alone' : ''}`;
    root.querySelectorAll('dd').forEach((node, i) => {
      node.textContent = `${Object.values(mWh)[i].toFixed(2)} mWh`;
    });
  }
  ranges.forEach(input => { input.oninput = update; });
  night.onchange = update;
  batteries.onchange = () => lab.set({batteries: +batteries.value});
  lab.watch(state => {
    batteries.value = state.batteries;
    update();
  });
}
