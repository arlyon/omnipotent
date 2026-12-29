import type { ExpressionSpecification, LayerSpecification, StyleSpecification, RasterDEMSourceSpecification } from 'maplibre-gl';
import type { readMaps } from './api.ts';
import { vectorTiers } from './map-tiles.ts';

export type Archive = Awaited<ReturnType<typeof readMaps>>[number];
const kind: ExpressionSpecification = ['coalesce', ['get','kind'], ['get','pmap:kind'], ''];
const name: ExpressionSpecification = ['coalesce', ['get','name:en'], ['get','name'], ''];
const ink = '#494541', halo = '#fffdf6';
const landmarks = ['museum','attraction','castle','monument','historic','art_gallery','viewpoint','fort','theatre','ruins','city_gate','townhall'];
const important: ExpressionSpecification = ['in', kind, ['literal',landmarks]];
const font = ['Allo','sans-serif'];
const rank: ExpressionSpecification = ['coalesce',['get','min_zoom'],['get','pmap:min_zoom'],17];

// Draw local, high-DPI symbols once. A symbol and its label collide together.
export function landmarkIcon() {
  const canvas=document.createElement('canvas');
  canvas.width=canvas.height=48;
  const ctx=canvas.getContext('2d');
  if (!ctx) throw new Error('Canvas unavailable');
  ctx.scale(2,2);ctx.beginPath();ctx.arc(12,12,10,0,2*Math.PI);
  ctx.fillStyle='#956239';ctx.fill();ctx.strokeStyle='#fffdf5';ctx.lineWidth=1.5;ctx.stroke();
  ctx.lineWidth=1.3;ctx.lineCap='round';ctx.lineJoin='round';
  ctx.stroke(new Path2D('M6.8 10 12 6.8 17.2 10Z M8.8 12v3 M12 12v3 M15.2 12v3 M7 17h10'));
  return ctx.getImageData(0,0,48,48);
}
const zoom = (low: number, high: number, start = 12, end = 18): ExpressionSpecification =>
  ['interpolate',['exponential',1.5],['zoom'],start,low,end,high];

function roads(kinds: string[], width: number, casing: boolean, color: string): LayerSpecification {
  const edge = casing ? 2 : 0;
  return {
    id:`${kinds[0]}-${casing?'edge':'surface'}`, source:'local', 'source-layer':'roads', type:'line',
    filter:['in',kind,['literal',kinds]], layout:{'line-cap':'round','line-join':'round'},
    paint:{'line-color':casing?'#d6d0c4':color,'line-width':zoom(width/20+edge/4,width+edge)},
  };
}

