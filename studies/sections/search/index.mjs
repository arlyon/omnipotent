import {notes} from './notes.mjs';
import {pack, reader, words} from './lexical.mjs';
import {plate} from './plates.mjs';

const icon = (path, size = 20) => `<svg aria-hidden="true" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6"><path d="${path}"/></svg>`;
const back = icon('M21 12H3M11 4l-8 8 8 8');
const next = icon('M3 12H21M13 4l8 8-8 8');
const replay = icon('M5 9a8 8 0 1 1 0 6M5 3v6h6');
const pad = n => String(n).padStart(2, '0');
const countHits = n => `${n} ${n === 1 ? 'match' : 'matches'}`;
const number = n => n.toLocaleString('en-US');

// Static layouts, local illustrations and trusted fixture data only. Never pass query text.
function render(node, markup) {
  node.replaceChildren(document.createRange().createContextualFragment(markup));
}

export function mount(root, v, lab) {
  const index = reader(pack(notes));
  const find = selector => root.querySelector(selector);
  if (v === 'a') catalogue(root, find, index);
  if (v === 'b') traversal(root, find, index, lab.reduced);
  if (v === 'c') measure(root, find, index);
}

function catalogue(root, find, index) {
  render(root, `<div class="catalogue composition">
    <div class="lookup">
      <h2>Big library.<br>Small machine.</h2>
      <p>A word index lets Omnipotent search without reading every page. Try it on ${notes.length} short notes in your browser.</p>
      <div class="search-box" role="search">
        ${icon('M17 10a7 7 0 1 1-14 0 7 7 0 0 1 14 0ZM15 15l7 7',26)}
        <input type="search" aria-label="Search note titles and text by keyword" value="radio" maxlength="100" placeholder="Search notes" spellcheck="false" autocomplete="off">
        <button aria-label="Clear search">${icon('M5 5l14 14M19 5L5 19')}</button>
      </div>
      <div class="examples"><span role="status"></span><div>Try ${['radio','water','maps','light'].map(t => `<button>${t}</button>`).join('')}</div></div>
      <div class="results" role="group" aria-label="Matching notes"></div>
      <p class="no-results" hidden>No notes found. Try a whole word like <strong>lens</strong> or <strong>solar</strong>, or clear the search to browse all ${notes.length} notes.</p>
    </div>
    <div class="file">
      <div class="stack">
        <div class="sheets" aria-hidden="true">${Array.from({length:notes.length-1},(_,i) => `<i style="--n:${notes.length-1-i}"></i>`).join('')}</div>
        <article id="note" aria-live="polite" aria-atomic="true">
          <div class="folio micro"><span></span><span></span></div>
          <figure></figure><h3></h3><p></p>
        </article>
      </div>
      <div class="paging"><button aria-label="Previous note">${back}</button><span class="micro"></span><button aria-label="Next note">${next}</button></div>
    </div>
  </div>`);
  const input = find('input'), results = find('.results'), card = find('article');
  const prevButton = find('.paging button'), nextButton = find('.paging button:last-child');
  const clear = find('.search-box button');
  let ids, terms, selected;
  // Only the original note text enters the DOM; query words are used as filters.
  function highlight(node, text) {
    node.replaceChildren();
    for (const word of text.split(/(\s+)/)) {
      if (words(word).some(w => terms.includes(w))) {
        const mark = document.createElement('mark');
        mark.textContent = word;
        node.append(mark);
      } else node.append(word);
    }
  }
  function illustrate(subject) {
    const figure = find('figure');
    if (figure.dataset.subject === subject) return;
    render(figure, plate(subject));
    figure.dataset.subject = subject;
  }
  function select(i) {
    selected = i;
    const id = ids[i], note = notes[id];
    for (const [n, button] of Array.from(results.children).entries()) button.setAttribute('aria-pressed', n === i);
    const button = results.children[i];
    if (button.offsetTop < results.scrollTop || button.offsetTop + button.offsetHeight > results.scrollTop + results.clientHeight) {
      results.scrollTop = button.offsetTop;
    }
    find('.folio span').textContent = note.subject;
    find('.folio span:last-child').textContent = `Note ${pad(id+1)}`;
    illustrate(note.subject);
    highlight(find('h3'),note.title);
    highlight(find('article p'),note.body);
    find('.paging span').textContent = `${pad(i+1)} / ${pad(ids.length)}`;
    prevButton.disabled = !i;
    nextButton.disabled = i === ids.length - 1;
  }
  function update() {
    const query = input.value.trim(), response = index.search(query);
    terms = response.terms;
    ids = query ? response.hits.map(hit => hit.id) : notes.map((_,id) => id);
    clear.hidden = !input.value;
    find('[role=status]').textContent = query ? countHits(ids.length) : `All ${ids.length} notes`;
    for (const b of root.querySelectorAll('.examples button')) b.hidden = b.textContent === query.toLowerCase();
    results.replaceChildren();
    ids.forEach((id,i) => {
      const result = document.createElement('button');
      render(result, `<span class="micro">${pad(id+1)}</span><span>${notes[id].title}</span>${next}`);
      result.setAttribute('aria-controls',card.id);
      result.onclick = () => {
        select(i);
        if (card.getBoundingClientRect().top > innerHeight * .68) card.scrollIntoView({block:'center'});
      };
      results.append(result);
    });
    find('.no-results').hidden = !!ids.length;
    find('.paging').hidden = !ids.length;
    if (ids.length) select(0);
    else {
      find('.folio span').textContent = 'Search guide';
      find('.folio span:last-child').textContent = 'A–Z';
      illustrate('Light');
      find('h3').textContent = 'How words match';
      find('article p').textContent = 'Search for “light” to find the word on its own, but not in “sunlight”. Enter several words to find notes that contain any of them.';
    }
  }
  function submit(q) { input.value = q; update(); input.focus({preventScroll:true}); input.select(); }
  clear.onclick = () => submit('');
  for (const b of root.querySelectorAll('.examples button')) b.onclick = () => submit(b.textContent);
  input.oninput = update;
  input.onkeydown = event => {
    if (ids.length && ['ArrowUp','ArrowDown'].includes(event.key)) {
      event.preventDefault();
      select(Math.max(0,Math.min(selected + (event.key === 'ArrowDown' ? 1 : -1),ids.length-1)));
    }
  };
  prevButton.onclick = () => select(selected - 1);
  nextButton.onclick = () => select(selected + 1);
  update();
}

