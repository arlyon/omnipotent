const icons = {
  rotate: '<path d="M6 9C3 10 2 11 2 13c0 2.6 4.5 5 10 5s10-2.4 10-5c0-2-2-3.5-6-4.5H9m3-3-3 3 3 3"/>',
  separate: '<path d="m3 8 9-5 9 5-9 5zm0 4 9 5 9-5M3 16l9 5 9-5"/>',
  out: '<path d="M5 19 19 5M6 5h13v13"/>',
  close: '<path d="M5 5l14 14M19 5 5 19"/>',
  minus: '<path d="M5 12h14"/>',
  plus: '<path d="M5 12h14M12 5v14"/>',
  battery: '<rect x="3" y="5" width="18" height="16" rx="2"/><path d="M6 5V3h3v2m6 0V3h3v2M9 8v10m6-10v10"/>',
  usb: '<rect x="2" y="7" width="20" height="10" rx="5"/><path d="M7 12h10"/>',
  check: '<path d="m4 12 5 5L20 6"/>',
  arrow: '<path d="M3 12h18m-7-7 7 7-7 7"/>',
};

export const icon = name => `<svg aria-hidden="true" viewBox="0 0 24 24" width="21" height="21" fill="none" stroke="currentColor" stroke-width="1.55" stroke-linejoin="round" stroke-linecap="round">${icons[name]}</svg>`;

// A small stamped device on each binding, drawn on the same 32-unit grid.
const stamps = {
  Wikipedia: '<circle cx="16" cy="16" r="13"/><ellipse cx="16" cy="16" rx="6.5" ry="13"/><path d="M3 16h26M6 8.5q10 3 20 0M6 23.5q10-3 20 0M16 3v26"/>',
  Games: '<path d="M5 12q1-6 7-4h8q6-2 7 4l2 9q.4 7-5 3l-4-4h-8l-4 4q-5.4 3-5-3zM8 14h6m-3-3v6"/><circle cx="20" cy="15" r="1"/><circle cx="24" cy="12" r="1"/>',
  Maps: '<path d="m3 7 9-3 8 3 9-3v21l-9 3-8-3-9 3zM12 4v21m8-18v21M4 20l4-5 4 1 8-6 4 6 5-2"/>',
  'AI models': '<path d="M4 9 16 3l12 6v14l-12 6-12-6zM4 9l12 6 12-6M16 15v14M4 16l12 6 12-6M10 6l12 6v13m-12 0V12l12-6"/>',
  Education: '<path d="m2 12 14-7 14 7-14 7zM7 15v8q9 6 18 0v-8m4-2v9"/>',
  Apps: '<rect x="4" y="4" width="10" height="10" rx="2"/><rect x="18" y="4" width="10" height="10" rx="2"/><rect x="4" y="18" width="10" height="10" rx="2"/><circle cx="23" cy="23" r="5"/>',
  Reference: '<path d="M4 8v16l12 5 12-5V8L16 3zM4 8l12 5 12-5M16 13v16M4 16l12 5 12-5M22 10v8m-12 0v8"/>',
  Books: '<path d="M16 9Q10 5 3 6v18q7-1 13 2 6-3 13-2V6q-7-1-13 3zm0 0v17M6 11l7 1m-7 3 7 1m6-4 7-1m-7 5 7-1"/>',
  Research: '<circle cx="16" cy="16" r="2"/><ellipse cx="16" cy="16" rx="14" ry="5.5"/><ellipse cx="16" cy="16" rx="14" ry="5.5" transform="rotate(60 16 16)"/><ellipse cx="16" cy="16" rx="14" ry="5.5" transform="rotate(-60 16 16)"/>',
  'Your files': '<path d="M3 24V6h10l3 4h11v5M3 25l4-11h23l-4 11z"/>',
};

export const stamp = item => `<svg viewBox="0 0 32 32" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" fill="none" aria-hidden="true">${stamps[item]}</svg>`;

