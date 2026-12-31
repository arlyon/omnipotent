import {loadRegistry} from './registry.mjs';

const $ = selector => document.querySelector(selector);
const search = $('input'), kind = $('select'), results = $('#results');
const status = $('[role=status]'), inspector = $('article'), dialog = $('dialog');
const compact = matchMedia('(max-width: 760px)');
const number = new Intl.NumberFormat('en', {maximumFractionDigits: 2});
function size(bytes) {
  const unit = bytes >= 1e9 ? 3 : bytes >= 1e6 ? 2 : bytes >= 1e3 ? 1 : 0;
  return `${number.format(bytes / 1000 ** unit)} ${['B', 'kB', 'MB', 'GB'][unit]}`;
}
function text(tag, value) {
  const el = document.createElement(tag);
  el.textContent = value;
  return el;
}

function browse({rows, sequence, publisher}) {
  $('#source').textContent = `Central registry · Release ${sequence} ↗`;
  let selected;
  function inspect(entry, open = false) {
    selected?.button.removeAttribute('aria-current');
    selected = entry;
    $('aside').hidden = !entry || compact.matches;
    if (!entry || (compact.matches && !open)) return;
    const {row, title, button} = entry;
    const {summary = {}} = row;
    button.setAttribute('aria-current', 'true');
    $('#title').textContent = title;
    $('#description').textContent = summary?.description ?? '';
    $('dl').replaceChildren();
    for (const [label, value] of [
      ['Collection', row.id], ['Creator', summary?.creator], ['Region', summary?.geography?.join(' / ')],
      ['Format', row.format.toUpperCase()], ['Generation', row.generation],
      ['Object size', `${number.format(row.bytes)} bytes`], ['SHA-256', row.sha256], ['Publisher key', publisher]
    ]) {
      if (value) $('dl').append(text('dt', label), text('dd', value));
    }
    (compact.matches ? dialog : $('aside')).append(inspector);
    inspector.hidden = false;
    if (compact.matches) dialog.showModal();
  }

  const entries = rows.map(row => {
    const s = row.summary ?? {};
    const title = s.title || row.id, type = s.kind || 'collection';
    const keywords = [title, row.id, type, s.creator, s.description, s.geography, s.subjects, s.tags].flat().join(' ').toLowerCase();
    const button = document.createElement('button');
    button.append(text('strong', title), text('span', type), text('span', size(row.bytes)));
    const entry = {button, title, type, keywords, row};
    button.onclick = () => inspect(entry, true);
    return entry;
  }).sort((a, b) => a.title.localeCompare(b.title, 'en'));
  results.replaceChildren(...entries.map(entry => entry.button));
  for (const type of [...new Set(entries.map(entry => entry.type))].sort()) {
    kind.add(new Option(type[0].toUpperCase() + type.slice(1), type));
  }
  function filter() {
    const terms = search.value.toLowerCase().trim().split(/\s+/);
    const matches = entries.filter(({button, type, keywords}) => {
      button.hidden = (kind.value && kind.value !== type) || !terms.every(term => keywords.includes(term));
      return !button.hidden;
    });
    const total = matches.reduce((sum, entry) => sum + entry.row.bytes, 0);
    status.textContent = !rows.length ? 'No collections published yet.' : !matches.length ? 'No matches. Try a different search or type.' :
      `${matches.length === rows.length ? rows.length : `${matches.length} of ${rows.length}`} ${rows.length === 1 ? 'collection' : 'collections'} · ${size(total)}`;
    inspect(matches.includes(selected) ? selected : matches[0]);
  }
  search.oninput = kind.onchange = filter;
  compact.onchange = () => {
    dialog.close();
    inspect(selected);
  };
  $('#close').onclick = () => dialog.close();
  $('#filters').hidden = !rows.length;
  filter();
}

async function start() {
  $('#retry').hidden = true;
  status.textContent = 'Loading the central registry…';
  try {
    browse(await loadRegistry($('#source').href, (done, count) => {
      status.textContent = `Loading registry pages · ${done} of ${count}`;
    }));
  } catch (error) {
    console.error(error);
    status.textContent = 'Could not load and verify the collection index. Check your connection or open the central registry directly.';
    $('#retry').hidden = false;
  }
}
$('#retry').onclick = start;
start();
