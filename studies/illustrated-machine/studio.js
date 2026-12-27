'use strict';

// Paint before the first frame, including when the storage API is blocked.
const finishes = [
  // Name, enamel, porcelain, table, type, accent, inlay, shadow, outline
  ['Original',   '#e13927', '#edece9', '#f7f5ef', '#282322', '#c82e1d', '#fff4dc', '#452d24', '#31221e'],
  ['Expedition', '#fac035', '#353437', '#fff1c8', '#302918', '#844007', '#372e21', '#503615', '#241914'],
  ['Marine',     '#1956bf', '#f3f0e8', '#e4edf6', '#142940', '#174cab', '#fff6de', '#122f54', '#111d31'],
  ['Alpine',     '#f7f5ed', '#b3b1aa', '#fdfdfb', '#303331', '#435c62', '#404034', '#666964', '#43453f'],
  ['Camo',       '#656a46', '#e6cfaa', '#eeeedf', '#2d3421', '#4a5325', '#fff0cd', '#303820', '#25251a'],
  ['Carbon',     '#45444a', '#1b1d1e', '#202125', '#f1eee6', '#ffae76', '#edebd9', '#000000', '#08090c']
];
const paints = ['primary','secondary','table','ink','accent','stamp','shadow','line'];
const root = document.documentElement;
const storageKey = 'omnipotent.finish';
const indexOf = name => finishes.findIndex(row => row[0] === name);
let selected = indexOf(new URLSearchParams(location.search).get('colour'));
if (selected < 0) {
  try { selected = indexOf(localStorage.getItem(storageKey)); } catch {}
}
if (selected < 0) selected = 0;
function paint(colours) {
  paints.forEach((name,i) => root.style.setProperty('--' + name,colours[i]));
}
paint(finishes[selected].slice(1));

