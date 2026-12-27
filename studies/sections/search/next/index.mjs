import {samples, search, refinements, related} from './samples.mjs';
import {mountRace, raceMarkup} from './race.mjs';
import {lights} from '../../content/samples.mjs';
import {illustration, updateDrawing, clock} from './illustrations.mjs';

const icons = {
  Calculator:'M4 2h16v20H4zM7 5h10v4H7zM7 13h1m3.5 0h1m3.5 0h1M7 17h1m3.5 0h1m3.5 0h1',
  Article:'M5 2h9l5 5v15H5zM14 2v6h5M8 12h8m-8 4h6',
  Guide:'M12 7Q7 4 2 5v15q5-1 10 2 5-3 10-2V5q-5-1-10 2v15',
  Atlas:'M8 3l8 3 6-3v15l-6 3-8-3-6 3V6zM8 3v15m8-12v15',
  Clock:'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0ZM12 6v6l5 3',
  forward:'M2 12h19m-8-8 8 8-8 8', back:'M22 12H3m8-8-8 8 8 8',
  lens:'M17.5 10a7.5 7.5 0 1 1-15 0 7.5 7.5 0 1 1 15 0ZM15.5 15.5L22 22', close:'M5 5l14 14M5 19L19 5'
};
const drawings = {Calculator:'Apps',Tool:'Apps',Game:'Games',Wiki:'Wikipedia',Lesson:'Education',Article:'Reference',Guide:'Education',Atlas:'Wikipedia'};
const icon = key => `<svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" stroke-linecap="round" aria-hidden="true"><path d="${icons[key]??icons.Article}"/></svg>`;
const stepper = label => `<div class="stepper"><button aria-label="Previous ${label}">${icon('back')}</button><span></span><button aria-label="Next ${label}">${icon('forward')}</button></div>`;
const headings = {
  d:'One search.<br>Everything<br>you brought.',
  e:'From millions<br>to <em>one.</em>',
  f:'Search everything. <span>All at once.</span>'
};
const intros = {
  d:`Try a word across ${samples.length} sample articles, tools and guides. No internet needed.`,
  e:`Start with a word. Add another to narrow these ${samples.length} offline samples.`,
  f:'One search looks across your whole library. Try “solar” to find an article about solar cells, a working power calculator and a guide to navigating by the sun.'
};

// The only markup sources are local sample objects and illustrations, never search input.
function render(node, template) {
  const range = document.createRange();
  range.selectNodeContents(node);
  node.replaceChildren(range.createContextualFragment(template));
}

function formatValue(value,unit) {
  if (unit === '° E/W') return value === 0 ? '0°' : `${Math.abs(value)}° ${value < 0 ? 'W' : 'E'}`;
  if (unit === '°') return `${value}°`;
  return `${value} ${unit}`;
}

export function preview(node) {
  const memory = new Map();
  let current;
  return item => {
    if (current === item) return;
    current = item;
    if (!item) { node.replaceChildren(); return; }
    const {art,title,body,controls=[],steps} = item;
    if(item.open){
      render(node,`<h3>${title}</h3><div class="received"></div>`);
      item.open(node.querySelector('.received'));return;
    }
    if(item.kind==='Game'){
      render(node,`<div class="game"></div><h3>${title}</h3><p>${body}</p>`);
      lights(node.querySelector('.game'),render);return;
    }
    render(node, `<figure>${illustration(item)}</figure>
      <div class="description"><h3>${title}</h3><output class="answer"></output></div>
      ${controls.map(([label,min,max,step]) => `<label><span>${label}</span><input type="range" aria-label="${label}" min="${min}" max="${max}" step="${step}"><span></span></label>`).join('')}
      <p>${body}</p>${steps ? stepper('step') : ''}`);
    const figure = node.querySelector('figure');
    const saved = memory.get(item) ?? {values:controls.map(control => control[4]), step:0};
    memory.set(item,saved);
    if (steps) {
      const [before,after] = node.querySelectorAll('button');
      const show = step => {
        saved.step = step;
        node.querySelector('p').textContent = steps[step];
        node.querySelector('p').setAttribute('aria-live','polite');
        node.querySelector('.stepper span').textContent = `Step ${step+1} of ${steps.length}`;
        before.disabled = step === 0;
        after.disabled = step === steps.length-1;
        figure.dataset.step = step;
      };
      before.onclick = () => show(saved.step-1);
      after.onclick = () => show(saved.step+1);
      show(saved.step);
    }
    const {values} = saved;
    function calculate() {
      node.querySelector('.answer').textContent = item.result(...values);
      updateDrawing(figure,art,values);
    }
    node.querySelectorAll('input').forEach((input,i) => {
      input.value = values[i];
      const sync = () => {
        values[i] = input.valueAsNumber;
        const text = formatValue(values[i],controls[i][5]);
        input.nextElementSibling.textContent = text;
        input.setAttribute('aria-valuetext',text);
      };
      input.oninput = () => { sync(); calculate(); };
      sync();
    });
    if (controls.length) calculate();
  };
}

