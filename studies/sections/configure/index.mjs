import { drawing, icon, stamp } from './drawings.mjs';
import { fittedParts, powerLabel, stacks, togglePart } from './power.mjs';

const finish = '<div class="finishes"></div>';
const notice = '<p class="notice">Illustrative build. Only the finish and module stack carry over to Workbench.</p>';
const actions = `<div class="actions">
  <a data-workbench="build">Open in Workbench ${icon('out')}</a>
  <button class="interest" aria-haspopup="dialog">Register interest <span>(preview)</span></button>
</div>`;
const dialog = `<dialog aria-labelledby="interest-title">
  <button class="close" aria-label="Close">${icon('close')}</button>
  <div class="tag">Preview only</div><h3 id="interest-title">Register interest</h3>
  <p>Registration isn’t open. This preview doesn’t collect, save or send contact details.</p>
  <p class="recap"></p><button class="done">Back to my build</button>
</dialog>`;
const viewer = `<div class="viewer">
  <div class="model" title="Drag or use the arrow keys to rotate"></div>
  <div class="view-tools">
    <button class="view" title="Reset view">${icon('rotate')} Reset view</button>
    <button class="slide">${icon('separate')}<span></span></button>
  </div>
  <p class="still">3D unavailable · Original finish shown</p>
</div>`;
const capacity = sizes => `<div class="sizes" role="group" aria-label="microSD capacity in GB">
  ${sizes.map(size => `<button data-size="${size}" aria-label="${size} GB"><span>${size}</span></button>`).join('')}
</div>`;

function studio({ sizes }) {
  return `<div class="studio layout">
    <h2>Make it yours<span>.</span></h2>
    <div class="stage">
      <div class="legend"><span class="tag">Omnipotent</span><span>Single-cartridge concept</span></div>
      ${viewer}
    </div>
    <div class="choices">
      <div class="control"><div class="heading">Housing finish</div>${finish}</div>
      <div class="control"><div class="heading">microSD storage <span>GB</span></div>${capacity(sizes)}</div>
      <div class="control">
        <div class="heading">Power modules</div>
        <div class="row">${icon('battery')} Battery cartridges
          <div class="stepper"><button class="less" aria-label="Remove a battery cartridge">${icon('minus')}</button>
            <output class="count"></output><button class="more" aria-label="Add a battery cartridge">${icon('plus')}</button></div>
        </div>
        <div class="row">${icon('usb')} USB-C base <button class="switch" role="switch" aria-label="USB-C base"></button></div>
        <p class="power-note"></p>
      </div>
      ${actions}${notice}
    </div>
  </div>`;
}

const parts = ['Cartridge 1', 'Cartridge 2', 'USB-C base'];
function assembly({ sizes }) {
  return `<div class="assembly">
    <div class="mat"><div class="layout">
      <header><h2>Build the stack<span>.</span></h2>
        <p>Drag modules from the tray or tap to fit. Keep at least one power source in the stack.</p>
      </header>
      <div class="specimen">${viewer}<p>Single-cartridge concept · Drag to rotate</p></div>
      <div class="rack">
        <div class="rack-head tag"><span>Stack</span><span>Tray</span></div>
        <div class="board"><span>${drawing('board')}</span><span>Mainboard<small>Fixed</small></span></div>
        ${parts.map((name, i) => `<button class="rail" aria-label="${name}">
          <svg class="socket" aria-hidden="true" viewBox="0 0 213 72"><path d="M6 32 62 3l145 36-56 29Z" vector-effect="non-scaling-stroke"/></svg>
          <span class="part">${drawing(i === 2 ? 'usb' : i)}</span>
          <span class="part-label">${name}<small>${icon('arrow')}<span></span></small></span>
        </button>`).join('')}
        <p class="stack-note" aria-live="polite"></p>
      </div>
    </div></div>
    <div class="layout bench-controls">
      <div><div class="heading">Housing finish</div>${finish}</div>
      <label class="heading">microSD storage<select class="card-size">${sizes.map(size => `<option value="${size}">${size} GB</option>`).join('')}</select></label>
      <div>${actions}${notice}</div>
    </div>
  </div>`;
}

