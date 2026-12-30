import { registry } from './registry.mjs';

// Each mounted medium owns a file, reader and installer. The internal device
// stays alive across card swaps, including when the card has a pending read.
let root, host, response, online=true;
const media = [];
const files = new Map();
const decode = new TextDecoder();
const bytes = (p,n) => new Uint8Array(host.memory.buffer,p,n);
function input(data) {
  const ptr = host.input(data.length);
  if (!ptr) return false;
  bytes(ptr,data.length).set(data);
  return true;
}
function fail(error) {postMessage({error:error.message});}
const queue = new MessageChannel();
queue.port1.onmessage=({data:slot})=>{
  const volume=media[slot];
  if(!volume?.scheduled) return;
  volume.scheduled=false;
  try {host.drive(slot);} catch(error) {fail(error);}
};
// WASM i32 imports arrive signed; flash offsets and lengths are Rust usize.
const browser = {
  random_seed(ptr) { crypto.getRandomValues(bytes(ptr,32)); },
  schedule(slot) {
    media[slot].scheduled=true;
    queue.port2.postMessage(slot);
  },
  flash_read(slot,at,p,n) {
    try {
      const dst=bytes(p,n);
      const size=media[slot].flash.read(dst,{at:at>>>0});
      dst.fill(255,size);
      return 0;
    } catch {return 2;}
  },
  flash_write(slot,at,p,n,durable) {
    const volume=media[slot];
    try {
      // The installer writes inactive extents. Flush those first, then the
      // metadata that checkpoints or activates them, never the reverse.
      if(durable && volume.dirty) volume.flash.flush();
      if(volume.flash.write(bytes(p,n),{at:at>>>0})!==n) return 2;
      if(durable) volume.flash.flush();
      volume.dirty=!durable;
      return 0;
    } catch(error) {return error.name==='QuotaExceededError'?1:2;}
  },
  reply(p,n) {response=bytes(p,n).slice();},
  release(slot) {media[slot]?.registry.close();},
  acquire(slot,p,n,offset,total) {
    const current=media[slot];
    const url=decode.decode(bytes(p,n));
    current.registry.read(url,offset>>>0,total>>>0).then(data=>{
      if(current!==media[slot]) return;
      host.resume(slot,input(data)?1:0);
    },()=>{if(current===media[slot]) host.resume(slot,0);}).catch(fail);
  },
};
function eject(slot) {
  const old=media[slot];
  if(!old) return;
  media[slot]=null;
  old.registry.close();
  host.mount(slot,0);
  old.flash.close();
}
async function openFlash(name){
  const image=await root.getFileHandle(name,{create:true});
  for(let i=0;;i++) {
    try {
      return await image.createSyncAccessHandle();
    } catch(error) {
      if(error.name!=='NoModificationAllowedError'||i===10) throw error;
      await new Promise(resolve=>setTimeout(resolve,50));
    }
  }
}
async function mount(slot,name,capacity) {
  const flash=await openFlash(name);
  media[slot]={name,capacity,flash,registry:registry(files,online),dirty:false,scheduled:false};
  if (!host.mount(slot,capacity)) {
    eject(slot);
    throw Error('Could not mount storage. Existing data was preserved.');
  }
}
// One owner for both volumes. A waiting tab opens no files. Terminating the
// worker on power loss or navigation releases the lock and the OPFS handles.
async function acquireDevice() {
  if (!navigator.locks || !navigator.storage?.getDirectory) throw Error('Device storage requires HTTPS or localhost and browser storage access.');
  const {promise,resolve,reject}=Promise.withResolvers();
  const hold=()=>{resolve();return new Promise(()=>{});};
  navigator.locks.request('omnipotent.flash',{ifAvailable:true},lock=>{
    if(lock)return hold();
    postMessage({waiting:true});
    return navigator.locks.request('omnipotent.flash',hold);
  }).catch(reject);
  await promise;
}
async function boot(connected) {
  online=connected;
  await acquireDevice();
  root=await navigator.storage.getDirectory();
  const wasm=await fetch(new URL('../device.wasm',import.meta.url));
  const {instance}=await WebAssembly.instantiate(await wasm.arrayBuffer(),{browser});
  host=instance.exports;
  await mount(0,'omnipotent.flash',3*1024**3);
  postMessage({ready:true,central:decode.decode(response)});
}
async function dispatch({id,wire,registry,card,slot,reset,online:connected}) {
  if(connected!==undefined){
    online=connected;
    for(const volume of media)volume?.registry.setInternet(online);
    return;
  }
  if(card!==undefined) {
    try {
      eject(1);
      if(card) {
        if(!Number.isSafeInteger(card.mib)||card.mib<1||card.mib>3072||!/^[-a-z0-9]+$/.test(card.id)) throw Error('Invalid card');
        await mount(1,`omnipotent-card-${card.id}-${card.mib}.flash`,card.mib*1024**2);
      }
      postMessage({id});
    } catch(error) {postMessage({id,problem:error.message});}
    return;
  }
  if(registry) {for(const [url,file] of registry) files.set(url,file);return;}
  if(!media[slot]) {postMessage({id,problem:'Storage disconnected'});return;}
  if(reset){
    // The owner, not the caller, chooses the file. Close the installer and
    // handle before erasing just the selected simulated volume.
    const {name,capacity}=media[slot];
    eject(slot);
    await root.removeEntry(name);
    await mount(slot,name,capacity);
    postMessage({id});return;
  }
  if(!input(wire)) {
    const reject=new TextEncoder().encode('HTTP/1.1 413 Content Too Large\r\nContent-Length: 0\r\n\r\n');
    postMessage({id,response:reject},[reject.buffer]);
    return;
  }
  if(!host.request(slot)) throw Error('The device rejected the request.');
  postMessage({id,response},[response.buffer]);
}
let commands=Promise.resolve();
onmessage=({data})=>{commands=commands.then(()=>data.boot?boot(data.online):dispatch(data)).catch(fail);};
