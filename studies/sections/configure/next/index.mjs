import { paintPreview } from '../../../../js/preview-ink.mjs';
import { icon } from '../drawings.mjs';
import { enclosure, enclosureDefs } from '../../hardware/next/enclosure.mjs';
import { exchange, fitted } from './stack.mjs';
import { studioQuery } from '../../catalogue.mjs';
import { estimate, initialCart } from '../../../build-lab/order.mjs';
import { layerOffsets } from '../../hardware/mechanics.mjs';

import { bindModule, powerModules } from '../../../../js/module-tray.mjs';
const illustration = src => `<svg class="illustration" aria-hidden="true"><use href="${src}#part"/></svg>`;


function markup(sizes) {
  return `<header><h2>Build your stack<span>.</span></h2>
    <p>Take a battery sled on the road or plug in at your desk with the USB-C base. Tap or drag a module to fit it. Pull it back to the tray to remove it.</p></header>
  <div class="builder">
    <div class="tray" role="group" aria-label="Power module tray">
      ${powerModules.map(part => `<button class="part" type="button">${illustration(part.image)}<span>${part.name} <i></i></span><small>${part.detail}</small></button>`).join('')}
    </div>
    <div class="stage">
      <div class="scene">
        ${enclosureDefs}
        <div class="housing" data-cad="shell" aria-hidden="true">${enclosure(null)}<canvas></canvas></div>
        <div class="stack" role="group" aria-label="Mainboard and fitted power modules">
          <div class="board" data-cad="board" aria-hidden="true">${illustration('/studies/build-lab/board.svg')}<canvas></canvas></div>
          <div class="socket" aria-hidden="true">
            <svg viewBox="0 0 168 212" preserveAspectRatio="none"><path d="M4 28 34 2l130 29-30 26zM4 28v149l130 30 30-26V31m-30 26v150"/></svg>
          </div>
          ${[0,1,2].map(id => `<button type="button" class="layer" data-cad="${id === 2 ? 'usb' : 'sled'}">
            ${illustration(powerModules[id === 2 ? 1 : 0].image)}<canvas aria-hidden="true"></canvas><i>${icon('minus')}</i></button>`).join('')}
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
      <div class="price"><span>Estimated total <small>USD · includes assembly</small></span><output aria-label="Estimated total in US dollars"></output></div>
      <a class="bench" data-workbench="build">Configure in Studio ${icon('out')}</a>
    </div>
  </div>`;
}

const notes = [
  'USB-C supplies power. Add a sled above it.',
  'Add another sled or fit the USB-C adapter below.',
  'Two sleds use the large shell, included in your estimate.',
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
    hint.textContent = usb && count===1 ? 'USB-C fitted underneath. Battery life excludes external power.' : notes[count];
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
    function begin() {
      if (drag) return false;
      const id = idFor(), next = exchange(count, single, usb, id, remove);
      if (!next) return false;
      drag = { id, next };
      return true;
    }
    function move(e, first) {
      if (!drag) return;
      const { id, next } = drag;
      const layer = layers[id];
      if (first) {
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
    }
    function end(tap, event) {
      if (!drag) return;
      const { ready, next } = drag;
      resetDrag();
      if (!event || (event.type === 'pointerup' && (tap || ready))) {
        commit(next);
        if (remove && !event) parts[index === 2 ? 1 : 0].focus({ preventScroll: true });
      } else refresh();
    }
    bindModule(button, {begin, move, end});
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
  const ink = root.querySelector('.housing .cad-device canvas');
  lab.watch(state => {
    const { finish, storage, items, batteries, usb } = state;
    root.querySelector('.price output').textContent = `$${estimate(initialCart(studioQuery(state)))}`;
    sizes.forEach(button => button.setAttribute('aria-pressed', Number(button.dataset.size) === storage));
    paintPreview(ink, finish, 'storage', storage);
    root.querySelector('.items span').textContent = items.join(', ') || 'Choose content';
    const supply = root.querySelector('.supply');
    const label = ['USB-C base', '1 battery sled', '2 battery sleds'][batteries] + (usb && batteries?' + USB-C':'');
    if (supply.textContent !== label) supply.textContent = label;
    root.querySelector('.estimate').textContent = batteries ? 'Battery life (est.)' : 'Supply';
    root.querySelector('.life').textContent = batteries ? `${lab.estimate().days} days` : 'Direct power only';
  });
}
