// The ten objects share a lighting direction, ink and a small set of materials.
const repeat = (count, draw) => Array.from({length: count}, (_, i) => draw(i)).join('');
const gradient = (id, ...stops) => `<linearGradient id="${id}" x2=".3" y2="1">${stops.map((color,i) => `<stop offset="${i/(stops.length-1)}" stop-color="${color}"/>`).join('')}</linearGradient>`;
export const materials = `<svg width="0" height="0" aria-hidden="true" style="position:absolute"><defs>
  ${gradient('porcelain','#fffef7','#f1ede1','#d6d0c2')}
  ${gradient('steel','#fff','#a3a6a3','#dddcd7','#787f7c')}
  ${gradient('brass','#ffedb0','#deb15d','#ba7934')}
  ${gradient('orange','#ff8050','#ff5125','#c93513')}
  ${gradient('royal','#5f9bef','#2a64bd','#104184')}
  ${gradient('graphite','#54565a','#29292d','#161719')}
  <radialGradient id="ocean" cx=".32" cy=".25" r=".75"><stop stop-color="#559dec"/><stop offset=".7" stop-color="#2468bc"/><stop offset="1" stop-color="#133d79"/></radialGradient>
  <radialGradient id="glass" cx=".26" cy=".22" r=".83"><stop stop-color="#fff" stop-opacity=".52"/><stop offset=".45" stop-color="#fff" stop-opacity="0"/><stop offset=".9" stop-color="#0c1924" stop-opacity=".14"/><stop offset="1" stop-color="#0c1924" stop-opacity=".38"/></radialGradient>
  <pattern id="blocks" width="25" height="23" patternUnits="userSpaceOnUse" patternTransform="rotate(-22)"><path fill="#cfccbe" stroke="none" d="M1 1h14v8H1zM17 1h7v8h-7zM1 11h9v11H1zM12 11h12v11H12z"/></pattern>
  <pattern id="vents" width="5" height="5" patternUnits="userSpaceOnUse"><circle cx="2" cy="2" r="1.1" fill="#515054" stroke="none"/></pattern>
  <clipPath id="atlas"><path d="M22 34 83 17 149 37 218 16V151L149 172 83 152 22 169Z"/></clipPath>
  <clipPath id="earth"><circle r="78"/></clipPath>
</defs></svg>`;

const globe = `<g transform="translate(120 95) rotate(15)">
  <path fill="url(#brass)" d="M-4-86H4V86H-4Z"/>
  <circle r="78" fill="url(#ocean)"/>
  <g clip-path="url(#earth)">
    <path fill="#e8e2c8" stroke="#174576" d="M-91-46 -44-81 -15-77 -24-69 -34-67 -26-63 -30-54 -24-51 -27-45 -33-47 -42-41 -39-37 -29-41 -17-40 -20-34 -11-32 -7-36 -8-42 -17-42 -16-46 -21-48 -21-58 -13-70 -2-69 -6-60 6-55 11-64 17-62 15-57 29-60 38-57 39-53 69-46 87-23 70-11 63-15 53-10 55-4 45-6 42 2 36 8 31 19 27 16 23 4 20 3 16-7 8-7 4-12 4-6 11-2 5 6 -5 11 -13-6 -18-9 -14 9 -5 15 5 12 1 20 -8 30 -6 37 -14 42 -19 56 -29 62 -34 61 -35 51 -41 42 -40 27 -46 22 -45 14 -58 14 -71 5 -74-12 -67-20 -59-29 -43-30 -38-23 -24-21 -21-24 -16-22 -16-30 -24-26 -32-34 -40-33 -47-37 -51-29 -60-31 -63-41 -57-43 -59-52 -63-54 -66-47 -70-47 -71-55 -83-55Z M-6 53 -9 48 -2 38 0 41 -2 51Z M51 16 46 9 48 2 51 8 57 13 56 17Z M59 37 63 32 70 33 85 26 75 62 59 59Z M-60-61 -57-53 -62-52 -63-57Z M-35-72 -47-65 -49-73Z"/>
    <g stroke="#e8f0f6" stroke-width=".85" opacity=".64" fill="none">
      ${[21,40,56,68,75].map(rx=>`<ellipse rx="${rx}" ry="78"/>`).join('')}
      ${repeat(11,i=>`<path d="M-80 ${-76+i*15}Q0 ${-56+i*14} 80 ${-76+i*15}"/>`)}
      <path d="M0-80V80"/>
    </g>
    <circle r="78" fill="url(#glass)"/>
  </g>
  <path d="M-81 0Q0 13 81 0" fill="none" stroke="#182737" stroke-width="3"/>
  <path d="M-81-1Q0 12 81-1" fill="none" stroke="#ffcd77"/>
  <path d="M-59-42Q-42-70-9-73" stroke="white" opacity=".6" stroke-width="2" fill="none"/>
</g>`;