const pageSize = 5;
function list(node, choose) {
  let page;
  return (hits, index, changed) => {
    const start = index - index % pageSize;
    if (changed || page !== start) {
      page = start;
      render(node, hits.slice(start,start+pageSize).map(item => `<button aria-controls="sample">
        ${icon(item.kind)}<span>${item.title}</span><small>${item.kind}</small>${icon('forward')}</button>`).join(''));
      [...node.children].forEach((b,i) => { b.onclick = () => choose(start+i); });
    }
    [...node.children].forEach((b,i) => b.setAttribute('aria-pressed',i === index-start));
  };
}

function fan(node, choose) {
  render(node, `<div class="deck" tabindex="0" role="slider" aria-label="Browse matching samples" aria-valuemin="1">
    ${samples.map(item => `<div class="leaf" aria-hidden="true">${icon(item.kind)}<span>${item.title}</span></div>`).join('')}
  </div>`);
  const deck = node.firstElementChild, leaves = [...deck.children];
  let selected, count, angles;
  const move = e => {
    const rect = deck.getBoundingClientRect();
    const x = (e.clientX - rect.left)/rect.width - .5;
    // Same pivot as the leaves (21% top + 48% transform origin, relative to width).
    const y = .69 - (e.clientY - rect.top)/rect.width;
    const direction = Math.atan2(x,y)*180/Math.PI;
    const nearest = angles.reduce((a,b) => Math.abs(a-direction) <= Math.abs(b-direction) ? a : b);
    const index = angles.indexOf(nearest);
    if (selected !== index) choose(index);
  };
  deck.onpointerdown = e => {
    if (!e.isPrimary || e.button !== 0) return;
    deck.setPointerCapture(e.pointerId);
    move(e);
  };
  deck.onpointermove = e => { if (deck.hasPointerCapture(e.pointerId)) move(e); };
  deck.onkeydown = e => {
    const actions = {ArrowRight:selected+1,ArrowLeft:selected-1,ArrowDown:selected-1,ArrowUp:selected+1,Home:0,End:count-1};
    if (!Object.hasOwn(actions,e.key)) return;
    e.preventDefault();
    choose(Math.max(0,Math.min(count-1,actions[e.key])));
  };
  return (hits,index,changed) => {
    selected = index;
    count = hits.length;
    if (!count) return;
    if (changed) {
      // Spread matching leaves among the others so even adjacent hits can be picked out.
      const order = samples.filter(item => !hits.includes(item));
      hits.forEach((item,i) => order.splice(Math.round((samples.length+1)*(i+1)/(count+1))-1,0,item));
      const angle = item => (order.indexOf(item)/(samples.length-1)-.5)*102;
      angles = hits.map(angle);
      leaves.forEach((leaf,i) => {
        const pos = order.indexOf(samples[i]);
        leaf.style.setProperty('--tilt',`${angle(samples[i])}deg`);
        leaf.style.zIndex = pos;
        leaf.classList.toggle('match',hits.includes(samples[i]));
      });
      deck.setAttribute('aria-valuemax',count);
    }
    leaves.forEach((leaf,i) => leaf.classList.toggle('selected',samples[i] === hits[index]));
    deck.setAttribute('aria-valuenow',index+1);
    deck.setAttribute('aria-valuetext',`${index+1} of ${count}: ${hits[index].title}`);
  };
}

