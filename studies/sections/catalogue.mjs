import { finishes } from '../../js/bench-labels.mjs';
export { finishes };
export const finishDuration=700;
export const originals = ['illustrated-machine','little-internet','interactive-manual'];
export const sections = {
  hero: ['Hero', 'Industrial', 'Infrastructure', 'Scale', 'Illustrated Machine', 'Little Internet', 'Interactive Manual'],
  content: ['Possibilities', 'Collection', 'Storage composer', 'Live samples'],
  energy: ['Battery life', 'Calendar', 'A day in the life', 'Switch it off'],
  paths: ['Distribution', 'Network', 'Pass it on', 'Multiple paths'],
  search: ['Search', 'Query', 'Inside the index', 'Performance lab'],
  format: ['OMNIBIN', 'Anatomy', 'Binary microscope', 'One format'],
  indexes: ['Open indexes', 'Constellation', 'Publish', 'Choose sources'],
  hardware: ['Hardware', 'Exploded assembly', 'Repair manual', 'Modular machine'],
  device: ['Live device', 'Embedded', 'Guided experiment', 'Hardware + software'],
  configure: ['Make it yours', 'Configurator', 'Assembly', 'Content first']
};
// Preserve the position of each section in existing shared recipe URLs.
export const keys = Object.keys(sections);
export const order = ['hero','content','search','energy','paths','indexes','format','hardware','device','configure'];
export const revisions = {
  hero:['Scale in motion'], energy:['Your schedule'], paths:['Offline','Object journey','Two machines'],
  content:['Digital collection','What fits?','Many things'], search:['Everything','Narrow the field','Related tools'],
  format:['Anatomy to bytes'], indexes:['Independent sources'], hardware:['Working drawing','Interface','Design a module'],
  device:['Try it live'], configure:['Build your stack']
};
export const letters='abcdefg';
export const curated={hero:'g',energy:'d',paths:'d',content:'d',search:'f',format:'d',indexes:'d',hardware:'d',device:'d',configure:'d'};
export const isRevision=(key,v)=>letters.indexOf(v)>=sections[key].length-1;
export function choices(key){return [...sections[key].slice(1),...revisions[key]];}
export function recipeFrom(q){
  return keys.map((key,i)=>variant(key,q.get('p')?.[i]??(q.get('mode')==='curated'?curated[key]:'a')));
}
export const scheduleDefaults={wake:540,duration:720,searches:24,minutes:2,night:'sleep'};
export const items = ['Wikipedia','Games','Maps','AI models','Education','Apps','Reference','Books','Research','Your files'];
export const sizes = [32,64,128,256,512,1024];
export const bounded = (value,min,max,fallback) => value != null && value !== '' && Number.isFinite(+value) ? Math.max(min,Math.min(max,+value)) : fallback;
export const choice = (list,value) => list.includes(value) ? value : list[0];
export function variant(key, value) {
  return choice(letters.slice(0,choices(key).length).split(''),value);
}
export function stateFrom(q) {
  return {
    finish:choice(Object.keys(finishes),q.get('colour')),
    wake:Math.round(bounded(q.get('wake'),0,1439,scheduleDefaults.wake)),
    duration:Math.round(bounded(q.get('duration'),120,1440,scheduleDefaults.duration)),
    searches:Math.round(bounded(q.get('searches'),0,60,scheduleDefaults.searches)),
    minutes:Math.round(bounded(q.get('minutes'),0,60,scheduleDefaults.minutes)),
    night:choice(['sleep','off'],q.get('night')),
    items:items.filter(item=>q.get('items')?.split(',').includes(item)),
    storage:sizes.includes(+q.get('gb')) ? +q.get('gb') : 128,
    batteries:Math.round(bounded(q.get('cells'),0,2,1)), usb:q.get('usb')==='1'||q.get('cells')==='0'
  };
}
export function stateTo(q,s) {
  q.set('colour',s.finish);
  for(const [id,value] of Object.entries(scheduleDefaults)){
    if(s[id]===value)q.delete(id);else q.set(id,s[id]);
  }
  for(const [key,value] of Object.entries({items:s.items.join(','),gb:s.storage===128?'':s.storage,cells:s.batteries===1?'':s.batteries,usb:s.usb?'1':''})) {
    if(value==='') q.delete(key); else q.set(key,value);
  }
}
export function studioQuery({finish,batteries,usb,storage=128,items=[]}) {
  const query=new URLSearchParams({finish,battery:String(batteries),usb:String(Number(usb))});
  if(batteries===2){query.set('shell','0');query.set('large','1');}
  if(storage!==128){query.set('sd128','0');query.set(`sd${storage}`,'1');}
  if(items.length)query.set('items',items.join(','));
  return query;
}
export function workbench(state,mode='build') {
  if(mode==='build')return `/build/?${studioQuery(state)}`;
  const stack=['head',...Array(state.batteries).fill('battery')];
  if(state.usb) stack.push('usb');
  return `/build/${mode==='device'?'device/':''}#mode=${mode}&colour=${state.finish}&case=${Number(state.batteries===1&&!state.usb)}&stack=${stack.join(',')}`;
}
