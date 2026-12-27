import {notes} from '../notes.mjs';
import {fieldbook} from './fieldbook.mjs';
import {editions} from '../../paths/next/editions.mjs';
import {pack, reader, words} from '../lexical.mjs';

// Original examples. Peak sun hours express daily irradiation as equivalent hours at 1 kW/m².
const power = {
  title:'Solar panel output', kind:'Calculator', subject:'Solar', art:'panel',
  body:'Multiply rated watts by equivalent hours of full sun (1 kW/m²). Heat, wiring and storage reduce the yield.',
  controls:[['Panel rating', 5, 100, 5, 20, 'W'], ['Peak sun', 0, 8, .5, 4, 'h']],
  result:(watts,hours) => `${watts * hours} Wh`
};
const direction = {
  title:'A solar compass', kind:'Guide', subject:'Solar', art:'compass',
  body:'Find east and west with a stick and two shadows.',
  steps:[
    'Stand a stick upright on level ground in the morning. Mark the tip of its shadow.',
    'Use a string to draw a circle around the stick, passing through your mark.',
    'After noon, mark where the shadow meets the circle again. A line from the first mark to the second points roughly east.'
  ]
};
export const planets = [
  ['Mercury',.387,88], ['Venus',.723,224.7], ['Earth',1,365.25], ['Mars',1.524,687]
];
const orbits = {
  title:'The inner solar system', kind:'Atlas', subject:'Solar', art:'orbits',
  body:'Compare the orbits of Mercury, Venus, Earth and Mars. Circular model, starting in line. Planet sizes exaggerated.',
  controls:[['Time elapsed',0,687,1,125,'days']],
  result:days => `${(days / planets[0][2]).toFixed(2)} Mercury orbits`
};
const meridian = {
  title:'Solar time', kind:'Clock', subject:'Solar', art:'globe',
  body:'When it’s noon at Greenwich, what’s the local mean solar time? Every degree east adds four minutes. Time zones don’t apply.',
  controls:[['Longitude',-180,180,1,45,'° E/W']],
  result:degrees => {
    const minutes = (720 + 4 * degrees) % 1440;
    return [Math.floor(minutes / 60), minutes % 60].map(n => String(n).padStart(2,'0')).join(':');
  }
};
export const waveSpeed = period => 9.81 * period / (2 * Math.PI);
const tools = [
  {
    title:'Radio wavelength', subject:'Radio',
    body:'Divide the speed of light by frequency to get the distance between successive wave crests. Approximation for air.',
    controls:[['Frequency',30,300,1,100,'MHz']], result:mhz => `${(299.792458 / mhz).toFixed(2)} m`
  },
  {
    title:'Map distance', subject:'Maps',
    body:'On a 1:25,000 map, each centimetre on paper stands for 250 metres on the ground. Measure along the route, not up the slope.',
    controls:[['On paper',1,40,1,8,'cm']], result:cm => `${cm / 4} km`
  },
  {
    title:'Wave speed in deep water', subject:'Water', art:'wave',
    body:'In deep water, a longer wave period means a faster crest. For surface gravity waves, multiply the period by 9.81 m/s² and divide by 2π.',
    controls:[['Period',5,12,.5,8,'s']], result:s => `${waveSpeed(s).toFixed(1)} m/s`
  },
  {
    title:'Light in glass', subject:'Light',
    body:'For a beam of light travelling from air into glass, divide the sine of the angle of incidence by 1.5. Take the inverse sine to find the angle from the normal.',
    controls:[['Incidence',0,90,1,45,'°']], result:degrees => `${(Math.asin(Math.sin(degrees * Math.PI / 180) / 1.5) * 180 / Math.PI).toFixed(1)}°`
  }
];
const articles = notes.map(note => ({...note,kind:'Article'}));
const cell = articles.find(note => note.title === 'Solar cells in series');
cell.subject = 'Solar';
cell.art = 'cells';
const electricity = [
  {title:'Ohm’s law',kind:'Calculator',body:'Voltage divided by resistance gives current. Try doubling the resistance without changing the voltage.',
    controls:[['Voltage',1,12,1,6,'V'],['Resistance',100,1000,50,300,'Ω']],result:(v,r)=>`${(1000*v/r).toFixed(1)} mA`},
  {title:'Electric current',kind:'Wiki',body:'Electric current is the rate at which charge passes a point. One ampere means one coulomb per second. Conventional current points in the direction a positive charge would travel.'},
  {title:'All dark',kind:'Game',body:'Turn off all the lights. Each switch flips its own lamp and its neighbours above, below, left and right.'},
  {title:'Circuits in series',kind:'Lesson',body:'Find the resistance of two resistors in series.',steps:['Start with a 100 Ω resistor. At 3 V it carries 30 mA.','Add another 100 Ω in series. Both carry the same current, but the total resistance is now 200 Ω.','Divide 3 V by 200 Ω. The current is now 15 mA, half the original value.']},
  {title:'Power consumption',kind:'Tool',body:'Convert the time a device runs into an energy budget. Assumes a steady load.',
    controls:[['Power',1,100,1,10,'W'],['Time',1,24,1,3,'h']],result:(w,h)=>`${w*h} Wh`}
].map(item=>({...item,subject:'Electricity'}));
export const samples = [power,cell,direction,orbits,meridian,
  ...tools.map(tool => ({...tool,kind:'Calculator'})), ...articles.filter(item => item !== cell),...electricity,
  ...fieldbook, ...editions.map((edition,i)=>({...edition,body:edition.source,
    kind:['Game','Atlas','Tool','Guide'][i],subject:['Games','Astronomy','Photography','Mechanics'][i]}))];