// The stack is a schematic, separate from the single-cartridge CAD sample.
// All parts share a projected 145 × 56 top face and mounting axis.
const row = (count, step, markup) => Array.from({ length: count }, (_, i) => `<g transform="translate(${step * i} 0)">${markup}</g>`).join('');
const topFace = '<path d="M6 32 62 3l145 36-56 29Z"/>';
const face = 'matrix(1 .248 0 1 6 32)';
const top = 'matrix(1 .248 -1 .518 62 3)';
const pads = row(10, 7, '<rect width="4" height="6" rx="1" fill="#e4b35d"/>');
const pins = row(7, 6, '<path d="M0 0v12" stroke="#ede8d5" stroke-width="3"/>');
const board = `<path d="M6 32v6l145 36 56-29v-6" fill="#315943"/>
  <g fill="#548061" stroke="#a5c7a6">${topFace}</g>
  <g transform="${top}">
    <g transform="translate(35 47)">${pads}</g><g transform="translate(36 3)">${pads}</g>
    <g fill="none" stroke="#ade6a9" opacity=".75"><path d="M18 51V35l14-14h45l12 12h38M25 51V35l10-10h39l14 14h39M82 6l14 14h42"/></g>
    <g transform="translate(40 11)">${pins}</g><g transform="translate(40 31)">${pins}</g>
    <path fill="#222a30" d="M34 15h48v23H34zM92 32h16v12H92z"/>
    <rect x="89" y="11" width="44" height="18" rx="1" fill="#d4d4ca"/><path fill="#999b97" d="M94 14h5v12h-5zm12 0h14v12h-14z"/>
    <g fill="#eee1c9"><circle cx="8" cy="9" r="3"/><circle cx="136" cy="47" r="3"/><path d="M13 16h9v9h-9zm114 18h9v4h-9z"/></g>
  </g>`;

function casing(height) {
  return `<path d="M6 32v${height}l145 36V68" fill="#d6d5ce"/>
    <path d="M151 68v${height}l56-29V39" fill="#8c908e"/>
    <g fill="#f3f1e8" stroke="#fffbed">${topFace}</g>`;
}

const cells = type => `<defs><linearGradient id="wrap-${type}"><stop stop-color="#574b3f"/><stop offset=".18" stop-color="#ed9c6e"/><stop offset=".33" stop-color="#ffbe8e"/><stop offset=".65" stop-color="#e98953"/><stop offset="1" stop-color="#8e422c"/></linearGradient></defs>
  ${casing(81)}<g transform="${top}"><rect x="43" y="19" width="78" height="19" rx="3" fill="#3a3e37"/><g transform="translate(49 25)">${pads}</g></g>
  <g transform="${face}"><rect x="6" y="6" width="133" height="68" rx="4" fill="#282729"/>
  <g transform="translate(12 9)">${row(3, 42, '<rect width="37" height="62" rx="4" fill="url(#wrap-' + type + ')"/><path d="M2 5h33M2 56h33" stroke="#592d18" opacity=".55"/><path d="M16 15h6m-3-3v6" stroke="#462417" stroke-width="2"/>')}</g>
  <path d="M4 36h136v9H4Z" fill="#c3c2ba"/></g>
  <path d="M163 74l31-16v56l-31 16z" fill="#757977"/><g fill="#333637"><circle cx="158" cy="76" r="2.5"/><circle cx="199" cy="54" r="2.5"/><circle cx="158" cy="138" r="2.5"/><circle cx="199" cy="116" r="2.5"/></g>`;
const base = `${casing(35)}<g transform="${top}"><rect x="36" y="17" width="75" height="20" fill="#474943"/><g transform="translate(40 24)">${pads}</g></g>
  <g transform="${face}"><rect x="50" y="7" width="46" height="20" rx="10" fill="#17191a" stroke="#868982" stroke-width="3"/><rect x="59" y="15" width="28" height="4" rx="2" fill="#aaa89d"/></g>
  <path d="M6 61l145 36 56-29v6l-56 29L6 67Z" fill="var(--shell)"/>`;

export const drawing = type => `<svg aria-hidden="true" viewBox="0 0 213 154">${type === 'board' ? board : type === 'usb' ? base : cells(type)}</svg>`;
