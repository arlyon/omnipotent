import {gears} from './gears.mjs';

const side = 5;
export function toggle(board, cell) {
  const column = cell % side;
  const neighbours = [cell];
  if (cell >= side) neighbours.push(cell - side);
  if (cell < side * (side - 1)) neighbours.push(cell + side);
  if (column > 0) neighbours.push(cell - 1);
  if (column < side - 1) neighbours.push(cell + 1);
  return neighbours.reduce((value, index) => value ^ (1 << index), board);
}

export function lights(node, render) {
  render(node, `<div class="lamps" role="group" aria-label="Switch off every light">
    ${Array.from({length:side*side}, (_, i) => `<button type="button" aria-label="Row ${1+Math.floor(i/side)}, column ${1+i%side}"></button>`).join('')}
  </div>
  <div class="game-controls"><output></output><button type="button" class="reset">Reset</button><button type="button" class="shuffle">New puzzle</button></div>`);
  const cells = [...node.querySelectorAll('.lamps button')];
  const output = node.querySelector('output');
  let moves = 0;
  // Start from the dark board and apply reversible moves: every puzzle has a solution.
  let initial = [6, 8, 12, 16, 18].reduce(toggle, 0);
  let board = initial;
  function paint() {
    cells.forEach((button,i) => button.setAttribute('aria-pressed', Boolean(board & (1 << i))));
    output.textContent = `${board ? '' : 'All dark! · '}${moves} ${moves === 1 ? 'move' : 'moves'}`;
  }
  function reset() {
    board = initial;
    moves = 0;
    paint();
  }
  cells.forEach((button,i) => {
    button.onclick = () => { board = toggle(board, i); moves++; paint(); };
  });
  node.querySelector('.reset').onclick = reset;
  node.querySelector('.shuffle').onclick = () => {
    initial = 0;
    for (let i = 0; i < cells.length; i++) if (Math.random() < .32) initial = toggle(initial, i);
    if (!initial) initial = toggle(0, 12);
    reset();
  };
  paint();
}

const bands = ['Black','Brown','Red','Orange','Yellow','Green','Blue','Violet','Grey','White','Gold','Silver'];
const colours = ['#19191b','#81462c','#e13927','#ff863d','#ffdc40','#258058','#1454a8','#8e4bad','#9b9c96','#fffdf8','#cf993d','#bcbaba'];
const tolerances = [null,1,2,null,null,.5,.25,.1,.05,null,5,10];
const multipliers = [0,1,2,3,4,5,6,7,8,9,-1,-2];
export function resistance(first, second, multiplier, tolerance) {
  const ohms = (first * 10 + second) * 10 ** multipliers[multiplier];
  const unit = Math.floor(Math.log10(Math.max(1, ohms)) / 3);
  const value = Number((ohms / 1000 ** unit).toPrecision(2));
  return `${value} ${['','k','M','G'][unit]}Ω ±${tolerances[tolerance]}%`;
}

