const series = (length, draw) => Array.from({ length }, (_, i) => draw(i)).join('');

function atlas() {
  return `<g clip-path="url(#plate)" stroke="currentColor" fill="none" stroke-width=".7">
    ${series(27, i => `<path transform="translate(94 98) scale(${(i + 1) * .074})" d="M-55 0C-24-21-37-39-12-39S74-15 63 16 30 28 11 58-44 67-65 36Q-83 20-55 0Z"/>`)}
    <path d="M0 135Q70 142 61 166T200 190" stroke="var(--paper)" stroke-width="10"/>
    <path d="M0 135Q70 142 61 166T200 190" stroke="var(--accent)" stroke-width="4"/>
    <circle cx="61" cy="166" r="4" fill="var(--paper)" stroke-width="1.5"/>
  </g>`;
}

function sunflower() {
  return `<g transform="translate(100 129)" stroke="currentColor" fill="none">
    ${series(26, i => `<path transform="rotate(${i * 360 / 26})" d="M-8-40Q-11-69 0-83Q11-69 8-40M0-42V-73"/>`)}
    <circle r="52" fill="var(--paper)"/>
    ${series(340, i => `<ellipse transform="rotate(${i * 137.508})" cy="${(Math.sqrt(i) * 2.67).toFixed(1)}" rx="1.9" ry="2.2" fill="var(--accent)" stroke="none"/>`)}
  </g>`;
}

function orbits() {
  return `<g stroke="currentColor" fill="none" transform="translate(100 129) rotate(-36)">
    <circle r="74"/><circle r="67"/><circle r="46"/><circle r="29"/>
    <circle r="13" fill="var(--accent)" stroke="none"/>
    ${series(36, i => `<path transform="rotate(${i * 10})" d="M0 74v${i % 3 ? 4 : 8}"/>`)}
    <g fill="var(--paper)"><circle cy="-67" r="10"/><circle cx="46" r="6"/><circle cy="29" r="5"/></g>
  </g>`;
}

function text() {
  return `<text x="22" y="94" font-size="61" font-family="Georgia,serif">Aa</text>
    ${series(15, i => `<path stroke="currentColor" d="M22 ${113 + 7 * i}h${i % 6 === 5 ? 88 : 153}"/>`)}`;
}

function mechanism() {
  return `<g transform="translate(110 130)" fill="none" stroke="currentColor">
    ${series(24, i => `<path transform="rotate(${i * 15})" d="M-8.9-67.4l4.4-.5L-3-79h6l1.5 11.1 4.4.5"/>`)}
    <circle r="61"/><circle r="23"/><circle r="16" stroke="var(--accent)" stroke-width="2"/>
    ${series(6, i => `<circle transform="rotate(${i * 60})" cy="43" r="12"/>`)}
    <path d="M-84 0h168M0-84V84" stroke-dasharray="7 2 1 2"/>
  </g>`;
}

function waves() {
  return `<g stroke="currentColor" fill="none" clip-path="url(#plate)">
    ${series(27, i => `<path transform="translate(0 ${55 + 6 * i})" d="M5 0Q28 -50 55 0T105 0T155 0T205 0"/>`)}
  </g>`;
}

function plates() {
  const subjects = [
    ['Botany', sunflower()], ['Cartography', atlas()], ['Astronomy', orbits()],
    ['Typography', text()], ['Mechanics', mechanism()], ['Waves', waves()]
  ];
  return `<defs>
    <clipPath id="plate"><rect x="18" y="46" width="164" height="166"/></clipPath>
    <g id="leaf">
      <path d="M-1 0h201v262H-1z" fill="var(--line)"/>
      <path d="M0 0h200v260H0z" stroke="currentColor" stroke-width=".85" fill="var(--paper)"/>
    </g>
    ${subjects.map(([name, figure], i) => `<g id="topic${i}" fill="currentColor">
      <use href="#leaf"/>
      <text x="${i >= 4 ? 72 : 18}" y="30" font-size="17" font-family="Georgia,serif">${name}</text>
      <path d="M18 37h164M18 222h164M18 232h84m-84 5h71m-71 5h83m10-10h70m-70 5h60m-60 5h68" stroke="currentColor" stroke-width=".85"/>
      ${figure}
    </g>`).join('')}
  </defs>`;
}

// Leave a wider step between volumes so their frontispieces stay visible.
const leaves = 14;
const volumes = 3;
export function leafPose(depth, side) {
  const volume = Math.floor(depth / leaves);
  const page = depth % leaves;
  const distance = volume * 201 + page * 4;
  const t = distance / 460;
  return {
    x: 800 + side * (248 + distance), y: 194 + 59 * t * t,
    angle: side * (9 + 14 * t),
    topic: page === 0 ? (side < 0 ? [0, 2, 3] : [1, 4, 5])[volume] : null
  };
}

function stack(side) {
  const count = leaves * volumes;
  return `<g class="stack">${series(count, i => {
    const { x, y, angle, topic } = leafPose(count - 1 - i, side);
    return `<use href="#${topic === null ? 'leaf' : 'topic' + topic}" transform="translate(${x} ${y}) rotate(${angle}) translate(-100 -130)"/>`;
  })}</g>`;
}

function storage() {
  return `<div class="storage" id="storage">
    <svg viewBox="0 0 172 200" aria-hidden="true" stroke="currentColor" fill="none">
      <path id="card" d="M20 175V35q0-5 5-5h85v38l-4 4v8l24-24v119q0 5-5 5H25q-5 0-5-5z" fill="var(--paper)"/>
      <use href="#card" x="-2" y="-2"/>
      <path d="M30 83h64M30 161h87v6H30z"/>
      ${series(8, i => `<rect x="${26 + i * 10}" y="36" width="6.5" height="${[3, 4].includes(i) ? 38 : 34}" fill="var(--accent)" stroke="none"/>`)}
      <g class="measurements">
        <path d="M18 20V6m110 14V6m-110 5h32m47 0h31m10 18h18m-18 150h18m-6-150v49m0 52v49"/>
        <g font-size="13" fill="currentColor" stroke="none" text-anchor="middle"><text x="73" y="15">11 mm</text><text transform="translate(154 104) rotate(90)">15 mm</text></g>
      </g>
    </svg>
    <p>Keep your library on a removable microSD card.<small>11 × 15 mm</small></p>
  </div>`;
}

export function library(headline, description, device) {
  return `<h1 class="wrap">${headline}</h1>
    <div class="volume">
      <svg class="leaves" viewBox="0 0 1600 475" role="img" aria-label="Illustrated pages on astronomy, typography, botany, cartography, mechanics and waves">
        ${plates()}${stack(-1)}${stack(1)}
      </svg>
      ${device}
      <button type="button" class="mechanism" aria-expanded="false" aria-controls="storage">
        <svg aria-hidden="true" width="18" height="18" viewBox="0 0 18 18" stroke="currentColor" stroke-width="1.55" fill="none"><circle cx="7.5" cy="7.5" r="6"/><path d="M12 12l5 5M4.5 7.5h6"/><path d="M7.5 4.5v6"/></svg>
        <span>Zoom in</span>
      </button>
      ${storage()}
    </div>
    <div class="wrap">${description}</div>`;
}