const gamepad = `<path fill="url(#graphite)" d="M61 43Q31 41 24 84L12 141C5 179 34 182 54 160L82 131H158L186 160C206 182 235 179 228 141L216 84Q209 41 179 43Z"/>
  <rect x="41" y="32" width="48" height="18" rx="8" fill="url(#graphite)"/><rect x="151" y="32" width="48" height="18" rx="8" fill="url(#graphite)"/>
  <path fill="url(#porcelain)" d="M61 37Q31 35 24 78L12 135C5 173 34 176 54 154L82 125H158L186 154C206 176 235 173 228 135L216 78Q209 35 179 37Z"/>
  <path stroke="#fffdf7" stroke-width="2" d="M19 115 27 77Q34 38 61 40H180Q207 39 213 77" fill="none"/>
  <circle cx="60" cy="83" r="32" fill="#d9d6cc" stroke="#b7b3a8"/>
  <path d="M51 57H69V74H86V92H69V109H51V92H34V74H51Z" fill="url(#graphite)"/>
  <path stroke="#949496" d="M53 71V59H67M36 89V76H50M72 76H84" fill="none"/>
  <circle cx="60" cy="83" r="6" fill="#27282a"/>
  ${['orange','royal','graphite','brass'].map((color,i)=>`<g transform="translate(${181+[19,0,-19,0][i]} ${82+[0,19,0,-19][i]})"><circle cy="1" r="12" fill="#b2aea5" stroke="#fefcf3"/><circle r="10" fill="#252423"/><circle cy="-2" r="9.6" fill="url(#${color})"/><path d="M-7-6Q-3-12 4-9" opacity=".72" stroke="#fff" fill="none"/></g>`).join('')}
  <path d="M107 101h8m10 0h8" stroke="#48484b" stroke-width="6"/>
  <rect x="106" y="63" width="28" height="16" rx="3" fill="url(#vents)" stroke="none"/>
  <path d="M115 50h10" stroke="#d14826" stroke-width="3"/>
  ${repeat(4,i=>`<path d="M${26+i*5} 133l6-16m${176-i*5} 16-6-16" stroke="#bab7b0"/>`)}`;

const map = `<g clip-path="url(#atlas)">
  <rect width="240" height="190" fill="#fffdf3"/>
  <rect x="29" y="24" width="182" height="140" fill="url(#blocks)"/>
  <g stroke="none" fill="#93ad79"><path d="M45 32 87 25 103 43 77 56 76 68 53 74Z M139 149 181 126 199 142 153 165Z M167 33 209 21 210 51 180 68Z M30 126 52 116 65 152 29 161Z"/></g>
  <path d="M56 20C107 42 55 104 125 94S169 127 199 157" stroke="#5299c4" stroke-width="18" fill="none"/>
  <path stroke="#9c9481" stroke-width="5" fill="none" d="M31 97 199 32M48 153 159 47 203 30M38 48 84 99 113 107 195 64M149 163 119 75 64 30M85 150 168 115 182 117 211 104"/>
  <path stroke="#fff8dc" stroke-width="3.5" fill="none" d="M31 97 199 32M48 153 159 47 203 30M38 48 84 99 113 107 195 64M149 163 119 75 64 30M85 150 168 115 182 117 211 104"/>
  <path d="M45 140 127 61 144 88 181 73 193 90" fill="none" stroke="#c73015" stroke-width="3"/>
  <circle cx="45" cy="140" r="5" fill="#f05c21" stroke="white" stroke-width="2"/>
  <path d="M83 14V156L149 181V24Z" fill="#392910" opacity=".14"/>
  <path d="M87 15V163M153 30V183" stroke="white" stroke-width="4" opacity=".55"/>
</g>
<path d="M22 34 83 17 149 37 218 16V151L149 172 83 152 22 169Z M83 17V152 M149 37V172" fill="none"/>
<path d="M193 90Q165 62 178 48A19 19 0 0 1 208 48Q221 62 193 90Z" fill="url(#orange)"/>
<circle cx="193" cy="60" r="7" fill="#fffaf0"/>`;

