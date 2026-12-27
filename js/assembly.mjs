import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';

export const head = ['board','sdLid','sdCard','lora','radioClips','radioPort','displayPort'];
export const battery = ['sled','contacts','cover','cell1','cell2','cell3'];
export const cartridge = [...head,...battery];

export async function loadAssembly() {
  const {scene} = await new GLTFLoader().loadAsync(new URL('../assets/models/omnipotent/assembly.glb', import.meta.url).href);
  if (!scene.children.every(mesh => mesh.isMesh && mesh.userData.part)) throw new Error('Missing CAD groups');
  return scene;
}

export async function loadBoards() {
  const {scene} = await new GLTFLoader().loadAsync(new URL('../assets/models/omnipotent/boards.glb', import.meta.url).href);
  return scene;
}

// Short homepage demonstration. The workbench uses independent part operations.
export function separate(scene, amount) {
  const step = (start, end) => Math.max(0, Math.min(1, (amount - start) / (end - start)));
  const screws = step(0, .13) * .019;
  const cap = step(.13, .26) * .018;
  const sled = step(.26, .78) * .096;
  for (const mesh of scene.children) {
    const part = mesh.userData.part;
    if (part === 'cap') mesh.position.y = -cap - sled - (mesh.name.startsWith('screw') ? screws : 0);
    else if (cartridge.includes(part)) mesh.position.y = -sled;
  }
}
