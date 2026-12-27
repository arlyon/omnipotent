const root = document.documentElement;
const reduced = matchMedia('(prefers-reduced-motion: reduce)');
const strip = document.querySelector('.finish');
const swatches = finishes.map((name, i) => {
  const key = document.createElement('button');
  key.type = 'button';
  key.className = 'key';
  key.setAttribute('role', 'radio');
  const cap = document.getElementById('keycap').content.firstElementChild.cloneNode(true);
  cap.dataset.finish = name;
  key.append(cap, name);
  key.addEventListener('click', () => choose(i));
  strip.append(key);
  return key;
});

// Resolve each paint once through the browser's colour conversion. Interpolating
// these channels keeps lightness perceptual, including during rapid reversals.
const paints = ['primary', 'secondary', 'paper', 'ink', 'accent', 'line', 'plate', 'pine', 'leaf',
  'river', 'cord', 'metal', 'shadow-tone', 'signal', 'route', 'cloud', 'starlight', 'window'];
const sample = document.createElement('span');
document.body.append(sample);
const palettes = swatches.map(key => {
  const css = getComputedStyle(key.querySelector('svg'));
  return Object.fromEntries(paints.map(name => {
    sample.style.color = `color-mix(in oklab, ${css.getPropertyValue('--' + name)} 100%, black)`;
    return [name, getComputedStyle(sample).color.slice(6, -1).split(' ').map(Number)];
  }));
});
sample.remove();

let selected = finishes.indexOf(root.dataset.finish);
let visible = palettes[selected];
let tween = 0;
function mix(a, b, t) {
  return Object.fromEntries(paints.map(name => [name,
    a[name].map((v, j) => v + (b[name][j] - v) * t)
  ]));
}

function paint(frame) {
  visible = frame;
  // Paper and ink reverse polarity on the way to Carbon. Keep the lettering
  // dark or light until the narrow crossover, even when holding a half-step.
  const lightness = frame.paper[0];
  const contrast = Math.min(1, Math.abs(lightness - frame.ink[0]) / .52);
  const opposite = 1 - Math.max(0, Math.min(1, (lightness - .53) / .08));
  for (const name of paints) {
    const [l, a, b] = frame[name];
    const strength = ['ink', 'accent', 'signal'].includes(name) ? contrast : 1;
    const value = l * strength + opposite * (1 - strength);
    root.style.setProperty('--' + name, `oklab(${value} ${a * strength} ${b * strength})`);
  }
}

function blend(target, duration, finish) {
  cancelAnimationFrame(tween);
  const from = visible;
  if (reduced.matches || from === target) return finish(target);
  const start = performance.now();
  function tick(now) {
    const t = Math.min(1, Math.max(0, (now - start) / duration));
    if (t === 1 || reduced.matches) return finish(target);
    paint(mix(from, target, 1 - (1 - t) ** 3));
    tween = requestAnimationFrame(tick);
  }
  tween = requestAnimationFrame(tick);
}

function mark(i) {
  swatches.forEach((key, j) => {
    key.setAttribute('aria-checked', i === j);
    key.tabIndex = i === j ? 0 : -1;
  });
}

function choose(i) {
  selected = i;
  mark(i);
  for (const link of document.querySelectorAll('[data-mode]')) {
    link.href = `/build/${link.dataset.mode==='device'?'device/':''}#mode=${link.dataset.mode}&colour=${finishes[i]}&case=1`;
  }
  blend(palettes[i], 450, target => {
    visible = target;
    root.dataset.finish = finishes[i];
    paints.forEach(name => root.style.removeProperty('--' + name));
    document.querySelector('meta[name=theme-color]').content = getComputedStyle(root).getPropertyValue('--paper');
    try { localStorage.setItem('omnipotent.finish', finishes[i]); } catch {}
  });
}
choose(selected);
strip.addEventListener('keydown', event => {
  const last = finishes.length - 1;
  const i = { ArrowLeft: selected - 1, ArrowUp: selected - 1, ArrowRight: selected + 1,
    ArrowDown: selected + 1, Home: 0, End: last }[event.key];
  if (i === undefined) return;
  event.preventDefault();
  choose((i + finishes.length) % finishes.length);
  swatches[selected].focus({ preventScroll: true });
});

