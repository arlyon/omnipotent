import { screenStates } from './state.mjs';
import { setEdition } from './epaper.mjs';
import { parseScenario } from './bench-state.mjs';

const el = id => document.getElementById(id);
const presets = {ready:'Ready', sleep:'Sleep', access:'Wi-Fi', index:'Indexing', mail:'Message', sun:'Solar', low:'Low battery'};
const fields = ['header','title','detail','footer','icon','battery','used','seconds'];
const key = 'omnipotent.scenarios.v1';
function preset(name) {
  const {header,title,icon,detail,footer='',battery=null,used=null} = screenStates[name];
  return {header,title,detail,footer,icon,battery,used,seconds:4};
}
const initial = () => ({version:1,name:'Overnight message',frames:['ready','sleep','mail','low'].map(preset)});

export function scenarios(display, ownsScreen) {
  let data = initial(), index = 0, frozen = false, playing = false;
  let timer, remaining, started, rate = 1;
  const editor = el('editor');
  editor.disabled = false;
  const row = () => data.frames[index];
  const status = text => { el('scenario-status').textContent = text; };
  const saved = () => {
    try {
      return JSON.parse(localStorage.getItem(key) || '[]').map(parseScenario);
    } catch (cause) {
      throw new Error('Cannot read saved scenarios', {cause});
    }
  };
  function library() {
    try {
      el('saved').replaceChildren(new Option('Load saved…',''), ...saved().map(s => new Option(s.name,s.name)));
    } catch { status('Local library unavailable. Export JSON to keep your work.'); }
  }
  function pause(reset = true) {
    if (playing) remaining = Math.max(0,remaining - (performance.now()-started)*rate);
    clearTimeout(timer);
    playing = false;
    if (reset) remaining = null;
    el('play').textContent = 'Play';
  }
  function paint() {
    if (frozen) return;
    if (ownsScreen()) display.setContent(row());
    el('frames').replaceChildren(...data.frames.map((f,i) => {
      const button = document.createElement('button');
      button.type = 'button';
      button.textContent = `${i+1} · ${f.title || 'Untitled'} / ${f.seconds}s`;
      button.setAttribute('aria-pressed',String(i===index));
      button.onclick = () => { pause(); index=i; update(); };
      return button;
    }));
    const active = el('frames').children[index];
    el('frames').scrollLeft = active.offsetLeft - el('frames').offsetLeft;
    el('remove-frame').disabled = data.frames.length===1;
    el('add-frame').disabled = data.frames.length===32;
    status(`Frame ${index+1} of ${data.frames.length} · ${data.frames.reduce((sum,f)=>sum+f.seconds,0)} s`);
  }
  function update() {
    el('scenario-name').value = data.name;
    for (const field of fields) el('field-'+field).value = row()[field] ?? '';
    paint();
  }
  function play() {
    if (frozen) return;
    playing = true;
    el('play').textContent = 'Pause';
    remaining ??= row().seconds*1000;
    started = performance.now();
    timer = setTimeout(() => {
      pause();
      if (index+1===data.frames.length && !el('loop').checked) return;
      index = (index+1)%data.frames.length;
      update(); play();
    }, remaining/rate);
  }
  for (const [name,label] of Object.entries(presets)) {
    const button = document.createElement('button');
    button.type = 'button'; button.textContent = label;
    button.onclick = () => { pause(); data.frames[index] = preset(name); update(); };
    el('presets').append(button);
  }
  for (const field of fields) {
    const input = el('field-'+field);
    input.oninput = () => {
      pause();
      const val = input.type === 'number' ? (input.value === '' ? null : input.valueAsNumber) : input.value;
      const draft = {...row(),[field]:val};
      try { parseScenario({version:1,name:'draft',frames:[draft]}); }
      catch { status('Check the value. Text must fit in 63 UTF-8 bytes.'); return; }
      data.frames[index] = draft; paint();
    };
    input.onblur = () => { input.value = row()[field] ?? ''; };
  }
  el('scenario-name').oninput = event => { data.name = event.target.value; };
  el('edition').onchange = event => { if (!frozen) setEdition(event.target.value); };
  el('speed').onchange = event => { const resume = playing; pause(false); rate = Number(event.target.value); if (resume) play(); };
  el('play').onclick = () => {
    if (playing) pause(false);
    else { paint(); play(); }
  };
  el('restart').onclick = () => { pause(); index=0; update(); };
  el('step').onclick = () => { pause(); index=(index+1)%data.frames.length; update(); };
  el('add-frame').onclick = () => { pause(); const frame = {...row()}; data.frames.splice(++index,0,frame); update(); };
  el('remove-frame').onclick = () => { pause(); data.frames.splice(index,1); index=Math.max(index-1,0); update(); };
  function load(value) {
    const next = parseScenario(value);
    pause(); data = next; index = 0; update();
  }
  el('new').onclick = () => load({version:1,name:'New scenario',frames:[preset('ready')]});
  el('reset-scenario').onclick = () => load(initial());
  el('save').onclick = () => {
    try {
      const next = parseScenario(data);
      const list = saved().filter(s => s.name !== next.name);
      localStorage.setItem(key,JSON.stringify([next,...list]));
      library(); status(`Saved “${next.name}” in this browser.`);
    } catch { status('Could not save. Check the name or export JSON.'); }
  };
  el('saved').onchange = event => {
    try { if (event.target.value) load(saved().find(s => s.name === event.target.value)); }
    catch { status('Cannot read that saved scenario.'); }
    event.target.value = '';
  };
  el('export').onclick = () => {
    try {
      const file = new Blob([JSON.stringify(parseScenario(data),null,2)],{type:'application/json'});
      const link = document.createElement('a');
      link.href = URL.createObjectURL(file); link.download = 'scenario.json'; link.click();
      setTimeout(() => URL.revokeObjectURL(link.href), 1000);
    } catch { status('Enter a scenario name first.'); }
  };
  el('import').onchange = async event => {
    const file = event.target.files[0]; event.target.value = '';
    if (!file) return;
    try {
      if (file.size > 65536) throw new Error('File too large');
      const value = JSON.parse(await file.text());
      if (!frozen) load(value);
    } catch { status('Invalid scenario. Use a v1 JSON file up to 64 KiB.'); }
  };
  el('import-button').onclick = () => el('import').click();
  el('pixels').onclick = () => { const link=document.createElement('a'); link.download='frame.png'; link.href=display.canvas.toDataURL(); link.click(); };
  update(); library();
  return {
    preview:paint,
    pause,
    disconnect() {
      pause(); frozen = true; editor.disabled = true;
      status('Disconnected · ink retained. Reassemble to resume.');
    },
    reconnect() {
      frozen = false; editor.disabled = false;
      if (ownsScreen()) display.setState('ready');
      status('Display reconnected. Your timeline is unchanged.');
    },
    get frozen() { return frozen; },
  };
}