function library({ sizes, items }) {
  return `<div class="library layout">
    <div class="collection">
      <h2>What would you keep<span>?</span></h2>
      <p>Pick a spine to add it to your offline library shortlist.</p>
      <div class="shelf" role="group" aria-label="Library shortlist">
        ${items.map(item => `<button class="book"><span class="binding">${stamp(item)}<span>${item}</span><i>${icon('check')}${icon('plus')}</i></span></button>`).join('')}
      </div>
      <div class="preferences">
        <div class="capacity"><div class="heading">Storage preference <span>GB</span></div>${capacity(sizes)}
          <p>File sizes depend on the editions you choose. This isn’t a capacity estimate.</p></div>
        <div><div class="heading">Housing finish</div>${finish}</div>
        <label class="heading">Power<select class="power">${stacks.map((stack, i) => `<option value="${i}">${powerLabel(stack)}</option>`).join('')}</select></label>
      </div>
    </div>
    <div class="sheet">
      <div class="sheet-head"><span class="tag">Omnipotent</span><button class="clear">Clear picks</button></div>
      <h3>My shortlist</h3>
      <div aria-live="polite" aria-atomic="true">
        <div class="line">Collections <span class="quantity"></span></div>
        <p class="picks"></p>
        <dl><div><dt>microSD</dt><dd class="storage"></dd></div>
          <div><dt>Finish</dt><dd class="finish"></dd></div>
          <div><dt>Power</dt><dd class="supply"></dd></div></dl>
      </div>
      ${notice}${actions}
    </div>
  </div>`;
}

function installViewer(root, lab, open) {
  const host = root.querySelector('.model');
  const slide = root.querySelector('.slide');
  const yaw = open ? .58 : -.37;
  const pitch = open ? -.24 : .17;
  const model = lab.cad(host, { yaw, pitch, open });
  const label = () => { slide.querySelector('span').textContent = open ? 'Seat sled' : 'Slide out sled'; };
  label();
  slide.onclick = () => {
    open = !open;
    model.open(open);
    label();
  };
  root.querySelector('.view').onclick = () => model.view(yaw, pitch);
}

function installStepper(root, lab) {
  const less = root.querySelector('.less');
  const more = root.querySelector('.more');
  const usb = root.querySelector('.switch');
  less.onclick = () => lab.set({ batteries: lab.state.batteries - 1 });
  more.onclick = () => lab.set({ batteries: lab.state.batteries + 1 });
  usb.onclick = () => lab.set({ usb: !lab.state.usb });
  lab.watch(state => {
    root.querySelector('.count').textContent = state.batteries;
    less.disabled = !state.batteries;
    more.disabled = state.batteries === 2;
    usb.disabled = !state.batteries;
    usb.setAttribute('aria-checked', state.usb);
    root.querySelector('.power-note').textContent = state.batteries
      ? 'Each cartridge holds three cells. The base is for direct power.'
      : 'With no cartridges, the USB-C base stays on for direct power.';
  });
}

function wireRail(rail, toggle) {
  let drag;
  const part = rail.querySelector('.part');
  rail.onpointerdown = event => {
    if (event.button !== 0 || !event.isPrimary || rail.getAttribute('aria-disabled') === 'true') return;
    drag = { x: event.clientX, id: event.pointerId, from: rail.getAttribute('aria-pressed') === 'true' ? 0 : 1 };
    rail.setPointerCapture(event.pointerId);
  };
  rail.onpointermove = event => {
    if (event.pointerId !== drag?.id) return;
    const distance = event.clientX - drag.x;
    if (!drag.active && Math.abs(distance) < 5) return;
    drag.active = true;
    drag.at = Math.max(0, Math.min(1, drag.from + distance / (rail.clientWidth - part.clientWidth)));
    part.style.left = `${drag.at * (rail.clientWidth - part.clientWidth)}px`;
    rail.classList.add('moving');
  };
  rail.onpointerup = rail.onpointercancel = rail.onlostpointercapture = event => {
    if (event.pointerId !== drag?.id) return;
    if (drag.active) {
      rail.classList.remove('moving');
      part.style.removeProperty('left');
      if (event.type === 'pointerup' && Math.round(drag.at) !== drag.from) toggle();
    }
    // A successful pointerup also dispatches click; leave keyboard clicks intact.
    drag = event.type === 'pointerup' && drag.active ? { consumed: true } : null;
  };
  rail.onclick = event => {
    if (!event.detail || !drag?.consumed) toggle();
    drag = null;
  };
}

