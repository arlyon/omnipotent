import { paintPreview } from '../../../../js/preview-ink.mjs';
import { enclosureDefs, enclosure } from '../../hardware/next/enclosure.mjs';
import { cover } from '../../paths/next/editions.mjs';
import { globe } from './globe.mjs';
import { publications } from '../../search/next/samples.mjs';

const arrow = '<svg aria-hidden="true" width="18" height="18" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.45"><path d="M2 9H16M10 3l6 6-6 6"/></svg>';

// A slot is the distance between consecutive titles. Keep phase continuous
// across reversals; only wrap a cover after it has cleared the frame.
function flow(stream, reduced) {
  const books = [...stream.children];
  let phase = 0, boost = 0, last, frame, visible = false, previousY;
  let width, height, bookWidth;
  function draw() {
    const portrait = width < height * 1.45;
    const gap = Math.min(width * (portrait ? .125 : .2), height * .21);
    const stride = (width * .5 - gap) / 2;
    books.forEach((book,i) => {
      const wraps = Math.floor((i + .5 + phase) / books.length);
      const slot = i + .5 + phase - wraps * books.length - books.length / 2;
      // Recycle only the four visible slots, including on backwards scroll.
      const id = ((i - wraps * books.length) % publications.length + publications.length) % publications.length;
      if (book.dataset.file !== String(id)) {
        book.replaceChildren(document.createRange().createContextualFragment(cover(id,publications[id])));
        book.dataset.file = id;
      }
      const d = Math.abs(slot), side = Math.sign(slot);
      const focus = Math.min(1,d * 1.65);
      const scale = focus * focus * (3 - 2 * focus);
      const exit = Math.max(0, d - 1.5) * 2;
      const x = side * (gap * scale + d * stride + exit * exit * bookWidth);
      const arc = portrait ? -.31 * scale - .025 * d : .045 - .055 * d * d;
      const y = height * arc + bookWidth * (i % 2 ? .055 : -.055);
      book.style.transform = `translate3d(${x}px,${y}px,0) rotateZ(${slot * 5 + (i % 2 ? 3 : -3)}deg) rotateY(${-side * 13}deg) scale(${scale})`;
    });
  }
  function tick(now) {
    const dt = Math.max(0, Math.min(.064, (now - last) / 1000));
    last = now;
    const decay = Math.exp(-dt / .46);
    phase += dt * .19 + boost * .46 * (1 - decay);
    boost *= decay;
    draw();
    frame = requestAnimationFrame(tick);
  }
  function scroll() {
    const delta = scrollY - previousY;
    previousY = scrollY;
    boost = Math.max(-2.6, Math.min(2.6, boost + delta * .007));
  }
  function sync() {
    cancelAnimationFrame(frame);
    removeEventListener('scroll',scroll);
    boost = 0;
    if (reduced.matches) { phase = 0; draw(); return; }
    if (!visible || document.hidden) return;
    previousY = scrollY;
    last = performance.now();
    addEventListener('scroll', scroll, {passive:true});
    frame = requestAnimationFrame(tick);
  }
  new ResizeObserver(() => {
    width = stream.clientWidth; height = stream.clientHeight; bookWidth = books[0].offsetWidth;
    draw();
  }).observe(stream);
  new IntersectionObserver(([entry]) => { visible = entry.isIntersecting; sync(); }).observe(stream);
  reduced.addEventListener('change',sync);
  document.addEventListener('visibilitychange',sync);
}

export function mount(root, _v, lab) {
  const markup = `<div class="frame">
    <h1>A small machine for <span>enormous things.</span></h1>
    <figure>
      <div class="stream" aria-hidden="true">${'<div class="slot"></div>'.repeat(4)}</div>
      <div class="machine levitate" aria-keyshortcuts="ArrowLeft ArrowRight ArrowUp ArrowDown Home">${enclosureDefs}${enclosure(null,'-490 -1414.7 980 1640')}</div>
      <figcaption>
        <span class="turn"><svg aria-hidden="true" width="25" height="20" viewBox="0 0 25 20" stroke="currentColor" fill="none" stroke-width="1.3"><path d="M10 14C4 13.5 1 12 1 9s5-5 11-5 12 2 12 5c0 2-3 4-8 5M7 10l4 4-5 3"/></svg> Drag to turn</span>
        <span class="keys">Arrows to turn<span> · Home to reset</span></span>
      </figcaption>
    </figure>
    <div class="intro">
      <p>Distribute, discover and use digital things independently of the internet.</p>
      <div class="actions">
        <button type="button">Build yours ${arrow}</button>
        <a data-workbench="device">Try it live ${arrow}</a>
      </div>
    </div>
  </div>`;
  root.replaceChildren(document.createRange().createContextualFragment(markup));
  flow(root.querySelector('.stream'),lab.reduced);
  const knowledge = document.querySelector('.static-intro .knowledge')?.cloneNode(true);
  if (knowledge) {
    root.append(knowledge);
    globe(knowledge, lab);
  }
  const machine=root.querySelector('.machine');
  const ink=machine.querySelector('.cad-device canvas');
  lab.watch(({finish})=>paintPreview(ink,finish,'daylight'));
  // Both projections share the same screen. Move a single diagonal edge across
  // their transparent silhouettes only once, after the first rendered frame.
  function reveal(){
    if(lab.reduced.matches)return;
    const timing={duration:850,easing:'cubic-bezier(.45,0,.2,1)'};
    machine.querySelector('.cad-device').animate([
      {visibility:'visible',clipPath:'polygon(0 0,100% 0,100% 100%,-24% 100%)'},
      {visibility:'visible',clipPath:'polygon(124% 0,100% 0,100% 100%,100% 100%)'}
    ],timing);
    machine.querySelector(':scope > canvas').animate([
      {clipPath:'polygon(0 0,0 0,-24% 100%,0 100%)'},
      {clipPath:'polygon(0 0,124% 0,100% 100%,0 100%)'}
    ],timing);
  }
  lab.cad(machine,{
    yaw:-.53,pitch:Math.asin(.33),onReady:reveal,
    loadAttachment:async()=> (await import('../../companion/dock.mjs')).dock()
  });
  root.querySelector('button').onclick = () => lab.go('configure');
}