const neural = `<g transform="translate(120 19)">
  ${[65,33,0].map((y,layer)=>`<g transform="translate(0 ${y})">
    <path d="M-86 43 0 87 86 43V55L0 99-86 55Z" fill="${['#102c43','#ab5722','#19467c'][layer]}"/>
    <path d="M-85 43 0 86V98L-85 55Z" fill="${['#34566c','#f29838','#3d76c2'][layer]}"/>
    ${repeat(15,i=>`<path d="M${i*5.1-79} ${50+2.58*i}v6m${158-i*10.2} 0v-6" stroke="${layer===1?'#693e27':'#ecc784'}" stroke-width="2"/>`)}
    <path d="M-86 43 0-1 86 43 0 87Z" fill="url(#${['graphite','brass','royal'][layer]})"/>
    <g transform="matrix(1 .51 -1 .51 0 6)" stroke="#e2eff9" fill="none">
      <rect width="72" height="72" rx="4"/>
      ${repeat(5,i=>`<path d="M${i*14+8} 8v56 M8 ${i*14+8}h56" opacity=".45"/>`)}
      <path d="M8 8 36 36 50 22H64M8 50H22L50 22V8M22 64 36 50 50 64M64 50H50L36 36" stroke-width="2"/>
      ${[[8,8],[8,50],[22,64],[50,8],[50,64],[64,50],[64,22],[36,36]].map(([x,y])=>`<circle cx="${x}" cy="${y}" r="3.7" fill="#fff4da"/>`).join('')}
    </g></g>`).join('')}
</g>`;

const compass = `<g fill="none" stroke="currentColor" opacity=".65" stroke-width=".9">
  <path d="M24 136Q78 100 164 119T209 157Q175 189 65 177T32 129"/>
  <path d="M18 157H224M111 119V187M40 176 185 119" stroke-dasharray="5 4"/>
</g>
<g transform="rotate(15 120 35)">
  <rect x="112" y="6" width="16" height="26" rx="3" fill="url(#graphite)"/>
  ${repeat(4,i=>`<path d="M${115+i*3} 9v17" stroke="#777876"/>`)}
  <path d="M120 39 141 157H131L112 46Z" fill="url(#steel)"/>
  <path d="M131 145H143L141 171H138Z" fill="url(#graphite)"/>
  <path d="M120 36 135 93 215 127 210 139 125 103 106 40Z" fill="url(#brass)"/>
  <path d="M124 55 132 97 203 130" stroke="#fbe09c" fill="none" stroke-width="3"/>
  <circle cx="130" cy="97" r="9" fill="url(#steel)"/>
  <path d="M126 99 134 95" stroke-width="2"/>
  <path d="M207 122 222 142 201 131Z" fill="#ebc783"/>
  <path d="M209 122 201 135 175 123 182 110Z" fill="url(#orange)"/>
  <path d="M215 135 222 142 212 138Z" fill="#323237"/>
  <rect x="101" y="67" width="48" height="5" fill="url(#steel)"/>
  <rect x="96" y="59" width="11" height="21" rx="3" fill="url(#graphite)"/>
  <circle cx="119" cy="37" r="16" fill="url(#brass)"/><circle cx="119" cy="37" r="10" fill="url(#steel)"/><path d="M113 43 125 31" stroke-width="2"/>
</g>`;

