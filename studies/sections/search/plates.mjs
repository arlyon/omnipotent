// Four subject plates, drawn in ink with a second colour for the phenomenon.
const repeat = (n, draw) => Array.from({length:n}, (_, i) => draw(i)).join('');
const path = (d, attrs = '') => `<path d="${d}" ${attrs}/>`;
const line = (x, y, a, b, attrs) => path(`M${x} ${y}L${a} ${b}`, attrs);
const oval = (x, y, a, b, attrs = '') => `<ellipse cx="${x}" cy="${y}" rx="${a}" ry="${b}" ${attrs}/>`;
const accent = 'stroke="var(--accent)"', paper = 'fill="var(--paper)"', solid = 'fill="currentColor"';
const guide = 'stroke-dasharray="3 4" opacity=".55"';
const rad = Math.PI / 180;

function radio() {
  // Orthographic projection of a paraboloid, including the feed and its supports.
  const point = (r, angle) => [(.866 * 32 * (r/100)**2 + .5*r*Math.cos(angle*rad)).toFixed(2), (r*Math.sin(angle*rad)).toFixed(2)];
  const rib = (r, a) => `M0 0 Q${point(r/2,a)[0] - 6.928} ${point(r/2,a)[1]} ${point(r,a)}`;
  return `
    ${oval(202,236,94,7,guide)}
    ${oval(202,235,53,5,paper)}${oval(202,230,53,5,paper)}
    ${path('M149 230v5M255 230v5M164 229L180 156H216L240 230Q198 237 164 229Z',paper)}
    ${repeat(15,i => line(165+i,229+i*.12,180+i*.74,156,'opacity=".7"'))}
    ${path('M185 232L190 180H209L218 232M186 217L214 193M213 216L189 193M190 180L213 216H186L209 180')}
    ${path('M177 181V151H219V181Q200 185 177 181Z',paper)}
    ${repeat(5,i => path(`M177 ${170+i*2}q21 4 42 0`))}
    ${path('M180 167L151 136L181 113L211 163Q200 175 180 167Z',paper)}
    ${oval(187,152,14,14,paper)}${oval(187,152,10,10)}${oval(187,152,3,3,solid)}
    ${path('M159 124Q131 188 172 198T224 177')}
    <g transform="translate(176 129) rotate(-36)">
      ${path('M-15 -37L-14 36L34 100L55 -84Z',paper)}
      ${repeat(13,i => line(-14,-35+i*6,...point(100,105+i*12)))}
      ${oval(27.71,0,50,100,paper)}
      ${repeat(19,i => {const r=(i+1)*5;return oval(27.71*(r/100)**2,0,r*.5,r,'stroke-width=".46"');})}
      ${repeat(48,i => path(rib(100,i*7.5),`stroke-width="${i%4 ? .42 : 1}"`))}
      ${oval(27.71,0,50,100,'stroke-width="1.4"')}
      ${repeat(3,i => line(...point(100,30+120*i),69,0,'stroke-width="2.4"'))}
      ${line(-40,0,155,0,guide)}
      <g ${accent} stroke-width="1.2">
        ${repeat(5,i => {const y = (i-2)*39, x = .002771*y*y;return path(`M${136+y*.58} ${y}H${x}L69 0M${126+y*.58} ${y-3}l-7 3 7 3`);})}
      </g>
      ${path('M65 -6L77 -3H84V3H77L65 6Z',paper)}${line(77,-3,77,3)}${oval(65,0,2.6,6,solid)}
    </g>`;
}

function light() {
  return `
    ${path('M196 35L100 201H292ZM196 35L232 20L328 186L292 201M100 201L136 186H328M232 20L136 186',guide)}
    ${repeat(25,i => line(197+4*i,35+6.92*i,233+4*i,20+6.92*i,'opacity=".55"'))}
    ${repeat(38,i => line(102+5*i,200,136+5*i,186,'opacity=".5"'))}
    ${path('M196 35L100 201H292Z M196 35L232 20L328 186L292 201','stroke-width="1.4"')}
    ${path('M84 100L211 173M192 173L318 100M13 140H413',guide)}
    ${path('M16 187L135 140M57 166L67 167L61 175','stroke-width="1.4"')}
    <g ${accent}>${repeat(11,i => path(`M135 140L${252+i*1.32} ${132+i*2.3}L407 ${172+i*6.6}`,`opacity="${1-i*.06}" stroke-width="1.6"`))}</g>
    ${path('M89 140a46 46 0 0 0 4 17M295 140a45 45 0 0 1 -4 16')}
    ${oval(135,140,3,3,solid)}`;
}

function maps() {
  const contour = (r,x,y,phase) => path('M'+repeat(90,i => {
    const a = i * 4 * rad;
    const d = r*(1+.12*Math.cos(3*a+phase)+.07*Math.sin(5*a+phase)+.025*Math.sin(8*a+r/16));
    return `${(x+d*1.2*Math.cos(a)).toFixed(1)},${(y+d*Math.sin(a)).toFixed(1)} `;
  })+'Z',`stroke-width="${r%30 ? .6 : 1.45}"`);
  return `<clipPath id="sheet"><path d="M45 18H375V232H45Z"/></clipPath>
    <g clip-path="url(#sheet)">
    ${repeat(9,i => line(45+i*41,0,45+i*41,250,guide))}${repeat(6,i => line(0,42+i*41,420,42+i*41,guide))}
    ${repeat(18,i => contour(6+i*6,116-i*.8,84-i*.4,.9))}
    ${repeat(15,i => contour(6+i*6,336,188,2))}
    ${repeat(9,i => contour(6+i*6,309,8,.2))}
    ${repeat(8,i => contour(6+i*6,157,264,.2))}
    ${path('M58 198Q72 177 110 176T164 157C156 145 202 158 202 144S238 137 230 120S246 117 248 91Q266 78 272 94T335 71',accent+' stroke-width="2.5"')}
    ${oval(58,198,4,4,accent+' '+paper)}${oval(335,71,4,4,accent+' fill="var(--accent)"')}</g>`;
}

function water() {
  const point = (x,y) => {
    const z = 35*Math.cos(x/21)*Math.cos(y/68) + 11*Math.sin(y/18+x/34);
    return `${(60+x+y*.54).toFixed(1)},${(78+y*.62+x*.11-z).toFixed(1)} `;
  };
  return `${repeat(28,i => path('M'+repeat(101,j => point(j*2.5,i*4)),`stroke-width="${i%3 ? .5 : .95}"`))}
    ${repeat(51,i => path('M'+repeat(55,j => point(i*5,j*2)),'stroke-width=".54"'))}
    ${path('M'+repeat(101,j => point(j*2.5,108)),accent+' stroke-width="2.3"')}
    ${line(60,24,60,78,guide)}${line(192,24,192,95,guide)}
    ${path('M60 29H192M66 26L60 29L66 32M186 26L192 29L186 32',accent)}`;
}

const plates = {Radio:radio, Maps:maps, Light:light, Water:water};
export function plate(subject) {
  return `<svg viewBox="0 0 420 256" aria-hidden="true" fill="none" stroke="currentColor" stroke-linejoin="round" stroke-width=".95">${plates[subject]()}</svg>`;
}
