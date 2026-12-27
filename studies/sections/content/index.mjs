const arrow = `<svg aria-hidden="true" width="22" height="20" viewBox="0 0 22 20" fill="none" stroke="currentColor" stroke-width="1.6"><path d="M1 10H20M12 2l8 8-8 8"/></svg>`;
const action = `<button class="configure" type="button">Configure ${arrow}</button>`;
const count = `<output class="count"></output>`;

function choice(item, detail = '') {
  return `<button class="choice" type="button" data-item="${item}" aria-label="${item}">${detail}<span class="label"><i aria-hidden="true"></i>${item}</span></button>`;
}

// Templates contain only authored illustrations, copy and fixed catalogue entries.
// Use textContent for all browser inputs and changing readouts.
function render(node, template) {
  const range = document.createRange();
  range.selectNodeContents(node);
  node.replaceChildren(range.createContextualFragment(template));
}

async function collection(root, lab) {
  const {materials, object} = await import('./objects.mjs');
  render(root, `<div class="collection wrap">
    <header><h2>What would you put on yours?</h2>
      <p>Pick the things you’d like to keep close, even without the internet.</p></header>
    ${materials}
    <div class="objects">${lab.items.map(item => choice(item, object(item))).join('')}</div>
    <div class="selection">${count}<button type="button" class="all"></button>${action}</div>
  </div>`);
  const all = root.querySelector('.all');
  all.onclick = () => lab.set({items: lab.state.items.length === lab.items.length ? [] : [...lab.items]});
  lab.watch(({items}) => { all.textContent = items.length === lab.items.length ? 'Clear all' : 'Select all'; });
}

export async function mount(root, v, lab) {
  if (v === 'a') await collection(root, lab);
  if (v === 'b') {
    const {compose} = await import('./storage.mjs');
    compose(root, lab, {choice, count, action, render});
  }
  if (v === 'c') {
    const {samples} = await import('./samples.mjs');
    samples(root, lab, {choice, count, action, render});
  }
  const buttons = [...root.querySelectorAll('[data-item]')];
  const output = root.querySelector('.count');
  for (const button of buttons) {
    button.onclick = () => {
      const {items} = lab.state;
      const item = button.dataset.item;
      lab.set({items: items.includes(item) ? items.filter(name => name !== item) : [...items, item]});
    };
  }
  root.querySelector('.configure').onclick = () => lab.go('configure');
  lab.watch(({items}) => {
    for (const button of buttons) button.setAttribute('aria-pressed', items.includes(button.dataset.item));
    output.textContent = `${items.length} of ${lab.items.length} selected`;
  });
}