function resistor(node, render) {
  const labels = ['First digit','Second digit','Multiplier','Tolerance'];
  const options = [[1,2,3,4,5,6,7,8,9],[0,1,2,3,4,5,6,7,8,9],[10,11,0,1,2,3,4,5,6,7,8,9],[1,2,5,6,7,8,10,11]];
  render(node, `<output class="ohms"></output>
    <svg viewBox="0 0 700 250" aria-hidden="true">
      <defs>
        <linearGradient id="cylinder" x1="0" y1="0" x2="0" y2="1">
          <stop stop-color="#161616" stop-opacity=".44"/><stop offset=".24" stop-color="#fff" stop-opacity=".46"/>
          <stop offset=".45" stop-color="#fff" stop-opacity="0"/><stop offset=".75" stop-color="#000" stop-opacity=".16"/>
          <stop offset=".96" stop-color="#000" stop-opacity=".54"/><stop offset="1" stop-color="#fff" stop-opacity=".24"/>
        </linearGradient>
        <path id="body" d="M125 112Q125 47 169 47H212Q223 47 245 56H455Q477 47 488 47H531Q575 47 575 112Q575 177 531 177H488Q477 177 455 168H245Q223 177 212 177H169Q125 177 125 112Z"/>
      </defs>
      <rect y="103" width="700" height="18" fill="#b1b2b0"/>
      <rect y="103" width="700" height="18" fill="url(#cylinder)"/>
      <use href="#body" fill="#f5d8a1"/>
      ${[185,279,373,513].map((x,i)=>`<rect class="band" x="${x-15}" width="30" y="${i===0||i===3?47:56}" height="${i===0||i===3?130:112}"/>`).join('')}
      <use href="#body" fill="url(#cylinder)"/>
      <path d="M185 188 87 236V250M279 177 262 236V250M373 177 438 236V250M513 188 613 236V250" fill="none" stroke="currentColor"/>
    </svg>
    <div class="band-controls">${labels.map((name,i)=>`<label>${name}<select>${options[i].map(index=>`<option value="${index}">${bands[index]}</option>`).join('')}</select></label>`).join('')}</div>`);
  const selects = [...node.querySelectorAll('select')];
  const stripes = [...node.querySelectorAll('.band')];
  function paint() {
    const values = selects.map((select,i) => {
      stripes[i].setAttribute('fill', colours[select.value]);
      return +select.value;
    });
    node.querySelector('.ohms').textContent = resistance(...values);
  }
  selects.forEach((select,i) => {
    select.value = [4,7,2,10][i];
    select.onchange = paint;
  });
  paint();
}

const exhibits = [
  {item:'Education', name:'Gear ratios', describe:'Drag right to turn the drive gear. How many teeth would make both gears turn at the same speed?', build: gears},
  {item:'Games', name:'All dark', describe:'Switch off every light. Each press flips that light and its neighbours above, below, left and right.', build: lights},
  {item:'Apps', name:'Resistor decoder', describe:'Match the colours to a four-band resistor. Read from the end opposite the tolerance band.', build: resistor}
];

export function samples(root, lab, {choice, count, action, render}) {
  const others = lab.items.filter(name => !exhibits.some(exhibit => exhibit.item === name));
  render(root, `<div class="samples"><div class="wrap">
    <header><h2>Try a few first.</h2>
      <p>Explore a lesson, a puzzle and a tool. Once this page loads, all three work offline.</p>
    </header>
    <div class="switches" role="group" aria-label="Choose an example">
      ${exhibits.map(({item,name})=>`<button type="button"><span>${item}</span>${name}</button>`).join('')}
    </div>
    <div class="stage">
      ${exhibits.map(({name,describe,item})=>`<section aria-label="${name}" hidden>
        <p>${describe}</p>
        <div class="instrument"></div>
        ${choice(item)}
      </section>`).join('')}
    </div>
    <div class="selection">
      <details><summary>More collections</summary><div class="more">${others.map(item=>choice(item)).join('')}</div></details>
      ${count}${action}
    </div>
  </div></div>`);
  const switches = [...root.querySelectorAll('.switches button')];
  const panels = [...root.querySelectorAll('.stage section')];
  function switchTo(index) {
    switches.forEach((button,i) => {
      button.setAttribute('aria-pressed', i===index);
      panels[i].hidden = i!==index;
    });
  }
  switches.forEach((button,i) => {
    button.onclick = () => switchTo(i);
    exhibits[i].build(panels[i].querySelector('.instrument'), render);
  });
  lab.watch(({items}) => {
    panels.forEach((panel, i) => {
      const {item} = exhibits[i];
      const button = panel.querySelector('.choice');
      const text = items.includes(item) ? `Remove ${item}` : `Add ${item}`;
      button.querySelector('.label').lastChild.textContent = text;
      button.setAttribute('aria-label', text);
    });
  });
  switchTo(0);
}