function choices(node, queries, choose) {
  for (const q of queries) {
    const b = document.createElement('button');
    b.textContent = q;
    b.onclick = () => {
      for (const option of node.children) option.setAttribute('aria-pressed',option === b);
      choose(q);
    };
    node.append(b);
  }
  node.firstElementChild.click();
}

function traversal(root, find, index, reduced) {
  render(root, `<div class="traversal composition">
    <div class="explain">
      <div class="micro">OMNILEX1 <span>/</span> Binary search</div>
      <h2>Find a word<br>by halves.</h2>
      <p>Omnipotent’s keyword index is sorted. Check the middle key, then keep only the half that could contain your word.</p>
      <div class="choose" role="group" aria-label="Look up a word"></div>
    </div>
    <figure class="trace">
      <div class="trace-head micro"><span>Key tested</span><span>Search range</span><span>Keys</span></div>
      <div class="walk" role="group" aria-label="Inspect a comparison"></div>
      <figcaption>
        <div class="transport">
          <button aria-label="Previous comparison">${back}</button><button class="play"></button><button aria-label="Next comparison">${next}</button>
        </div>
        <span class="decision" role="status"></span>
      </figcaption>
    </figure>
    <div class="outcome" role="status"></div>
  </div>`);
  const walk = find('.walk'), play = find('.play');
  const prev = find('.transport button'), forward = find('.transport button:last-child');
  let rows, steps, timer, current;
  function show(i, playing = false) {
    clearTimeout(timer);
    current = i;
    const step = steps[i], end = i === steps.length - 1;
    rows.forEach((row,n) => {
      row.classList.toggle('pending',n > i);
      row.setAttribute('aria-pressed',i === n);
    });
    prev.disabled = !i;
    forward.disabled = end;
    render(play, end ? `${replay} Replay` : playing ? `${icon('M9 4v16M15 4v16')} Pause` : `${icon('M6 4l13 8-13 8Z')} Play`);
    const decision = step.df ? `Found in ${step.df} notes` : end ? 'No matching key' : step.word < step.term ? 'Keep the right half' : 'Keep the left half';
    find('.decision').textContent = decision;
    timer = playing && !end ? setTimeout(() => show(i+1,true), 620) : null;
  }
  prev.onclick = () => show(current - 1);
  forward.onclick = () => show(current + 1);
  play.onclick = () => timer ? show(current) : show((current + 1) % steps.length,true);
  choices(find('.choose'),['light','radio','water','satellite'], q => {
    steps = index.search(q).steps;
    walk.replaceChildren();
    rows = steps.map(({lo,hi,mid,word,df},i) => {
      const row = document.createElement('button');
      const x = n => (n + .5)*1000/index.count;
      const a = x(mid), b = x(steps[i+1]?.mid ?? mid);
      const left = lo*100/index.count, width = (hi-lo)*100/index.count;
      render(row, `<span>${word}</span>
        <span class="track" aria-hidden="true">
          <span class="range" style="left:${left}%;width:${width}%"></span>
          ${i+1 === steps.length ? '' : `<svg viewBox="0 0 1000 100" preserveAspectRatio="none"><path vector-effect="non-scaling-stroke" d="M${a} 0C${a} 46 ${b} 54 ${b} 100"/></svg>`}
          <i style="left:${a/10}%"></i>
        </span><span>${hi-lo}</span>`);
      row.setAttribute('aria-label', `Step ${i+1}: check ${word} among ${hi-lo} keys`);
      row.classList.toggle('found',!!df);
      row.onclick = () => show(i);
      walk.append(row);
      return row;
    });
    render(find('.outcome'), `<strong>${index.count-steps.length} of ${index.count} keys skipped</strong><p>${steps.length} comparisons in this ${notes.length}-note sample.</p>`);
    if (reduced.matches || current === undefined) show(steps.length-1);
    else show(0,true);
  });
}

