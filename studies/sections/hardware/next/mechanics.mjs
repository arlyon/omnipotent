// Millimetres along the insertion axis. Extra separation is drawing space, not
// a clearance spec. The board stays on the sled until clear of the enclosure.
export const stops = [0,41,162,188];
export function withdrawal(distance) {
  const bolts=Math.max(0,Math.min(distance,stops.at(-1)));
  const cap=Math.max(0,bolts-19);
  const sled=Math.max(0,bolts-stops[1]);
  return {bolts,cap,sled,host:Math.min(sled,stops[2]-stops[1])};
}

// Local motion on top of the plate's shared float, in drawing units and
// degrees. Blend poses, not clocks, so reversing a drag never resets a phase.
export function floatingPoses({bolts,cap,sled,host},time) {
  const shell={lift:0,tilt:0};
  function blend(parent,travel,span,phase){
    if(time===null||travel<=0)return parent;
    const t=Math.min(1,travel/span),weight=t*t*(3-2*t);
    const lift=19*Math.sin(time*.93+phase)+7*Math.sin(time*1.327+phase*2);
    const tilt=.54*Math.sin(time*.71+phase);
    return {lift:parent.lift+(lift-parent.lift)*weight,
            tilt:parent.tilt+(tilt-parent.tilt)*weight};
  }
  // Stay coaxial until the shank and the cartridge have cleared their guides.
  const lid=blend(shell,cap-sled,22,1.6);
  const frame=blend(shell,host-82,stops[2]-stops[1]-82,3.2);
  return {shell,cap:lid,bolts:blend(lid,bolts-cap-9.2,19-9.2,.2),sled:frame,
          host:blend(frame,sled-host,stops[3]-stops[2],4.8)};
}

// Assembly GLB axes. Both the sled and the z-reflected A0 board present
// two pairs at these centres. The host's underside targets are still proposed.
export const contacts=[-11.3,11.3].flatMap(x=>[-10.6,-8].map(z=>[x,z]));
export const compression=.4953;
export function contactTravel(gap) {
  const travel=Math.max(0,compression-Math.max(0,gap));
  return {travel,clearance:Math.max(0,gap-compression)};
}

export function projection(right,up) {
  const along=Math.sqrt(1-up*up),front=Math.sqrt(1-right*right);
  return (x,y,z)=>[front*x-right*z,up*(right*x+front*z)-along*y];
}
