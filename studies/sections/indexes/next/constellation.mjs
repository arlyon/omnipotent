import { sources } from '../examples.mjs';
import { titles } from './trace.mjs';

const repeat = (count, draw) => Array.from({ length: count }, (_, i) => draw(i)).join('');
const marks = [
  repeat(4, i => `<path d="M2 ${10 + i * 6}c12-12 20 10 32-2"/>`),
  repeat(3, i => `<ellipse cx="${12 + i * 6}" cy="18" rx="7.5" ry="14" transform="rotate(25 18 18)"/>`),
  repeat(7, i => `<path transform="rotate(${i * 13 - 39} 18 31)" d="M18 31V4"/>`)
];

export function mark(source) {
  return `<svg viewBox="0 0 36 36" fill="none" stroke="currentColor" stroke-width="2.6" aria-hidden="true">${marks[sources.indexOf(source)]}</svg>`;
}

const drawings = {
  'coast-atlas': `
    <path d="M3 13 17 6l15 6 13-6v29l-13 7-15-6-14 7Z"/>
    <path fill="var(--tint)" d="m3 13 14-7 15 6 13-6v10l-8 5-2 5-4-1-7 5-3-9-4 6-6-2-8 5Z"/>
    <path d="M17 6v30m15-24v30"/>
    <path stroke-width="1.2" d="m3 34 8-5 6 2 3-4 3 7 9-6 5 2 3-7 5-3M6 15l7-3M6 19l5-2"/>`,
  'tide-tables': `
    <path d="m4 10 34-4 6 5v26l-34 5-6-5Z"/><path fill="var(--tint)" d="m4 10 6 5v27l-6-5Z"/>
    <path d="m10 15 34-4M8 8l6 6m18-7 6 5M15 23l4-.5m3-1 4-.5m3-1 4-.5m3-1 4-.5"/>
    <path d="M15 33q4-11 9-5t8 0 8-4m-25 13q4-11 9-5t8 0 8-4"/>`,
  'radio-repair': `
    <path d="m37 18-17-15M7 17l5-5 31 4 2 2v19l-5 5-35-4V19Z"/>
    <path fill="var(--tint)" d="m40 22 5-5v20l-5 5Z"/>
    <path d="m6 18 34 4m-30-7 32 4M9 22l17 2v12L9 34Zm21 4 7 1"/>
    <path stroke-width="1.2" d="m9 25 17 2M9 28l17 2M9 31l17 2"/><circle cx="33" cy="33" r="3.5"/>`,
  circuits: `
    <path d="M3 17 24 6l21 11v11L24 40 3 28Z"/><path fill="var(--tint)" d="m3 24 21 12 21-12v4L24 40 3 28Z"/>
    <path d="m3 17 21 12 21-12M24 29v11M16 17l8-4 8 4-8 5Z"/>
    <path stroke-width="1.4" d="m9 17 5-3h3l4-2m-8 8 4-2m0 5 3-2m1 4 3-2m3 2 9-5v-2l3-1m-7-2 3-2M7 23l13 7m9 0 12-7"/>`,
  type: `
    <path d="M8 11 34 5l6 4v28l-26 6-6-4Z"/><path fill="var(--tint)" d="m8 11 6 4v28l-6-4Z"/>
    <path d="m14 15 26-6M11 9l5 3 22-5"/>
    <path fill="currentColor" stroke="none" transform="translate(17 36) skewY(-14)" d="M0 0v-1h2l6-16h2l6 16h2v1h-8v-1h2l-1.5-4H5L3.5-1H6v1ZM5.5-6.5h4.4L7.7-13Z"/>`
};

// The drawing and the buttons share one set of anchors, even when the chart
// stretches vertically to leave room for full-size labels on small screens.
const hubs = [[174, 160], [229, 445], [548, 294]];
const positions = {
  'coast-atlas': [361, 55], 'tide-tables': [91, 306], type: [588, 117],
  'radio-repair': [448, 514], circuits: [117, 588]
};
const at = ([x, y]) => `left:${x / 7.2}%;top:${y / 6.5}%`;

function orbit([x, y], i) {
  const [tilt, radius, depth] = [[-29, 200, 118], [27, 180, 111], [-61, 218, 133]][i];
  return `<g class="orbit" data-from="${i}" transform="translate(${x} ${y}) rotate(${tilt})">
    ${repeat(31, k => `<ellipse cx="${k * 1.32}" rx="${radius - k * 2.7}" ry="${depth - k * 1.25}" transform="rotate(${k * 2.25})"/>`)}
  </g>`;
}

// Curve away from the switch labels so every connection stays legible.
const bends = [
  { 'coast-atlas': [235, 46], 'tide-tables': [-80, 180] },
  { 'radio-repair': [373, 406], circuits: [103, 452] },
  { 'coast-atlas': [403, 213], 'radio-repair': [384, 336], type: [667, 199] }
];
function routes(source, i) {
  const [x, y] = hubs[i];
  return source.collections.map(({ id }) => {
    const d = `M${x} ${y}Q${bends[i][id]} ${positions[id]}`;
    return `<g class="route" data-from="${i}" data-to="${id}">
      <path d="${d}"/><path class="bead" d="${d}" pathLength="100"/>
    </g>`;
  }).join('');
}

function indexButton(source, i) {
  return `<button type="button" class="hub" role="switch" aria-label="${source.name} index" data-from="${i}" style="${at(hubs[i])}">
    <span class="seal">${mark(source)}</span>
    <span class="name">${source.name}<span class="switch" aria-hidden="true"></span></span>
  </button>`;
}

function collectionButton([id, listings]) {
  const title = listings[0].release.summary.title;
  return `<button type="button" class="collection" data-id="${id}" aria-label="Trace ${title}" style="${at(positions[id])}">
    <svg viewBox="0 0 48 48" fill="var(--paper)" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round" aria-hidden="true">${drawings[id]}</svg>
    <span class="name">${title}</span>
  </button>`;
}

export function constellation() {
  return `<figure>
    <div class="chart" role="group" aria-label="Example indexes and collections" aria-describedby="instructions">
      <svg class="lines" viewBox="0 0 720 650" preserveAspectRatio="none" fill="none" aria-hidden="true">
        ${hubs.map(orbit).join('')}${sources.map(routes).join('')}
      </svg>
      ${sources.map(indexButton).join('')}
      ${[...titles].map(collectionButton).join('')}
    </div>
    <figcaption id="instructions">Local example · Toggle an&nbsp;index or trace a&nbsp;collection.</figcaption>
  </figure>`;
}
