import { template } from './template.mjs';
import { catalogue, sources } from './examples.mjs';
import { walkthrough } from './package.mjs';

const all = catalogue(sources);
const title = id => all.get(id)[0].release.summary.title;
const repeat = (n, draw) => Array.from({ length: n }, (_, i) => draw(i)).join('');
const fragment = hex => `${hex.slice(0, 4)}…${hex.slice(-4)}`;
const marks = [
  repeat(4, i => `<path d="M1 ${7 + i * 6}c12-12 18 10 30-2"/>`),
  repeat(3, i => `<ellipse cx="${10 + i * 6}" cy="16" rx="7.5" ry="13" transform="rotate(25 16 16)"/>`),
  repeat(5, i => `<path transform="rotate(${i * 14 - 28} 16 28)" d="M16 28V3"/>`)
];
function mark(source) {
  return `<svg aria-hidden="true" viewBox="-1 -1 34 34" fill="none" stroke="currentColor" stroke-width="2.4">${marks[sources.indexOf(source)]}</svg>`;
}
const box = `<svg aria-hidden="true" viewBox="0 0 32 32" fill="var(--paper)" stroke="currentColor" stroke-linejoin="round" stroke-width="1.4">
  <path d="M2 11v10l14 8 14-8V11"/><path d="m2 16 14 8 14-8M16 19v10"/>
  <path d="M2 11 16 3l14 8-14 8z"/><path d="M9 7l14 8v5"/>
</svg>`;

// Publisher centres, then the positions shared by all listings of a title.
const centres = [[170, 162], [227, 449], [553, 286]];
const positions = {
  'coast-atlas': [359, 64], 'tide-tables': [82, 298],
  'radio-repair': [433, 490], circuits: [132, 569], type: [608, 96]
};
const at = ([x, y]) => `left:${x / 7.2}%;top:${y / 6.4}%`;

function orbits(i) {
  const [x, y] = centres[i];
  const [tilt, radius, depth] = [[-29, 193, 123], [27, 184, 111], [-61, 215, 139]][i];
  return `<g class="orbits" data-orbit="${i}" transform="translate(${x} ${y}) rotate(${tilt})">
    ${repeat(25, k => `<ellipse cx="${k * 1.55}" rx="${radius - k * 3.3}" ry="${depth - k * 1.45}" transform="rotate(${k * 2.75})"/>`)}
  </g>`;
}
function traces(source, i) {
  const [x, y] = centres[i];
  return source.collections.map(({ id }) => {
    const [endX, endY] = positions[id];
    const bendX = (x + endX) / 2 + (y - endY) * .28;
    const bendY = (y + endY) / 2 + (endX - x) * .28;
    const d = `M${x} ${y}Q${bendX} ${bendY} ${endX} ${endY}`;
    return `<g class="trace" data-from="${i}" data-to="${id}">
      <path d="${d}"/><path class="traveller" d="${d}" pathLength="100"/>
    </g>`;
  }).join('');
}
function constellation(root) {
  const ids = [...all.keys()];
  root.replaceChildren(template`<div class="sky layout">
    <div class="intro">
      <h2>Anyone can publish.<br>Anyone can <em>discover.</em></h2>
      <p>An OMNIBIN file holds a collection. An open index is a signed list of what’s available. You choose which publishers to trust.</p>
    </div>
    <figure>
      <div class="chart" role="group" aria-label="Explore example indexes and their collections">
        <svg class="network" viewBox="0 0 720 640" preserveAspectRatio="none" fill="none" aria-hidden="true">
          ${repeat(sources.length, orbits)}${sources.map(traces).join('')}
        </svg>
        ${sources.map((source, i) => `<button data-hub="${i}" style="${at(centres[i])}" aria-label="Explore ${source.name} index"><span>${mark(source)}</span><b>${source.name}</b></button>`).join('')}
        ${ids.map(id => `<button data-id="${id}" style="${at(positions[id])}" aria-label="Trace ${title(id)}">${box}<b>${title(id)}</b></button>`).join('')}
      </div>
      <figcaption>Local illustration · Select a publisher or collection</figcaption>
    </figure>
    <div class="inspector" aria-live="polite" aria-atomic="true"></div>
  </div>`);
  const inspector = root.querySelector('.inspector');
  const hubs = root.querySelectorAll('[data-hub]');
  const collections = root.querySelectorAll('[data-id]');
  function trace(node) {
    const { hub, id } = node.dataset;
    const chosen = sources[hub];
    const listings = chosen ? chosen.collections.map(release => ({ source: chosen, release })) : all.get(id);
    for (const path of root.querySelectorAll('.trace')) {
      path.classList.toggle('on', path.dataset.from === hub || path.dataset.to === id);
    }
    hubs.forEach((button, i) => {
      const on = listings.some(({ source }) => source === sources[i]);
      root.querySelector(`[data-orbit="${i}"]`).classList.toggle('on', on);
      button.classList.toggle('on', on);
      button.setAttribute('aria-pressed', String(button === node));
    });
    collections.forEach(button => {
      button.classList.toggle('on', listings.some(({ release }) => release.id === button.dataset.id));
      button.setAttribute('aria-pressed', String(button === node));
    });
    inspector.replaceChildren(template`<div class="subject">${chosen ? mark(chosen) : box}<span>${chosen ? chosen.name : title(id)}</span><small>${chosen ? 'Signed index' : 'OMNIBIN'}</small></div>
      ${listings.map(({ source, release }) => `<div class="listing">
        <span>${chosen ? release.summary.title : source.name}</span>
        <small>${chosen ? 'SHA-256 ' + fragment(release.sha256) : 'Key ' + fragment(source.publisher)}</small>
        <span>Gen ${release.generation}</span></div>`).join('')}`);
  }
  for (const button of [...hubs, ...collections]) button.onclick = () => trace(button);
  trace(collections[0]);
}

