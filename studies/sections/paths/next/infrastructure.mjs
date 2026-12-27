import {repeat} from './machine.mjs';

function rack(x,y,units) {
  const h = 19 * units + 12;
  return `<g transform="translate(${x} ${y})">
    <path d="M-10 ${h}l75 37 77-39-73-36Z" fill="url(#hatch)" stroke="none"/>
    <path d="M0 0L72-36L138-3L66 33Z" fill="var(--paper)"/>
    <g transform="matrix(1 .5 -1 .5 72 -36)" stroke-width=".8">
      <rect x="5" y="5" width="56" height="62" rx="1.5"/>
      ${repeat(9,i=>`<path d="M16 ${12+5*i}h34"/>`)}
    </g>
    <g transform="matrix(1 -.5 0 1 66 33)">
      <rect width="72" height="${h}" fill="var(--panel)"/>
      <rect width="72" height="${h}" fill="url(#hatch)" opacity=".65"/>
      <rect x="5" y="5" width="62" height="${h-10}" stroke-width=".8"/>
      ${repeat(6,i=>`<path d="M10 ${h-13-i*3}h33" stroke-width="1"/>`)}
    </g>
    <g transform="matrix(1 .5 0 1 0 0)">
      <rect width="66" height="${h}" fill="var(--paper)"/>
      <path d="M4 0V${h}M62 0V${h}" stroke-width=".75"/>
      ${repeat(units,i=>`<g transform="translate(5 ${i*19+5})" stroke-width=".95">
        <rect width="56" height="17" rx="1" fill="var(--panel)"/>
        <rect x="4" y="4" width="18" height="9" rx="1" fill="currentColor"/>
        <path d="M8 4V13M13 4V13M18 4V13" stroke="var(--paper)"/>
        <path d="M26 5H43M26 8H43M26 11H43"/>
        <circle cx="49" cy="8" r="2.5" fill="var(--accent)"/>
      </g>`)}
    </g>
  </g>`;
}

function globe() {
  return `<g transform="translate(144 106) rotate(19)">
    <circle r="91" fill="var(--paper)"/>
    <g stroke-width=".9">
      ${repeat(7,i=>`<ellipse rx="${91*Math.cos((i+1)*Math.PI/16)}" ry="91"/>`)}
      ${repeat(13,i=>{
        const angle=(i-6)*Math.PI/14;
        return `<ellipse rx="${91*Math.cos(angle)}" ry="${13*Math.cos(angle)}" cy="${90*Math.sin(angle)}"/>`;
      })}
      <path d="M0-91V91"/>
    </g>
    <circle r="91"/>
    <g transform="rotate(-52)">
      <path d="M-91-27C-137-22-152-4-127 13S59 51 122 17S67-40-26-36" stroke="var(--accent)" stroke-dasharray="3 4"/>
      <path d="M-126 14C-80 41 82 41 122 17" stroke="var(--paper)" stroke-width="6"/>
      <path d="M-126 14C-80 41 82 41 122 17" stroke="var(--accent)" stroke-width="2"/>
      <circle cx="65" cy="30" r="6" fill="var(--accent)" stroke="var(--paper)"/>
    </g>
  </g>`;
}

export const infrastructure = `<svg class="infrastructure" viewBox="0 0 380 400" aria-hidden="true" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" fill="none">
  <g class="draft" stroke-width=".8" opacity=".35">
    <path d="M12 24H276M12 105H276M12 196H276M53 0V242M235 0V292M144 0V388" stroke-dasharray="10 3 2 3"/>
    ${repeat(4,i=>`<path d="M${i*53} 211l224 112M${i*53} 299l170-85"/>`)}
    <circle cx="144" cy="106" r="99"/>
  </g>
  <g class="remote">
    ${globe()}
    <path d="M30 252l116-58 208 104-116 58Z" fill="var(--paper)"/>
    <path d="M30 252v7l208 104 116-58v-7l-116 58Z" fill="url(#hatch)"/>
    ${rack(118,154,3)}${rack(49,177,5)}${rack(191,220,4)}
    <g stroke="var(--accent)" stroke-width="2.5">
      <path d="M62 244C29 232 5 281 55 306L168 362Q188 371 204 358L242 336"/>
      <path d="M62 264C33 255 32 286 56 298L166 353Q188 364 205 351L218 343"/>
      <path d="M204 299C174 284 173 326 158 324L97 294"/>
    </g>
  </g>
</svg>`;

