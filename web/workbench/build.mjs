import { execFileSync } from 'node:child_process';
import { copyFileSync } from 'node:fs';

// Ask Cargo for its artifact path: target and build directories may differ.
const log=execFileSync('cargo', ['rustc','--locked','--release','-p','omnipotent-browser',
  '--target','wasm32-unknown-unknown','--message-format=json-render-diagnostics','--',
  '-C','link-arg=-zstack-size=8388608','-C','strip=symbols'],
  {encoding:'utf8',stdio:['ignore','pipe','inherit'],maxBuffer:16*1024*1024});
const artifact=log.trim().split('\n').map(JSON.parse).find(entry=>entry.reason==='compiler-artifact' && entry.target.name==='omnipotent_browser');
copyFileSync(artifact.filenames.find(path=>path.endsWith('.wasm')),new URL('../../assets/device.wasm',import.meta.url));
