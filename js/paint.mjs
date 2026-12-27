import * as THREE from 'three';

// The CAD paint map's green channel encodes the blend between the two
// enclosure materials. Keep the map resident while changing only uniforms.
export function assemblyPaint(root, invalidate) {
  const parts = [];
  root.traverse(mesh => { if (mesh.userData.finish) parts.push(mesh); });
  const shell = parts.find(mesh => mesh.userData.finish === 'shell');
  const primary = new THREE.Color('#e13927');
  const secondary = new THREE.Color('#edece9');
  shell.material.onBeforeCompile = shader => {
    shader.uniforms.casePrimary = { value: primary };
    shader.uniforms.caseSecondary = { value: secondary };
    shader.fragmentShader = `uniform vec3 casePrimary, caseSecondary;\n${shader.fragmentShader}`.replace(
      '#include <map_fragment>',
      `vec4 maskSample = texture2D(map, vMapUv);
       float weight = clamp((sRGBTransferOETF(maskSample).g * 255.0 - 57.0) / 179.0, 0.0, 1.0);
       diffuseColor.rgb *= mix(casePrimary, caseSecondary, weight);`
    );
  };
  shell.material.needsUpdate = true;
  return (a,b) => {
    primary.set(a);
    secondary.set(b);
    for (const mesh of parts) {
      if (mesh.userData.finish === 'red') mesh.material.color.copy(primary);
      if (mesh.userData.finish === 'white') mesh.material.color.copy(secondary);
    }
    invalidate();
  };
}