const calculator = `<rect x="56" y="13" width="128" height="169" rx="13" fill="#982b16"/>
  <rect x="56" y="7" width="128" height="169" rx="13" fill="url(#orange)"/>
  <rect x="58" y="9" width="124" height="165" rx="11" fill="none" stroke="#ffb392"/>
  <rect x="65" y="18" width="110" height="40" rx="5" fill="url(#graphite)"/>
  <rect x="72" y="25" width="96" height="26" rx="1" fill="#c0c5a6"/>
  <path d="M76 48 98 28H114L92 48Z" fill="#fff" stroke="none" opacity=".22"/>
  <text x="163" y="45" text-anchor="end" font-family="monospace" font-size="19" letter-spacing="1" stroke="none" fill="#23282a">3.14159</text>
  ${repeat(16,i=>`<g transform="translate(${67+i%4*27} ${66+Math.floor(i/4)*25})">
    <rect width="23" height="20" y="2" rx="5" fill="#392c29"/>
    <rect width="23" height="20" rx="5" fill="url(#${i%4===3?'graphite':'porcelain'})"/>
    <text x="11.5" y="14" text-anchor="middle" font-family="Arial" font-size="12" stroke="none" fill="${i%4===3?'#fff':'#232222'}">${'789÷456×123−0.=+'[i]}</text>
  </g>`)}`;

const manual = `<rect x="57" y="16" width="129" height="163" fill="#383b35" rx="4"/>
  <rect x="57" y="12" width="127" height="162" fill="url(#porcelain)" rx="3"/>
  <path d="M62 170H183M62 168H183M62 172H183" stroke="#b1b0ac"/>
  <rect x="57" y="8" width="129" height="157" rx="3" fill="#ffc247"/>
  <path d="M79 8V165M85 33H174" fill="none"/>
  <text x="85" y="27" font-family="Arial" font-size="12" stroke="none" font-weight="bold" fill="#292723">M6 × 1.0</text>
  <g transform="translate(129 94) rotate(24)" fill="#ffdd89">
    <path d="M0-61V63" stroke-dasharray="4 3"/>
    <path d="M-9-30H9V0Q0 7-9 0Z"/>
    ${repeat(10,i=>`<path d="M-9 ${i*3-28}q9 5 18-1"/>`)}
    <path d="M-19-42 0-49 19-42V-30L0-23-19-30Z"/>
    <path d="M-19-42 0-35 19-42M0-35V-23"/>
    <ellipse cy="17" rx="21" ry="7"/><ellipse cy="14" rx="21" ry="7"/><ellipse cy="14" rx="11" ry="4" fill="#f2b841"/>
    <path d="M-19 35 0 28 19 35V47L0 54-19 47Z"/>
    <path d="M-19 35 0 42 19 35M0 42V54"/><ellipse cy="35" rx="8" ry="3" fill="#5e4829"/>
  </g>
  ${repeat(12,i=>`<g transform="translate(51 ${18+i*12.3})"><circle cx="15" r="3.5" fill="#333"/><rect x="0" y="-2.5" width="16" height="5" rx="2.5" fill="url(#steel)"/></g>`)}
  <path d="M187 33h8v24h-8" fill="url(#royal)"/><path d="M187 59h8v24h-8" fill="url(#orange)"/>`;

const books = `<g transform="translate(35 39) rotate(-15 86 60)">
  <path d="M8 0H153V117H8Q0 117 0 107V10Q0 0 8 0Z" fill="url(#orange)"/>
  <path d="M17 8H150V113H17Z" fill="url(#porcelain)"/>
  ${repeat(4,i=>`<path d="M28 ${100+i*3}h122" stroke="#bca994"/>`)}
  <path d="M101 119v13l9-4 9 4v-13Z" fill="#ad3821"/>
</g>
<g transform="translate(67 12)">
  <path d="M7 4H119V161H7Q0 161 0 153V13Q0 4 7 4Z" fill="#122f5d"/>
  <path d="M12 16H116V157H12Z" fill="url(#porcelain)"/>
  <path d="M8 0H119V143H8Q0 143 0 150V8Q0 0 8 0Z" fill="url(#royal)"/>
  <path d="M10 0V144M17 0V144" stroke="#193362"/>
  <path d="M4 7V139M19 2V141" stroke="#78a1d3"/>
  <path d="M18 149H116M18 152H116M18 155H116" stroke="#beaf96"/>
  <g fill="none" stroke="#ffdb97">
    <path d="M26 11H110V132H26Z"/>
    ${repeat(14,i=>`<ellipse cx="68" cy="72" rx="11" ry="34" transform="rotate(${i*12.86} 68 72)"/>`)}
    <path stroke-width="2" d="M44 25H92M56 117H80"/>
  </g>
  <path d="M76 145V168L84 162 92 168V145Z" fill="#f25529"/>
</g>`;

