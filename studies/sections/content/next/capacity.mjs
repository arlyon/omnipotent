import {examples, amount, measure} from '../measure.mjs';
import {stamp} from '../../configure/drawings.mjs';

const number = n => n.toLocaleString('en');
const copies = (n, multiple) => multiple ? (n === 1 ? 'set' : 'sets') : (n === 1 ? 'copy' : 'copies');
const files = ['Apps', 'Reference', 'Education', 'AI models', 'Your files'];
const repeat = (length, draw) => Array.from({length}, (_, i) => draw(i)).join('');

// Choose a legible unit once per sample, not per slider position. Changing the
// card can then double the paper density without secretly changing the scale.
export function comparison(state, localBytes, maxGB) {
  const selected = measure(state, localBytes);
  const preview = state.items.length === selected.unknown.length;
  const {total, limit} = preview ? measure({...state, items: ['Apps']}) : selected;
  const ideal = total ? maxGB * 1e9 / total / 360 : 1;
  const decade = 10 ** Math.floor(Math.log10(Math.max(1, ideal)));
  const unit = decade * [1, 2, 5, 10].find(n => n * decade >= ideal);
  return {preview, total, limit, unknown: selected.unknown, unit, sheets: Math.ceil(limit / unit)};
}

const chip = `<g stroke-linejoin="round" filter="url(#shade)">
  <defs>
    <linearGradient id="body" x2=".8" y2="1"><stop stop-color="#38383b"/><stop offset="1" stop-color="#101013"/></linearGradient>
    <linearGradient id="contact" x2="1" y2=".35"><stop stop-color="#cb873d"/><stop offset=".5" stop-color="#ffe196"/><stop offset="1" stop-color="#da9d54"/></linearGradient>
    <path id="laminate" d="M-49-71H49Q52-71 52-68V68Q52 71 49 71H-49Q-52 71-52 68V9L-42-1V-9H-48V-21H-42V-30L-52-40V-68Q-52-71-49-71Z"/>
  </defs>
  <use href="#laminate" stroke="#101013" y="3"/>
  <use href="#laminate" stroke="#706e6c" fill="url(#body)"/>
  <path d="M-38-70v32h84v-32" stroke="#191719" stroke-width="2" fill="none"/>
  ${repeat(8, i => `<rect x="${-36+10.3*i}" y="${i===3||i===5 ? -70 : -67}" width="8.8" height="${i===3||i===5 ? 30 : 27}" rx=".7" fill="url(#contact)"/>`)}
  <path d="M-52 15Q-17 14 2-8T52-29V11Q24 29-7 18T-52 22Z" fill="var(--shell)"/>
  ${repeat(13,i=>`<path d="M-42 ${-11+i*2.6}C-16 ${17-i*1.6} 14 ${-29+i*3} 52 ${i*2.2-18}" stroke="var(--trim)" fill="none" stroke-width=".55"/>`)}
  <path d="M-46 66l1-5h90l1 5Z" fill="#38383b" stroke="#666268"/>
  <text class="gb" x="0" y="51" fill="#fff" text-anchor="middle" font-family="Arial,sans-serif" font-weight="bold" font-size="20"/>
</g>`;

const fan = `<svg class="fan" viewBox="-330 -330 660 496" aria-hidden="true">
  <defs>
    <filter id="shade" width="160%" height="160%" x="-30%" y="-20%"><feDropShadow dx="1" dy="7" stdDeviation="5" flood-color="#151516" flood-opacity=".28"/></filter>
    <path id="page" d="M-58-112V-304H37L58-283V-112Z"/>
    <g id="leaf" stroke="var(--ink)" stroke-width=".85" stroke-linejoin="round">
      <use href="#page" x="2" y="2" fill="var(--panel)"/>
      <use href="#page"/>
      <path d="M37-304v21h21" fill="var(--wash)"/><path d="M-49-292h44m-44 6h30" stroke-width="2"/>
      <path d="M-49-272h98v75h-98zM-49-127h38m42 0h18" fill="none"/>
      ${repeat(9, i => `<path d="M-49 ${i*6-188}h${i===8?40:98}"/>`)}
    </g>
  </defs>
  <g class="leaves" fill="var(--paper)"></g>${chip}
</svg>`;

function leaves(n) {
  // One continuous sweep. Keep the exposed face detailed, even when a tiny
  // number of copies would leave only one sheet in the fan.
  if (!n) return '';
  return repeat(n, i => {
    const angle = n === 1 ? 0 : -108 + i*216/(n-1);
    const last = i === n-1;
    return `<g transform="rotate(${angle.toFixed(3)})">
      <use href="#leaf" fill="${last ? 'var(--shell)' : i%10 ? 'var(--paper)' : 'var(--wash)'}"/>
      ${last ? `<g transform="translate(0 -234)" fill="none" stroke="var(--ink)">
        ${repeat(20, j => `<ellipse rx="39" ry="${3+j*1.55}" transform="rotate(${j*8})"/>`)}
      </g>` : ''}
    </g>`;
  });
}

