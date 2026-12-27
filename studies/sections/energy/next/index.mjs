import {cartridgeAssumption, cartridgeWh, profile, targetDays} from '../power.mjs';
import {angle, bounds, close, day, dialMinute, editTime, move, turn} from './schedule.mjs';

const pad = n => String(n).padStart(2, '0');
const exact = time => `${pad(Math.floor(time / 60))}:${pad(time % 60)}`;
const label = time => `${Math.floor(time / 60) % 12 || 12}${time % 60 ? ':' + pad(time % 60) : ''} ${time < 720 ? 'am' : 'pm'}`;
const title = state => state.duration === day ? 'Open 24 hours' : `Open ${label(state.wake)} to ${label(close(state))}`;
const point = (time, r) => `${-Math.cos(angle(time)) * r} ${-Math.sin(angle(time)) * r}`;

// Two half arcs let even a completely full day keep the same drag target.
function arc(start, duration) {
  const at = t => point(start + t, 211);
  return `M${at(0)} A211 211 0 0 1 ${at(duration / 2)} A211 211 0 0 1 ${at(duration)}`;
}

function dial() {
  const minutes = Array.from({length: 11}, (_, i) => {
    const time = 540 + 5 * (i + 1);
    return `M${point(time, 244)}L${point(time, i === 5 ? 254 : 249)}`;
  }).join('');
  const ticks = Array.from({length: 24}, (_, hour) => `<g transform="rotate(${hour * 15})">
    <path d="M-244 0h-17" stroke-width="1.7"/>
    <path d="${minutes}"/>
    <text transform="translate(-280 0) rotate(${-hour * 15})" dy=".34em">${pad((hour + 9) % 24)}</text>
  </g>`);
  return `<svg class="dial" role="group" aria-label="Daily schedule" viewBox="-300 -300 600 600" fill="none">
    <defs><pattern id="sleep" width="5" height="5" patternTransform="rotate(36)" patternUnits="userSpaceOnUse">
      <path d="M0 0v5" stroke="var(--muted)" stroke-width="1.5"/>
    </pattern></defs>
    <g aria-hidden="true" stroke="var(--ink)">
      <path class="sleep-band" stroke="url(#sleep)" stroke-width="50"/>
      <path class="open-band" stroke="var(--paint)" stroke-width="50"/>
      <path class="transfer-band" stroke-width="50"/>
      <path class="events" stroke-width="2"/>
      ${ticks.join('')}
      <path class="pointers" stroke-width="4"/>
      <path class="arc-focus" stroke-width="4" stroke-dasharray="6 4"/>
    </g>
    <path data-part="arc" role="slider" tabindex="0" aria-label="Shift opening hours" aria-describedby="dial-help"/>
  </svg>`;
}

const sun = `<circle r="4"/><path d="M0-7v-3M0 7v3M7 0h3M-7 0h-3M5-5l2-2M5 5l2 2M-5 5l-2 2M-5-5l-2-2"/>`;
const moon = `<path d="M1-8A8 8 0 1 0 8 2 7.5 7.5 0 0 1 1-8Z"/>`;
const icon = paths => `<svg viewBox="-12 -12 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">${paths}</svg>`;
function range(name, text) {
  return `<label class="setting ${name}">${text}<span aria-hidden="true"></span>
    <input name="${name}" type="range" min="0" max="60" step="1">
  </label>`;
}

