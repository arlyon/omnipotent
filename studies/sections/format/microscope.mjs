import {inspectTides} from './tides.mjs';

const width = 8;
const arrow = '<svg width="20" height="20" viewBox="0 0 20 20" aria-hidden="true"><path d="M2 10h15m-6-6 6 6-6 6" stroke="currentColor" fill="none" stroke-width="1.5"/></svg>';
const hex = value => value.toString(16).padStart(2,'0').toUpperCase();
const sample = new URL('tides.omnibin', import.meta.url);

// The overview and the enlarged rows have the same bit order, MSB first.
function overview(bytes) {
  let lines = '';
  bytes.forEach((value,x)=>{
    for(let bit = 0; bit < 8; bit++) {
      if (value & (128 >> bit)) lines += `M${x+.5} ${bit}v1`;
    }
  });
  return lines;
}

export async function microscope(root) {
  root.replaceChildren(document.createRange().createContextualFragment(`<div class="microscope">
    <header>
      <div><h2>OMNIBIN, byte by byte<span>.</span></h2>
      <p class="lede">A table and a note in one open file format. Drag across this example to read eight bytes as text, hex and bits.</p></div>
      <a download href="./format/tides.omnibin"><svg width="20" height="20" aria-hidden="true"><path d="M10 1v12m-5-5 5 5 5-5M2 12v5h16v-5" fill="none" stroke="currentColor" stroke-width="1.5"/></svg>tides.omnibin</a>
    </header>
    <p class="loading" role="status">Opening tides.omnibin…</p>
    <figure hidden>
      <div class="scrub">
        <div class="ruler" aria-hidden="true">${[0,1024,2048,3072,4096].map(i=>`<span style="left:${i/4664*100}%">${i}</span>`).join('')}<span>4664 B</span></div>
        <div class="strip">
          <svg viewBox="0 0 4664 8" preserveAspectRatio="none" aria-hidden="true"><path/></svg>
          <div class="lens"></div>
          <input type="range" min="0" value="0" step="1" aria-label="First byte to magnify">
        </div>
        <svg class="fan" viewBox="0 0 1000 60" preserveAspectRatio="none" aria-hidden="true"><path vector-effect="non-scaling-stroke"/></svg>
      </div>
      <div class="octets" aria-hidden="true">
        ${Array.from({length:width},()=>`<div class="octet">
          <span class="at"></span><span class="glyph"></span><span class="hex"></span>
          <span class="bits">${'<i></i>'.repeat(8)}</span>
        </div>`).join('')}
      </div>
      <div class="steps">
        <div class="stepper"><button aria-label="Previous eight bytes">${arrow}</button><output aria-live="off"></output><button aria-label="Next eight bytes">${arrow}</button></div>
        <div class="jump" role="group" aria-label="Jump to a field"></div>
      </div>
      <div class="reading" aria-live="polite" aria-atomic="true"><strong></strong><p></p></div>
      <p class="sr-only" aria-live="polite"></p>
    </figure>
  </div>`));
  const find = selector => root.querySelector(selector);
  let bytes, fields;
  try {
    const response = await fetch(sample);
    if (!response.ok) throw new Error('Example unavailable');
    bytes = new Uint8Array(await response.arrayBuffer());
    fields = inspectTides(bytes);
  } catch {
    find('.loading').textContent = 'Could not open the example. In a resource collection, the first page gives the directory size. The original files follow that directory, end to end.';
    find('a').hidden = true;
    return;
  }
  find('.loading').remove();
  find('figure').hidden = false;
  const range = find('input');
  const cells = [...root.querySelectorAll('.octet')];
  const jumps = fields.filter(f=>!f.skip).map(field=>{
    const button = document.createElement('button');
    button.textContent = field.name;
    button.onclick = ()=>seek(field.start);
    find('.jump').append(button);
    return {field, button};
  });
  const [prev,next] = root.querySelectorAll('.stepper button');
  const last = bytes.length - width;
  range.max = last;
  find('.strip path').setAttribute('d',overview(bytes));
  function seek(offset) {
    range.value = offset;
    const start = range.valueAsNumber;
    const field = fields.findLast(f=>f.start<=start);
    const x = 1000 * start / bytes.length;
    find('.lens').style.left = `${x/10}%`;
    find('.fan path').setAttribute('d',`M0 60L${x} 0h${1000*width/bytes.length}L1000 60`);
    const slice = bytes.subarray(start,start+width);
    cells.forEach((cell,i)=>{
      const value = slice[i];
      cell.querySelector('.at').textContent = start+i;
      const glyph = cell.querySelector('.glyph');
      const printable = value>=33 && value<=126;
      glyph.textContent = printable ? String.fromCharCode(value) : value===32 ? '␣' : value===10 ? '↵' : '·';
      glyph.classList.toggle('control', !printable);
      cell.querySelector('.hex').textContent = hex(value);
      cell.querySelectorAll('i').forEach((dot,j)=>dot.classList.toggle('one',Boolean(value & (128 >> j))));
    });
    jumps.forEach(({button,field:f})=>button.setAttribute('aria-pressed', field===f));
    prev.disabled = start===0;
    next.disabled = start===last;
    const span = `Bytes ${start}–${start+width-1}`;
    find('output').textContent = span;
    range.setAttribute('aria-valuetext',`${span}, ${field.name}`);
    find('.sr-only').textContent = `${span} in hexadecimal: ${Array.from(slice,hex).join(' ')}.`;
    if (find('.reading strong').textContent!==field.name) {
      find('.reading strong').textContent = field.name;
      find('.reading p').textContent = field.detail;
    }
  }
  prev.onclick = ()=>seek(range.valueAsNumber-width);
  next.onclick = ()=>seek(range.valueAsNumber+width);
  range.oninput = ()=>seek(range.valueAsNumber);
  seek(0);
}