// Keep the four interactive editions first on the illustrated shelf. Interleave
// subjects so adjacent spines and consecutive network pages cover different topics.
export const publications=[...samples.slice(-editions.length),...samples.slice(0,-editions.length)
  .sort((a,b)=>(a.plate??0)-(b.plate??0))];

// The existing fixture reader accepts whole words with OR. Expand each prefix in
// this tiny vocabulary, then intersect the groups so adding a word narrows the set.
const text = samples.map(({title,kind,subject,body,steps=[],controls=[]}) => ({
  title, body:[kind,subject,body,...steps,...controls.map(([label]) => label),
    ({Calculator:'tools',Tool:'tools',Article:'wiki encyclopedia',Game:'games',Lesson:'education',Guide:'education'})[kind]].join(' ')
}));
const index = reader(pack(text));
const titles = samples.map(item => words(item.title));
const vocabulary = [...new Set(text.flatMap(({title,body}) => words(`${title} ${body}`)))];
export function search(query) {
  if (!query.trim()) return samples;
  const terms = [...new Set(words(query.normalize('NFKC')))];
  if (!terms.length) return [];
  let ids = samples.map((_,id) => id);
  for (const term of terms) {
    const matches = vocabulary.filter(key => key.startsWith(term));
    const found = new Set(index.search(matches.join(' ')).hits.map(hit => hit.id));
    ids = ids.filter(id => found.has(id));
    if (!ids.length) return [];
  }
  // Prefer visible title matches, then retain the editorial order within each group.
  const rank = id => terms.filter(term => titles[id].some(word => word.startsWith(term))).length;
  return ids.sort((a,b) => rank(b)-rank(a)).map(id => samples[id]);
}

export function refinements(query, hits) {
  if (hits.length < 2) return [];
  const candidates = new Set(hits.flatMap(item => words(item.title)));
  const choices = [];
  for (const term of candidates) {
    if (term.length < 4 || (term.endsWith('s') && candidates.has(term.slice(0,-1)))) continue;
    const count = search(`${query} ${term}`).length;
    if (count > 0 && count < hits.length) choices.push(term);
    if (choices.length === 3) break;
  }
  return choices;
}

// Subjects are assigned by hand, not inferred from the visitor’s query.
export function related(item) {
  return samples.filter(other => other !== item && other.subject === item.subject).slice(0,4);
}