async function constellation(node, open) {
  const {object,materials} = await import('../../content/objects.mjs');
  render(node, `${materials}<svg aria-hidden="true" class="links" viewBox="0 0 1000 500" preserveAspectRatio="none">
    <path d="M145 80C270 80 263 132 320 132M145 366C270 366 227 196 320 196M855 80C730 80 737 132 680 132M855 366C730 366 773 196 680 196"/>
    </svg>${Array.from({length:4}, () => '<button aria-controls="sample"></button>').join('')}`);
  const buttons = [...node.querySelectorAll('button')];
  let visible = [];
  return (item,hits) => {
    const matches=hits.filter(hit=>hit!==item);
    const links=[...new Set([...matches,...related(item)])].slice(0,4);
    // Keep neighbours in place when following a link; only replace departed items.
    const entering = links.filter(choice => !visible.includes(choice));
    visible = buttons.map((_,i) => links.includes(visible[i]) ? visible[i] : entering.shift());
    visible.forEach((choice,i) => {
      const button = buttons[i];
      render(button, `${choice.kind === 'Clock' ? clock : object(drawings[choice.kind])}<small>${choice.kind}</small><span>${choice.title}</span>`);
      button.onclick = () => open(choice);
    });
  };
}

const performanceSection = `<section class="performance" aria-labelledby="performance-title">
  <div class="race-intro">
    <h2 id="performance-title">Ruthlessly <span>efficient.</span></h2>
    <div>
      <p>A large USB power bank stores about a quarter of a million joules. One Omnipotent cartridge holds about half that. How long can each keep a library running?</p>
      <p>We built our search engine for a microcontroller. An index lets it skip most of the reading, finish the search and get back to sleep. An always-on Raspberry Pi keeps spending energy even when nobody’s looking anything up.</p>
    </div>
  </div>
  ${raceMarkup}
  <p class="sleep">We don’t make it fast just because waiting is annoying. <strong>We make it fast so it can go back to sleep.</strong></p>
</section>`;