const microscope = `<path d="M70 146H166L186 161V174Q186 179 179 179H58Q51 179 51 174V163Z" fill="url(#graphite)"/>
  <path d="M70 142H166L186 161H51Z" fill="url(#porcelain)"/>
  <path d="M103 149V142C62 118 51 66 112 43L122 63C90 72 88 105 112 117L125 149Z" fill="url(#porcelain)"/>
  <path d="M77 108Q57 67 112 45" stroke="white" stroke-width="2" fill="none"/>
  <ellipse cx="144" cy="145" rx="18" ry="8" fill="url(#steel)"/>
  <rect x="137" y="127" width="14" height="18" fill="url(#graphite)"/>
  <path d="M103 112H183V122H103Z" fill="url(#graphite)"/>
  <rect x="120" y="108" width="51" height="4" fill="#91bfd5"/>
  <g transform="rotate(-28 110 40)">
    <rect x="99" y="6" width="22" height="28" fill="url(#graphite)"/><rect x="94" y="4" width="32" height="9" rx="3" fill="url(#graphite)"/>
    <rect x="92" y="29" width="36" height="45" rx="5" fill="url(#porcelain)"/>
    <path d="M92 37H128V42H92Z" fill="url(#orange)"/>
    <rect x="85" y="73" width="50" height="9" rx="4" fill="url(#graphite)"/>
    ${repeat(3,i=>`<g transform="translate(${92+18*i} 82) rotate(${(1-i)*14})"><rect width="12" height="18" x="-6" fill="url(#steel)"/><path d="M-6 10H6" stroke-width="3" stroke="${['#1d5798','#e13e17','#d69b2a'][i]}"/></g>`)}
  </g>
  <circle cx="82" cy="92" r="18" fill="url(#graphite)"/><circle cx="82" cy="92" r="12" fill="url(#steel)"/><circle cx="82" cy="92" r="7" fill="url(#graphite)"/>
  <rect x="64" y="164" width="43" height="11" fill="url(#vents)" stroke="none"/><circle cx="168" cy="169" r="5" fill="url(#orange)"/>`;

const files = `<path d="M28 153 20 40Q20 32 28 32H83L98 45H192Q200 45 200 52L197 153Z" fill="url(#brass)"/>
  <g transform="rotate(-9 88 90)">
    <rect x="46" y="20" width="111" height="111" fill="url(#porcelain)"/>
    <rect x="54" y="28" width="95" height="84" fill="url(#royal)"/>
    <circle cx="79" cy="47" r="12" fill="#ffcf60" stroke="none"/>
    <path d="M54 65Q78 48 105 64T149 57V112H54Z" fill="#b9cecf" stroke="none"/>
  </g>
  <g transform="rotate(9 157 57)">
    <rect x="108" y="20" width="90" height="120" rx="2" fill="url(#porcelain)"/>
    ${repeat(33,i=>`<path d="M${119+i*2.1} 48v${3+Math.abs(Math.sin(i*.9)*Math.sin(i*.21)*16)}m0-3V${46-Math.abs(Math.sin(i*.9)*Math.sin(i*.21)*16)}" stroke="#1f3f43"/>`)}
  </g>
  <path d="M28 159Q27 165 36 165H194Q200 165 202 158L222 78Q224 70 216 70H54Q48 70 46 78Z" fill="url(#brass)"/>
  <path d="M30 155 49 79Q50 73 57 73H215" fill="none" stroke="#fff1b1" stroke-width="2"/>
  <path d="M61 84H133L127 109H55Z" fill="url(#porcelain)" stroke="#baa775"/>
  <path d="M66 93H104M65 99H119" stroke="#656357"/>
  <path d="M151 147H192M149 152H190" stroke="#a96427"/>
`;

const drawings = {
  Wikipedia: [globe, -6], Games: [gamepad, 10], Maps: [map,-9], 'AI models': [neural, 0], Education: [compass,-10],
  Apps: [calculator,9], Reference:[manual,-7], Books:[books,9], Research:[microscope,-3], 'Your files':[files,6]
};
export function object(item) {
  const [art,angle] = drawings[item];
  return `<svg aria-hidden="true" viewBox="0 0 240 190" stroke="#292829" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round" style="--turn:${angle}deg">${art}</svg>`;
}
