import createGlobe from '../../../../assets/vendor/cobe/index.esm.js';
import { cover } from '../../paths/next/editions.mjs';
import { publications } from '../../search/next/samples.mjs';

const theta = .32, scale = 1.06, arcHeight = .22;
const routes = [
  [41,-74,52,-2], [-24,-46,15,-17], [60,10,41,69], [-1,37,-34,18],
  [30,31,19,73], [29,77,1,104], [40,116,36,140], [15,121,-34,151],
  [-37,174,-14,-172], [21,-158,38,-122], [49,-123,44,-79], [19,-99,-12,-77]
].map(([lat,lon,toLat,toLon]) => ({from:[lat,lon], to:[toLat,toLon]}));

// Match COBE’s spherical arc shader. Its DOM anchors expose only the midpoint;
// a travelling cover needs the full quadratic curve and depth at every step.
function flight({from,to}) {
  function vector([lat,lon]) {
    const a = lat*Math.PI/180, b = lon*Math.PI/180;
    return [Math.cos(a)*Math.cos(b), Math.sin(a), -Math.cos(a)*Math.sin(b)];
  }
  const start = vector(from), end = vector(to);
  const mid = start.map((v,i) => v+end[i]);
  const lift = (.8+arcHeight)/Math.hypot(...mid);
  return (t,phi) => {
    const k = 1-t;
    const [x,y,z] = start.map((v,i) => .8*(k*k*v+t*t*end[i])+2*t*k*lift*mid[i]);
    const depth = z*Math.cos(phi)-x*Math.sin(phi);
    return [x*Math.cos(phi)+z*Math.sin(phi), depth*Math.sin(theta)-y*Math.cos(theta),
      y*Math.sin(theta)+depth*Math.cos(theta)];
  };
}

const rgb = hex => hex.slice(1).match(/../g).map(pair => parseInt(pair,16)/255);

export function globe(section, {reduced,colours}) {
  const stage = document.createElement('div');
  stage.className = 'planet';
  stage.setAttribute('aria-hidden','true');
  const canvas = document.createElement('canvas');
  stage.append(canvas);
  section.append(stage);
  const cards = routes.map((route,i) => {
    const card = document.createElement('div');
    card.className = 'parcel';
    stage.append(card);
    return {card, position:flight(route), phase:(i*.37+.34)%1};
  });
  function publish(card,id) {
    if (card.dataset.file === String(id)) return;
    card.replaceChildren(document.createRange().createContextualFragment(cover(id,publications[id])));
    card.dataset.file = id;
  }
  let model, palette, frame, last, radius, visible = false, elapsed = 0;
  function fallback() {
    cancelAnimationFrame(frame);
    model?.destroy();
    model = null;
    stage.classList.add('offline');
    const fan = cards.slice(0,3).map(({card},i) => {
      publish(card,i+1);
      card.hidden = false;
      card.removeAttribute('style');
      return card;
    });
    stage.replaceChildren(...fan);
  }
  function draw(options) {
    const phi = -1.68 + elapsed*.028;
    model.update({phi,...options});
    cards.forEach(({card,position,phase},i) => {
      const progress = phase + elapsed/(8+i%3);
      const t = progress%1;
      const [x,y,z] = position(t,phi);
      card.hidden = z <= .12;
      if (card.hidden) return;
      card.style.opacity = Math.min(1,(z-.12)*5);
      publish(card,(i+Math.floor(progress)*routes.length)%publications.length);
      const size = (.78+.35*z)*Math.min(1, t*7, (1-t)*7);
      card.style.transform = `translate(${radius*x}px,${radius*y}px) translate(-50%,-50%) rotate(${(t-.5)*30}deg) scale(${size})`;
    });
  }
  function tick(now) {
    if (now-last >= 1000/24) {
      elapsed += (now-last)/1000;
      last = now;
      draw();
    }
    frame = requestAnimationFrame(tick);
  }
  function sync() {
    cancelAnimationFrame(frame);
    if (!visible || document.hidden || stage.classList.contains('offline')) return;
    radius = stage.clientWidth*scale/2;
    const size = Math.min(1400,Math.round(stage.clientWidth*devicePixelRatio));
    if (!size) return;
    if (!model) {
      model = createGlobe(canvas, {
        width:size, height:size, devicePixelRatio:1, theta, phi:-1.68, scale,
        mapSamples:26000, mapBrightness:1.3, mapFade:.18, shading:.12,
        arcs:routes, arcHeight, arcWidth:.38, markerElevation:0, markerSurface:0,
        markers:routes.flatMap(({from,to}) => [from,to].map(location => ({location,size:.024}))),
        ...palette
      });
      // COBE only wraps the canvas after successfully initialising WebGL.
      if (canvas.parentElement === stage) return fallback();
      canvas.addEventListener('webglcontextlost',fallback,{once:true});
    }
    draw(canvas.width === size ? palette : {...palette,width:size,height:size});
    last = performance.now();
    if (!reduced.matches) frame = requestAnimationFrame(tick);
  }
  colours.add({palette(_shell,trim,paper,ink,accent) {
    const background = rgb(paper);
    palette = {baseColor:rgb(trim).map((v,i) => .35*v+.65*background[i]),
      mapColor:rgb(ink), glowColor:background, arcColor:rgb(accent),markerColor:rgb(accent)};
    if (model && visible && !document.hidden) draw(palette);
  }});
  new ResizeObserver(sync).observe(stage);
  new IntersectionObserver(([entry]) => { visible = entry.isIntersecting; sync(); }).observe(stage);
  reduced.addEventListener('change',sync);
  document.addEventListener('visibilitychange',sync);
}
