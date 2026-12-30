import * as T from 'three';

// Fine mould texture on the CAD surfaces themselves. No applied scales or trim.
export function grip(body){
  const grain=new Uint8Array(128*128);
  let seed=42;
  for(let i=0;i<grain.length;i++){
    seed=(Math.imul(seed,1664525)+1013904223)>>>0;
    grain[i]=seed>>>24;
  }
  const map=new T.DataTexture(grain,128,128,T.RedFormat);
  map.wrapS=map.wrapT=T.RepeatWrapping;
  map.minFilter=T.LinearMipmapLinearFilter;map.magFilter=T.LinearFilter;
  map.generateMipmaps=true;map.needsUpdate=true;
  for(const {geometry,material} of body.children){
    const positions=geometry.attributes.position;
    const uv=new Float32Array(positions.count*2);
    // Oblique projection keeps the noise visible on both the face and hook.
    for(let i=0;i<positions.count;i++){
      const z=positions.getZ(i);
      uv[i*2]=(positions.getX(i)+.72*z)*100;
      uv[i*2+1]=(positions.getY(i)-.47*z)*100;
    }
    geometry.setAttribute('uv',new T.BufferAttribute(uv,2));
    material.bumpMap=map;material.bumpScale=.045;material.roughness=.53;
  }
  return (shell,trim)=>{
    for(const part of body.children)part.material.color.set(part.name==='Membrane'?shell:trim);
  };
}
