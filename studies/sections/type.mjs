import {bounded, choice} from './catalogue.mjs';

// Limits correspond to the fvar tables of the local Latin faces. Italic is a
// separate outline, not a slant axis. System stacks have no guaranteed axes.
const system = [400, 700];
export const fonts = {
  schibsted: {name:'Schibsted Grotesk', family:'"Schibsted Grotesk", sans-serif', weight:[400,900]},
  industrial: {name:'Industrial', family:'"Helvetica Neue", Arial, sans-serif', weights:system},
  libre: {name:'Libre Baskerville', family:'"Libre Baskerville", Georgia, serif', weight:[400,700], headingOnly:true},
  work: {name:'Work Sans', family:'"Work Sans", sans-serif', weight:[100,900]},
  plex: {name:'IBM Plex Sans', family:'"IBM Plex Sans", sans-serif', weight:[100,700], wdth:[75,100]},
  allo: {name:'Allo', family:'Allo, sans-serif', weight:[100,900], rond:[0,100], opsz:[9,32]},
  humanist: {name:'Humanist', family:'system-ui, sans-serif', weights:system},
  mono: {name:'Monospace', family:'"Adwaita Mono", ui-monospace, monospace', weights:system, headingOnly:true},
  print: {name:'Book', family:'"Bitstream Charter", Georgia, serif', weights:system, headingOnly:true},
  narrow: {name:'Condensed', family:'"Arial Narrow", "Liberation Sans Narrow", sans-serif', weights:system},
  original: {name:'Red Hat Display', family:'RedHat, sans-serif', weights:[500,600]}
};

const alternates={
  ss01:'Single-storey a',ss02:'Disambiguation',ss03:'Open figures',ss04:'Broken-bar currency',ss05:'Round dots',
  cv01:'Footed 1',cv02:'Slashed zero',cv03:'Tailed l',cv04:'Serifed I',cv05:'Dotted zero',tnum:'Tabular figures'
};
export function fontSettings(t){
  if(t.rond==null)return {variation:'normal',optical:'auto',features:'normal'};
  const tags=Object.keys(alternates).filter(tag=>t[tag]).map(tag=>`"${tag}" 1`);
  return {
    variation:`"ROND" ${t.rond}`+(t.opsz==='auto'?'':`, "opsz" ${t.opsz}`),
    optical:t.opsz==='auto'?'auto':'none',features:tags.join(', ')||'normal'
  };
}
export function applyType(p,root=document.documentElement){
  const t=readType(p), face=fonts[t.font];
  const {variation,optical,features}=fontSettings(t);
  const values={display:face.family,body:face.headingOnly?'system-ui,sans-serif':face.family,
    scale:t.scale/100,weight:t.weight,tracking:`${t.tracking}em`,'type-width':`${t.wdth??100}%`,
    'type-style':t.style??'normal',variation,optical,features,leading:t.leading,'word-gap':`${t.words}em`};
  for(const [key,value] of Object.entries(values))root.style.setProperty(`--${key}`,value);
  root.dataset.font=t.font;
}
const layout={
  scale:{label:'Scale (%)',min:80,max:125,step:1,initial:100},
  tracking:{label:'Tracking (em)',min:-.06,max:.03,step:.001,initial:-.025,unit:1000},
  leading:{label:'Line height',min:.85,max:1.6,step:.01,initial:1.03},
  words:{label:'Word gap (em)',min:-.15,max:.5,step:.005,initial:0}
};
function axes(face){
  if(face.weights)return {weight:{label:'Weight',options:face.weights,initial:face.weights[0]}};
  const options={weight:{label:'Weight',min:face.weight[0],max:face.weight[1],step:.1,initial:400}};
  if(face.wdth)options.wdth={label:'Width (%)',min:face.wdth[0],max:face.wdth[1],step:.1,initial:100};
  if(face.rond){
    options.rond={label:'Roundness',min:face.rond[0],max:face.rond[1],step:.1,initial:50};
    options.opsz={label:'Optical size',min:face.opsz[0],max:face.opsz[1],step:.1,initial:'auto',manual:14};
    for(const [tag,label] of Object.entries(alternates))options[tag]={label,toggle:true,initial:0};
  }else options.style={label:'Style',options:['normal','italic'],initial:'normal'};
  return options;
}
function normalize(spec,value){
  if(spec.toggle)return Number(value)==1?1:0;
  if(spec.initial==='auto'&&(value==null||value===''||!Number.isFinite(+value)))return 'auto';
  if(spec.options)return choice(spec.options,typeof spec.initial==='number'?Number(value):value);
  const clamped=bounded(value,spec.min,spec.max,spec.initial);
  return Number((Math.round(clamped/spec.step)*spec.step).toFixed(4));
}
export function readType(q){
  const font=choice(Object.keys(fonts),q.get('font'));
  const values={font};
  for(const [id,spec] of Object.entries({...axes(fonts[font]),...layout})){
    const raw=q.get(id);
    values[id]=normalize(spec,raw && spec.unit ? Number(raw)/spec.unit : raw);
  }
  return values;
}
export function writeType(q,values){
  q.set('font',values.font);
  for(const [id,spec] of Object.entries({...axes(fonts[values.font]),...layout})){
    const value=values[id];
    if(value!==spec.initial)q.set(id,spec.unit?Math.round(value*spec.unit):value);
  }
}

