const source=`<a class="source" href="/docs/cad/battery-sled/generated/21700-pogo-holder.FCStd" download title="Original FreeCAD frame, before the rail cuts">Frame CAD<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M10 1v13m-5-5 5 5 5-5M2 15v3h16v-3"/></svg></a>`;

export async function mount(root,v,lab) {
  if(v==='e')return (await import('./mating.mjs')).mating(root,lab,source);
  if(v==='d')return (await import('./exploded.mjs')).exploded(root,lab,source);
  return (await import('./draft.mjs')).draft(root,source);
}
