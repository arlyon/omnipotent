const rad = Math.PI / 180;
const moduleSize = 12;
const axis = -22;
const spacing = 48 * moduleSize / 2;
const centers = [[183, 328], [183 + spacing * Math.cos(axis * rad), 328 + spacing * Math.sin(axis * rad)]];
const point = (radius, angle) => `${(radius * Math.cos(angle)).toFixed(2)} ${(radius * Math.sin(angle)).toFixed(2)}`;
const involute = angle => Math.tan(angle) - angle;

// Both tooth profiles use the same module and 20° pressure angle. Sample the
// involute above the base circle; the root below it is a radial extension.
function profile(teeth, radius) {
  const base = radius * Math.cos(20 * rad);
  const root = radius - 1.25 * moduleSize;
  const tip = radius + moduleSize;
  const step = Math.PI * 2 / teeth;
  const half = step / 4 + involute(20 * rad);
  const points = [];
  for (let i = 0; i < teeth; i++) {
    const angle = i * step;
    points.push(point(root, angle - step / 2), point(root, angle - half));
    for (const side of [-1, 1]) {
      for (let j = 0; j <= 6; j++) {
        const r = base + (tip - base) * (side === -1 ? j : 6 - j) / 6;
        points.push(point(r, angle + side * (half - involute(Math.acos(base / r)))));
      }
    }
    points.push(point(root, angle + half));
  }
  return `M${points.join('L')}Z`;
}

function gear(teeth, i) {
  const r = teeth * moduleSize / 2;
  const holes = i ? 6 : 4;
  const bore = Math.min((r-76)/2, r*.185);
  const [cx,cy] = centers[i];
  return `<g transform="translate(${cx} ${cy})">
    <g class="wheel" fill="${i ? 'var(--paper)' : 'var(--shell)'}" stroke="${i ? 'var(--ink)' : 'var(--on-shell)'}" stroke-width="1.25">
      <path d="${profile(teeth,r)}" stroke-linejoin="round"/>
      <circle r="${r-24}" fill="none"/>
      <circle r="${r-28}" fill="none" stroke-width=".65"/>
      <circle r="${r}" fill="none" stroke-dasharray="4 5" opacity=".55"/>
      ${Array.from({length:holes}, (_, n) => `<g transform="rotate(${360*n/holes})">
        <g transform="translate(${(r+5)/2} 0)">
          <circle r="${bore+3}" fill="none"/>
          <circle r="${bore}" fill="var(--ink)"/>
        </g>
        <g transform="rotate(${180/holes}) translate(${i ? r*.7 : r*.54} 0)">
          <circle r="8" fill="none"/><circle r="5" fill="var(--ink)"/>
        </g>
      </g>`).join('')}
      <circle r="32"/><circle r="26"/><circle r="20" fill="var(--ink)"/>
      <path d="M-10-21v-10h20v10" fill="var(--ink)"/>
      <path d="M-9 ${-r+13}h18l-9 10Z" fill="${i?'var(--ink)':'var(--on-shell)'}" stroke="none"/>
    </g>
    <path d="M-12 0H12M0-12V12" fill="none" stroke="var(--paper)"/>
  </g>`;
}

export function transmission(inputTeeth, turns) {
  // The opposing tooth sits half a pitch out of phase at zero input.
  const outputTeeth = 48 - inputTeeth;
  const output = -turns * inputTeeth / outputTeeth;
  return {outputTeeth, output, angles: [axis + turns * 360, axis + (output * 360) + 180 / outputTeeth]};
}

export function gears(node, render) {
  render(node, `<svg class="wheels" viewBox="0 0 700 530" aria-hidden="true">
    <g fill="none" stroke="currentColor" stroke-width="1.2" opacity=".7">
      <path d="M183 328V107L149 73H49M450 220V437L485 472H647"/>
      <path d="M12 397 690 123" stroke-dasharray="12 7 2 7"/>
      <path d="M281 474A175 175 0 0 1 61 453m0 17v-17h17M330 19A234 234 0 0 0 254 91m-2-17 2 17 17-3"/>
    </g>
    <g class="parts"></g>
    <g fill="currentColor" font-size="22">
      <text x="48" y="59">Drive</text><text class="driver" x="48" y="101"/>
      <text x="648" text-anchor="end" y="458">Output</text><text class="driven" x="648" text-anchor="end" y="501"/>
    </g>
  </svg>
  <div class="gear-controls"><label>Teeth <select aria-label="Drive and output teeth"><option value="16">16 : 32</option><option value="20">20 : 28</option><option value="24">24 : 24</option></select></label>
    <label>Turn the drive <input aria-label="Drive angle in degrees" type="range" min="0" max="360" value="0"></label>
    <output class="rotation"></output>
  </div>`);
  const svg = node.querySelector('.wheels');
  const slider = node.querySelector('input');
  const ratio = node.querySelector('select');
  const output = node.querySelector('.rotation');
  function rotate() {
    const {angles, output: turns} = transmission(+ratio.value, +slider.value / 360);
    node.querySelectorAll('.wheel').forEach((wheel,i) => wheel.setAttribute('transform', `rotate(${angles[i]})`));
    output.textContent = `${slider.value}° → ${Math.round(turns*360)}°`;
  }
  function draw() {
    const inputTeeth = +ratio.value;
    const {outputTeeth} = transmission(inputTeeth, 0);
    svg.querySelector('.driver').textContent = `${inputTeeth} teeth`;
    svg.querySelector('.driven').textContent = `${outputTeeth} teeth`;
    render(svg.querySelector('.parts'), gear(inputTeeth,0) + gear(outputTeeth,1));
    rotate();
  }
  let drag;
  svg.onpointerdown = event => {
    if (!event.isPrimary || event.button !== 0) return;
    svg.setPointerCapture(event.pointerId);
    drag = {x: event.clientX, from: +slider.value, width: svg.getBoundingClientRect().width};
  };
  svg.onpointermove = event => {
    if (!drag || !svg.hasPointerCapture(event.pointerId)) return;
    slider.value = drag.from + (event.clientX - drag.x) / drag.width * 720;
    rotate();
  };
  svg.onlostpointercapture = () => { drag = null; };
  ratio.onchange = draw;
  slider.oninput = rotate;
  draw();
}
