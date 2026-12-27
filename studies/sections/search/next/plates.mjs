// All plates use a 300-unit square, shared by the pocket covers and the reader.
const times=(n,draw)=>Array.from({length:n},(_,i)=>draw(i)).join('');
const radial=(n,mark)=>times(n,i=>`<g transform="rotate(${360*i/n})">${mark}</g>`);
const circle=r=>`<circle r="${r}"/>`;
const line=d=>`<path d="${d}"/>`;
const diagrams={
  Solar:n=>circle(48)+circle(57)+radial(24+n*4,line('M0-62V-129M3-62V-93')),
  Radio:n=>times(6,i=>circle(20+i*22))+radial(n+2,line('M0 0L21-120L-21-120Z')),
  Maps:n=>times(12,i=>`<ellipse rx="${130-i*9}" ry="${95-i*8}" transform="rotate(${i*n}) translate(${i} 0)"/>`),
  Water:n=>times(10,i=>`<g transform="translate(0 ${i*22-100})">${line(`M-120 0q30 ${n*6} 60 0t60 0t60 0t60 0`)}</g>`),
  Light:n=>line('M0-110L-110 80H110Z')+times(n+4,i=>line(`M-140 0H0L130 ${i*12-60}`)),
  Electricity:n=>radial(n+3,line('M0-120V-80L-8-74L8-62L-8-50L8-38L0-32V-20'))+circle(120)+circle(20),
  Astronomy:n=>times(4,i=>`<g transform="rotate(${i*32+n*9})"><ellipse rx="136" ry="${35+i*17}"/><circle cx="136" r="7" fill="currentColor"/></g>`)+circle(22),
  Computing:n=>times(100,i=>`<rect x="${i%10*24-117}" y="${Math.floor(i/10)*24-117}" width="18" height="18" fill="${(i*(n+2)+Math.floor(i/10))%11<5?'currentColor':'none'}"/>`),
  Geometry:n=>times(14,i=>`<rect x="-95" y="-95" width="190" height="190" transform="rotate(${i*(n+2)}) scale(${1-i*.058})"/>`),
  Mechanics:n=>circle(115)+circle(75)+circle(30)+radial(12+n*2,line('M-10-115L-7-134H7L10-115'))+radial(n+3,line('M0-32V-73M-4-32V-73')),
  Photography:n=>circle(132)+circle(112)+circle(37)+radial(5+n,line('M-28-108Q14-78 37-4'))+radial(60,line('M0-123V-130')),
  Nature:n=>times(168,i=>`<circle transform="rotate(${i*(137+n*.12)})" cy="${-Math.sqrt(i)*10}" r="${2+i/52}"/>`),
  Acoustics:n=>times(12,i=>line('M'+times(101,j=>`${j*2.65-132},${(96*Math.sin(j*.031416)*Math.sin(j*.031416*(n+1)+i*.23)).toFixed(1)} `))),
  Workshop:n=>times(10,i=>`<g transform="rotate(${i*18+n*5})"><rect x="-16" y="-125" width="32" height="250" rx="7"/>${circle(3+i*4)}</g>`),
  Navigation:n=>circle(120)+circle(90)+radial(72,line('M0-125V-134'))+radial(8,line('M0-112L12-16L0 0L-12-16Z'))+`<path transform="rotate(${n*29})" fill="currentColor" d="M0-130L13 0H-13Z"/>`,
  Games:n=>times(64,i=>`<rect x="${i%8*30-120}" y="${Math.floor(i/8)*30-120}" width="30" height="30" fill="currentColor" opacity="${(i+Math.floor(i/8))%2?.4:.08}"/>`)+times(6,i=>`<circle cx="${(i+1)*30-105}" cy="${(i*n)%8*30-105}" r="11" fill="currentColor"/>`),
};

export function engraving(item){
  const n=item.plate;
  return `<g transform="translate(150 150)" fill="none" stroke="currentColor" stroke-width="1.8">${diagrams[item.subject](n)}</g>`;
}
