// The exported red and white regions keep their grain and clearcoat. Workbench
// clones materials per mesh, while the homepage shares them across parts.
export function assemblyPaint(root, invalidate) {
  const red = new Set(), white = new Set();
  root.traverse(mesh => {
    if (mesh.userData.finish === 'red') red.add(mesh.material);
    if (mesh.userData.finish === 'white') white.add(mesh.material);
  });
  return (primary, secondary) => {
    for (const material of red) material.color.set(primary);
    for (const material of white) material.color.set(secondary);
    invalidate();
  };
}