export function mount(root, _v, lab) {
  root.classList.add('energy', 'day');
  root.replaceChildren(root.ownerDocument.createRange().createContextualFragment(`
    <header>
      <h2>Months. <span>Not hours.</span></h2>
      <p>Find what you need, take a copy and keep reading while Omnipotent sleeps. We’re designing for six months of standby on a single battery cartridge. See how long a charge might last with your daily routine.</p>
    </header>
    <figure>
      <div class="clock">
        ${dial()}
        <div class="knob" data-part="wake" role="slider" tabindex="0" aria-label="Wake time" aria-describedby="dial-help">${icon(sun)}</div>
        <div class="knob" data-part="sleep" role="slider" tabindex="0" aria-label="Sleep or switch-off time" aria-describedby="dial-help">${icon(moon)}</div>
        <div class="reading">
          <h3></h3>
          <div class="estimate-label"></div>
          <div class="estimate" role="status"></div>
          <div class="cost"></div>
        </div>
      </div>
      <figcaption>
        <div class="scale" aria-hidden="true">
          <div class="track"><i></i></div>
          <div class="marks"><span>0</span><span>6-month goal</span><span>12+ months</span></div>
        </div>
        <p class="balance"></p>
      </figcaption>
    </figure>
    <div class="controls">
      <div class="times">
        <label>${icon(sun)}Wake<input type="time" name="wake" required></label>
        <label>${icon(moon)}<span class="end-label"></span><input type="time" name="sleep" required></label>
      </div>
      <p class="note guidance">Drag a handle or move the whole arc. Match the times for 24 hours.</p>
      <p class="sr-only" id="dial-help">Use arrows for five minutes, Shift and arrows for one minute, or Page Up and Page Down for one hour. Minimum two hours. Matching times mean 24 hours.</p>
      <p class="note warning" role="status"></p>
      ${range('searches', 'Short searches')}
      ${range('minutes', 'File transfers')}
      <div class="switches">
        <label>When closed<select name="night"><option value="sleep">Deep sleep</option><option value="off">Off</option><option value="none" hidden>Open 24 h</option></select></label>
        <label>Cartridges<select name="batteries"><option value="0">0 · USB only</option><option value="1">1</option><option value="2">2</option></select></label>
      </div>
      <details>
        <summary>How we estimate battery life</summary>
        <p class="note">These are design assumptions, not measurements. Connected idle assumes ${profile.idleMA} mA in Wi-Fi station mode with modem sleep and automatic light sleep. This isn’t a prediction for hotspot use.</p>
        <dl class="ledger">
          <dt>Connected idle · ${profile.idleMA} mA</dt><dd data-load="idle"></dd>
          <dt>Search · ${profile.searchMA} mA for ${profile.seconds} s each</dt><dd data-load="search"></dd>
          <dt>Transfer · ${profile.transferMA} mA</dt><dd data-load="transfer"></dd>
          <dt>Closed · ${profile.sleepMA} mA asleep, 0 off</dt><dd data-load="night"></dd>
        </dl>
        <p class="note">Daily energy at 3.3 V. Search ticks and the solid transfer bar replace idle time. We model each cartridge with ${cartridgeAssumption}. We assume 80% is usable (${cartridgeWh.toFixed(2)} Wh) and exclude USB input and other loads.</p>
        <p class="note budget"></p>
      </details>
    </div>`));

  const find = selector => root.querySelector(selector);
  const clock = find('.clock');
  const arcHandle = find('[data-part=arc]');
  const parts = [...clock.querySelectorAll('[data-part]')];
  const fields = Object.fromEntries([...root.querySelectorAll('[name]')].map(input => [input.name, input]));
  const warning = find('.warning');

  function draw(state) {
    const {wake, duration, minutes, searches} = state;
    const end = close(state);
    const open = arc(wake, duration);
    find('.open-band').setAttribute('d', open);
    find('.arc-focus').setAttribute('d', open);
    arcHandle.setAttribute('d', open);
    find('.sleep-band').setAttribute('d', state.night === 'sleep' && duration < day ? arc(end, day - duration) : '');
    const transfer = wake + (duration - minutes) / 2;
    find('.transfer-band').setAttribute('d', minutes ? arc(transfer, minutes) : '');
    const ticks = Array.from({length: searches}, (_, i) => {
      const t = wake + (i + .5) * (duration - minutes) / searches;
      const time = t < transfer ? t : t + minutes;
      return `M${point(time, 171)}L${point(time, 197)}`;
    });
    find('.events').setAttribute('d', ticks.join(''));
    find('.pointers').setAttribute('d', [wake, end].map(t => `M${point(t, 180)}L${point(t, 252)}`).join(''));
    // Fan the grips apart at the two limits. The index lines stay on the exact minute.
    const halfChord = Math.sin(duration * Math.PI / day) * 211 / 6;
    clock.style.setProperty('--half-chord', `${halfChord}cqw`);
    clock.classList.toggle('long', duration > day / 2);
    const hours = duration === day ? `24 hours starting at ${label(wake)}` : title(state);
    for (const el of parts) {
      const part = el.dataset.part;
      const time = part === 'sleep' ? end : wake;
      const {min, now, max} = bounds(state, part);
      el.setAttribute('aria-valuemin', min);
      el.setAttribute('aria-valuenow', now);
      el.setAttribute('aria-valuemax', max);
      el.setAttribute('aria-valuetext', part === 'arc' ? hours : label(time));
      if (part !== 'arc') {
        el.style.setProperty('--angle', `${angle(time)}rad`);
        if (fields[part].value !== exact(time)) fields[part].value = exact(time);
      }
    }
    find('h3').textContent = title(state);
  }

  function report() {
    const {days, total, remaining, budget, mWh} = lab.estimate();
    const usb = days === null;
    find('.estimate-label').textContent = usb ? 'Power source' : 'Estimated runtime';
    const runtime = usb ? 'USB only' : `${days} days`;
    if (find('.estimate').textContent !== runtime) find('.estimate').textContent = runtime;
    find('.cost').textContent = `${total.toFixed(1)} mWh / day`;
    find('.scale').hidden = usb;
    if (!usb) find('.track').style.setProperty('--progress', `${Math.min(100, 50 * days / targetDays)}%`);
    const difference = usb ? null : Math.abs(remaining);
    find('.balance').textContent = usb ? 'Add a cartridge to estimate battery life.'
      : `${difference < .05 ? '<0.1' : difference.toFixed(1)} mWh ${remaining < 0 ? 'over budget' : 'to spare'} per day`;
    find('.budget').textContent = usb ? 'USB alone gives no battery runtime to estimate.'
      : `To last ${targetDays} days, your daily budget is ${budget.toFixed(1)} mWh. We divide usable energy by daily use to estimate full days on battery alone.`;
    for (const row of root.querySelectorAll('[data-load]')) row.textContent = `${mWh[row.dataset.load].toFixed(2)} mWh`;
  }

  let previous;
  lab.watch(state => {
    if (previous && ['wake','duration','searches','minutes','night','batteries'].every(k => previous[k] === state[k])) return;
    previous = state;
    draw(state);
    report();
    for (const name of ['searches', 'minutes']) {
      fields[name].value = state[name];
      updateRange(fields[name]);
    }
    find('.end-label').textContent = state.night === 'off' ? 'Off' : 'Sleep';
    fields.batteries.value = state.batteries;
    fields.night.disabled = state.duration === day;
    fields.night.value = fields.night.disabled ? 'none' : state.night;
  });

  // Preview each turn locally. Publishing the shared state also rewrites the URL.
  let pending, timer;
  function publish() {
    clearTimeout(timer);
    timer = null;
    const patch = pending;
    pending = null;
    if (patch && Object.keys(patch).some(k => patch[k] !== lab.state[k])) lab.set(patch);
  }
  function queue(patch) {
    pending = {...pending, ...patch};
    timer ??= setTimeout(publish, 250);
  }
  function updateRange(input) {
    const text = input.name === 'minutes' ? `${input.value} min` : input.value;
    input.previousElementSibling.textContent = `${text} / day`;
    input.setAttribute('aria-valuetext', `${text} per day`);
    input.style.setProperty('--progress', `${100 * input.valueAsNumber / input.max}%`);
  }
  for (const name of ['searches', 'minutes']) {
    const input = fields[name];
    input.oninput = () => {
      updateRange(input);
      queue({[name]: input.valueAsNumber});
    };
    input.onchange = publish;
  }
  fields.night.onchange = () => lab.set({night: fields.night.value});
  fields.batteries.onchange = () => lab.set({batteries: +fields.batteries.value});
  for (const part of ['wake','sleep']) {
    const input = fields[part];
    input.onchange = () => {
      const time = input.valueAsNumber / 60000;
      if (!Number.isInteger(time)) return;
      const next = editTime(lab.state, part, time);
      const result = part === 'wake' ? next.wake : close(next);
      warning.textContent = result === time ? '' : 'The shortest opening time is two hours.';
      input.value = exact(result);
      lab.set(next);
    };
    input.onblur = () => {
      if (!input.value) input.value = exact(part === 'wake' ? lab.state.wake : close(lab.state));
    };
  }
  let drag;
  function position(e) {
    const rect = clock.getBoundingClientRect();
    return dialMinute(e.clientX - rect.x - rect.width / 2, e.clientY - rect.y - rect.height / 2);
  }
  for (const el of parts) {
    const part = el.dataset.part;
    el.onkeydown = e => {
      if (drag || e.altKey || e.metaKey || e.ctrlKey) return;
      const {min, max, now} = bounds(lab.state, part);
      const step = e.shiftKey ? 1 : 5;
      const delta = {ArrowLeft: -step, ArrowDown: -step, ArrowRight: step, ArrowUp: step,
        PageDown: -60, PageUp: 60, Home: min - now, End: max - now}[e.key];
      if (delta === undefined) return;
      e.preventDefault();
      warning.textContent = '';
      lab.set(move(lab.state, part, delta));
    };
    el.onpointerdown = e => {
      if (!e.isPrimary || e.button || drag) return;
      el.setPointerCapture(e.pointerId);
      warning.textContent = '';
      drag = {id: e.pointerId, last: position(e), delta: 0, start: lab.state};
    };
    el.onpointermove = e => {
      if (drag?.id !== e.pointerId) return;
      const current = position(e);
      drag.delta += turn(drag.last, current);
      drag.last = current;
      const next = move(drag.start, part, 5 * Math.round(drag.delta / 5));
      const last = pending ?? lab.state;
      if (next.wake === last.wake && next.duration === last.duration) return;
      draw({...lab.state, ...next});
      queue(next);
    };
    el.onlostpointercapture = el.onpointerup = el.onpointercancel = e => {
      if (drag?.id !== e.pointerId) return;
      drag = null;
      publish();
    };
  }
}