export function mapStyle(archives: Archive[], terrain: Archive[]): StyleSpecification {
  const tiers = vectorTiers(archives);
  const dem: RasterDEMSourceSpecification | undefined = terrain.length ? {
    type:'raster-dem', encoding:'terrarium', tileSize:512,
    tiles:['atlas://terrain/{z}/{x}/{y}'],
    minzoom:Math.min(...terrain.map(a => a.min_zoom)), maxzoom:Math.max(...terrain.map(a => a.max_zoom)),
  } : undefined;
  // MapLibre needs separate tile managers for the mesh and the hillshade.
  const shade: LayerSpecification[] = dem ? [{id:'shade',type:'hillshade',source:'shade',
    paint:{'hillshade-exaggeration':.34,'hillshade-shadow-color':'#564b3b','hillshade-highlight-color':'#fffef4'}}] : [];
  const streets = [true,false].flatMap(edge => [
    roads(['minor_road','other','service'],14,edge,'#fffefa'),
    roads(['medium_road'],22,edge,'#fffefa'),
    roads(['major_road','highway'],29,edge,'#ffefc8'),
  ]);
  const style: StyleSpecification = {
    version:8,
    sources:{...(dem ? {elevation:dem,shade:{...dem}} : {}), ...Object.fromEntries(tiers.map(tier => [tier.id, {
      type:'vector', tiles:[`atlas://vector/${tier.max}/{z}/{x}/{y}`], minzoom:tier.min, maxzoom:tier.max,
    }]))},
    layers:[
      {id:'paper',type:'background',paint:{'background-color':'#f2efe8'}},
      {id:'cover',type:'fill',source:'local','source-layer':'landcover',paint:{'fill-color':['match',kind,['forest','wood','grassland'],'#c4d9be','#ede9dd']}},
      {id:'land',type:'fill',source:'local','source-layer':'landuse',paint:{'fill-color':['match',kind,
        ['park','garden','grass','pitch','playground','cemetery','recreation_ground','village_green'],'#cfe0bc',
        ['wood','forest'],'#b9d5b3',['hospital','school','university'],'#e9dfd5',
        ['pedestrian','plaza'],'#f9f5ec',['industrial','railway'],'#e4e3df','#eeeae2']}},
      {id:'green',type:'fill',source:'local','source-layer':'natural',paint:{'fill-color':['match',kind,['wood','forest','scrub'],'#bed6af','#d5e4bd']}},
      ...shade,
      {id:'rivers',type:'line',source:'local','source-layer':'physical_line',filter:['in',kind,['literal',['river','canal','stream']]],paint:{'line-color':'#94c4d4','line-width':zoom(.7,6)}},
      // Current Protomaps puts waterways and shore polygons in the same layer.
      {id:'water',type:'fill',source:'local','source-layer':'water',filter:['==',['geometry-type'],'Polygon'],paint:{'fill-color':'#91c2d3','fill-outline-color':'#80b1c3'}},
      {id:'waterways',type:'line',source:'local','source-layer':'water',filter:['==',['geometry-type'],'LineString'],paint:{'line-color':'#86b7ca','line-width':zoom(.65,3.2)}},
      {id:'rail',type:'line',source:'local','source-layer':'transit',filter:['==',kind,'rail'],paint:{'line-color':'#c2bdb6','line-width':1.6,'line-dasharray':[4,2]}},
      ...streets,
      {id:'paths',type:'line',source:'local','source-layer':'roads',minzoom:14,filter:['==',kind,'path'],paint:{'line-color':'#c4ac93','line-dasharray':[1.3,1.5],'line-width':zoom(.6,2.2)}},
      {id:'buildings',type:'fill',source:'local','source-layer':'buildings',minzoom:13,paint:{'fill-color':'#ded6ca','fill-outline-color':'#cfc6b9','fill-opacity':zoom(.35,.94,13,16)}},
      {id:'relief',type:'fill-extrusion',source:'local','source-layer':'buildings',minzoom:15,filter:['has','height'],
        paint:{'fill-extrusion-color':'#e9e1d2','fill-extrusion-height':['to-number',['get','height'],0],'fill-extrusion-opacity':0}},
      {id:'points',type:'symbol',source:'local','source-layer':'pois',minzoom:13,
        filter:['all',['has','name'],['!',important],['<=',rank,['zoom']],['any',['>=',['zoom'],16],['in',kind,['literal',['garden','park','station','university','hospital']]]]],
        layout:{'text-field':name,'text-font':font,'text-size':zoom(11,14,13,18),'text-max-width':11,'text-padding':12,'symbol-sort-key':rank},
        paint:{'text-color':['case',['in',kind,['literal',['garden','park']]],'#41674a',ink],'text-halo-color':halo,'text-halo-width':1.6}},
      {id:'districts',type:'symbol',source:'local','source-layer':'places',maxzoom:15,layout:{'text-field':name,'text-font':font,'text-transform':'uppercase','text-letter-spacing':.14,'text-size':zoom(11,15,11,15),'text-padding':22,'symbol-sort-key':rank},paint:{'text-color':'#595651','text-halo-color':halo,'text-halo-width':1.8}},
      {id:'landmarks',type:'symbol',source:'local','source-layer':'pois',minzoom:13,filter:['all',important,['has','name'],['<=',rank,['+',['zoom'],1]]],
        layout:{'icon-image':'landmark','icon-size':.84,'text-field':name,'text-font':font,'text-size':zoom(12,15,13,18),'text-anchor':'top','text-offset':[0,.9],'text-max-width':12,'text-padding':14,'symbol-sort-key':rank},
        paint:{'text-color':'#734426','text-halo-color':halo,'text-halo-width':1.7}},
      {id:'streets',type:'symbol',source:'local','source-layer':'roads',minzoom:13,filter:['has','name'],layout:{'symbol-placement':'line','text-field':['get','name'],'text-font':font,'text-size':zoom(10,13,13,18),'text-max-angle':25,'symbol-spacing':290},paint:{'text-color':'#6d6963','text-halo-width':1.55,'text-halo-color':'#fffefa'}},
    ],
  };
  style.layers = style.layers.flatMap(layer => {
    if (!('source' in layer) || layer.source !== 'local') return [layer];
    // Paint coarse geometry first, but let the finest labels win collisions.
    const order = layer.type === 'symbol' ? [...tiers].reverse() : tiers;
    return order.map(tier => ({...layer, id:`${layer.id}-${tier.max}`, source:tier.id}));
  });
  return style;
}
