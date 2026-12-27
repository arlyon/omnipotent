'use strict';

const root = document.documentElement;
const reduced = matchMedia('(prefers-reduced-motion: reduce)');
const $ = selector => document.querySelector(selector);
const key = 'omnipotent.finish';
const tokens = ['body', 'trim', 'stock', 'ink', 'muted', 'accent', 'inverse', 'shadow'];
const finishes = {
  Original:   ['#e13927', '#edece9', '#fbf2e7', '#41241e', '#704943', '#c52e1c', '#fff8ee', '#602216'],
  Expedition: ['#fac035', '#353437', '#ffefbf', '#372817', '#69502c', '#74400b', '#fff3cf', '#66340b'],
  Marine:     ['#1956bf', '#f3f0e8', '#f1f4f5', '#142f52', '#42597a', '#1956bf', '#fffdf2', '#12294b'],
  Alpine:     ['#f7f5ed', '#b3b1aa', '#fffef8', '#252d30', '#4f595c', '#485f6b', '#ffffff', '#4c4f4c'],
  Camo:       ['#656a46', '#e6cfaa', '#f0ead3', '#293423', '#555c3d', '#4d5c30', '#fff5d4', '#31341d'],
  Carbon:     ['#45444a', '#1b1d1e', '#1d1e23', '#f7f3e7', '#c8c4ba', '#ffbf6c', '#201d1a', '#000000'],
};
const names = Object.keys(finishes);
const last = names.length - 1;
const clamp = n => Math.min(last, Math.max(0, n));
const override = new URLSearchParams(location.search).get('colour');
let stored;
try { stored = localStorage.getItem(key); } catch { /* Private storage may be unavailable. */ }
let finish = names.includes(override) ? override : names.includes(stored) ? stored : 'Marine';
function paint(palette) {
  tokens.forEach((token, i) => root.style.setProperty('--' + token, palette[i]));
}
paint(finishes[finish]);

