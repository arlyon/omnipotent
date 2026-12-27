import * as THREE from 'three';

// Filter ink coverage before decoding to linear light. Filtering linear RGB would
// make a half-covered black stroke too pale to read on a small screen.
export function epaperMaterial(canvas, renderer) {
  const map = new THREE.CanvasTexture(canvas);
  map.flipY = false;
  map.colorSpace = THREE.NoColorSpace;
  map.magFilter = THREE.LinearFilter;
  map.minFilter = THREE.LinearMipmapLinearFilter;
  map.anisotropy = Math.min(8, renderer.capabilities.getMaxAnisotropy() || 1);
  const material = new THREE.MeshStandardMaterial({map, roughness: .72, toneMapped: false});
  material.onBeforeCompile = shader => {
    shader.fragmentShader = shader.fragmentShader.replace('#include <map_fragment>', `
      vec2 resolution = vec2(textureSize(map, 0));
      vec2 pixel = vMapUv * resolution;
      vec2 footprint = max(fwidth(pixel), vec2(0.0001));
      vec2 local = fract(pixel);
      // Keep ink square when magnified, with a one-fragment transition at edges.
      // At distance retain the original derivatives for mip and anisotropy choice.
      vec2 width = min(footprint, vec2(1.0));
      vec2 edge = local - clamp(local, 0.5 * width, 1.0 - 0.5 * width);
      vec2 sampleUV = (floor(pixel) + 0.5 + edge / width) / resolution;
      vec4 ink = textureGrad(map, sampleUV, dFdx(vMapUv), dFdy(vMapUv));
      float closeUp = 1.0 - smoothstep(0.15, 0.35, max(footprint.x, footprint.y));
      vec2 grid = smoothstep(vec2(0.0), footprint, min(local, 1.0-local));
      float grain = fract(52.982 * fract(dot(floor(pixel), vec2(0.06711, 0.00584))));
      ink.rgb *= 1.0 + closeUp * (0.019 * (grain - 0.5) - 0.055 * (1.0 - min(grid.x, grid.y)));
      diffuseColor *= sRGBTransferEOTF(ink);
    `).replace('#include <opaque_fragment>', `
      // Matte paper with a weak protective reflection. Limit studio highlights
      // without discarding the directional lighting when the panel rotates.
      vec3 paper = mix(diffuseColor.rgb, totalDiffuse, 0.42);
      outgoingLight = min(paper, diffuseColor.rgb) + 0.14 * totalSpecular;
      #include <opaque_fragment>
    `);
  };
  return material;
}
