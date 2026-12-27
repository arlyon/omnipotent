// Verify the actual saved program before importing it. Browser storage is not trusted.
export const gameDigest = '56bfc09bf9de7fd175db2271c99c23855d8ebd0a2d0b270e01a8f31f729c1ef7';
const key = 'omnipotent.bends.';

async function loadGame(source) {
  const bytes = new TextEncoder().encode(source);
  const hash = await crypto.subtle.digest('SHA-256', bytes);
  const hex = Array.from(new Uint8Array(hash), n => n.toString(16).padStart(2, '0')).join('');
  if (hex !== gameDigest) throw new Error('Incomplete game');
  const url = URL.createObjectURL(new Blob([bytes], {type: 'text/javascript'}));
  try {
    return await import(url);
  } finally {
    URL.revokeObjectURL(url);
  }
}

// The printed cover shows puzzle one. No game code is loaded for this preview.
export const cover = {
  tiles: '010011110010101111010100011000', start: 2, goal: 2, level: 1, moves: 0,
  route: [24, 13, 14, 3, 5, 16, 19, 30, 29, 40, 42, 31, 32, 21, 23, 34, 33, 44, 47, 58]
};

export async function takeaway(root) {
  const tile = `<button class="tile" type="button" tabindex="-1" disabled>
    <svg viewBox="0 0 100 100" aria-hidden="true">
      <path d="M50 -.5V0A50 50 0 0 0 100 50h.5"/>
      <path d="M50 100.5V100A50 50 0 0 0 0 50h-.5"/>
    </svg>
  </button>`;
  root.replaceChildren(document.createRange().createContextualFragment(`
    <div class="intro">
      <header>
        <h2>Seconds to deliver.<br><span>Hours to enjoy.</span></h2>
        <p>Take a game with you and let Omnipotent sleep. Your browser runs the copy, so the host doesn’t need to stay on.</p>
      </header>
      <div class="delivery">
        <button class="power" role="switch" aria-label="Demo host" type="button">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 2v10M7.5 5.5a9 9 0 1 0 9 0"/></svg>
          Demo host <strong></strong>
        </button>
        <button class="save" type="button">Save Bends <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3v13m-6-6 6 6 6-6M3 16v5h18v-5"/></svg></button>
        <button class="delete" type="button" hidden>Remove copy</button>
      </div>
      <p class="note" role="status"></p>
    </div>
    <div class="game">
      <div class="score"><h3>Bends</h3><span class="level"></span></div>
      <span class="sr-only" id="keys">Use arrow keys to move between tiles. Press Enter or Space to turn a tile.</span>
      <div class="board" role="group" aria-label="Bends puzzle" aria-describedby="instructions keys">
        <i class="entry"></i>${tile.repeat(30)}<i class="exit"></i>
      </div>
      <div class="underboard">
        <p id="instructions" aria-live="polite"></p>
        <button class="again" type="button" hidden></button>
      </div>
    </div>`));
  const select = selector => root.querySelector(selector);
  const power = select('.power'), save = select('.save'), remove = select('.delete');
  const note = select('[role=status]'), instructions = select('#instructions');
  const board = select('.board'), again = select('.again');
  const cells = [...root.querySelectorAll('.tile')];
  let host, program, game = cover, saved = false, busy = false;
  let warning = '';

  function read(name) {
    try { return localStorage.getItem(key + name); } catch { return null; }
  }
  function store(name, value) {
    try {
      if (value === null) localStorage.removeItem(key + name);
      else localStorage.setItem(key + name, value);
      return true;
    } catch {
      return false;
    }
  }
  function status() {
    power.setAttribute('aria-checked', String(!!host));
    power.querySelector('strong').textContent = host ? 'On' : 'Off';
    power.disabled = busy;
    save.hidden = !!program;
    save.disabled = busy || !host;
    remove.hidden = !program;
    note.textContent = warning || (busy ? 'Getting Bends from the demo host…'
      : program && !saved ? 'Playing in memory. Browser storage is unavailable, so reloading will lose this game.'
      : program && host ? 'Saved in this browser. Switch the demo host off and keep playing.'
      : program ? 'Running your saved copy. Reload this page to resume, even with the demo host off.'
      : host ? 'Save this game in your browser, then switch the demo host off. Only Bends is saved, not this page.'
      : 'Switch the demo host on to get a copy of Bends.');
  }
  function display() {
    const {route, solved} = program ? program.trace(game) : cover;
    const {tiles, start, goal, moves, level} = game;
    const hadFocus = board.contains(root.getRootNode().activeElement);
    select('.level').textContent = program
      ? `Puzzle ${String(level).padStart(2, '0')}  /  ${moves} ${moves === 1 ? 'turn' : 'turns'}`
      : 'Puzzle 01  /  Preview';
    const instruction = solved ? `Connected in ${moves} ${moves === 1 ? 'turn' : 'turns'}.`
      : program ? `Turn tiles to join the dot on row ${start + 1} to the ring on row ${goal + 1}.`
      : 'Turn the tiles to connect the dot to the ring.';
    if (instructions.textContent !== instruction) instructions.textContent = instruction;
    board.classList.toggle('playing', !!program);
    board.classList.toggle('solved', !!solved);
    board.style.setProperty('--start', `${start * 20 + 10}%`);
    board.style.setProperty('--goal', `${goal * 20 + 10}%`);
    again.hidden = !program;
    again.textContent = solved ? 'Next puzzle →' : 'Reset';
    cells.forEach((cell, i) => {
      const flipped = tiles[i] === '1';
      cell.disabled = !program || solved;
      cell.classList.toggle('flipped', flipped);
      const [a, b] = cell.querySelectorAll('path');
      const top = route.includes(i * 2), bottom = route.includes(i * 2 + 1);
      a.classList.toggle('live', top);
      b.classList.toggle('live', bottom);
      cell.setAttribute('aria-label', `Row ${1 + Math.floor(i / 6)}, column ${1 + i % 6}. Top to ${flipped ? 'left' : 'right'}${top ? ', connected' : ''}. Bottom to ${flipped ? 'right' : 'left'}${bottom ? ', connected' : ''}.`);
    });
    if (saved && !store('progress', JSON.stringify(game))) {
      warning = 'This browser could not save the latest move.';
      status();
    }
    if (solved && hadFocus) again.focus({preventScroll: true});
  }
  function aim(index, focus) {
    cells.forEach((cell, i) => { cell.tabIndex = i === index ? 0 : -1; });
    if (focus) cells[index].focus({preventScroll: true});
  }
  cells.forEach((cell, i) => {
    cell.onclick = () => {
      aim(i, false);
      game = program.turn(game, i);
      display();
    };
    cell.onkeydown = e => {
      const index = {ArrowUp: i - 6, ArrowDown: i + 6, ArrowLeft: i - 1, ArrowRight: i + 1}[e.key];
      if (index === undefined) return;
      e.preventDefault();
      if (cells[index]) aim(index, true);
    };
  });
  again.onclick = () => {
    game = program.puzzle(game.level + Number(program.trace(game).solved));
    display();
    aim(game.start * 6, true);
  };

  async function install(source, resume) {
    try {
      if (!source) throw new Error('Missing copy');
      program = await loadGame(source);
      let progress;
      if (resume) {
        try { progress = JSON.parse(read('progress')); } catch { /* Start at the first puzzle. */ }
      }
      game = program.resume(progress);
      saved = resume || store('program', source);
      display();
      aim(game.start * 6, !resume);
    } catch {
      warning = !crypto.subtle ? 'A secure browser context is needed to verify Bends.'
        : resume ? 'The saved copy could not be verified. Get a fresh copy with the demo host on.'
        : 'Couldn’t load Bends. Check that the game file is available and try again.';
    }
    busy = false;
    status();
  }
  function switchHost(on) {
    warning = '';
    if (on) {
      try {
        host = new Worker(new URL('./host.mjs', import.meta.url), {type: 'module'});
        host.onmessage = e => install(e.data, false);
        host.onerror = () => {
          switchHost(false);
          busy = false;
          warning = 'The demo host could not start. Switch it on to retry.';
          status();
        };
      } catch {
        warning = 'This browser cannot run the demo host.';
      }
    } else {
      host?.terminate();
      host = null;
    }
    status();
  }
  power.onclick = () => {
    switchHost(!host);
    store('host', host ? 'on' : 'off');
  };
  save.onclick = () => {
    warning = '';
    busy = true;
    status();
    host.postMessage('Bends');
  };
  remove.onclick = () => {
    if (!saved || (store('program', null) && store('progress', null))) {
      saved = false;
      program = null;
      game = cover;
      warning = '';
      display();
      status();
      (host ? save : power).focus({preventScroll: true});
      return;
    }
    warning = 'This browser could not remove the saved game.';
    status();
  };
  display();
  switchHost(read('host') !== 'off');
  const source = read('program');
  if (source) await install(source, true);
}