export async function mount(root,v,lab) {
  const find = selector => root.querySelector(selector);
  const isList = v === 'd', isFan = v === 'e', isSpatial = v === 'f';
  render(root, `<div class="lookup layout-${v}">
    <header><h2>${headings[v]}</h2><p>${intros[v]}</p></header>
    <div class="query" role="search">
      <div class="field">${icon('lens')}<input type="search" aria-label="Search local samples" autocomplete="off" spellcheck="false" maxlength="90" placeholder="Search samples" value="${isFan ? 'water' : 'solar'}">
      <button aria-label="Clear search">${icon('close')}</button></div>
      <div class="suggestions"><span role="status"></span><div>Try ${(isSpatial?['electricity','solar','radio','games']:['solar','water','radio','maps']).map(term => `<button>${term}</button>`).join('')}</div></div>
      ${isFan ? '<div class="refine"></div>' : ''}
    </div>
    <div class="browse"><div class="choices" role="group" aria-label="${isSpatial?'Related samples':'Search results'}"></div>${stepper(isList?'page':'match')}</div>
    <article id="sample"></article>
    <div class="empty" hidden><h3>No matching samples.</h3><p>Try a shorter word or browse the full set.</p><button>Show all ${samples.length} samples ${icon('forward')}</button></div>
    <span class="sr-only" aria-live="polite"></span>
  </div>${isSpatial ? performanceSection : ''}`);
  if (isSpatial) mountRace(root,lab);
  const input = find('input'), clear = find('.field button'), choices = find('.choices');
  const pager = find('.browse .stepper'), [back,next] = pager.querySelectorAll('button');
  const show = preview(find('article'));
  let hits, selected;
  const draw = isList ? list(choices,choose) : isFan ? fan(choices,choose) : await constellation(choices,open);
  function open(item) {
    show(item);
    find('.sr-only').textContent = `${item.kind}: ${item.title}`;
    if (isSpatial) {
      draw(item,hits);
      const i = hits.indexOf(item);
      if (i !== -1) selected = i;
      pager.querySelector('span').textContent = i === -1 ? '' : `${i+1} / ${hits.length}`;
      render(back,icon('back'));
      if (i === -1) back.append('Back to search results');
      back.setAttribute('aria-label',i === -1 ? 'Back to search results' : 'Previous match');
      next.hidden = i === -1;
      pager.hidden = hits.length === 1 && i !== -1;
    }
  }
  function choose(index,changed=false) {
    if (!hits[index]) return;
    selected = index;
    open(hits[index]);
    if (isSpatial) return;
    draw(hits,index,changed);
    pager.hidden = hits.length <= (isList ? pageSize : 1);
    if (isFan) pager.querySelector('span').textContent = `${index+1} / ${hits.length}`;
    if (isList) {
      const start = index - index % pageSize;
      pager.querySelector('span').textContent = `${start+1}–${Math.min(hits.length,start+pageSize)} of ${hits.length}`;
      back.disabled = !start;
      next.disabled = start+pageSize >= hits.length;
    }
  }
  function refine() {
    const node = find('.refine'), query = input.value.trim();
    const terms = refinements(query,hits);
    node.replaceChildren();
    if (terms.length) node.append('Add a word');
    for (const term of terms) {
      const button = document.createElement('button');
      button.textContent = `+ ${term}`;
      button.onclick = () => submit(`${query} ${term}`.trim());
      node.append(button);
    }
    if (/\s/.test(query)) {
      const remove = document.createElement('button');
      remove.textContent = 'Undo last word';
      remove.onclick = () => submit(query.replace(/\s+\S+$/,''));
      node.append(remove);
    }
  }
  function update() {
    const query = input.value.trim();
    hits = search(query);
    clear.hidden = !input.value;
    find('[role=status]').textContent = !query ? `All ${hits.length} samples` : `${hits.length} ${hits.length===1?'match':'matches'}${isSpatial ? ` in ${samples.length} samples` : ''}`;
    for (const b of root.querySelectorAll('.suggestions button')) b.hidden = b.textContent === query.toLowerCase();
    if (isFan) refine();
    find('.empty').hidden = !!hits.length;
    find('.browse').hidden = find('article').hidden = !hits.length;
    if (hits.length) choose(0,true);
    else {
      show(null);
      find('.sr-only').textContent = '';
    }
  }
  function submit(text) {
    const keyboard = find('button:focus-visible');
    input.value = text;
    update();
    if (!text || keyboard) {
      input.focus({preventScroll:true});
      input.select();
    }
  }
  clear.onclick = find('.empty button').onclick = () => submit('');
  for (const button of root.querySelectorAll('.suggestions button')) button.onclick = () => submit(button.textContent);
  input.oninput = update;
  input.onkeydown = e => {
    if (e.isComposing || !hits.length || !['ArrowUp','ArrowDown'].includes(e.key)) return;
    e.preventDefault();
    choose((selected+(e.key === 'ArrowDown'?1:-1)+hits.length)%hits.length);
  };
  const turn = direction => {
    if (isList) choose(selected-selected%pageSize+pageSize*direction);
    else if (isSpatial && next.hidden) choose(selected);
    else choose((selected+direction+hits.length)%hits.length);
  };
  back.onclick = () => turn(-1);
  next.onclick = () => turn(1);
  update();
}
