import * as T from 'three';

// One seamless repeat of the sheath. Offset the two diagonal yarn families
// half a crossing at a time so each bundle passes alternately over and under.
export function braid(){
  const size=128,mask=new Uint8Array(size*size*4),normal=mask.slice();
  const heights=new Float32Array(size*size);
  const index=(x,y)=>((y+size)%size)*size+(x+size)%size;
  for(let y=0;y<size;y++)for(let x=0;x<size;x++){
    const i=index(x,y),u=4*x/size,v=4*y/size;
    const left=u+v,right=u-v;
    const a=Math.round(left),b=Math.round(right);
    const over=(a+b)%2===0;
    const distance=over?left-a:right-b;
    const ridge=Math.cos(distance*Math.PI);
    const fibres=.5+.5*Math.cos(distance*10*Math.PI);
    const h=.72*ridge+.075*fibres+.16*Math.cos((over?right-b:left-a)*Math.PI);
    heights[i]=h;
    // R: dyed yarn coverage, G: roughness, B: shadow between bundles.
    mask[4*i]=over&&a%2===0?0:255;
    mask[4*i+1]=190-45*fibres;
    mask[4*i+2]=120+105*ridge+25*fibres;
    mask[4*i+3]=255;
  }
  const n=new T.Vector3();
  for(let y=0;y<size;y++)for(let x=0;x<size;x++){
    n.set(heights[index(x-1,y)]-heights[index(x+1,y)],
      heights[index(x,y-1)]-heights[index(x,y+1)],.34).normalize();
    const k=index(x,y)*4;
    normal[k]=127.5*(1+n.x);normal[k+1]=127.5*(1+n.y);normal[k+2]=127.5*(1+n.z);normal[k+3]=255;
  }
  function tile(data){
    const texture=new T.DataTexture(data,size,size);
    texture.wrapS=texture.wrapT=T.RepeatWrapping;
    texture.generateMipmaps=true;
    texture.minFilter=T.LinearMipmapLinearFilter;texture.magFilter=T.LinearFilter;
    texture.needsUpdate=true;
    return texture;
  }
  const map=tile(mask),undyed=new T.Color();
  const material=new T.MeshStandardMaterial({map,normalMap:tile(normal),roughnessMap:map,roughness:1});
  // Only uniforms change during a finish transition. Never recolour or upload
  // a canvas every frame, and keep lighting in the standard Three.js shader.
  material.onBeforeCompile=shader=>{
    shader.uniforms.undyed={value:undyed};
    shader.fragmentShader='uniform vec3 undyed;\n'+shader.fragmentShader.replace('#include <map_fragment>',`
      vec3 weave=texture2D(map,vMapUv).rgb;
      diffuseColor.rgb=mix(undyed,diffuseColor.rgb,weave.r)*weave.b;
    `);
  };
  return {material,undyed};
}
