const artwork = name => new URL(`../studies/sections/configure/next/${name}.svg`, import.meta.url).href;
export const powerModules = [
  {id:'battery', name:'Battery sled', detail:'3 × 21700 cells', image:artwork('sled')},
  {id:'usb', name:'USB-C base', detail:'Fits underneath', image:artwork('a0')},
];

// Pointer releases own taps as well as drops: touch browsers can suppress
// the first click after a drag. Native keyboard clicks still activate once.
export function bindModule(button, {begin, move, end}) {
  let start, consumed = false;
  button.onclick = event => {
    if (event.detail && consumed) return;
    if (begin()) end(true);
  };
  button.onpointerdown = event => {
    if (event.button !== 0 || !event.isPrimary || start) return;
    consumed = false;
    if (!begin()) return;
    start = event;
    button.setPointerCapture(event.pointerId);
  };
  button.onpointermove = event => {
    if (start?.pointerId !== event.pointerId) return;
    if (!consumed && Math.hypot(event.clientX-start.clientX,event.clientY-start.clientY) < 6) return;
    move(event, !consumed);
    consumed = true;
  };
  button.onpointerup = button.onpointercancel = button.onlostpointercapture = event => {
    if (start?.pointerId !== event.pointerId) return;
    start = null;
    const tap = !consumed;
    consumed = true;
    end(tap, event);
  };
}