document.addEventListener('DOMContentLoaded', () => {
  const byId = id => document.getElementById(id);
  const clamp = (v,hi) => Math.max(0, Math.min(v,hi));
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  const dial = byId('dial');
  const links = document.querySelectorAll('[data-mode]');
  const meta = document.querySelector('[name="theme-color"]');
  const buttons = finishes.map(([name,a,b],i) => {
    const button = document.createElement('button');
    const angle = (i*26-65)*Math.PI/180;
    button.style.cssText = `--a:${a};--b:${b};--x:${Math.cos(angle)*80-60}px;--y:${17+i*36}px`;
    button.textContent = name;
    button.onclick = () => select(i);
    byId('names').append(button);
    return button;
  });
  const mix = (a,b,t) => a + (b-a)*t;
  const ease = t => 1 - (1-t)**3;
  const limit = finishes.length-1;
  let position = selected;
  let colourFrame;
  function turn(value) {
    position = value;
    dial.style.setProperty('--angle', (value*26-65)+'deg');
  }
  function indicator(i) {
    const name = finishes[i][0];
    dial.setAttribute('aria-valuenow',i+1);
    dial.setAttribute('aria-valuetext',name);
    buttons.forEach((button,j) => button.setAttribute('aria-pressed',i===j));
    links.forEach(link => link.href = `/build/${link.dataset.mode==='device'?'device/':''}#mode=${link.dataset.mode}&colour=${name}&case=1`);
  }
  function settle(i) {
    paint(finishes[i].slice(1));
    turn(i);
    indicator(i);
    meta.content = finishes[i][3];
    try { localStorage.setItem(storageKey,finishes[i][0]); } catch {}
  }
  // Let the browser convert sRGB to Oklab. Sample the computed paint when
  // interrupted, never a previous destination or a stack of nested mixes.
  const sampler = document.createElement('span');
  sampler.hidden = true;
  document.body.append(sampler);
  function sample() {
    return paints.map(name => {
      sampler.style.color = `var(--${name})`;
      return getComputedStyle(sampler).color;
    });
  }
  function blend(start,end,t) {
    paint(start.map((c,i) => `color-mix(in oklab, ${c}, ${end[i]} ${t*100}%)`));
  }
  function select(i) {
    cancelAnimationFrame(colourFrame);
    selected = clamp(i,limit);
    if (reduced.matches) return settle(selected);
    indicator(selected);
    const from = position;
    const start = sample();
    const destination = finishes[selected].slice(1);
    const time = performance.now();
    function frame(now) {
      const t = clamp((now-time)/460,1);
      if (t === 1) return settle(selected);
      blend(start,destination,ease(t));
      turn(mix(from,selected,ease(t)));
      colourFrame = requestAnimationFrame(frame);
    }
    colourFrame = requestAnimationFrame(frame);
  }
  settle(selected);
  dial.onkeydown = e => {
    const keys = {Home:0, End:limit, ArrowUp:selected-1, ArrowLeft:selected-1, ArrowDown:selected+1, ArrowRight:selected+1};
    if (e.key in keys) { e.preventDefault(); select(keys[e.key]); }
  };

  function gesture(node, begin) {
    // SVG groups do not consistently honour touch-action. Keep the rest of the tabletop scrollable.
    node.addEventListener('touchstart', e => e.preventDefault(), {passive:false});
    node.addEventListener('pointerdown', e => {
      if (!e.isPrimary || e.button !== 0) return;
      const control = begin(e);
      if (!control) return;
      e.preventDefault();
      node.setPointerCapture(e.pointerId);
      let dragged = false;
      node.onpointercancel = () => { dragged = true; };
      node.onpointermove = move => {
        if (move.pointerId !== e.pointerId) return;
        const dx = move.clientX - e.clientX, dy = move.clientY - e.clientY;
        if (Math.hypot(dx,dy)>3) dragged = true;
        if (dragged) control.move(dx,dy);
      };
      node.onlostpointercapture = end => {
        if (end.pointerId !== e.pointerId) return;
        node.onpointercancel = node.onpointermove = node.onlostpointercapture = null;
        control.release(dragged);
      };
    });
  }
  gesture(dial,e => {
    cancelAnimationFrame(colourFrame);
    const bounds = dial.getBoundingClientRect();
    const x = e.clientX - bounds.left - bounds.width/2;
    const y = e.clientY - bounds.top - bounds.height/2;
    const start = position;
    const origin = sample();
    let horizontal;
    const rim = x>0 && Math.hypot(x,y)>bounds.width*.25;
    const angle = (x,y) => Math.atan2(y,Math.max(0,x))*180/Math.PI;
    return {
      move(dx,dy) {
        // Follow the rim in degrees, or scrub either axis from the hub.
        horizontal ??= Math.abs(dx)>Math.abs(dy);
        const delta = rim ? (angle(x+dx,y+dy)-angle(x,y))/26 : (horizontal ? dx : dy)/22;
        const value = clamp(start+delta,limit);
        const left = Math.floor(value), right = Math.min(limit,left+1);
        // The first interval begins with the exact intermediate paint, even
        // if a long tap transition was caught halfway through.
        if (Math.abs(value-start)<1 && (left===Math.floor(start) || right===Math.ceil(start))) {
          const edge = value>start ? right : left;
          blend(origin,finishes[edge].slice(1),edge===start ? 0 : (value-start)/(edge-start));
        } else blend(finishes[left].slice(1),finishes[right].slice(1),value-left);
        turn(value);
        indicator(Math.round(value));
      },
      release(dragged) {
        const tap = rim ? (angle(x,y)+65)/26 : (selected+1)%finishes.length;
        select(Math.round(dragged ? position : tap));
      }
    };
  });

  const instrument = byId('instrument');
  const camera = byId('camera');
  const moving = instrument.querySelectorAll('.moves');
  const slide = byId('slide');
  const hint = byId('hint');
  const paper = byId('paper');
  const wash = byId('wash');
  const travel = 430;
  let offset = 155;
  let target = offset;
  let seated = false;
  let slideFrame, inkTimer;
  function refresh() {
    if (reduced.matches) return;
    clearTimeout(inkTimer);
    wash.setAttribute('opacity','0');
    paper.classList.add('negative');
    inkTimer = setTimeout(() => {
      paper.classList.remove('negative');
      wash.setAttribute('opacity','.86');
      inkTimer = setTimeout(() => wash.setAttribute('opacity','0'),125);
    },170);
  }
  // Reframe the whole assembly as it opens. The cap's projected centre
  // follows a straight line, so the inverse map keeps it under the finger.
  const rail = value => (value-155) * (value<155 ? .72 : .39);
  function place(value) {
    offset = value;
    moving.forEach(g => g.setAttribute('transform', `translate(0 ${value + 480})`));
    const scale = 1 - .19*(value-155)/(travel-155);
    const centerX = .8*217 - .6*535;
    const centerY = .46*217 + .614*535;
    const shift = 155 + rail(value) - value*scale;
    const x = centerX*(1-scale) - .6*shift;
    const y = centerY*(1-scale) + .614*shift;
    camera.setAttribute('transform',`translate(${x} ${y}) scale(${scale})`);
    byId('recess').setAttribute('opacity',clamp(value/66,1) * clamp((travel-value)/65,1));
    updateLens();
  }
  function seat(end) {
    cancelAnimationFrame(slideFrame);
    target = end;
    const start = offset;
    const wasOpen = !seated;
    const time = performance.now();
    const duration = 120 + Math.abs(end-start)*.84;
    function frame(now) {
      const t = reduced.matches || end===start ? 1 : clamp((now-time)/duration,1);
      // Slow against the latch, then snap the final few units home.
      const latch = Math.min(9,start);
      if (t===1) place(end);
      else if (end===0) place(t<.8 ? mix(start,latch,ease(t/.8)) : latch*(1-((t-.8)/.2)**2));
      else place(mix(start,end,ease(t)));
      if (t<1) slideFrame = requestAnimationFrame(frame);
      else {
        hint.textContent = end===0 ? 'Seated · Tap to eject' : 'Ink retained · Tap to seat';
        seated = end === 0;
        if (seated && wasOpen) refresh();
      }
    }
    slideFrame = requestAnimationFrame(frame);
  }
  const toggle = () => seat(target===0 ? travel : 0);
  slide.onclick = event => { if (!event.detail) toggle(); };
  slide.onkeydown = e => {
    const keys = {Home:0,End:travel,ArrowUp:0,ArrowRight:0,ArrowLeft:travel,ArrowDown:travel};
    if (e.key in keys) { e.preventDefault(); seat(keys[e.key]); }
  };
  for (const part of ['tray','pull','slide']) gesture(byId(part),() => {
    cancelAnimationFrame(slideFrame);
    const start = offset;
    const scale = instrument.getScreenCTM().a;
    instrument.classList.add('dragging');
    return {
      move(dx,dy) {
        const distance = (dy*.614-dx*.6)/(.614**2+.6**2)/scale;
        const along = rail(start)+distance;
        place(clamp(155 + along/(along<0 ? .72 : .39),travel));
        if (offset>0) seated = false;
      },
      release(dragged) {
        instrument.classList.remove('dragging');
        if (dragged) seat(offset>travel/2 ? travel : 0);
        else toggle();
      }
    };
  });

  const details = [
    ['E-paper display','The ink holds its last image without power. Slide the cartridge home to see an illustrated refresh.',185,154,312],
    ['Antenna','Nearby phones and laptops connect directly over Wi-Fi. No internet connection or separate router is needed.',107,-58,197],
    ['Split housing','The two colours meet along a curved seam. Run a thumb across the raised ribs to find the grip.',209,341,306],
    ['Power cartridge','The end cap and three-cell sled slide out together. This cutaway omits the protective cover so you can see the cells.',185,454,343]
  ];
  let detail = 0;
  const notes = byId('notes');
  const inspect = byId('inspect');
  function updateLens() {
    if (notes.hidden) return;
    const [, ,x,y,size] = details[detail];
    const center = detail===3 ? y+offset*.68 : y;
    byId('lens').setAttribute('viewBox', `${x-size/2} ${center-size*.4} ${size} ${size*.8}`);
  }
  function show(index) {
    detail = (index+details.length)%details.length;
    byId('index').textContent = `${detail+1} / ${details.length}`;
    byId('part').textContent = details[detail][0];
    byId('explanation').textContent = details[detail][1];
    updateLens();
  }
  function inspecting(open) {
    notes.hidden = !open;
    inspect.parentElement.hidden = open;
    inspect.setAttribute('aria-expanded',open);
    if (open) show(detail);
    (open ? byId('close') : inspect).focus({preventScroll:true});
  }
  inspect.onclick = () => inspecting(true);
  byId('close').onclick = () => inspecting(false);
  byId('back').onclick = () => show(detail-1);
  byId('forward').onclick = () => show(detail+1);
  document.addEventListener('keydown', e => {
    if (e.key==='Escape' && !notes.hidden) inspecting(false);
  });
  root.classList.add('ready');
});
