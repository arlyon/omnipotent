import {handoff} from '../handoff.mjs';
import {editions, cover} from './editions.mjs';
import {machine} from './machine.mjs';
import {render} from './render.mjs';

function trail() {
  return `<svg class="trail" viewBox="0 0 1000 300" preserveAspectRatio="none" aria-hidden="true" fill="none">
    ${[0,1].map(index=>`<g transform="translate(${145+355*index} 0)">
      ${Array.from({length:15},(_,i)=>{
        const delta = 7*(i-7);
        return `<path d="M0 150C113 150 91 ${42+delta} 177 115S248 ${236-delta} 355 150"/>`;
      }).join('')}
    </g>`).join('')}
  </svg>`;
}

const arrow = `<svg viewBox="0 0 24 24" width="24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.5"><path d="M2 12H21M14 5L21 12L14 19"/></svg>`;
const stages = ['Independent publisher', 'Your Omnipotent', 'A friend’s tablet'];

export function journey(root) {
  render(root, `<header>
    <h2>Pass it on. <span>Keep yours.</span></h2>
    <div class="picker" role="group" aria-label="Choose what to share">
      ${editions.map(({type},i)=>`<label><input type="radio" name="edition" ${i?'':'checked'}><span>${type}</span></label>`).join('')}
    </div>
  </header>
  <div class="passage">
    <div class="route">
      ${trail()}
      <div class="publisher"><div class="book"></div></div>
      <div class="host">${machine('Ready')}<div class="miniature"></div></div>
      <div class="destination"><div class="tablet"><div class="glass">
        <svg class="blank" viewBox="0 0 180 240" aria-hidden="true" fill="none" stroke="currentColor">
          <rect x="26" y="36" width="128" height="168" rx="4" stroke-dasharray="4 4"/>
          <path d="M90 95V133M75 118L90 133L105 118M69 132V144H111V132" stroke-width="3"/>
        </svg><div class="received" hidden></div>
      </div></div></div>
      <div class="parcel" aria-hidden="true"></div>
    </div>
    <ol>${stages.map(stage=>`<li>${stage}</li>`).join('')}</ol>
  </div>
  <div class="foot">
    <p role="status"></p>
    <div class="actions"><button class="again" type="button">Start over</button><button type="button" class="primary"><span></span>${arrow}</button></div>
  </div>`);
  const get = selector => root.querySelector(selector);
  const route = get('.route'), parcel = get('.parcel'), received = get('.received');
  const primary = get('.primary'), restart = get('.again');
  let state = {stop:0}, index = 0;

  function paint() {
    const {stop} = state;
    const {title, source, open, use} = editions[index];
    root.dataset.stop = stop;
    get('.legend').textContent = stop ? title : 'Ready';
    root.querySelectorAll('li').forEach((item,i)=>{
      if (i===stop) item.setAttribute('aria-current','step');
      else item.removeAttribute('aria-current');
    });
    get('.foot p').textContent = [
      `${source} See how a copy could reach a friend offline.`,
      `You’ve saved ${title} on Omnipotent. Your friend can take a copy over local Wi-Fi, without internet access.`,
      `You both keep ${title}. ${use} on your friend’s tablet, even with Omnipotent switched off.`
    ][stop];
    restart.hidden = stop !== 1;
    primary.querySelector('span').textContent = ['Get a copy','Give a copy','Start over'][stop];
    received.hidden = stop!==2;
    if (stop===2) {
      received.setAttribute('aria-label',title);
      received.setAttribute('role','group');
      open(received);
    } else received.replaceChildren();
  }
  function choose(i) {
    index = i;
    const print = cover(i);
    render(get('.book'),print);
    render(get('.miniature'),print);
    render(parcel,print);
    state = handoff(state,'restart');
    paint();
  }
  function advance() {
    state = handoff(state,['keep','peer','restart'][state.stop]);
    paint();
  }
  root.querySelectorAll('input').forEach((radio,i)=>radio.onchange=()=>choose(i));
  primary.onclick = e => {
    advance();
    if (e.detail===0 && state.stop===2) received.querySelector('button,select').focus({preventScroll:true});
  };
  restart.onclick = () => { state = handoff(state,'restart'); paint(); primary.focus({preventScroll:true}); };
  choose(0);

  // Moving a copy leaves the cover on the original, just as the recipient keeps theirs.
  let drag;
  route.onpointerdown = e => {
    if (!e.isPrimary || e.button || state.stop===2 || !e.target.closest(state.stop ? '.host' : '.publisher')) return;
    const rect = route.getBoundingClientRect();
    drag = {id:e.pointerId, x:e.clientX, width:rect.width};
    route.setPointerCapture(e.pointerId);
  };
  route.onpointermove = e => {
    if (drag?.id!==e.pointerId) return;
    const distance = Math.max(0,e.clientX-drag.x);
    if (!drag.active && distance<5) return;
    drag.active = true;
    parcel.style.setProperty('--distance',`${Math.min(distance,drag.width*.35)}px`);
    route.classList.add('dragging');
  };
  route.onpointerup = route.onpointercancel = route.onlostpointercapture = e => {
    if (drag?.id!==e.pointerId) return;
    if (e.type==='pointerup' && Math.abs(e.clientX-drag.x)<5 && !drag.active) advance();
    else if (e.type==='pointerup' && e.clientX-drag.x>drag.width*.16) advance();
    drag = null;
    route.classList.remove('dragging');
    parcel.style.removeProperty('--distance');
  };
}
