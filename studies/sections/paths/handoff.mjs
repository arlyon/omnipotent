import {manual, notes} from './manual.mjs';

const stops = ['Publisher', 'Your library', 'Next device'];
const symbols = [
  '<path d="M9 3H24L31 10V31H9ZM24 3V10H31M13 15H27M13 19H27M13 23H21M5 9V35H25"/>',
  '<rect x="8" y="9" width="23" height="27" rx="3"/><path d="M13 9V2M12 14H27V20H12ZM8 29H31M21 24H27"/>',
  '<path d="M7 29V9Q7 7 9 7H31Q33 7 33 9V29M2 29H38L36 33H4ZM11 25V11H29V25ZM17 31H23"/>'
];
const routes = {
  card: 'A spare microSD carries the notes to another device. Neither device needs a network.',
  peer: 'A nearby device could take a copy directly from yours over local Wi-Fi. Peer sharing is a design goal.'
};

// The two routes produce the same reading copy, not a link back to its sender.
export function handoff(state, action) {
  if (action === 'restart') return {stop: 0};
  if (state.stop === 0 && action === 'keep') return {stop: 1};
  if (state.stop === 1 && Object.hasOwn(routes, action)) return {stop: 2, route: action};
  if (state.stop === 2 && action === 'open') return {...state, page: 1};
  if (state.page && action === 'turn') return {...state, page: 3-state.page};
  return state;
}

function describe({stop, route, page}) {
  if (!stop) return ['A cycle workshop publishes Wheel care, a collection of service notes. Take a copy for your Omnipotent.', ['keep', 'Get a copy']];
  if (stop === 1) return ['Your copy is local. How would you pass it to someone without internet access?', ['card', 'Carry a microSD'], ['peer', 'Share with a peer']];
  if (!page) return [routes[route], ['open', 'Open their copy']];
  const {check, detail} = notes[page-1];
  return [`${check} ${detail}`, ['turn', page === 1 ? 'Next page' : 'First page']];
}

export function pass(root) {
  root.replaceChildren(document.createRange().createContextualFragment(`<div class="handoff">
    <div class="library-art">${manual()}</div>
    <div class="story">
      <div class="kicker">Sharing concept</div>
      <h2>Pass it on.</h2>
      <ol class="journey" aria-label="Collection route">
        ${stops.map((label,i)=>`<li><svg viewBox="0 0 40 40" aria-hidden="true">${symbols[i]}</svg>${label}</li>`).join('')}
      </ol>
      <div class="description" role="status"><h3></h3><p></p></div>
      <div class="actions"><button></button><button></button></div>
      <button class="restart" data-action="restart">↺ &nbsp; Start over</button>
    </div>
  </div>`));
  const get = selector => root.querySelector(selector);
  let state = {stop: 0};
  function draw() {
    const {stop, route, page} = state;
    const [body, ...actions] = describe(state);
    get('.stack').dataset.step = page ? 'read' : stop;
    get('.cover').classList.toggle('second-page', page === 2);
    get('.folio span').textContent = notes[(page ?? 1)-1].name;
    get('.folio span:last-child').textContent = `0${page ?? 1} / 02`;
    root.querySelectorAll('li').forEach((node, i) => {
      node.classList.toggle('visited', i <= stop);
      if (i === stop) node.setAttribute('aria-current', 'step');
      else node.removeAttribute('aria-current');
    });
    get('h3').textContent = page ? `Wheel care / 0${page}` : ['The first copy', 'On your device', route === 'card' ? 'By hand' : 'From a peer'][stop];
    get('.description p').textContent = body;
    root.querySelectorAll('.actions button').forEach((button, i) => {
      button.hidden = !actions[i];
      if (actions[i]) [button.dataset.action, button.textContent] = actions[i];
    });
    get('.restart').style.visibility = stop ? 'visible' : 'hidden';
  }
  for (const button of root.querySelectorAll('button')) button.onclick = () => {
    state = handoff(state, button.dataset.action);
    draw();
    if (button.hidden || !state.stop) get('.actions button').focus();
  };
  draw();
}
