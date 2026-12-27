import { sources } from '../examples.mjs';
import { template } from '../template.mjs';
import { constellation, mark } from './constellation.mjs';
import { trace } from './trace.mjs';

function explanation({ listings, visible, sharedFile }) {
  if (!visible.length) return 'No listing left. A copy on your microSD card would still work.';
  if (visible.length > 1) return sharedFile
    ? 'Both indexes list the same file. A friend could hand it to you on a microSD card.'
    : 'Same title, different files. The fingerprints tell them apart.';
  const [{ source }] = visible;
  if (listings.length === 1) return `Only ${source.name} lists this collection. Switch it off to see what changes.`;
  return sharedFile
    ? `You can still find the very same file through ${source.name}.`
    : `Only ${source.name}’s edition is listed now. The other has a different fingerprint.`;
}

function listing({ source, release }, enabled) {
  const hash = release.sha256;
  const digest = `SHA-256 ${hash.slice(0, 6)}…${hash.slice(-6)}`;
  return `<div class="listing">
    ${mark(source)}${source.name}
    <span>${enabled.has(source) ? digest : 'Index off'}</span>
  </div>`;
}

export function mount(root, v, lab) {
  root.replaceChildren(template`<div class="layout">
    <div class="intro">
      <h2>No single store.<br>No single <span>gatekeeper.</span></h2>
      <p>A school could publish its curriculum. A repair group could share a catalog of manuals. Anyone can publish an index, a signed list of collections. You choose which ones to follow.</p>
    </div>
    ${constellation()}
    <div class="detail" role="status" aria-atomic="true"></div>
  </div>`);

  const enabled = new Set(sources);
  const hubs = root.querySelectorAll('.hub');
  const buttons = root.querySelectorAll('.collection');
  const connections = root.querySelectorAll('[data-from]');
  const detail = root.querySelector('.detail');
  let selected = 'coast-atlas';

  function draw(changedSource) {
    const result = trace(selected, enabled);
    for (const node of connections) {
      const source = sources[node.dataset.from];
      const linked = result.visible.some(item => item.source === source);
      node.classList.toggle('linked', linked && (!node.dataset.to || node.dataset.to === selected));
      node.classList.toggle('off', !enabled.has(source));
    }
    hubs.forEach((hub, i) => hub.setAttribute('aria-checked', String(enabled.has(sources[i]))));
    for (const button of buttons) {
      const id = button.dataset.id;
      const unlisted = !trace(id, enabled).visible.length;
      button.classList.toggle('unlisted', unlisted);
      button.ariaDescription = unlisted ? 'No selected index lists this collection.' : null;
      button.setAttribute('aria-pressed', String(id === selected));
    }
    // Avoid announcing an unchanged file when an unrelated index switches.
    if (changedSource && !result.listings.some(item => item.source === changedSource)) return;
    detail.replaceChildren(template`
      <div class="heading">${result.listings[0].release.summary.title}<span>OMNIBIN</span></div>
      ${result.listings.map(entry => listing(entry, enabled)).join('')}
      <p>${explanation(result)}</p>`);
  }

  hubs.forEach((hub, i) => hub.onclick = () => {
    const source = sources[i];
    if (!enabled.delete(source)) enabled.add(source);
    draw(source);
  });
  buttons.forEach(button => button.onclick = () => {
    if (selected === button.dataset.id) return;
    selected = button.dataset.id;
    draw();
  });
  draw();
}
