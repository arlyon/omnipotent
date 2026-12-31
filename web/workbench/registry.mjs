// One reader per installer. The WASM bridge asks for bounded pieces; those
// boundaries must not turn into new HTTP requests or unbounded read-ahead.
const block=256*1024;
// Matches the single metadata record bound in omnipotent-sync.
export const indexLimit=16*1024*1024;

export function registry(files, online=true) {
  let active;
  function close() {
    if (!active) return;
    const previous=active;
    active=undefined;
    previous.controller.abort();
    previous.reader?.cancel().catch(()=>{});
  }
  async function open(state) {
    const {url,offset,total,controller}=state;
    const file=files.get(url);
    if(file) {
      if(total ? file.size!==total : file.size>indexLimit) throw new Error('Incorrect registry file size');
      return file.slice(offset).stream().getReader();
    }
    if(url.startsWith('https://local.invalid/')) throw new Error('Select the local registry files again');
    if(!online)throw new Error('Internet disconnected');
    const result=await fetch(url,{credentials:'omit',redirect:'error',referrerPolicy:'no-referrer',
      signal:controller.signal,headers:offset ? {Range:`bytes=${offset}-`} : {}});
    const valid=offset ? result.status===206 && result.headers.get('content-range')===`bytes ${offset}-${total-1}/${total}` : result.status===200;
    if(!valid || !result.body) throw new Error('Registry did not serve the requested object');
    return result.body.getReader();
  }
  async function read(url,offset,total) {
    if(active && (active.url!==url || active.total!==total || active.offset!==offset)) close();
    const state=active ??= {url,offset,total,controller:new AbortController()};
    // Time out stalled reads, not the total duration of a multi-GiB transfer.
    let timer;
    function watchdog() {
      clearTimeout(timer);
      timer=setTimeout(()=>state.controller.abort(),60000);
    }
    let data=new Uint8Array(total ? Math.min(block,total-offset) : block);
    let n=0;
    try {
      watchdog();
      state.reader ??= await open(state);
      while(n<data.length || !total || offset+n===total) {
        if(!state.pending?.length) {
          const {done,value}=await state.reader.read();
          state.controller.signal.throwIfAborted();
          if(done) {
            if(total && offset+n!==total) throw new Error('Incomplete registry object');
            active=undefined;
            state.reader.releaseLock();
            return data.subarray(0,n);
          }
          state.pending=value;
          if(value.length) watchdog();
        }
        if(n===data.length) {
          if(total || n===indexLimit) throw new Error('Oversized registry response');
          const grown=new Uint8Array(Math.min(n*2,indexLimit));
          grown.set(data);
          data=grown;
        }
        const take=Math.min(data.length-n,state.pending.length);
        data.set(state.pending.subarray(0,take),n);
        state.pending=state.pending.subarray(take);
        n+=take;
      }
      state.offset+=n;
      return data;
    } catch(error) {
      if(active===state) close();
      throw error;
    } finally {clearTimeout(timer);}
  }
  function setInternet(connected){
    online=connected;
    if(!online && active && !files.has(active.url))close();
  }
  return {read,close,setInternet};
}