// Capture only a real drag so taps and assistive clicks stay native buttons.
let scrub;
strip.addEventListener('pointerdown', event => {
  if (!event.isPrimary || event.button !== 0) return;
  const centers = swatches.map(key => {
    const { left, width } = key.getBoundingClientRect();
    return left + width / 2;
  });
  scrub = { id: event.pointerId, x: event.clientX, centers };
});
strip.addEventListener('pointermove', event => {
  if (event.pointerId !== scrub?.id) return;
  if (!scrub.dragging && Math.abs(event.clientX - scrub.x) < 4) return;
  if (!scrub.dragging) {
    strip.setPointerCapture(event.pointerId);
    scrub.dragStart = performance.now();
    scrub.dragging = true;
  }
  const { centers } = scrub;
  const at = (event.clientX - centers[0]) / (centers[1] - centers[0]);
  const x = Math.max(0, Math.min(centers.length - 1, at));
  const i = Math.floor(x);
  const frame = mix(palettes[i], palettes[Math.ceil(x)], x - i);
  cancelAnimationFrame(tween);
  const progress = Math.min(1, (performance.now() - scrub.dragStart) / 100);
  paint(reduced.matches || progress === 1 ? frame : mix(visible, frame, progress));
  if (!reduced.matches && progress < 1) blend(frame, 100 * (1 - progress), paint);
  scrub.target = Math.round(x);
  mark(scrub.target);
});
window.addEventListener('pointerup', event => {
  if (event.pointerId !== scrub?.id) return;
  if (scrub.dragging) {
    choose(scrub.target);
    swatches[selected].focus({ preventScroll: true });
  }
  scrub = null;
});
window.addEventListener('pointercancel', event => {
  if (event.pointerId !== scrub?.id) return;
  if (scrub.dragging) choose(selected);
  scrub = null;
});

const toggle = document.querySelector('.toggle');
const plug = document.getElementById('connector');
const grab = document.getElementById('grab');
const wire = document.getElementById('wire');
const network = document.querySelector('.network');
const feedback = document.querySelector('.feedback');
const connection = document.querySelector('.connection');
let travel = 0;
let unplugged;
let pull;
let snap = 0;
function moveCable(t) {
  travel = t;
  const dx = -83 * t;
  const dy = 40 * t;
  plug.setAttribute('transform', `translate(${205 + dx} ${280 + dy})`);
  wire.setAttribute('d', `M${154 + dx} ${312 + dy} C${98 + dx} ${333 + dy} ${78 + dx / 2} 295 ${101 + dx / 2} 274 S79 207 29 237 S-12 288-160 269L-630 220`);
  const out = t > .27;
  if (out === unplugged) return;
  unplugged = out;
  document.body.classList.toggle('offline', out);
  toggle.querySelector('span').textContent = out ? 'Plug back in' : 'Unplug internet';
  feedback.textContent = out ? 'Internet unplugged. Local Wi‑Fi is still on. Try the field guide.' : 'Drag the plug out of the router. Can you still read?';
  connection.textContent = out ? 'Local Wi-Fi · No internet' : 'Reading over local Wi-Fi';
}
function settle(out) {
  cancelAnimationFrame(snap);
  const start = performance.now();
  const from = travel;
  function tick(now) {
    const t = reduced.matches ? 1 : Math.min(1, Math.max(0, (now - start) / 260));
    moveCable(from + (Number(out) - from) * (1 - (1 - t) ** 3));
    if (t < 1) snap = requestAnimationFrame(tick);
  }
  snap = requestAnimationFrame(tick);
}
moveCable(0);
toggle.addEventListener('click', () => settle(!unplugged));
// Some touch browsers disregard touch-action on individual SVG shapes.
grab.addEventListener('touchstart', event => event.preventDefault(), { passive: false });
grab.addEventListener('pointerdown', event => {
  if (!event.isPrimary || event.button !== 0) return;
  cancelAnimationFrame(snap);
  grab.setPointerCapture(event.pointerId);
  pull = { id: event.pointerId, x: event.clientX, y: event.clientY, start: travel, out: unplugged, scale: network.getScreenCTM().a };
});
grab.addEventListener('pointermove', event => {
  if (event.pointerId !== pull?.id) return;
  const x = event.clientX - pull.x;
  const y = event.clientY - pull.y;
  if (Math.hypot(x, y) < 4 && !pull.dragging) return;
  pull.dragging = true;
  moveCable(Math.max(0, Math.min(1, pull.start + (-83 * x + 40 * y) / (8489 * pull.scale))));
});
grab.addEventListener('pointerup', event => {
  if (event.pointerId !== pull?.id) return;
  settle(pull.dragging ? travel > .5 : !pull.out);
  pull = null;
});
grab.addEventListener('pointercancel', event => {
  if (event.pointerId !== pull?.id) return;
  settle(pull.out);
  pull = null;
});

const guide = document.querySelector('dialog');
const needles = document.getElementById('needles');
const route = document.getElementById('route');
const next = document.querySelector('.next');
function read(map) {
  needles.hidden = map;
  route.hidden = !map;
  guide.setAttribute('aria-labelledby', map ? 'map-title' : 'guide-title');
  next.textContent = map ? '← Field guide' : 'Trail map →';
  if (!guide.open) guide.showModal();
  guide.scrollTop = 0;
}
next.addEventListener('click', () => read(route.hidden));
document.querySelector('.open-map').addEventListener('click', () => read(true));
for (const target of document.querySelectorAll('.open-guide,.read')) {
  target.addEventListener('click', () => read(false));
}
document.querySelector('.close').addEventListener('click', () => guide.close());
guide.addEventListener('click', event => {
  if (event.target === guide) guide.close();
});
for (const control of document.querySelectorAll('.callout,.controls')) control.hidden = false;
