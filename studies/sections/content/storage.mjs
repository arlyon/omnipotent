import {examples, measure, amount} from './measure.mjs';

const outline = 'M12 1H288Q299 1 299 12V398Q299 409 288 409H12Q1 409 1 398V230L30 200V178H13V143H30V120L1 92V12Q1 1 12 1Z';
const card = `<svg class="micro" aria-hidden="true" viewBox="-34 -15 370 451">
  <defs>
    <linearGradient id="foil" x1="0" y1=".25" x2="1" y2=".65">
      <stop stop-color="#c88836"/><stop offset=".25" stop-color="#eac27b"/><stop offset=".41" stop-color="#ffda8e"/><stop offset=".55" stop-color="#eecc83"/><stop offset=".87" stop-color="#bb8034"/><stop offset="1" stop-color="#eab553"/>
    </linearGradient>
    <linearGradient id="rim" x1="0" y1="0" x2="1" y2=".85">
      <stop stop-color="#5b5b5c"/><stop offset=".6" stop-color="#2a292b"/><stop offset="1" stop-color="#171619"/>
    </linearGradient>
    <linearGradient id="matte" x1="0" y1="0" x2=".78" y2="1">
      <stop stop-color="#37373a"/><stop offset="1" stop-color="#151518"/>
    </linearGradient>
    <filter id="grain"><feTurbulence type="fractalNoise" baseFrequency=".77" numOctaves="3" stitchTiles="stitch"/></filter>
    <clipPath id="card-shape"><path d="${outline}"/></clipPath>
    <clipPath id="fill-shape"><rect x="21" y="317" width="258" height="38" rx="3"/></clipPath>
  </defs>
  <path d="${outline}" transform="translate(0 10)" stroke="#171516" stroke-linejoin="round" stroke-width="3" fill="#0e0f13"/>
  <path d="${outline}" transform="translate(0 6)" stroke="#464447" stroke-width="2" fill="url(#rim)"/>
  <path d="${outline}" stroke="#6a686a" stroke-width="2" fill="url(#matte)"/>
  <g clip-path="url(#card-shape)">
    <path d="M-2 201Q35 201 110 149T310 116V270Q190 272 127 236T-2 221Z" fill="var(--shell)"/>
    ${Array.from({length: 22}, (_,i)=>`<path d="M0 ${175+i*4}C110 ${79+i*6} 197 ${273-i*5} 306 ${160-i*3}" stroke="var(--trim)" stroke-width="1.15" fill="none"/>`).join('')}
    <rect width="300" height="409" filter="url(#grain)" opacity=".14"/>
  </g>
  <path d="M46 2V83Q46 90 53 90H275Q282 90 282 83V2" stroke="#121216" fill="#252528"/>
  ${Array.from({length:8}, (_,i)=>`<g transform="translate(${50+i*29} 2)">
    <rect width="25" height="82" fill="#1b1b1d" stroke="#424145" rx="3"/>
    <rect y="${i===3||i===5?1:9}" x="1" width="23" height="${i===3||i===5?79:71}" rx="2" fill="url(#foil)"/>
    <path d="M2 78V11H23" stroke="#ffde9c" stroke-opacity=".65" fill="none"/>
    <path d="M10 18V45M16 38V64" stroke="#936a27" opacity=".24"/>
  </g>`).join('')}
  <path d="M20 50 28 39 36 50Z" fill="#e9e5dd"/>
  <path d="M13 377Q13 372 19 372H281Q287 372 287 377L292 399H8Z" stroke="#111013" fill="url(#rim)"/>
  <path d="M16 377Q16 375 20 375H280Q284 375 284 377" stroke="#6b6a66" fill="none"/>
  <rect x="21" y="317" width="258" height="38" rx="3" fill="#151518" stroke="#878681"/>
  <g clip-path="url(#fill-shape)">
    <rect class="fill" x="21" y="317" width="258" height="38" fill="url(#foil)"/>
    ${Array.from({length: 49}, (_,i)=>`<path d="M${21+(i+1)*258/50} 317v38" stroke="#232225" stroke-width="1.6"/>`).join('')}
  </g>
  <g fill="#f7f3e8" font-family="Arial,sans-serif">
    <text x="20" y="302" class="capacity" font-size="46" font-weight="600" letter-spacing="-2"/>
    <text x="279" y="301" font-size="20" text-anchor="end">microSD</text>
  </g>
</svg>`;

