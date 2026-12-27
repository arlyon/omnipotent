export const definitions=`<defs>
  <pattern id="hatch" width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(38)">
    <path d="M0 0V6" stroke="var(--ink)" stroke-width="1.2"/>
  </pattern>
  <linearGradient id="sleeve">
    <stop stop-color="var(--edge)"/><stop offset=".18" stop-color="var(--panel)"/>
    <stop offset=".44" stop-color="var(--paper)"/><stop offset=".82" stop-color="var(--panel)"/>
    <stop offset="1" stop-color="var(--edge)"/>
  </linearGradient>
</defs>`;

// GLB-derived paths use 40 units/mm. Draw above the paper silhouette so
// overlapping layers occlude each other even when the finish changes.
export function part(name,art,extra='') {
  const fill=(path,paint)=>path?`<path d="${path}" fill="${paint}"/>`:'';
  return `<g data-part="${name}"><g class="engraving" transform="scale(.25)">
    ${fill(art.outline,name==='cap'?'var(--coating)':'var(--paper)')}
    ${fill(art.pcb,'var(--ink)')}${fill(art.components,'var(--paper)')}
    ${fill(art.case,'var(--coating)')}${extra}
    ${fill(art.display,'var(--edge)')}${fill(art.glass,'var(--paper)')}
    ${[art.cell1,art.cell2,art.cell3].map(d=>fill(d,'url(#sleeve)')).join('')}
    ${fill(art.face,'var(--wash)')}${fill(art.pins,'var(--shell)')}
    <path class="contour" d="${art.outline}"/>
    <path class="edge" d="${art.edges}"/>
    ${art.details?`<path class="fine" d="${art.details}"/>`:''}
  </g></g>`;
}

export function slide(node,x,y){node.setAttribute('transform',`translate(${x} ${y})`);}

// Measure drags along the drawing axis, independent of the responsive scale.
export function motion(svg,{axis,scale,max,initial,lab,render,keys,tap,range}) {
  let value=initial,frame,drag;
  function set(next) {
    value=Math.max(0,Math.min(max,next));
    svg.setAttribute('aria-valuenow',Math.round(value));
    svg.setAttribute('aria-valuetext',render(value));
  }
  function move(to,animate=true) {
    drag=null;cancelAnimationFrame(frame);
    if(!animate||lab.reduced.matches||to===value)return set(to);
    const start=performance.now(),from=value,duration=190+Math.abs(to-from)/max*440;
    function tick(now) {
      const t=Math.max(0,Math.min(1,(now-start)/duration));
      // Leave time to see the last fraction of travel as the pins compress.
      const eased=svg.dataset.snap&&to===max?1-(1-t)**4*(1+4*t):t*t*(3-2*t);
      set(t===1?to:from+(to-from)*eased);
      if(t<1)frame=requestAnimationFrame(tick);
    }
    frame=requestAnimationFrame(tick);
  }
  svg.onkeydown=e=>{
    if(e.ctrlKey||e.altKey||e.metaKey)return;
    const next=keys(e.key,value);
    if(next==null)return;
    e.preventDefault();move(next,false);
  };
  // Trackpads already supply decaying deltas. Only add inertia to direct drags.
  function scroll(e){
    if(drag||e.ctrlKey||e.metaKey||Math.abs(e.deltaX)<=Math.abs(e.deltaY))return;
    const unit=e.deltaMode===1?16:e.deltaMode===2?svg.clientWidth:1;
    const delta=-e.deltaX*unit/(axis.getScreenCTM().c*scale());
    if((value===max&&delta>0)||(value===0&&delta<0))return;
    e.preventDefault();move(value+delta,false);
  }
  if(range){
    for(const surface of [svg.parentElement,range])surface.addEventListener('wheel',scroll,{passive:false});
    let slider;
    range.onpointerdown=e=>{
      if(e.button!==0||!e.isPrimary)return;
      cancelAnimationFrame(frame);
      slider={id:e.pointerId,time:e.timeStamp,speed:0,moved:false};
      range.setPointerCapture(e.pointerId);
    };
    range.onpointermove=e=>{if(slider?.id===e.pointerId)slider.moved=true;};
    range.oninput=e=>{
      const next=range.valueAsNumber;
      if(slider){
        slider.speed=(next-value)/Math.max(8,e.timeStamp-slider.time);
        slider.time=e.timeStamp;
      }
      move(next,false);
    };
    range.onpointerup=e=>{
      if(slider?.id!==e.pointerId)return;
      if(slider.moved)release(slider.speed,e.timeStamp-slider.time);
      slider=null;
    };
    range.onlostpointercapture=()=>{slider=null;};
  }
  // Frame changes during separation must not move the pointer's reference frame.
  const local=(e,inverse)=>new DOMPoint(e.clientX,e.clientY).matrixTransform(inverse).y;
  svg.onpointerdown=e=>{
    const part=e.target.closest('[data-part]');
    if(e.button!==0||!e.isPrimary||!part)return;
    cancelAnimationFrame(frame);
    const inverse=axis.getScreenCTM().inverse();
    drag={id:e.pointerId,x:e.clientX,y:e.clientY,inverse,start:local(e,inverse),value,part:part.dataset.part,time:e.timeStamp,speed:0};
    svg.setPointerCapture(e.pointerId);
  };
  svg.onpointermove=e=>{
    if(e.pointerId!==drag?.id)return;
    if(!drag.active&&Math.hypot(e.clientX-drag.x,e.clientY-drag.y)<4)return;
    drag.active=true;
    const previous=value;
    set(drag.value+(local(e,drag.inverse)-drag.start)/scale(drag.part));
    const dt=Math.max(8,e.timeStamp-drag.time);
    drag.speed=(value-previous)/dt;
    drag.time=e.timeStamp;
  };
  svg.onpointerup=e=>{
    if(e.pointerId!==drag?.id)return;
    const {active,part,time,speed}=drag;drag=null;
    if(!active)return move(tap(part,value));
    if(svg.dataset.snap)return move(value<max/2?0:max);
    release(speed,e.timeStamp-time);
  };
  function release(speed,age){
    if(age>80||Math.abs(speed)<max/5000||lab.reduced.matches)return;
    const start=performance.now(),from=value;
    const travel=Math.max(-max*.55,Math.min(max*.55,speed*155));
    function coast(now){
      if(lab.reduced.matches)return;
      const remaining=Math.exp(-Math.max(0,now-start)/155);
      set(from+travel*(1-remaining));
      if(value>0&&value<max&&remaining>.005)frame=requestAnimationFrame(coast);
    }
    frame=requestAnimationFrame(coast);
  }
  svg.onlostpointercapture=e=>{
    if(e.pointerId===drag?.id)move(drag.value,false);
  };
  set(initial);
  return move;
}
