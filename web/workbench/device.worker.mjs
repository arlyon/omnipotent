import { registry } from './registry.mjs';

// Each mounted medium owns a file, reader and installer. The internal device
// stays alive across card swaps, including when the card has a pending read.
let root, host, response;
const media = [];
const files = new Map();
const decode = new TextDecoder();
const bytes = (p,n) => new Uint8Array(host.memory.buffer,p,n);
function input(data) {
  const ptr = host.input(data.length);
  bytes(ptr,data.length).set(data);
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
      input(data);host.resume(slot,1);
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
async function mount(slot,name,capacity) {
  const image=await root.getFileHandle(name,{create:true});
  for(let i=0;;i++) {
    try {
      const flash=await image.createSyncAccessHandle();
      media[slot]={flash,registry:registry(files),dirty:false,scheduled:false};
      break;
    } catch(error) {
      if(error.name!=='NoModificationAllowedError'||i===10) throw error;
      await new Promise(resolve=>setTimeout(resolve,50));
    }
  }
  if (!host.mount(slot,capacity)) {
    eject(slot);
    throw Error('Could not mount storage. Existing data was preserved.');
  }
}
async function boot() {
  if (!navigator.storage?.getDirectory) throw Error('Persistent device storage requires HTTPS or localhost.');
  root=await navigator.storage.getDirectory();
  const wasm=await fetch(new URL('../device.wasm',import.meta.url));
  const {instance}=await WebAssembly.instantiate(await wasm.arrayBuffer(),{browser});
  host=instance.exports;
  await mount(0,'omnipotent.flash',3*1024**3);
  postMessage({ready:true,central:decode.decode(response)});
}
async function dispatch({id,wire,registry,card,slot}) {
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
  input(wire);
  if(!host.request(slot)) throw Error('The device rejected the request.');
  postMessage({id,response},[response.buffer]);
}
let commands=boot().catch(fail);
onmessage=({data})=>{commands=commands.then(()=>dispatch(data)).catch(fail);};
