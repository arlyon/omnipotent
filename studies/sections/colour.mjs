import {finishes,finishDuration} from './catalogue.mjs';
const names=Object.keys(finishes);
const tones=[
  ['#faf8f3','#221e1b','#ad291b','#fff9f3'],['#fff6d9','#2b261d','#794400','#251e16'],
  ['#eff4fb','#132544','#174dab','#fffaf0'],['#fbfaf4','#292826','#57544e','#24221f'],
  ['#f4eddb','#262a1e','#4b552b','#fff6df'],['#1b1d1e','#f6f2eb','#e6d4bd','#fcfaf4']
];
const tokens=['shell','trim','paper','ink','accent','on-shell'];
// Resolve sRGB to perceptual coordinates once. Keep one interruptible timeline
// for every section, including shader uniforms in live CAD views.
function lab(hex){
  const node=document.createElement('span');node.style.color=`color-mix(in oklab, ${hex} 100%, black)`;
  document.body.append(node);const value=getComputedStyle(node).color;node.remove();
  return value.slice(6,-1).split(' ').map(Number);
}
const palettes=names.map((n,i)=>[...finishes[n],...tones[i]].map(lab));
const mix=(a,b,t)=>a.map((value,i)=>value.map((v,j)=>v+(b[i][j]-v)*t));
function rgb([L,a,b]){
  const l=(L+.3963377774*a+.2158037573*b)**3,m=(L-.1055613458*a-.0638541728*b)**3,s=(L-.0894841775*a-1.291485548*b)**3;
  return '#'+[4.0767416621*l-3.3077115913*m+.2309699292*s,-1.2684380046*l+2.6097574011*m-.3413193965*s,-.0041960863*l-.7034186147*m+1.707614701*s].map(c=>Math.round(Math.max(0,Math.min(1,c<=.0031308?12.92*c:1.055*c**(1/2.4)-.055))*255).toString(16).padStart(2,'0')).join('');
}
export function colourEngine(initial){
  let current,frame=0;
  const models=new Set();
  const reduced=matchMedia('(prefers-reduced-motion:reduce)');
  function paint(values,exact){
    current=values;
    const colors=values.map(rgb);
    if(exact) [colors[0],colors[1]]=finishes[exact];
    if(Math.abs(values[2][0]-values[3][0])<.46){
      colors[3]=values[2][0]>.57?'#19191a':'#fffdf9';colors[4]=colors[3];
    }
    if(Math.abs(values[0][0]-values[5][0])<.41)colors[5]=values[0][0]>.57?'#141312':'#fffdf9';
    tokens.forEach((key,i)=>document.documentElement.style.setProperty('--'+key,colors[i]));
    for(const model of models)model.palette(colors[0],colors[1]);
  }
  function finish(name){
    cancelAnimationFrame(frame);
    const from=current,to=palettes[names.indexOf(name)];
    document.documentElement.dataset.finish=name;
    if(!from||reduced.matches){paint(to,name);return;}
    const start=performance.now();
    function tick(now){
      const t=Math.max(0,Math.min(1,(now-start)/finishDuration));
      if(t===1){paint(to,name);return;}
      paint(mix(from,to,t*t*(3-2*t)));frame=requestAnimationFrame(tick);
    }
    frame=requestAnimationFrame(tick);
  }
  finish(initial);
  return {finish,remove(model){models.delete(model);},add(model){models.add(model);model.palette(rgb(current[0]),rgb(current[1]));},scrub(index){
    cancelAnimationFrame(frame);const x=Math.min(names.length-1,Math.max(0,index)),i=Math.floor(x);
    paint(mix(palettes[i],palettes[Math.ceil(x)],x-i));
  }};
}