function coverArt(id) {
  switch (id) {
    case 'coast-atlas':
      return repeat(34, i => `<path d="M-5 ${75 + i * 3.3}q38 -9 38 -42t32 -31 50 -37"/>`);
    case 'tide-tables':
      return repeat(26, i => `<path d="M-10 ${24 + i * 2.8}q23 ${-38 + i * 3} 57 0t62 0"/>`);
    case 'radio-repair':
      return repeat(15, i => `<circle cx="20" cy="60" r="${4 + i * 6}" stroke-width="${1 + i / 6}"/>`);
    case 'circuits':
      return repeat(8, i => `<g transform="translate(${i * 13} 0)"><path d="M-4-2v42l16 16v68M2-2v36l16 16v22"/><circle cx="18" cy="75" r="3"/><path d="M18 87v36"/></g>`);
    case 'type':
      return '<text x="-8" y="98" font-family="Georgia,serif" font-size="119" fill="currentColor" stroke="none">Aa</text>';
  }
}

function book(id) {
  return `<button class="book" data-id="${id}" aria-label="Inspect ${title(id)}">
    <span class="jacket" aria-hidden="true">
      <span class="book-name">${title(id).replace(' ', '<br>')}</span>
      <svg class="art" viewBox="0 0 100 120" fill="none" stroke="currentColor" stroke-width="1.6">${coverArt(id)}</svg>
      <span class="imprints"></span>
    </span>
  </button>`;
}
function shelf(root) {
  const ids = ['tide-tables', 'coast-atlas', 'type', 'radio-repair', 'circuits'];
  root.replaceChildren(template`<div class="shelf layout">
    <div class="intro">
      <h2>Choose your<br> sources.</h2>
      <p>Anyone can publish a signed index. Combine lists to make your own catalogue. The collections stay in separate OMNIBIN files.</p>
      <fieldset><legend>Local example · Choose publishers</legend>
        ${sources.map(source => `<label>${mark(source)}${source.name}<input type="checkbox" checked></label>`).join('')}
      </fieldset>
    </div>
    <div class="library">
      <div class="books" role="group" aria-label="Select a collection to see who lists it">
        ${ids.map(book).join('')}
        <p hidden>Choose an index to see its collections.</p>
      </div>
      <div class="imprint" aria-live="polite" aria-atomic="true"></div>
    </div>
  </div>`);
  const boxes = [...root.querySelectorAll('input')];
  const books = root.querySelectorAll('.book');
  const imprint = root.querySelector('.imprint');
  let selected = 'coast-atlas';
  function arrange() {
    const groups = catalogue(sources.filter((_, i) => boxes[i].checked));
    if (!groups.has(selected)) selected = ids.find(id => groups.has(id));
    for (const button of books) {
      const id = button.dataset.id;
      const listings = groups.get(id);
      button.hidden = !listings;
      button.setAttribute('aria-pressed', String(id === selected));
      const seals = listings?.map(({ source }) => mark(source)) ?? [];
      button.querySelector('.imprints').replaceChildren(template`${seals.join('')}`);
    }
    root.querySelector('.books p').hidden = !!groups.size;
    if (!selected) {
      imprint.textContent = 'No indexes selected.';
      return;
    }
    const listings = groups.get(selected);
    const different = listings.some(({ release }) => release.sha256 !== listings[0].release.sha256);
    const note = listings.length === 1 ? 'One publisher' : different ? 'Same title, different files' : 'Two publishers, identical file';
    imprint.replaceChildren(template`<div class="caption"><h3>${title(selected)}</h3><span>${note}</span></div>
      ${listings.map(({ source, release }) => `<div class="listing"><span>${mark(source)}${source.name}</span><span>Gen ${release.generation}</span><small>SHA-256 ${fragment(release.sha256)}</small></div>`).join('')}`);
  }
  boxes.forEach(input => input.onchange = arrange);
  books.forEach(button => button.onclick = () => { selected = button.dataset.id; arrange(); });
  arrange();
}

export function mount(root, v, lab) {
  if (v === 'a') constellation(root);
  else if (v === 'b') walkthrough(root);
  else shelf(root);
}
