import * as THREE from 'three';

// Fixed studio around the origin: highlights travel over the case as it rotates.
export function lightStudio(renderer, scene) {
  renderer.toneMapping = THREE.NeutralToneMapping;
  const studio = new THREE.Scene();
  studio.background = new THREE.Color(0x59565a);
  const rectangle = new THREE.PlaneGeometry();
  function softbox(x, y, z, width, height, intensity, tint) {
    const color = new THREE.Color(tint).multiplyScalar(intensity);
    const panel = new THREE.Mesh(rectangle, new THREE.MeshBasicMaterial({color}));
    panel.position.set(x, y, z);
    panel.scale.set(width, height, 1);
    panel.lookAt(0, 0, 0);
    studio.add(panel);
  }
  softbox(-4, 1, 2, 1.4, 6, 8, 0xfff6ed); // tall key along the left grip
  softbox(-2, .5, 4, 1.2, 5, 2.4, 0xf0f5ff); // softer reflection at the front edge
  softbox(4, 0, -1, .65, 7, 5, 0xeaf3ff); // cool rim on the opposite shoulder
  softbox(0, 4, 1, 6, 2, 5, 0xfffcf7); // crown and ribs
  softbox(-1, 1, -4, 3, 4, 1.8, 0xfff9ef); // rear fill
  const generator = new THREE.PMREMGenerator(renderer);
  const environment = generator.fromScene(studio, .025);
  generator.dispose();
  rectangle.dispose();
  for (const panel of studio.children) panel.material.dispose();
  scene.environment = environment.texture;
  scene.add(new THREE.HemisphereLight(0xfffcf7, 0xc0b9b8, .72));
  const key = new THREE.DirectionalLight(0xfffdfb, 1.32);
  key.position.set(-3, 4, 5);
  scene.add(key);
  return environment;
}
