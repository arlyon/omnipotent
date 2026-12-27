import {regions} from '../tides.mjs';

// OMNIBIN stores exclusive ends; the microscope labels individual bytes.
const total = regions.at(-1).end;
const descriptions = [
  'The first 4 KiB give the directory size and name this collection “Tide tables”. This example has no search index.',
  'The directory lists “Water levels” and “Tide notes” with their media types. A reader can identify both without opening either file.',
  'Each 16-byte entry marks the byte after its file. The CSV spans 4,449–4,553 and the note runs from 4,554 to 4,663.',
  'The files follow the directory, end to end. Extract either one and it opens in its original format, with no conversion.'
];
export const layers = regions.map(({name,start,end},i)=>({
  name, start, end, detail:descriptions[i], number:String(i+1).padStart(2,'0'),
  range:`Bytes ${start}–${end-1}`,
  left:`${100*start/total}%`, width:`${100*(end-start)/total}%`
}));

// An eight-byte view can straddle a boundary. The first byte drives the
// heading and field explanation, just as it drives the microscope's lens.
export function layerAt(offset) {
  return layers.find(layer=>offset>=layer.start && offset<layer.end);
}
