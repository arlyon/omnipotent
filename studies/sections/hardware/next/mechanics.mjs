// Millimetres along the insertion axis. Extra separation is drawing space, not
// a clearance spec. The board stays on the sled until clear of the enclosure.
export const stops = [0,41,162,188];
export function withdrawal(distance) {
  const bolts=Math.max(0,Math.min(distance,stops.at(-1)));
  const cap=Math.max(0,bolts-19);
  const sled=Math.max(0,bolts-stops[1]);
  return {bolts,cap,sled,host:Math.min(sled,stops[2]-stops[1])};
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
