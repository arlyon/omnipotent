import { drawing, icon } from '../drawings.mjs';
import { exchange, fitted } from './stack.mjs';
import { layerOffsets } from '../../hardware/mechanics.mjs';

const sled = new URL('./sled.svg', import.meta.url).href;
const base = new URL('./a0.svg', import.meta.url).href;
const illustration = src => `<img alt="" draggable="false" src="${src}">`;
const shell = `<svg viewBox="0 0 100 152" aria-hidden="true" stroke="#252525" stroke-width=".55">
  <defs><linearGradient id="gloss"><stop stop-opacity=".2"/><stop offset=".09" stop-color="white" stop-opacity=".37"/><stop offset=".2" stop-color="white" stop-opacity="0"/><stop offset=".82" stop-opacity="0"/><stop offset="1" stop-opacity=".3"/></linearGradient></defs>
  <g transform="rotate(5 50 86)">
    <g fill="var(--shell)"><path id="body" d="M10 141V55q0-13 13-13h54q13 0 13 13v86Z"/></g>
    <path fill="var(--trim)" stroke="none" d="M65 42h12q13 0 13 13v80H40c-30-32 48-41 20-67q-9-14 5-26Z"/>
    <path d="M10 135h80"/><rect x="20" y="8" width="9" height="34" rx="3" fill="#201f23"/><path fill="silver" d="M20 36h9v6h-9z"/>
    <path fill="none" stroke-width="2" opacity=".4" stroke="white" d="M13 95V56q0-11 10-11h50"/>
    <use href="#body" fill="url(#gloss)"/>
    <rect x="26" y="57" width="54" height="30" rx="1.5" fill="#25242a"/><rect x="28" y="61" width="50" height="22" fill="#f1eee6"/>
    <text x="31" y="68" font-family="monospace" stroke="none" font-size="4">OMNIPOTENT</text>
    <path d="M31 71h44"/><text x="31" y="80" class="screen-size" font-family="monospace" stroke="none" font-size="7"/>
    <path d="M16 55v68m37-8h23m-23 9h23" stroke="black" opacity=".22" stroke-width="5" stroke-linecap="round"/>
    <path d="M17 55v68m36-10h23m-23 9h23" stroke="white" opacity=".45" stroke-width="2" stroke-linecap="round"/>
  </g></svg>`;

function markup(sizes) {
  return `<header><h2>Build your stack<span>.</span></h2>
    <p>Drag or tap to fit a module. Pull it back to the tray to remove it.</p></header>
  <div class="builder">
    <div class="tray" role="group" aria-label="Power module tray">
      <button class="part" type="button">${illustration(sled)}<span>Battery sled <i></i></span><small>3 × 21700 cells</small></button>
      <button class="part" type="button">${illustration(base)}<span>USB-C base <i></i></span><small>Fits underneath</small></button>
    </div>
    <div class="stage">
      <div class="plate"><span>Prototype</span><span class="schematic">Schematic</span></div>
      <div class="scene">
        <div class="housing" data-cad="shell" aria-hidden="true">${shell}<canvas></canvas></div>
        <div class="stack" role="group" aria-label="Mainboard and fitted power modules">
          <div class="board" data-cad="board" aria-hidden="true">${drawing('board')}<canvas></canvas></div>
          <div class="socket" aria-hidden="true">
            <svg viewBox="0 0 168 212" preserveAspectRatio="none"><path d="M4 28 34 2l130 29-30 26zM4 28v149l130 30 30-26V31m-30 26v150"/></svg>
          </div>
          ${[0,1,2].map(id => `<button type="button" class="layer" data-cad="${id === 2 ? 'usb' : 'sled'}">
            ${illustration(id === 2 ? base : sled)}<canvas aria-hidden="true"></canvas><i>${icon('minus')}</i></button>`).join('')}
        </div>
      </div>
      <p class="hint" role="status"></p>
    </div>
    <div class="summary">
      <div class="finish"><strong>Housing finish</strong><div class="swatches"></div></div>
      <div class="storage"><strong>microSD storage</strong> <span>GB</span></div>
      <div class="sizes" role="group" aria-label="microSD capacity">
        ${sizes.map(size => `<button type="button" aria-label="${size} GB" data-size="${size}"><span>${size}</span></button>`).join('')}
      </div>
      <dl>
        <div><dt>Content</dt><dd><button class="items" type="button"><span></span>${icon('arrow')}</button></dd></div>
        <div><dt>Power</dt><dd class="supply" aria-live="polite"></dd></div>
        <div><dt class="estimate"></dt><dd class="life"></dd></div>
      </dl>
      <button class="assumptions" type="button">See energy assumptions ${icon('arrow')}</button>
      <a class="bench" data-workbench="build">Open in Workbench ${icon('out')}</a>
      <p class="transfer">Only the finish and modules carry over.</p>
      <details><summary>Register interest <span>(preview)</span></summary>
        <p>Registration isn’t open. This preview doesn’t collect any personal information.</p></details>
    </div>
  </div>`;
}