export function setupType(q,sync){
  const family=document.getElementById('font');
  for(const [id,face] of Object.entries(fonts))family.add(new Option(face.name,id));
  let values=readType(q);
  family.value=values.font;
  function control(id,spec){
    const label=document.createElement('label');label.textContent=spec.label;label.htmlFor=id;
    if(spec.toggle){
      const input=document.createElement('input');input.type='checkbox';input.id=id;input.checked=!!values[id];
      input.onchange=()=>{values[id]=Number(input.checked);sync();};
      label.prepend(input);return label;
    }
    if(spec.options){
      const select=document.createElement('select');select.id=id;
      for(const value of spec.options)select.add(new Option(value==='normal'?'Upright':value==='italic'?'Italic':value,value));
      select.value=values[id];
      select.onchange=()=>{values[id]=normalize(spec,select.value);sync();};
      label.append(select);return label;
    }
    const box=document.createElement('div');box.className='parameter';
    const slider=document.createElement('input'),number=document.createElement('input');
    slider.type='range';slider.id=id;number.type='number';number.id=id+'-value';
    number.setAttribute('aria-label',spec.label+' value');
    for(const input of [slider,number]){
      Object.assign(input,{min:spec.min,max:spec.max,step:spec.step,value:values[id]==='auto'?spec.manual:values[id]});
      input.oninput=()=>{
        // Permit partial input such as the first digit of a three-digit weight.
        if(!input.validity.valid||input.value==='')return;
        values[id]=input.valueAsNumber;
        (input===slider?number:slider).value=values[id];sync();
      };
    }
    number.onchange=()=>{
      values[id]=normalize(spec,number.value||spec.manual);
      number.value=slider.value=values[id];sync();
    };
    const lo=document.createElement('small'),hi=document.createElement('small');
    lo.textContent=spec.min;hi.textContent=spec.max;
    box.append(label,number,slider,lo,hi);
    if(spec.initial==='auto'){
      const auto=document.createElement('input'),hint=document.createElement('label');
      auto.type='checkbox';auto.id='auto-opsz';auto.checked=values[id]==='auto';
      hint.className='automatic';hint.append(auto,'Automatic optical size');
      slider.disabled=number.disabled=auto.checked;
      auto.onchange=()=>{
        slider.disabled=number.disabled=auto.checked;
        values[id]=auto.checked?'auto':slider.valueAsNumber;sync();
      };
      box.append(hint);
    }
    return box;
  }
  function draw(){
    const panel=document.getElementById('axes');panel.replaceChildren();
    const features=document.createElement('details');
    const summary=document.createElement('summary');summary.textContent='OpenType alternates';features.append(summary);
    for(const [id,spec] of Object.entries(axes(fonts[values.font]))){
      (spec.toggle?features:panel).append(control(id,spec));
    }
    if(features.childElementCount>1)panel.append(features);
    document.getElementById('spacing').replaceChildren(...Object.entries(layout).map(([id,spec])=>control(id,spec)));
  }
  family.onchange=()=>{
    const next=new URLSearchParams();writeType(next,values);next.set('font',family.value);
    values=readType(next);draw();sync();
  };
  document.getElementById('reset-type').onclick=()=>{
    values=readType(new URLSearchParams({font:family.value}));draw();sync();
  };
  draw();
  return params=>writeType(params,values);
}