// Each arch joins a directory record to its key; the tail is the actual posting offset.
function arcs(steps, length) {
  const scale = p => 1000*p/length;
  return `<svg viewBox="0 0 1000 225" preserveAspectRatio="none" aria-hidden="true">${steps.map(({at,key,post,word},i) => {
    const a = scale(at), b = scale(key), height = (b-a)*.43;
    const label = `${word.replace('\0','Title: ')} · byte ${at} → ${key}${post ? ` → ${post}` : ''}`;
    return `<g style="--i:${i}"><title>${label}</title><path d="M${a} 225 C${a} ${225-height} ${b} ${225-height} ${b} 225"/>
      ${post ? `<path class="tail" d="M${b} 225 Q${(b+scale(post))/2} 100 ${scale(post)} 225"/>` : ''}</g>`;
  }).join('')}</svg>`;
}

function measure(root, find, index) {
  const size = index.boundaries.at(-1);
  const regions = ['Header','Directory','Keys','Postings','Positions'];
  const trials = 9, batch = 256;
  render(root, `<div class="measure composition">
    <header><h2>How much does<br>a search read?</h2>
      <p>Run a keyword search on ${notes.length} notes. This measures JavaScript in <strong>your browser</strong>, not the speed of Omnipotent hardware.</p>
    </header>
    <div class="controls">
      <div class="choose" role="group" aria-label="Choose a test query"></div>
      <button class="run">${replay} Run again</button>
    </div>
    <figure class="memory">
      <div class="caption micro"><span>OMNILEX1</span><span>${number(size)} bytes</span></div>
      <div class="diagram">
        <div class="arcs"></div>
        <div class="band">${regions.map((name,i) => {
          const bytes = index.boundaries[i+1]-index.boundaries[i];
          return `<span title="${name}: ${number(bytes)} bytes" style="width:${100*bytes/size}%">${i > 0 && i < 4 ? name : ''}</span>`;
        }).join('')}</div>
      </div>
      <figcaption><span>Directory to key</span><span>Key to matches</span></figcaption>
    </figure>
    <dl class="readout" role="status">
      <div><dt>Matches</dt><dd class="hits"></dd></div>
      <div><dt>Key comparisons</dt><dd class="comparisons"></dd></div>
      <div><dt>Bytes per search</dt><dd class="bytes"></dd></div>
      <div><dt>Median · ${batch} searches</dt><dd class="elapsed"></dd></div>
    </dl>
    <details><summary>Measurement method</summary><p>For each search, the reader looks up whole words and ranks notes containing any of them with BM25. Each arc links byte offsets in the index. The byte count includes repeated reads of index fields in memory, not disk traffic. The timer covers ${trials} batches of ${batch} searches after one untimed batch. Index building and drawing are excluded.</p>
      <p class="durations"></p><p>${regions.map((name,i) => `${name}: ${number(index.boundaries[i+1]-index.boundaries[i])} bytes`).join(' · ')}.</p>
    </details>
  </div>`);
  let frame;
  function run(query) {
    cancelAnimationFrame(frame);
    const result = index.search(query);
    render(find('.arcs'),arcs(result.steps,size));
    find('.hits').textContent = result.hits.length;
    find('.comparisons').textContent = result.steps.length;
    find('.bytes').textContent = number(result.bytesRead);
    find('.elapsed').textContent = 'Timing…';
    find('.durations').textContent = '';
    const times = [];
    let warm = false;
    function trial() {
      if (!root.isConnected) return;
      const start = performance.now();
      for (let i = 0; i < batch; i++) index.search(query);
      const duration = performance.now() - start;
      if (warm) times.push(duration);
      warm = true;
      if (times.length < trials) frame = requestAnimationFrame(trial);
      else {
        find('.durations').textContent = `Batches (ms): ${times.map(t => t.toFixed(2)).join(' · ')}.`;
        const median = times.sort((a,b) => a-b)[Math.floor(trials/2)];
        find('.elapsed').textContent = median >= .05 ? `${median.toFixed(1)} ms` : 'Below timer resolution';
      }
    }
    frame = requestAnimationFrame(trial);
    find('.run').onclick = () => run(query);
  }
  choices(find('.choose'),['air waves','solar','the'],run);
}
