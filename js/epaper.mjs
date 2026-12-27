import { screenStates } from './state.mjs';

export const EPAPER_WIDTH = 296;
export const EPAPER_HEIGHT = 128;
export const epaperPalette = Object.freeze([
  Object.freeze([245, 243, 233]), Object.freeze([25, 25, 24]),
  Object.freeze([248, 210, 0]), Object.freeze([196, 29, 34]),
]);
// Wire order matches omnipotent-display/src/wasm.rs.
const icons = ['moon', 'radio', 'books', 'mail', 'sun', 'battery',
  'starting', 'ready', 'transfer', 'installed', 'interrupted', 'search', 'reading', 'unavailable'];
const encoder = new TextEncoder();
const editions = new EventTarget();
let edition = 'black-yellow';
export function setEdition(value) {
  if (value !== 'black-yellow' && value !== 'red-white') throw new RangeError('Unknown display edition');
  if (edition === value) return;
  edition = value;
  editions.dispatchEvent(new Event('change'));
}

// Compile once; each surface owns its own framebuffer and synchronization state.
async function load() {
  const response = await fetch(new URL('../assets/display.wasm', import.meta.url));
  if (!response.ok) throw new Error(`Display renderer: HTTP ${response.status}`);
  return WebAssembly.compile(await response.arrayBuffer());
}
const module = await load().catch(error => { console.error(error); return null; });
export const displayAvailable = Boolean(module);

function adapter(canvas) {
  if (!module) throw new Error('Display renderer unavailable');
  const wasm = new WebAssembly.Instance(module).exports;
  const memory = wasm.memory.buffer;
  const text = new Uint8Array(memory, wasm.text(), 256);
  const stride = EPAPER_WIDTH / 4;
  const pixels = new Uint8Array(memory, wasm.pixels(), stride * EPAPER_HEIGHT);
  canvas.width = EPAPER_WIDTH;
  canvas.height = EPAPER_HEIGHT;
  const ctx = canvas.getContext('2d');
  if (!ctx) throw new Error('A 2D canvas is required for the e-paper display');
  const image = ctx.createImageData(canvas.width, canvas.height);
  const palette = epaperPalette.map(rgb => [...rgb, 255]);
  return (content) => {
    text.fill(0);
    for (const [i, key] of ['header', 'title', 'detail', 'footer'].entries()) {
      encoder.encodeInto(String(content[key] ?? ''), text.subarray(i * 64, i * 64 + 64));
    }
    const count = wasm.render(icons.indexOf(content.icon), edition === 'red-white', content.battery ?? -1, content.used ?? -1);
    const regions = new Uint8Array(memory, wasm.regions(), count * 4);
    for (let i = 0; i < regions.length; i += 4) {
      const [x, y, width, height] = regions.subarray(i, i + 4);
      for (let row = y; row < y + height; row++) {
        for (let p = row * stride + x; p < row * stride + x + width; p++) {
          for (let j = 0; j < 4; j++) {
            image.data.set(palette[(pixels[p] >> (6 - j * 2)) & 3], p * 16 + j * 4);
          }
        }
      }
      ctx.putImageData(image, 0, 0, x * 4, y, width * 4, height);
    }
    // The WASM region list is reused on the next draw. Pass stable pixel bounds
    // to presentation subscribers; the packed x and width are in four-pixel bytes.
    const dirty = [];
    for (let i=0; i<regions.length; i+=4) dirty.push([regions[i]*4, regions[i+1], regions[i+2]*4, regions[i+3]]);
    wasm.commit();
    return dirty;
  };
}

export function createEpaperSurface({ canvas = document.createElement('canvas'), state = 'blank' } = {}) {
  const draw = adapter(canvas);
  let current, content, disposed = false;
  const listeners = new Set();
  function paint() {
    const dirty = draw(content);
    canvas.setAttribute('aria-label', `Concept e-paper screen: ${content.label || content.title || 'Custom content'}`);
    for (const listener of listeners) listener(canvas, dirty);
  }
  function setState(next) {
    if (!Object.hasOwn(screenStates, next)) throw new RangeError(`Unknown screen state: ${next}`);
    if (disposed || current === next) return;
    content = screenStates[next];
    current = next;
    paint();
  }
  function setContent(value) {
    if (!value || typeof value !== 'object') throw new TypeError('Display content must be an object');
    if (disposed) return;
    content = { ...value, icon: icons.includes(value.icon) ? value.icon : 'books' };
    current = 'custom';
    paint();
  }
  setState(state);
  return {
    canvas, setState, setContent,
    get state() { return current; },
    subscribe(listener) {
      listeners.add(listener);
      editions.addEventListener('change', paint);
      return () => {
        listeners.delete(listener);
        if (!listeners.size) editions.removeEventListener('change', paint);
      };
    },
    dispose() { disposed = true; listeners.clear(); editions.removeEventListener('change', paint); },
  };
}

export class EpaperDisplay extends HTMLElement {
  static observedAttributes = ['state'];
  #surface;
  #timer;
  #unsubscribe;
  constructor() {
    super();
    const shadow = this.attachShadow({ mode: 'open' });
    const style = document.createElement('style');
    style.textContent = ':host{display:block;aspect-ratio:296/128}canvas{display:block;width:100%;height:auto;image-rendering:pixelated}';
    this.#surface = createEpaperSurface();
    shadow.append(style, this.#surface.canvas);
  }
  connectedCallback() {
    this.setAttribute('role', 'img');
    this.#unsubscribe = this.#surface.subscribe(() => {
      this.setAttribute('aria-label', this.#surface.canvas.getAttribute('aria-label'));
      this.dispatchEvent(new CustomEvent('displaychange', { detail: { state: this.#surface.state } }));
    });
    if (!Object.hasOwn(screenStates, this.state)) {
      this.setAttribute('aria-invalid', 'true');
      this.setAttribute('aria-label', 'Invalid e-paper state');
      return;
    }
    this.#surface.setState(this.state);
    this.setAttribute('aria-label', this.#surface.canvas.getAttribute('aria-label'));
  }
  disconnectedCallback() { clearTimeout(this.#timer); this.#unsubscribe?.(); }
  attributeChangedCallback() {
    clearTimeout(this.#timer);
    if (this.#surface) {
      if (!Object.hasOwn(screenStates, this.state)) {
        this.setAttribute('aria-invalid', 'true');
        this.setAttribute('aria-label', 'Invalid e-paper state');
        return;
      }
      this.removeAttribute('aria-invalid');
      this.#surface.setState(this.state);
    }
  }
  get canvas() { return this.#surface.canvas; }
  get state() { return this.getAttribute('state') || 'ready'; }
  set state(value) {
    if (!Object.hasOwn(screenStates, value)) throw new RangeError(`Unknown screen state: ${value}`);
    this.setAttribute('state', value);
  }
  set content(value) { clearTimeout(this.#timer); this.#surface.setContent(value); }
  refreshTo(state) {
    if (!Object.hasOwn(screenStates, state)) throw new RangeError(`Unknown screen state: ${state}`);
    clearTimeout(this.#timer);
    if (matchMedia('(prefers-reduced-motion: reduce)').matches) { this.state = state; return; }
    // Keep the last frame visible until the next update; clearing would defeat dirty regions.
    this.#timer = setTimeout(() => { this.state = state; }, 160);
  }
}
if (displayAvailable && !customElements.get('epaper-display')) customElements.define('epaper-display', EpaperDisplay);