function installRack(root, lab) {
  const size = root.querySelector('.card-size');
  size.onchange = () => lab.set({ storage: Number(size.value) });
  const rails = root.querySelectorAll('.rail');
  let single = 0;
  rails.forEach((rail, i) => wireRail(rail, () => {
    const change = togglePart(fittedParts(lab.state, single), i);
    if (!change) return;
    single = change.single;
    lab.set(change.power);
  }));
  lab.watch(state => {
    size.value = state.storage;
    const fitted = fittedParts(state, single);
    rails.forEach((rail, i) => {
      const locked = !togglePart(fitted, i);
      rail.setAttribute('aria-disabled', locked);
      rail.setAttribute('aria-pressed', fitted[i]);
      rail.querySelector('small span').textContent = locked ? 'Required' : fitted[i] ? 'Remove' : 'Fit';
    });
    root.querySelector('.stack-note').textContent = powerLabel(state) + (state.usb ? ' · USB-C for direct power' : ` · ${state.batteries * 3} cells`);
  });
}

function installLibrary(root, lab) {
  const power = root.querySelector('.power');
  power.onchange = () => lab.set(stacks[power.value]);
  const books = root.querySelectorAll('.book');
  const clear = root.querySelector('.clear');
  clear.onclick = () => lab.set({ items: [] });
  books.forEach((book, i) => {
    book.onclick = () => {
      const picks = new Set(lab.state.items);
      const name = lab.items[i];
      if (picks.has(name)) picks.delete(name);
      else picks.add(name);
      lab.set({ items: lab.items.filter(item => picks.has(item)) });
    };
  });
  lab.watch(state => {
    books.forEach((book, i) => book.setAttribute('aria-pressed', state.items.includes(lab.items[i])));
    clear.disabled = !state.items.length;
    power.value = stacks.findIndex(item => item.usb === state.usb && item.batteries === state.batteries);
    root.querySelector('.quantity').textContent = state.items.length;
    root.querySelector('.picks').textContent = state.items.join(', ') || 'No collections picked yet.';
    root.querySelector('.storage').textContent = `${state.storage} GB`;
    root.querySelector('.finish').textContent = state.finish;
    root.querySelector('.supply').textContent = powerLabel(state);
  });
}

export function mount(root, v, lab) {
  // Templates use only local drawings and the fixed catalogue, never URL or user state.
  const markup = ({ a: studio, b: assembly, c: library })[v](lab) + dialog;
  root.replaceChildren(document.createRange().createContextualFragment(markup));
  lab.swatches(root.querySelector('.finishes'));
  const sizes = root.querySelectorAll('[data-size]');
  sizes.forEach(button => { button.onclick = () => lab.set({ storage: Number(button.dataset.size) }); });
  const modal = root.querySelector('dialog');
  root.querySelector('.interest').onclick = () => modal.showModal();
  modal.querySelector('.close').onclick = modal.querySelector('.done').onclick = () => modal.close();
  lab.watch(state => {
    sizes.forEach(button => button.setAttribute('aria-pressed', Number(button.dataset.size) === state.storage));
    modal.querySelector('.recap').textContent = [state.finish, `${state.storage} GB`, powerLabel(state), ...state.items].join(' · ');
  });
  if (v !== 'c') installViewer(root, lab, v === 'b');
  ({ a: installStepper, b: installRack, c: installLibrary })[v](root, lab);
}