export const connector = `<svg class="connector" viewBox="0 0 180 64" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linejoin="round" aria-hidden="true">
  <g class="jack">
    <path d="M-12 35H50" stroke="var(--accent)" stroke-width="4"/>
    <rect x="30" y="28" width="26" height="14" rx="2" fill="var(--panel)"/>
    <path d="M36 28V42M42 28V42M48 28V42"/>
    <path d="M52 21H79V49H52ZM79 24H104V46H79ZM84 17H101V24H89Z" fill="var(--paper)"/>
    <path d="M58 28V42M63 28V42M68 28V42M85 29H101M85 33H101M85 37H101M85 41H101"/>
  </g>
  <g class="socket">
    <path d="M130 35H275" stroke="var(--accent)" stroke-width="4"/>
    <rect x="116" y="26" width="29" height="18" rx="4" fill="var(--panel)"/>
    <path d="M127 26V44M133 26V44M139 26V44"/>
    <rect x="84" y="16" width="39" height="38" rx="2" fill="var(--paper)"/>
    <rect x="84" y="16" width="9" height="38" fill="url(#hatch)"/>
    <path d="M100 26H116M100 31H116M100 36H116M100 41H116"/>
  </g>
</svg>`;

const wheel = `<g transform="translate(47 62)" stroke="currentColor" fill="none">
  <circle r="27" stroke-width="2"/><circle r="24"/><circle r="4"/>
  ${repeat(24,i=>`<path transform="rotate(${i*15})" d="M0 -24L${i%2?3:-3} -2" stroke-width=".72"/>`)}
</g>`;
export const reader = `<svg viewBox="0 0 210 156" stroke="currentColor" stroke-width="1.6" fill="none" aria-hidden="true">
  <path d="M7 108L95 152L200 60L117 19Z" fill="url(#hatch)" stroke="none"/>
  <g transform="matrix(.95 .47 -.75 .68 108 4)">
    <rect x="5" y="6" width="94" height="137" rx="8" fill="url(#hatch)"/>
    <rect width="94" height="137" rx="8" fill="var(--paper)"/>
    <rect x="7" y="8" width="80" height="110" rx="1" fill="var(--panel)" stroke-width="1"/>
    <text x="13" y="23" stroke="none" fill="currentColor" font-weight="600" font-size="11">Wheel care</text>
    <path d="M36 127H57M12 28H82M12 97H82M12 102H82M12 107H54"/>
    ${wheel}
  </g>
</svg>`;

export const laptop = `<svg viewBox="0 0 268 228" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" fill="none" aria-hidden="true">
  <path d="M1 154L145 226L266 166L119 93Z" stroke="none" fill="url(#hatch)"/>
  <g transform="matrix(1 .5 -.19 1 103 3)">
    <rect x="4" y="-2" width="151" height="101" rx="5" fill="var(--panel)"/>
    <rect width="151" height="101" rx="5" fill="var(--paper)"/>
    <rect x="6" y="6" width="139" height="89" stroke-width="1" fill="var(--panel)"/>
    <text x="13" y="27" font-weight="600" font-size="13" stroke="none" fill="currentColor">Exposure</text>
    <path d="M13 35H66M13 42H52M13 64H63M13 77H63M89 84H128"/>
    <g transform="translate(108 48)" stroke="var(--paper)" stroke-width="1">
      <circle r="28" fill="var(--ink)"/>
      ${repeat(8,i=>`<path transform="rotate(${i*45})" d="M0-28L13-2"/>`)}
      <circle r="12" fill="var(--shell)"/>
    </g>
    <circle cx="54" cy="64" r="3" fill="currentColor"/><circle cx="26" cy="77" r="3" fill="currentColor"/>
  </g>
  <path d="M6 143L156 218L235 178V185L156 225L6 150Z" fill="var(--panel)"/>
  <g transform="matrix(1 .5 -1 .5 84 104)">
    <rect width="151" height="78" rx="2" fill="var(--paper)"/>
    <g stroke-width=".9">
      <rect x="7" y="5" width="137" height="41" rx="2" fill="var(--panel)"/>
      ${repeat(4,i=>`<path d="M7 ${13+i*8}H144"/>`)}
      ${repeat(13,i=>`<path d="M${15+10*i} 5v8h2v8h-4v8h4v8${i<3||i>8?'v9':''}"/>`)}
      <rect x="50" y="51" width="51" height="21" rx="1.5"/>
    </g>
  </g>
</svg>`;
