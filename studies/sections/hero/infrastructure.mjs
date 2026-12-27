// Two oblique projections keep the drawing and the keys on the same planes.
function laptop() {
  const keys = Array.from({ length: 5 }, (_, row) => {
    const count = [14, 13, 13, 12, 11][row];
    const width = 168 / count;
    return Array.from({ length: count }, (_, col) =>
      `<rect x="${11 + col * width}" y="${9 + row * 10}" width="${width - 2}" height="7.5" rx="1.6"/>`).join('');
  }).join('');
  return `<svg class="laptop" viewBox="0 0 288 244" aria-hidden="true" stroke="currentColor" stroke-linejoin="round" fill="var(--paper)">
    <defs><clipPath id="screen"><rect x="7" y="8" width="176" height="101" rx="2"/></clipPath></defs>
    <path fill="var(--panel)" stroke="none" d="m21 189 170-57 95 49-175 60z"/>
    <path fill="var(--line)" d="M26 179v5q0 2 5 5l67 41q5 3 12 1l159-52q5-2 5-6v-5z"/>
    <g transform="matrix(.9 -.3 .8 .49 26 179)">
      <rect width="190" height="96" rx="6"/><path d="M18 3h154M7 8v50M182 8v50" fill="none"/>
      <g fill="var(--panel)" stroke-width=".8">${keys}</g>
      <rect x="61" y="62" width="68" height="29" rx="3" stroke-width=".8"/>
    </g>
    <path d="m41 193 8 5m3 2 8 5" stroke-width="1.6"/>
    <g transform="matrix(.9 -.3 .13 .97 10 63)">
      <rect x="-4" y="-1" width="191" height="120" rx="6" fill="var(--line)"/>
      <rect width="190" height="120" rx="6"/>
      <rect x="7" y="8" width="176" height="101" rx="2" fill="var(--wash)"/>
      <circle cx="95" cy="4" r="1"/>
      <g clip-path="url(#screen)" fill="none">
        <g stroke-width=".62" stroke-opacity=".65">${Array.from({length: 24}, (_,i) =>
          `<path transform="translate(${i * 10 - 96} 0)" d="M2 5Q-9 40 35 32S115 37 74 68 41 93 43 120"/>`).join('')}</g>
        <path d="M9 76C43 33 84 80 113 43S144 22 185 33" stroke="var(--paper)" stroke-width="6"/>
        <path class="trace" d="M9 76C43 33 84 80 113 43S144 22 185 33" stroke-width="2" pathLength="1"/>
        <circle cx="113" cy="43" r="4" stroke-width="2" fill="var(--paper)"/>
        <rect x="7" y="8" width="37" height="101" fill="var(--paper)"/><path d="M13 20h18m-18 5h23m-23 5h17m-17 5h21M13 47h23m-23 5h16m-16 5h20"/>
      </g>
    </g>
  </svg>`;
}

function reader() {
  return `<svg class="reader" viewBox="0 0 288 244" aria-hidden="true" stroke="currentColor" stroke-linejoin="round" fill="var(--paper)">
    <g transform="matrix(.96 .37 -.55 .79 135 17)">
      <rect width="140" height="195" y="13" rx="11" fill="var(--panel)" stroke="none"/>
      <rect width="140" height="195" y="5" x="2" rx="11" fill="var(--line)"/>
      <rect width="140" height="195" rx="11"/>
      <rect class="page" x="11" y="12" width="118" height="158" rx="3" fill="var(--panel)"/>
      <path d="M59 183h22" stroke-width="3" stroke-linecap="round"/>
      <path d="M26 198h10m27 0h13" stroke-width="1.6"/>
      <g stroke-width=".95" fill="none">
        <path class="trace" d="M40 30h60m-47 5h34" stroke-width="2.5" pathLength="1"/>
        <circle cx="70" cy="65" r="21"/>
        <ellipse cx="70" cy="65" rx="13" ry="21"/>
        <path d="M49 65h42m-21-21v42M52 54q18 7 36 0M52 76q18-7 36 0M39 80l61-30"/>
        ${Array.from({ length: 12 }, (_, i) => `<path d="M24 ${98 + i * 5}h${i === 11 ? 55 : i % 3 ? 92 : 88}"/>`).join('')}
      </g>
    </g>
  </svg>`;
}

function connection(reverse) {
  const line = reverse ? 'M0 69C46 6 142 102 200 40S321 28 400 55' : 'M0 55C72 55 81 7 162 8S310 129 400 69';
  return `<svg class="link" viewBox="0 0 400 125" preserveAspectRatio="none" aria-hidden="true" fill="none" stroke="currentColor">
    <path d="${line}" vector-effect="non-scaling-stroke" class="wire"/>
    <path d="${line}" pathLength="100" stroke-width="5" stroke-linecap="round" stroke-dasharray="3 100" class="packet"/>
    <path d="M${reverse ? 400 : 0} 55h.01" vector-effect="non-scaling-stroke" stroke-width="8" stroke-linecap="round"/>
    <path d="M${reverse ? 400 : 0} 55h.01" vector-effect="non-scaling-stroke" stroke-width="4" stroke-linecap="round" stroke="var(--paper)"/>
  </svg>`;
}

export function infrastructure(headline, description, device, finish) {
  return `<div class="wrap drawing">
    <div class="summary"><h1>${headline}</h1>${description}</div>
    <div class="diagram" role="group" aria-label="Explore two ways to read from the machine">
      <button class="route browse" type="button" aria-pressed="true">
        ${laptop()}${connection(false)}
        <span>Browse over Wi-Fi</span><small>Open a map in your browser.</small>
      </button>
      <div class="source">${device}${finish}</div>
      <button class="route keep" type="button" aria-pressed="false">
        ${reader()}${connection(true)}
        <span>Keep a copy</span><small>Read a book while the machine sleeps.</small>
      </button>
    </div>
  </div>`;
}
