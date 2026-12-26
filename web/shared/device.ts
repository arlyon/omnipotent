// The standalone app uses browser history. The panel has its own route stack:
// no device links change the workbench URL or open a network connection.
export let deviceFetch: typeof fetch = (...args) => fetch(...args);
export let embedded = false;
export let central: string | undefined;
export function embed(transport: typeof fetch, origin: string) {
  central = origin;
  deviceFetch = transport;
  embedded = true;
}
const route = new URL('/settings', window.location.origin);
const entries = [route.href];
let cursor = 0;
const changes = new EventTarget();
function move(path: string | URL, push: boolean) {
  const next = URL.parse(path, route);
  if (!next || next.origin !== window.location.origin) throw Error('Invalid library route');
  if (push && next.href !== route.href) entries.splice(++cursor);
  route.pathname = next.pathname;
  route.search = next.search;
  route.hash = next.hash;
  entries[cursor] = route.href;
  document.getElementById('device-scroll')?.scrollTo(0,0);
  changes.dispatchEvent(new Event('change'));
}
export function panelRoute() {
  return {path:route.pathname + route.search + route.hash, back: cursor > 0, forward:cursor < entries.length-1};
}
export function observeRoute(update: () => void) {
  changes.addEventListener('change',update);
  return () => changes.removeEventListener('change',update);
}
export function traverse(delta: -1 | 1) {
  if (!entries[cursor+delta]) return;
  cursor += delta;
  move(entries[cursor], false);
}
export function navigation() {
  if (!embedded) return {location: window.location, history: window.history};
  return {location:route, history:{
    pushState(_data:unknown, _title:string, path:string | URL) { move(path,true); },
    replaceState(_data:unknown, _title:string, path:string | URL) { move(path,false); },
  }};
}
