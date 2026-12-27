import {icon} from '../../configure/drawings.mjs';

const ideas = {
  Wikipedia: 'An offline edition of the encyclopaedia.',
  Education: 'Geometry lessons with interactive diagrams.',
  Games: 'Puzzle games to play in your browser.',
  Apps: 'Small tools, from calculators to almanacs.',
  Books: 'Novels to take with you on an e-reader.',
  Maps: 'Street maps you can open without a signal.',
  Reference: 'Service manuals and parts lists for repairs.',
  'AI models': 'Model files to run on a compatible computer.',
  Research: 'Papers and the data behind them.',
  'Your files': 'Your own photographs, recordings and notes.'
};

export function toggleItem(items, item) {
  return items.includes(item) ? items.filter(name => name !== item) : [...items, item];
}

function pick(item, art = '', detail = '') {
  return `<button type="button" class="pick" data-item="${item}">${art}
    <span class="label"><i>${icon('plus')}${icon('check')}</i>${item}</span>${detail}</button>`;
}
const action = `<div class="actions"><output class="count"></output>
  <button type="button" class="configure">Configure ${icon('arrow')}</button></div>`;

// The templates use authored art, copy and the fixed catalogue only.
function render(root, markup) {
  const range = document.createRange();
  range.selectNodeContents(root);
  root.replaceChildren(range.createContextualFragment(markup));
}

async function spread(root) {
  const {materials, object} = await import('../objects.mjs');
  render(root, `<div class="spread">
    <header><h2>What would you put on <span>yours?</span></h2>
      <p>A workshop full of service manuals? A lifetime of books? A few good games? Choose what you’d take offline.</p></header>
    ${materials}
    ${Object.keys(ideas).map(item => pick(item, object(item))).join('')}
    ${action}
  </div>`);
  const caption = root.querySelector('p');
  const instruction = caption.textContent;
  function describe() {
    const current = root.querySelector('.pick:focus-visible') || root.querySelector('.pick:hover');
    caption.textContent = current ? ideas[current.dataset.item] : instruction;
  }
  for (const button of root.querySelectorAll('.pick')) {
    button.setAttribute('aria-description', ideas[button.dataset.item]);
    button.onfocus = button.onblur = button.onpointerenter = button.onpointerleave = describe;
  }
}

export async function mount(root, v, lab) {
  if (v === 'd') await spread(root);
  else if (v === 'e') {
    const {capacity} = await import('./capacity.mjs');
    capacity(root, lab, {pick, action, render});
  } else {
    const {scenes} = await import('./scenes.mjs');
    scenes(root, lab, {pick, action, render});
  }
  const picks = [...root.querySelectorAll('.pick')];
  const count = root.querySelector('.count');
  for (const button of picks) {
    button.onclick = () => lab.set({items: toggleItem(lab.state.items, button.dataset.item)});
  }
  root.querySelector('.configure').onclick = () => lab.go('configure');
  let previous;
  lab.watch(({items}) => {
    const selection = items.join(',');
    if (selection === previous) return;
    previous = selection;
    for (const button of picks) button.setAttribute('aria-pressed', items.includes(button.dataset.item));
    count.textContent = `${items.length} selected`;
  });
}