function bindFinishes() {
  const fan = $('.fan');
  const label = $('.finish-label strong');
  const links = document.querySelectorAll('a[href^="/workbench.html"]');
  const samples = $('.samples');
  const spread = 25;
  const tabs = names.map((name, i) => {
    const [body, trim] = finishes[name];
    const tab = document.createElement('span');
    tab.className = 'sample';
    tab.style.setProperty('--swatch', body);
    tab.style.setProperty('--angle', (i - last / 2) * spread + 'deg');
    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    const wave = document.createElementNS(svg.namespaceURI, 'path');
    svg.setAttribute('viewBox', '0 0 44 104');
    wave.setAttribute('d', 'M0 44C12 58 27 21 44 34V108H0Z');
    wave.setAttribute('fill', trim);
    svg.append(wave);
    tab.append(svg);
    samples.append(tab);
    return tab;
  });
  function moveTabs(position) {
    tabs.forEach((tab, i) => {
      const strength = Math.max(0, 1 - Math.abs(i - position));
      tab.style.setProperty('--pull', 1 + .13 * strength);
      tab.style.setProperty('--chosen', strength);
      tab.style.zIndex = Math.round(strength * 5);
    });
  }
  function nameFinish(index) {
    finish = names[index];
    label.textContent = finish;
    fan.setAttribute('aria-valuenow', index + 1);
    fan.setAttribute('aria-valuetext', finish);
    for (const link of links) {
      const href = link.getAttribute('href');
      link.setAttribute('href', href.replace(/colour=\w+/, `colour=${finish}`));
    }
  }
  function saveFinish() {
    try { localStorage.setItem(key, finish); } catch { /* Keep the choice in this tab. */ }
  }

  // Resolve color-mix at interruption so the next tween starts at the visible ink.
  const probe = document.createElement('span');
  fan.append(probe);
  function visibleColors() {
    return tokens.map(token => {
      probe.style.color = `var(--${token})`;
      return getComputedStyle(probe).color;
    });
  }
  function mix(a, b, ratio) {
    return a.map((from, i) => `color-mix(in oklab, ${from}, ${b[i]} ${ratio * 100}%)`);
  }
  let position = names.indexOf(finish);
  let frame;
  let pointer;
  moveTabs(position);
  nameFinish(position);
  if (names.includes(override)) saveFinish();

  function settle(index) {
    cancelAnimationFrame(frame);
    const initial = position;
    const from = visibleColors();
    const to = finishes[names[index]];
    nameFinish(index);
    const start = performance.now();
    function tick(now) {
      const time = reduced.matches ? 1 : Math.min(1, Math.max(0, now - start) / 400);
      const t = 1 - (1 - time) ** 3;
      position = initial + (index - initial) * t;
      moveTabs(position);
      paint(time === 1 ? to : mix(from, to, t));
      if (time < 1) frame = requestAnimationFrame(tick);
      else saveFinish();
    }
    tick(start);
  }
  function scrub(now) {
    const { startTime, initial, from, target } = pointer;
    const lower = Math.floor(target);
    const upper = Math.ceil(target);
    const palette = mix(finishes[names[lower]], finishes[names[upper]], target - lower);
    // Ease the pickup only. Once caught, the swatches follow the hand directly.
    const t = reduced.matches ? 1 : Math.min(1, Math.max(0, now - startTime) / 120);
    position = initial + (target - initial) * t;
    moveTabs(position);
    paint(t === 1 ? palette : mix(from, palette, t));
    if (finish !== names[Math.round(position)]) nameFinish(Math.round(position));
    if (t < 1) frame = requestAnimationFrame(scrub);
  }
  const step = delta => settle((names.indexOf(finish) + names.length + delta) % names.length);
  $('.finishes .prev').onclick = () => step(-1);
  $('.finishes .next').onclick = () => step(1);
  fan.onkeydown = event => {
    const at = names.indexOf(finish);
    const keys = { ArrowLeft: at - 1, ArrowDown: at - 1, ArrowRight: at + 1, ArrowUp: at + 1, Home: 0, End: last };
    if (!Object.hasOwn(keys, event.key)) return;
    event.preventDefault();
    settle(clamp(keys[event.key]));
  };
  fan.onpointerdown = event => {
    if (event.button || !event.isPrimary) return;
    const { x, y } = samples.getBoundingClientRect();
    const width = fan.getBoundingClientRect().width;
    const angle = Math.atan2(event.clientX - x, y - event.clientY) * 180 / Math.PI;
    const atPivot = Math.hypot(event.clientX - x, event.clientY - y) < width * .09;
    const tap = atPivot ? position : clamp(last / 2 + angle / spread);
    pointer = { id: event.pointerId, x, width, start: event.clientX, target: tap, moved: false };
    fan.setPointerCapture(event.pointerId);
  };
  fan.onpointermove = event => {
    if (event.pointerId !== pointer?.id) return;
    if (!pointer.moved && Math.abs(event.clientX - pointer.start) < 4) return;
    if (!pointer.moved) {
      pointer.moved = true;
      pointer.startTime = performance.now();
      pointer.initial = position;
      pointer.from = visibleColors();
    }
    pointer.target = clamp(last / 2 + (event.clientX - pointer.x) * 7.5 / pointer.width);
    cancelAnimationFrame(frame);
    scrub(performance.now());
  };
  fan.onpointercancel = () => {
    if (pointer?.moved) settle(Math.round(pointer.initial));
    pointer = null;
  };
  fan.onlostpointercapture = event => {
    if (event.pointerId !== pointer?.id) return;
    settle(Math.round(pointer.target));
    pointer = null;
  };
}

