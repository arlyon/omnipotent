import {cartridgeAssumption, endurance} from '../../energy/power.mjs';
import {enclosure, enclosureDefs} from '../../hardware/next/enclosure.mjs';

const piDrawing = `<svg viewBox="0 0 270 160" fill="var(--paper)" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" aria-hidden="true">
  <g transform="translate(11 10) rotate(-6 42 68)">
    <rect width="84" height="136" rx="12" fill="var(--trim)"/>
    <rect width="79" height="132" rx="10"/>
    <path d="M14 16h28" stroke-width="4" stroke-dasharray="4 3"/>
    <text x="12" y="115" font-size="14" fill="currentColor" stroke="none">74 Wh</text>
  </g>
  <path d="M59 145q0 11 14 11h62q14 0 14-13v-19" fill="none" stroke-width="4"/>
  <g transform="translate(112 29)">
    <rect width="135" height="95" rx="6" fill="var(--trim)"/>
    <rect x="5" y="6" width="97" height="12" rx="2"/>
    <path d="M9 10h90M9 14h90" stroke-dasharray="2 2" stroke-width="2"/>
    <rect x="36" y="32" width="33" height="33" rx="2" fill="var(--ink)"/>
    <path d="M5 31h21v26H5zM80 41h18v18H80zM27 87h20v12H27zM58 87h14v10H58zM80 87h14v10H80z"/>
    <path d="M111 5h29v24h-29zM111 35h29v24h-29zM107 65h33v26h-33z"/>
    <path d="M136 6v22m0 8v22m0 8v24M15 71h9m5 0h9m5 0h9"/>
    <circle cx="10" cy="84" r="3" fill="var(--accent)"/>
  </g>
</svg>`;

function lane(id, name, drawing) {
  return `<div class="lane ${id}">
    <div class="machine-art" aria-hidden="true">${drawing}</div>
    <h3>${name}</h3><div class="supply"></div>
    <div class="stored"></div><div class="charge" aria-hidden="true"><div></div></div>
    <div class="left"></div><div class="runtime"></div>
  </div>`;
}

export const raceMarkup = `<div class="race-track">
  <div class="race">
    <div class="race-title">Estimated time on battery <span>Elapsed: <b></b></span></div>
    <div class="lanes">
      ${lane('pi','Raspberry Pi 4B',piDrawing)}
      ${lane('omni','Omnipotent',enclosureDefs+enclosure('Library ready'))}
    </div>
    <div class="timeline"><button type="button">Replay</button>
      <input type="range" min="0" max="1000" value="0" aria-label="Elapsed time in the battery comparison">
    </div>
    <div class="assumption">The bars show usable joules left, assuming 80% of stored energy reaches each device. These are estimates for an always-on Pi and your schedule below, not measured runtimes. <span>Time speeds up after the Pi runs out.</span></div>
  </div>
</div>
<p class="method">The 3.7 V power bank supplies an estimated 3.06 joules per second at <a href="https://www.raspberrypi.com/documentation/computers/raspberry-pi.html#typical-power-requirements">Raspberry Pi’s Ethernet idle load</a> (5.1 V × 0.6 A). We model each cartridge with ${cartridgeAssumption}. We average your daily use over 24 hours, assuming Wi-Fi station mode, not hotspot operation.</p>`;

const joules = n => `${Math.round(n).toLocaleString('en-US')} J`;
function duration(seconds) {
  if (seconds >= 86400) {
    const days = Math.floor(seconds/86400);
    return `${days} ${days === 1 ? 'day' : 'days'}`;
  }
  const minutes = Math.round(seconds/60);
  return `${Math.floor(minutes/60)} h ${minutes%60} min`;
}

export function mountRace(root, lab) {
  const find = selector => root.querySelector(selector);
  const track = find('.race-track'), race = find('.race');
  const slider = find('.timeline input'), replay = find('.timeline button');
  const clock = find('.race-title b');
  let pi, device, frame, visible = false, manual = false;

  function prepare(selector, source, supply) {
    const lane = find(selector);
    lane.querySelector('.supply').textContent = supply;
    lane.querySelector('.stored').textContent = source ? `${joules(source.stored)} stored` : 'No battery';
    lane.querySelector('.runtime').textContent = source ? `Lasts ${duration(source.seconds)}` : 'USB power only';
    const left = lane.querySelector('.left'), bar = lane.querySelector('.charge div');
    const capacity = Math.max(pi.usable,device?.usable ?? 0);
    bar.parentElement.style.width = `${100*(source?.usable ?? 0)/capacity}%`;
    return seconds => {
      const empty = source && seconds >= source.seconds;
      const remaining = !source || empty ? 0 : source.usable - seconds*source.watts;
      lane.classList.toggle('empty-pack',!!empty);
      left.textContent = !source ? 'Plugged in' : empty ? '0 J · Empty' : `${joules(remaining)} left`;
      bar.style.transform = `scaleX(${source ? remaining/source.usable : 0})`;
    };
  }

  let drawPi, drawDevice;
  function draw(t) {
    // Reserve the first half for hours so a day is legible next to months.
    let seconds = pi.seconds*t;
    if (device) {
      seconds = t <= .5 ? pi.seconds*t*2 : device.seconds-(device.seconds-pi.seconds)*2*(1-t);
    }
    slider.value = Math.round(t*1000);
    clock.textContent = duration(seconds);
    slider.setAttribute('aria-valuetext',clock.textContent);
    drawPi(seconds);
    drawDevice(seconds);
  }
  function stop() {
    cancelAnimationFrame(frame);
    frame = null;
    replay.textContent = 'Replay';
  }
  replay.onclick = () => {
    manual = true;
    if (frame) return stop();
    const start = performance.now();
    replay.textContent = 'Pause';
    function tick(now) {
      const progress = Math.min(1,(now-start)/8000);
      draw(progress);
      if (progress < 1) frame = requestAnimationFrame(tick);
      else stop();
    }
    tick(start);
  };
  // A delayed intersection or scroll event must not overwrite a scrub or replay.
  slider.oninput = () => { manual = true; stop(); draw(slider.valueAsNumber/1000); };
  function scroll() {
    if (!visible || lab.reduced.matches || manual) return;
    const distance = track.offsetHeight-race.offsetHeight;
    if (!distance) return;
    const start = parseFloat(getComputedStyle(race).top);
    draw(Math.max(0,Math.min(1,(start-track.getBoundingClientRect().top)/distance)));
  }
  lab.watch(({batteries}) => {
    ({pi,device} = endurance(batteries,lab.estimate().total));
    find('.assumption span').hidden = !device;
    drawPi = prepare('.pi',pi,'20,000 mAh bank');
    drawDevice = prepare('.omni',device,batteries === 1 ? '1 cartridge' : `${batteries} cartridges`);
    draw(slider.valueAsNumber/1000);
  });
  function motion() {
    manual = false;
    stop();
    replay.hidden = lab.reduced.matches;
    if (lab.reduced.matches) draw(0);
    else scroll();
  }
  lab.reduced.addEventListener('change',motion);
  motion();
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    if (visible) scroll();
    else { manual = false; stop(); }
  }).observe(track);
  addEventListener('scroll',scroll,{passive:true});
  addEventListener('resize',scroll);
}
