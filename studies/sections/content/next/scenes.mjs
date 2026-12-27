import {face} from '../../device/plates.mjs';
import {stamp} from '../../configure/drawings.mjs';
import {plates} from './plates.mjs';

const scenesCopy = {
  Maps: 'With map files on Omnipotent, you could explore a city in your phone’s browser without internet access.',
  Games: 'You could save a puzzle to your phone and keep playing while the machine sleeps.',
  Apps: 'Omnipotent could serve an offline almanac. Your browser would do the calculations.',
  'AI models': 'Omnipotent would host the model files. You’d run the model on a compatible computer.'
};

export function scenes(root, lab, {pick, action, render}) {
  const roles = Object.keys(plates);
  const initial = roles.find(item => lab.state.items.includes(item)) || roles[0];
  render(root, `<div class="scenes">
    <header><h2>One machine.<br><span>Many uses.</span></h2>
      <div class="roles" role="radiogroup" aria-label="Explore a use">
        ${roles.map(item=>`<label><input type="radio" name="role" value="${item}" ${item===initial?'checked':''}>${item}</label>`).join('')}
      </div>
    </header>
    <figure class="panorama" aria-hidden="true">
      <svg class="world" viewBox="0 0 1320 470" preserveAspectRatio="xMidYMid slice" fill="none" stroke="currentColor" stroke-linejoin="round" stroke-width="1.35"></svg>
      <div class="machine">${face}<div class="screen"></div></div>
    </figure>
    <div class="use">
      <p role="status"></p>
      ${roles.map(item => pick(item)).join('')}
      ${action}
    </div>
  </div>`);
  const stage = root.querySelector('.panorama');
  const radio = [...root.querySelectorAll('.roles input')];
  const world = root.querySelector('.world');
  function show(item) {
    render(world, plates[item]());
    render(root.querySelector('.screen'), stamp(item));
    root.querySelector('.use p').textContent = scenesCopy[item];
    for (const button of root.querySelectorAll('.pick')) button.hidden = button.dataset.item !== item;
  }
  for (const button of radio) button.onchange = () => show(button.value);
  show(initial);

  let start;
  stage.onpointerdown = event => {
    if (event.button !== 0 || !event.isPrimary) return;
    start = {id: event.pointerId, x: event.clientX};
    stage.setPointerCapture(event.pointerId);
  };
  stage.onpointermove = event => {
    if (start?.id !== event.pointerId || lab.reduced.matches) return;
    const offset = Math.max(-24, Math.min(24, (event.clientX - start.x) / 4));
    world.style.translate = `${offset}px`;
  };
  stage.onlostpointercapture = () => {
    start = undefined;
    world.style.translate = '';
  };
  stage.onpointerup = event => {
    if (start?.id !== event.pointerId) return;
    const distance = start.x - event.clientX;
    if (Math.abs(distance) < 32) return;
    const next = radio.findIndex(button => button.checked) + Math.sign(distance);
    radio[(next + radio.length) % radio.length].click();
  };
}