const files = [
  { id: 'map', label: 'Trail map', short: 'map', title: 'Pine Lake', alt: 'Walking map of an imaginary lake, with a loop trail from the ferry past Pine Hut and Low Pass.' },
  { id: 'bike', label: 'Bike manual', short: 'manual', title: 'Front hub', alt: 'Exploded view of a front bicycle hub showing the axle, bearings, cone and locknut.' },
  { id: 'birds', label: 'Bird guide', short: 'guide', title: 'Barn Swallow', alt: 'Barn Swallow, Hirundo rustica. Look for a deeply forked tail and pointed wings skimming low over water.' },
];
function bindExperiment() {
  const experiment = $('.experiment');
  const card = $('.sd');
  const start = $('.load-path');
  const device = $('.device');
  const hint = $('.hint');
  const help = [...hint.childNodes];
  const load = $('.load');
  const read = $('.read');
  const reader = $('.reader');
  const eject = $('.eject');
  const dialog = $('dialog');
  const papers = $('.papers');
  let current = 0;
  let drag;
  let moving = false;
  function select(index) {
    if (moving || drag || experiment.classList.contains('loaded')) return;
    current = (index + files.length) % files.length;
    const file = files[current];
    files.forEach(({ id }, i) => {
      $('.' + id).dataset.layer = ['front', 'right', 'left'][(i - current + files.length) % files.length];
    });
    $('.select strong').textContent = file.label;
    card.setAttribute('aria-label', `Load ${file.label.toLowerCase()} onto Omnipotent`);
    $('.online text').textContent = file.title.toUpperCase();
    $('.reader strong').textContent = $('#page-title').textContent = file.title;
    read.firstChild.textContent = `Open ${file.short} `;
    const source = `${file.id}.svg`;
    $('dialog img').alt = file.alt;
    $('dialog img').src = $('.reader img').src = source;
    for (const save of document.querySelectorAll('.save')) {
      save.href = source;
      save.download = file.title.toLowerCase().replace(' ', '-') + '.svg';
      save.firstChild.textContent = `Save the sample ${file.short} `;
    }
  }
  $('.select .prev').onclick = () => select(current - 1);
  $('.select .next').onclick = () => select(current + 1);
  papers.onclick = event => {
    const chosen = files.findIndex(({id}) => event.target.closest('.' + id));
    select(chosen === -1 || chosen === current ? current + 1 : chosen);
  };
  select(0);

  function showResult(loaded) {
    const refocus = experiment.contains(document.activeElement);
    experiment.classList.toggle('loaded', loaded);
    load.hidden = card.hidden = $('.select').hidden = loaded;
    reader.hidden = read.hidden = eject.hidden = !loaded;
    if (loaded) {
      hint.textContent = 'Join the library’s Wi-Fi to read in a browser. Open this sample to keep a copy.';
    } else hint.replaceChildren(...help);
    if (refocus) (loaded ? read : load).focus({preventScroll:true});
  }
  function dock(reverse = false) {
    if (moving || drag) return;
    moving = true;
    if (reverse) showResult(false);
    const home = start.getBoundingClientRect();
    const target = device.getBoundingClientRect();
    const dx = target.x + target.width * .45 - home.x - home.width / 2;
    const dy = target.y + target.height * .8 - home.y - home.height / 2;
    function finishMove() {
      if (!reverse) showResult(true);
      moving = false;
    }
    if (reduced.matches) return finishMove();
    experiment.classList.add('transferring');
    const motion = card.animate([
      { transform: getComputedStyle(card).transform },
      { transform: `translate(${dx}px, ${dy}px) rotate(99deg) scale(.48)` },
    ], { duration: 580, easing:'cubic-bezier(.42,0,.35,1)', direction: reverse ? 'reverse' : 'normal', fill:'forwards' });
    card.style.transform = '';
    motion.onfinish = () => {
      finishMove();
      motion.cancel();
      experiment.classList.remove('transferring');
    };
  }
  card.disabled = false;
  load.onclick = () => dock();
  card.onclick = event => { if (!event.detail) dock(); };
  eject.onclick = () => dock(true);
  reader.onclick = read.onclick = () => dialog.showModal();
  dialog.onclick = event => { if (event.target === dialog) dialog.close(); };
  card.onpointerdown = event => {
    if (moving || event.button || !event.isPrimary) return;
    card.setPointerCapture(event.pointerId);
    drag = { id:event.pointerId, x:event.clientX, y:event.clientY, moved:false };
    card.style.transition = 'none';
  };
  card.onpointermove = event => {
    if (drag?.id !== event.pointerId) return;
    const dx = event.clientX - drag.x;
    const dy = event.clientY - drag.y;
    if (!drag.moved && Math.hypot(dx, dy) < 5) return;
    drag.moved = true;
    card.style.transform = `translate(${dx}px, ${dy}px) rotate(5deg)`;
    const rect = device.getBoundingClientRect();
    experiment.classList.toggle('over', event.clientX > rect.left && event.clientX < rect.right && event.clientY > rect.top && event.clientY < rect.bottom);
  };
  card.onpointerup = event => {
    if (drag?.id !== event.pointerId) return;
    const loadIt = !drag.moved || experiment.classList.contains('over');
    resetDrag(loadIt);
  };
  function resetDrag(loadIt) {
    drag = null;
    experiment.classList.remove('over');
    if (loadIt) dock();
    card.style.transition = card.style.transform = '';
  }
  card.onlostpointercapture = () => { if (drag) resetDrag(false); };
}

document.addEventListener('DOMContentLoaded', () => {
  bindFinishes();
  bindExperiment();
  const slide = $('.slide');
  slide.onclick = () => {
    const closed = $('.drawing').classList.toggle('closed');
    slide.setAttribute('aria-expanded', !closed);
    slide.firstChild.textContent = closed ? 'Slide sled out ' : 'Slide sled in ';
  };
  root.classList.add('js');
});
