// Check the bundled publication before handing the original to Workbench.
export async function sheet(bytes, release) {
  const view = new DataView(bytes);
  const start = view.getUint32(48, true);
  if (new TextDecoder().decode(bytes.slice(0, 8)) !== 'OMNIBIN\x01' ||
      start < 4096 + 16 || start >= bytes.byteLength || view.getUint32(52, true) !== 1 ||
      view.getBigUint64(56, true) !== BigInt(bytes.byteLength) ||
      view.getBigUint64(start - 8, true) !== BigInt(bytes.byteLength) ||
      release.format !== 'omnibin' || bytes.byteLength !== release.bytes) throw Error('Invalid guide');
  const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
  const hex = Array.from(digest, n => n.toString(16).padStart(2, '0')).join('');
  if (hex !== release.sha256) throw Error('Guide does not match index');
  return new Uint8Array(bytes,start);
}

async function local(name) {
  const response = await fetch(new URL(name, import.meta.url), {mode:'same-origin', redirect:'error'});
  if (!response.ok) throw Error('Guide unavailable');
  return response.arrayBuffer();
}

export async function loadGuides() {
  const raw = await local('index.json');
  const {index} = JSON.parse(new TextDecoder().decode(raw));
  const guides = await Promise.all(index.collections.map(async release => {
    if (!/^[a-z][a-z0-9-]*$/.test(release.id)) throw Error('Invalid guide name');
    const bytes = await local(`${release.id}.omnibin`);
    await sheet(bytes,release);
    return new File([bytes], release.sha256);
  }));
  return {guides, index:new File([raw], 'index.json')};
}

// Use the same local registry import as the Workbench folder control. The
// firmware verifies the signed index; only the user's Download installs a file.
export function attach(doc, {index, guides}) {
  const files = new doc.defaultView.DataTransfer();
  files.items.add(index);
  for (const guide of guides) files.items.add(guide);
  const picker = doc.querySelector('.device-tools input[type=file]');
  picker.files = files.files;
  picker.dispatchEvent(new Event('change', {bubbles:true}));
}