const notes = [
  'USB-C supplies power. Add a sled above it.',
  'Add another sled or fit the USB-C adapter below.',
  'Two sleds need a longer case. Pull either one out to keep the case shown.',
];

function installAssembly(root, lab) {
  const stage = root.querySelector('.stage');
  const tray = root.querySelector('.tray');
  const parts = [...tray.querySelectorAll('.part')];
  const layers = [...stage.querySelectorAll('.layer')];
  const board = stage.querySelector('.board');
  const socket = stage.querySelector('.socket');
  const stack = stage.querySelector('.stack');
  const hint = stage.querySelector('.hint');
  let count, usb, single = 0, drag;

  // Match the orthographic projection: 84 mm frame, 80 mm shoulders and
  // 0.44 rad pitch. Open both interfaces to expose the insertion envelope.
  function arrange(n, first, withBase, open = false) {
    const ids = fitted(n, first, withBase);
    const spread = !n ? (open ? 2.1 : 1.5) : open ? 1.3 : n === 2 ? .12 : .78;
    const offsets = layerOffsets(n, spread);
    const axis = offsets.map(y => -1000 * Math.cos(.44) * y);
    if (!n) axis[1] = 0;
    if(n && withBase) axis.push(axis.at(-1) + 80 * Math.cos(.44) + (open ? 30 : 10));
    const center = (axis[0] - 26 + axis.at(-1) + (withBase ? 25 : 88)) / 2;
    const place = (layer, mm) => { layer.style.marginTop = `${(mm - center) / 84 * 100}%`; };
    stack.dataset.count = n;
    stack.classList.toggle('with-base',withBase);
    stack.classList.toggle('open', open);
    place(board, axis[0] - 26);
    layers.forEach((layer, id) => {
      const i = ids.indexOf(id);
      layer.classList.toggle('in', i !== -1);
      if (i === -1) return;
      layer.style.zIndex = 2 - i;
      place(layer, axis[i + 1] - (id === 2 ? 17 : 18));
    });
    if (open) {
      const target = layers[drag.id];
      socket.style.marginTop = target.style.marginTop;
      socket.classList.toggle('thin', drag.id === 2);
    }
  }

  function refresh() {
    arrange(count, single, usb);
    const ids = fitted(count, single, usb);
    const actions = [count === 2 ? 'Two sleds fitted' : count ? 'Add a second battery sled' : 'Add a battery sled',
      usb ? 'USB-C base fitted' : 'Fit USB-C underneath'];
    parts.forEach((part, i) => {
      const full = i ? usb : count === 2;
      part.setAttribute('aria-disabled', full);
      part.title = actions[i];
      part.setAttribute('aria-label', actions[i]);
      const mark = full ? icon('check') : icon('plus');
      part.querySelector('i').replaceChildren(document.createRange().createContextualFragment(mark));
    });
    layers.forEach((layer, id) => {
      layer.disabled = !ids.includes(id) || ids.length===1;
      const label = layer.disabled ? 'Keep one power source fitted' : id === 2 ? 'Remove USB-C base' : count === 1 ? 'Remove battery sled' : `Remove ${ids[0] === id ? 'upper' : 'lower'} battery sled`;
      layer.title = label;
      layer.setAttribute('aria-label', label);
    });
    hint.textContent = usb && count ? 'USB-C fitted underneath. Battery estimate excludes external power.' : notes[count];
  }

  function commit(next) {
    single = next.single;
    lab.set(next.power);
  }

  function resetDrag() {
    const layer = layers[drag.id];
    layer.style.removeProperty('transform');
    layer.classList.remove('held');
    delete stage.dataset.drag;
    tray.classList.remove('return');
    drag = null;
  }

  function wire(button, remove, index) {
    const idFor = () => remove ? index : index ? 2 : count === 1 ? 1 - single : 0;
    let consumed = false;
    button.onclick = e => {
      if (e.detail && consumed) return;
      const next = exchange(count, single, usb, idFor(), remove);
      if (!next) return;
      commit(next);
      if (remove && !e.detail) parts[index === 2 ? 1 : 0].focus({ preventScroll: true });
    };
    button.onpointerdown = e => {
      if (e.button !== 0 || !e.isPrimary || drag) return;
      consumed = false;
      const id = idFor(), next = exchange(count, single, usb, id, remove);
      if (!next) return;
      drag = { x: e.clientX, y: e.clientY, finger: e.pointerId, id, next };
      button.setPointerCapture(e.pointerId);
    };
    button.onpointermove = e => {
      if (drag?.finger !== e.pointerId) return;
      const dx = e.clientX - drag.x, dy = e.clientY - drag.y;
      const { id, next } = drag;
      const layer = layers[id];
      if (!consumed) {
        if (Math.hypot(dx, dy) < 6) return;
        consumed = true;
        layer.classList.add('held');
        if (remove) arrange(count, single, usb, true);
        else arrange(next.power.batteries, next.single, next.power.usb, true);
      }
      const bounds = stage.getBoundingClientRect();
      const inside = e.clientX >= bounds.left && e.clientX <= bounds.right && e.clientY >= bounds.top && e.clientY <= bounds.bottom;
      drag.ready = remove ? !inside : inside;
      stage.dataset.drag = drag.ready ? 'ready' : 'active';
      tray.classList.toggle('return', remove);
      const target = socket.getBoundingClientRect();
      const x = e.clientX - target.left - target.width / 2, y = e.clientY - target.top - target.height / 2;
      const snap = !remove && inside && Math.hypot(x, y) < target.width * .65;
      layer.style.transform = snap ? 'none' : `translate(${x}px,${y}px) scale(${inside ? 1 : .68})`;
      const action = remove ? (id===2?'remove USB-C':'remove this sled')
        : id === 2 ? 'fit USB-C underneath' : count ? 'fit the second sled' : 'fit a battery sled';
      const message = drag.ready ? `Release to ${action}.` : remove ? 'Pull back to the tray to remove.' : `Drop here to ${action}.`;
      if (hint.textContent !== message) hint.textContent = message;
    };
    button.onpointerup = button.onpointercancel = button.onlostpointercapture = e => {
      if (drag?.finger !== e.pointerId) return;
      const { ready, next } = drag;
      resetDrag();
      // Touch browsers can suppress the first click after a drag. Handle
      // pointer releases here and leave native keyboard clicks to onclick.
      if (e.type === 'pointerup' && (ready || !consumed)) {
        consumed = true;
        commit(next);
      } else if (consumed) refresh();
    };
  }
  parts.forEach((part, i) => wire(part, false, i));
  layers.forEach((layer, i) => wire(layer, true, i));
  lab.watch(state => {
    if (count !== state.batteries || usb !== state.usb) {
      if (drag) resetDrag();
      count = state.batteries;
      usb = state.usb;
      refresh();
    }
  });
  const observer = new IntersectionObserver(entries => {
    if (!entries.some(e => e.isIntersecting)) return;
    observer.disconnect();
    import('./cad.mjs').then(({ project }) => project(stage, lab)).catch(() => {
      // The schematic has identical controls, geometry and insertion guides.
    });
  }, { rootMargin: '250px' });
  observer.observe(stage);
}

