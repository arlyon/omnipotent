import {anatomy} from '../anatomy.mjs';
import {microscope} from '../microscope.mjs';
import {layers, layerAt} from './layers.mjs';

export async function mount(root, _v, lab) {
  anatomy(root);
  const spread = root.querySelector('.spread');
  const diagram = spread.querySelector('figure');
  const parts = spread.querySelector('.parts');
  const buttons = [...parts.querySelectorAll('.part button')];
  const pieces = diagram.querySelectorAll('[data-plate]');
  const markup = document.createRange();
  spread.querySelector('header').replaceChildren(markup.createContextualFragment(`
    <h2>Inside <br>OMNIBIN<span>.</span></h2>
    <p class="lede">The trick to searching a big collection on a tiny computer is to do the expensive work up front. The publisher builds the search index before you download the collection.</p>
    <p class="lede">OMNIBIN is our open format for keeping files, their sources and the index together. The device can jump straight to the bytes it needs.</p>`));
  diagram.querySelector('figcaption').remove();
  parts.prepend(markup.createContextualFragment('<p class="instruction">Select a layer to inspect its bytes</p>'));

  // Keep one microscope and its decoded sample throughout the interaction.
  const host = document.createElement('div');
  const loading = microscope(host);
  const scope = host.firstElementChild;
  scope.inert = true;
  host.className = 'detail';
  root.append(host);
  const link = scope.querySelector('a');
  link.href = new URL('../tides.omnibin', import.meta.url);
  link.setAttribute('aria-label','Download tides.omnibin');
  const download = link.cloneNode(true);
  download.className = 'download';
  diagram.append(download);
  const header = scope.querySelector('header');
  header.replaceChildren(markup.createContextualFragment(`
    <div class="toolbar">
      <button type="button" class="back" aria-describedby="layer"><svg width="20" height="20" aria-hidden="true"><path d="M18 10H2m6-6-6 6 6 6" fill="none" stroke="currentColor" stroke-width="1.5"/></svg>Back to layers</button>
    </div>
    <h2 id="layer"><span class="no"></span><span class="name"></span></h2>
    <p class="description"></p>`));
  scope.querySelector('.toolbar').append(link);
  scope.style.setProperty('--top',lab.composed?'var(--nav-height)':'0px');
  const back = scope.querySelector('.back');
  const range = scope.querySelector('input');
  const extent = document.createElement('div');
  extent.className = 'extent';
  scope.querySelector('.strip').prepend(extent);
  scope.querySelector('.scrub').before(markup.createContextualFragment('<div class="guide"><span></span>Drag to read text, hex and bits</div>'));

  let active, origin;
  function describe(layer) {
    if (active===layer) return;
    active = layer;
    scope.querySelector('.no').textContent = layer.number;
    scope.querySelector('.name').textContent = layer.name;
    scope.querySelector('.description').textContent = layer.detail;
    scope.querySelector('.guide span').textContent = layer.range;
    extent.style.left = layer.left;
    extent.style.width = layer.width;
  }
  function highlight(i) {
    buttons.forEach((b,j)=>b.classList.toggle('selected',i===j));
    pieces.forEach(p=>p.classList.toggle('selected',+p.dataset.plate===i));
  }
  function seekLayer() {
    range.value = active.start;
    range.dispatchEvent(new Event('input',{bubbles:true}));
  }
  function inspect(i) {
    origin = buttons[i];
    highlight(i);
    describe(layers[i]);
    if (!scope.querySelector('figure').hidden) seekLayer();
    spread.inert = true;
    scope.inert = false;
    back.focus({preventScroll:true});
  }
  function close() {
    scope.inert = true;
    spread.inert = false;
    origin.focus({preventScroll:true});
  }
  back.onclick = close;
  scope.onkeydown = e=>{if(e.key==='Escape') close();};

  // The list is the keyboard equivalent of both the plates and leader dots.
  function connect(target,i) {
    target.onpointerenter = e=>{if(e.pointerType==='mouse') highlight(i);};
    target.onclick = ()=>inspect(i);
  }
  buttons.forEach((button,i)=>{
    button.removeAttribute('aria-expanded');
    button.removeAttribute('aria-controls');
    button.parentElement.querySelector('.fold').remove();
    button.append(markup.createContextualFragment('<svg width="20" height="20" aria-hidden="true"><path d="M2 10h16m-6-6 6 6-6 6" stroke="currentColor" stroke-width="1.5" fill="none"/></svg>'));
    button.onfocus = ()=>highlight(i);
    connect(button,i);
  });
  pieces.forEach(piece=>connect(piece,+piece.dataset.plate));
  highlight(0);
  await loading;
  if (link.hidden) {
    download.hidden = true;
    return;
  }
  // The native slider, stepper and field jumps all update the same offset.
  const cells = scope.querySelectorAll('.octet');
  function sync() {
    const offset = range.valueAsNumber;
    describe(layerAt(offset));
    cells.forEach((cell,i)=>cell.classList.toggle('adjacent',offset+i>=active.end));
  }
  scope.addEventListener('input',sync);
  scope.querySelector('.steps').addEventListener('click',sync);
  if (!scope.inert) seekLayer();
}
