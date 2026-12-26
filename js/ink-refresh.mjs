// Presentation only: the native WASM framebuffer always contains the target ink.
export function inkRefresh(display, mode, onChange) {
  const source=display.canvas;
  const canvas=document.createElement('canvas');
  canvas.width=source.width; canvas.height=source.height;
  const ctx=canvas.getContext('2d');
  const reduced=matchMedia('(prefers-reduced-motion: reduce)');
  // The next WASM draw may arrive before the previous transition has settled.
  // Keep the previous target so a rapid edit cannot skip its own transition.
  const target=canvas.cloneNode();
  const snapshot=target.getContext('2d');
  let pending, lastFlash=-Infinity;
  function settle() {
    clearTimeout(pending); pending=null;
    ctx.drawImage(target,0,0);onChange();
  }
  function redraw(kind, regions) {
    if (pending) settle();
    snapshot.drawImage(source,0,0);
    if (reduced.matches || kind==='instant') { settle();return; }
    if (kind==='full' && performance.now()-lastFlash>1250) {
      lastFlash=performance.now();
      ctx.globalCompositeOperation='difference';ctx.fillStyle='white';
      ctx.fillRect(0,0,canvas.width,canvas.height);ctx.globalCompositeOperation='source-over';onChange();
      pending=setTimeout(()=>{
        ctx.fillStyle='#f5f3e9';ctx.fillRect(0,0,canvas.width,canvas.height);onChange();
        pending=setTimeout(settle,125);
      },155);
    } else {
      ctx.globalAlpha=.45;
      for (const rect of regions) ctx.drawImage(target,...rect,...rect);
      ctx.globalAlpha=1;onChange();pending=setTimeout(settle,105);
    }
  }
  snapshot.drawImage(source,0,0);
  ctx.drawImage(target,0,0);
  display.subscribe((_,regions)=>{if (regions.length) redraw(mode.value,regions);});
  mode.onchange=settle;
  return {canvas,settle,flash:()=>redraw('full',[[0,0,canvas.width,canvas.height]])};
}