export function mount(root, _v, lab) {
  root.replaceChildren(document.createRange().createContextualFragment(markup(lab.sizes)));
  installAssembly(root, lab);
  lab.swatches(root.querySelector('.swatches'));
  const sizes = root.querySelectorAll('[data-size]');
  sizes.forEach(button => { button.onclick = () => lab.set({ storage: Number(button.dataset.size) }); });
  root.querySelector('.items').onclick = () => lab.go('content');
  root.querySelector('.assumptions').onclick = () => lab.go('energy');
  lab.watch(({ storage, items, batteries, usb }) => {
    sizes.forEach(button => button.setAttribute('aria-pressed', Number(button.dataset.size) === storage));
    root.querySelector('.screen-size').textContent = `${storage} GB`;
    root.querySelector('.items span').textContent = items.join(', ') || 'Choose content';
    const supply = root.querySelector('.supply');
    const label = ['USB-C base', '1 battery sled', '2 battery sleds'][batteries] + (usb && batteries?' + USB-C':'');
    if (supply.textContent !== label) supply.textContent = label;
    root.querySelector('.estimate').textContent = batteries ? 'Battery life (est.)' : 'Supply';
    root.querySelector('.life').textContent = batteries ? `${lab.estimate().days} days` : 'Direct power only';
  });
}