export function compose(root, lab, {choice, count, action, render}) {
  const files = Object.entries(examples);
  const other = lab.items.filter(item => !examples[item] && item !== 'Your files');
  render(root, `<div class="composer wrap">
    <header><h2>What fits on yours?</h2><p>Fill a microSD card with sample files, or measure your own. Nothing gets uploaded.</p></header>
    <div class="bench">
      <div class="sizes" role="group" aria-label="Card size in gigabytes">
        ${lab.sizes.map(gb=>`<button type="button" aria-label="${gb} GB">${gb}</button>`).join('')}<span>GB</span>
      </div>
      ${card}
      <div class="mix">
        <div class="reading"><output class="used"></output><span class="percent"></span></div>
        <label class="copies">Repeat sample mix <output></output>
          <input type="range" value="1" min="1" aria-label="Number of sample sets">
        </label>
        <div class="note"></div>
      </div>
    </div>
    <div class="manifest">
      <div class="measured">
        ${files.map(([item, entry])=>choice(item, `<span class="example">${entry.label}</span><span class="amount">${amount(entry.bytes)}</span>`)).join('')}
        <div class="local">${choice('Your files', '<span class="amount"></span>')}
          <label>Choose files<input type="file" multiple aria-label="Choose files to measure locally"></label>
        </div>
      </div>
      <details class="sources"><summary>File sizes &amp; sources</summary>
        <p>Decimal units: 1 GB = 1,000,000,000 bytes. This compares raw file sizes to the nominal capacity, before formatting or packaging. Only categories and card size carry over to Configure.</p>
        <dl>${files.map(([item, entry])=>`<dt>${item} · ${entry.bytes.toLocaleString('en')} B</dt><dd>${entry.source}</dd>`).join('')}</dl>
        <p>Your files stay on this device. The calculator only reads their sizes.</p>
      </details>
      <p class="unmeasured">Size depends on edition · not counted</p>
      <div class="more">${other.map(item=>choice(item)).join('')}</div>
      <div class="selection">${count}${action}</div>
    </div>
  </div>`);
  const find = selector => root.querySelector(selector);
  const sizes = [...root.querySelectorAll('.sizes button')];
  for (const [item, {label, bytes}] of files) {
    find(`[data-item="${item}"]`).setAttribute('aria-description', `${label}, ${amount(bytes)}`);
  }
  const local = find('[type=file]');
  const copies = find('[type=range]');
  let localBytes;
  let lastUnit;
  function update(state) {
    const single = measure(state, localBytes);
    // Adding an unmeasured edition must not change the measured mix. Retain
    // the repeat count across card changes, capped by the new capacity.
    const result = single.total === lastUnit ? measure(state, localBytes, +copies.value) : single;
    lastUnit = single.total;
    const {unknown, limit, sets, total, capacity, fraction} = result;
    sizes.forEach((button, i) => button.setAttribute('aria-pressed', lab.sizes[i] === state.storage));
    find('.capacity').textContent = `${state.storage} GB`;
    find('.local .amount').textContent = localBytes == null ? '' : amount(localBytes);
    find('.fill').style.scale = `${Math.min(1, fraction)} 1`;
    find('.used').textContent = `${amount(total)} of ${amount(capacity)}`;
    const percent = fraction * 100;
    let label = `${Number(percent.toFixed(2))}%`;
    if (total > capacity) label = 'Over capacity';
    else if (total < capacity && percent > 99.99) label = '> 99.99%';
    else if (percent > 0 && percent < .01) label = '< 0.01%';
    find('.percent').textContent = label;
    copies.max = Math.max(limit, 1);
    copies.value = sets;
    copies.disabled = limit < 2;
    find('.copies output').textContent = `× ${sets.toLocaleString('en')}`;
    const excluded = unknown.length ? `Not counted: ${unknown.join(', ')}.` : '';
    find('.note').textContent = total > capacity ? `Choose a larger card or fewer files. ${excluded}` :
      excluded || (total ? 'Sample sizes only, before formatting.' : 'Pick a sample to try repeating the mix.');
  }
  sizes.forEach((button,i) => { button.onclick = () => lab.set({storage: lab.sizes[i]}); });
  copies.oninput = () => update(lab.state);
  local.onchange = () => {
    if (!local.files.length) return;
    localBytes = [...local.files].reduce((sum, file) => sum + file.size, 0);
    local.value = '';
    const {items} = lab.state;
    if (items.includes('Your files')) update(lab.state);
    else lab.set({items: [...items, 'Your files']});
  };
  lab.watch(update);
}