export function capacity(root, lab, {pick, action, render}) {
  const other = lab.items.filter(item => !files.includes(item));
  render(root, `<div class="capacity">
    <header><h2>What fits<span>?</span></h2><p>Pick files to make a set. Slide to compare microSD cards.</p></header>
    <div class="result" role="status"><div class="limit"></div><p class="unit"></p>
      <p class="assumption">Nominal capacity, before formatting or packaging.</p><p class="excluded"></p></div>
    <figure>${fan}
      <figcaption><span class="density"></span>
        <input type="range" min="0" max="${lab.sizes.length-1}" aria-label="microSD capacity">
        <div class="sizes">${lab.sizes.map(size=>`<button type="button" aria-label="${size} GB">${size}</button>`).join('')}</div>
      </figcaption>
    </figure>
    <div class="samples" role="group" aria-label="Files in one comparison set">
      ${files.map(item => `<div>${pick(item, stamp(item), `<span class="detail">${examples[item]?.label ?? 'Size unknown'}</span><span class="bytes">${examples[item] ? amount(examples[item].bytes) : ''}</span>`)}
        ${item === 'Your files' ? `<label class="local">Choose files<input type="file" multiple aria-label="Choose files to measure locally"></label>` : ''}</div>`).join('')}
    </div>
    <div class="foot">
      <details><summary>Sizes &amp; sources</summary>
        <p class="raw"></p>
        <p>One set includes one of each selected sample. Divide the card’s nominal bytes by the raw set size and round down. The last sheet may be partial.</p>
        <p>1 GB = 1,000,000,000 bytes. Usable space will be lower after formatting and adding OMNIBIN containers and indexes. This compares example files, not entire categories.</p>
        <dl>${Object.values(examples).map(entry=>`<dt>${entry.label} · ${number(entry.bytes)} B</dt><dd>${entry.source}</dd>`).join('')}</dl>
        <p>Model files are for use on another computer. Only file sizes are read here. Nothing is uploaded. Only categories and card capacity carry over to Configure.</p>
      </details>
      <details><summary>Other picks</summary><p>Sizes depend on the edition. Not included in the count.</p>
        <div class="others">${other.map(item => pick(item)).join('')}</div>
      </details>
      ${action}
    </div>
  </div>`);
  const find = selector => root.querySelector(selector);
  const slider = find('[type=range]');
  const local = find('[type=file]');
  const sizes = [...root.querySelectorAll('.sizes button')];
  let localBytes;
  let previous;
  function show(state) {
    const key = `${state.storage}:${state.items}:${localBytes}`;
    if (previous === key) return;
    previous = key;
    const {preview, total, limit, unknown, unit, sheets} = comparison(state, localBytes, lab.sizes.at(-1));
    const known = state.items.filter(item => !unknown.includes(item));
    const label = preview ? 'the Almanac sample' : examples[known[0]]?.label || 'your files';
    const multiple = known.length > 1;
    const unitLabel = copies(limit, multiple) + (multiple ? '' : ` of ${label}`);
    const cardSize = `${state.storage} GB`;
    find('.gb').textContent = cardSize;
    slider.value = lab.sizes.indexOf(state.storage);
    slider.setAttribute('aria-valuetext', cardSize);
    sizes.forEach((button,i) => button.setAttribute('aria-pressed',lab.sizes[i]===state.storage));
    const display = find('.limit');
    display.textContent = total ? number(limit) : '0 B';
    display.style.setProperty('--digits', display.textContent.length);
    find('.unit').textContent = total ? `${unitLabel} (${amount(total).replace(' ', '\u00a0')})` : 'Empty files have no raw data to measure.';
    find('.excluded').textContent = unknown.length ? `Size unknown, not counted: ${unknown.join(', ')}.` : '';
    const density = sheets ? `Up to ${number(unit)} ${copies(unit, multiple)} per sheet` : (total ? 'Too large for this card' : 'Choose non-empty files');
    find('.density').textContent = `${cardSize} · ${density}`;
    find('.raw').textContent = `${number(state.storage * 1e9)} B nominal · ${number(total)} B per ${preview ? 'Almanac sample' : 'set'}.`;
    render(find('.leaves'), leaves(sheets));
  }
  sizes.forEach((button, i) => { button.onclick = () => lab.set({storage: lab.sizes[i]}); });
  slider.oninput = () => lab.set({storage:lab.sizes[slider.valueAsNumber]});
  local.onchange = () => {
    if (!local.files.length) return;
    localBytes = [...local.files].reduce((sum, file)=>sum + file.size, 0);
    find('[data-item="Your files"] .detail').textContent = `${local.files.length} local ${local.files.length === 1 ? 'file' : 'files'} · ${amount(localBytes)}`;
    local.value = '';
    const {items} = lab.state;
    if (!items.includes('Your files')) lab.set({items: [...items,'Your files']});
    else show(lab.state);
  };
  lab.watch(show);
}
