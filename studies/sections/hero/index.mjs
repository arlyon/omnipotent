import { infrastructure } from './infrastructure.mjs';
import { library } from './library.mjs';

const arrow = '<svg aria-hidden="true" width="18" height="18" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.45"><path d="M2 9H16M10 3l6 6-6 6"/></svg>';
const finish = '<div class="palette"></div>';
const description = `<div class="intro">
  <p>Distribute, discover and use digital things independently of the internet.</p>
  <div class="actions">
    <button type="button" class="build">Build yours ${arrow}</button>
    <a data-workbench="device">Try it live ${arrow}</a>
  </div>
</div>`;
const device = '<div class="machine" aria-keyshortcuts="ArrowLeft ArrowRight ArrowUp ArrowDown Home"></div>';

function industrial() {
  return `<div class="stage wrap">
    <div class="copy">
      <h1>A small machine for enormous things<span>.</span></h1>
      ${description}
      ${finish}
    </div>
    <figure class="studio">
      <div class="pedestal">${device}</div>
      <figcaption>
        <span class="turn"><svg aria-hidden="true" width="25" height="20" viewBox="0 0 25 20" stroke="currentColor" fill="none" stroke-width="1.3"><path d="M10 14C4 13.5 1 12 1 9s5-5 11-5 12 2 12 5c0 2-3 4-8 5M7 10l4 4-5 3"/></svg>Drag to turn</span>
        <button type="button" class="mechanism" aria-expanded="false">
          <svg aria-hidden="true" width="21" height="21" viewBox="0 0 21 21" stroke="currentColor" fill="none" stroke-width="1.35"><path d="M3 10.5h15M7 5l3.5-3.5L14 5m-3.5-3.5V8M7 16l3.5 3.5L14 16m-3.5 3.5V13"/></svg>
          <span>Open case</span>
        </button>
      </figcaption>
    </figure>
  </div>`;
}

export function mount(root, v, lab) {
  const headline = 'A small machine for <span>enormous things.</span>';
  const section = v === 'a' ? industrial() : v === 'b'
    ? infrastructure(headline, description, device, finish)
    : library(headline, description, device);
  const markup = `<div class="hero">
    <header class="wrap">
      <div class="brand"><svg aria-hidden="true" width="32" height="32" viewBox="0 0 32 32"><rect width="32" height="32" rx="6" fill="var(--accent)"/><path fill="var(--paper)" d="M5 24V8h5v11h4V8h5v11h4V8h4v16H5Z"/></svg>Omnipotent</div>
      ${v === 'c' ? finish : ''}
      <nav aria-label="Product"><a href="/docs/" target="_top">Docs</a><a data-workbench="build">Workbench ${arrow}</a></nav>
    </header>
    ${section}
    <p class="fallback">Static preview in the Original finish.</p>
  </div>`;
  root.replaceChildren(document.createRange().createContextualFragment(markup));
  root.firstElementChild.classList.add(v);
  const get = selector => root.querySelector(selector);
  lab.swatches(get('.palette'));
  const model = lab.cad(get('.machine'), v === 'a' ? { yaw: .4, pitch: -.22 } :
    v === 'b' ? { yaw: -.3, pitch: .36 } : { yaw: .18, pitch: .08 });
  get('.build').onclick = () => lab.go('configure');
  if (v === 'b') {
    const routes = root.querySelectorAll('.route');
    for (const route of routes) route.onclick = () => {
      if (!lab.reduced.matches && route.getAttribute('aria-pressed') === 'true') {
        for (const pulse of route.querySelector('.packet').getAnimations()) pulse.currentTime = 0;
      }
      for (const button of routes) button.setAttribute('aria-pressed', String(button === route));
    };
    return;
  }
  const action = get('.mechanism');
  const label = action.querySelector('span');
  const initial = label.textContent;
  const expandedLabel = v === 'a' ? 'Close case' : 'Zoom out';
  action.onclick = () => {
    const expanded = action.getAttribute('aria-expanded') !== 'true';
    action.setAttribute('aria-expanded', String(expanded));
    label.textContent = expanded ? expandedLabel : initial;
    if (v === 'a') model.open(expanded);
  };
}
