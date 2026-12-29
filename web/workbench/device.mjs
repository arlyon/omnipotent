const encoder=new TextEncoder();
const decoder=new TextDecoder();
function parse(bytes) {
  const end=bytes.findIndex((c,i)=>c===13 && bytes[i+1]===10 && bytes[i+2]===13 && bytes[i+3]===10);
  if(end<0) throw Error('Missing device response headers');
  const [line,...fields]=decoder.decode(bytes.subarray(0,end)).split('\r\n');
  const status=Number(line.split(' ')[1]);
  const headers=new Headers();
  for(const field of fields) {
    const i=field.indexOf(':');
    headers.append(field.slice(0,i),field.slice(i+1).trim());
  }
  const response=new Response([204,304].includes(status)?null:bytes.subarray(end+4),{status,headers});
  // Unlike fetch, constructing a Response does not decode HTTP content codings.
  if(response.body && headers.get('Content-Encoding')==='gzip') {
    return new Response(response.body.pipeThrough(new DecompressionStream('gzip')),{status,headers});
  }
  return response;
}
// Embedding affects presentation only. Every view mounts the same OPFS images.
export const embedded = window.self !== window.top;
export function startDevice(report,activity,online=true) {
  const worker=new Worker(new URL('./assets/workbench/device.worker.mjs',document.baseURI),{type:'module'});
  worker.postMessage({boot:true,online});
  function setInternet(connected){worker.postMessage({online:connected});}
  const pending=new Map();
  let sequence=0,live=false,central,cardEpoch=0;
  const timers=[];
  function stop(reason='Power disconnected') {
    live=false; worker.terminate();
    timers.forEach(clearTimeout);
    for(const call of pending.values()) call.reject(Error(reason));
    pending.clear();
  }
  function fail(message) {stop(message);report('error',message);}
  worker.onerror=e=>fail(e.message || 'Device worker unavailable');
  worker.onmessage=({data})=>{
    if(data.waiting){report('waiting');return;}
    if(data.error) return fail(data.error);
    if(data.ready) {central=data.central;live=true;report('online');return;}
    const call=pending.get(data.id);
    if(call) {
      pending.delete(data.id);
      if(data.problem) call.reject(Error(data.problem));
      else call.resolve(data.response);
    }
  };
  async function mount(card) {
    if(!live) throw Error('Device offline');
    cardEpoch++;
    clearTimeout(timers[1]);
    const id=++sequence;
    await new Promise((resolve,reject)=>{
      pending.set(id,{resolve,reject});worker.postMessage({id,card});
    });
  }
  // The simulated HTTP wire materializes each WASM reply. Pull bounded ranges
  // from that wire so a large file never has to fit in the WASM heap at once.
  async function modelStream(req,slot,epoch,start) {
    const first=start??0;
    let offset=first;
    const read=()=>request(req.url,{signal:req.signal,headers:{Range:`bytes=${offset}-${offset+4194303}`}},slot,epoch);
    let part=await read();
    if(!part.ok) return part;
    const total=Number(part.headers.get('Content-Range')?.split('/')[1]);
    if(!Number.isSafeInteger(total)||total<=first) throw Error('Invalid model length');
    const headers=new Headers(part.headers);
    headers.set('Content-Length',String(total-first));
    if(start==null) headers.delete('Content-Range');
    else headers.set('Content-Range',`bytes ${first}-${total-1}/${total}`);
    const body=new ReadableStream({async pull(controller) {
      req.signal.throwIfAborted();
      if(epoch!==cardEpoch) throw Error('Card changed');
      if(offset!==first) part=await read();
      const end=Math.min(offset+4194304,total);
      if(part.status!==206||part.headers.get('Content-Range')!==`bytes ${offset}-${end-1}/${total}`) throw Error('Invalid model range');
      const bytes=new Uint8Array(await part.arrayBuffer());
      if(bytes.length!==end-offset) throw Error('Incomplete model range');
      controller.enqueue(bytes);
      offset=end;
      if(offset===total) controller.close();
    }});
    return new Response(body,{headers,status:start==null?200:206});
  }
  async function request(url,init,slot=0,epoch=cardEpoch) {
    const req=new Request(url instanceof Request ? url : new URL(url, location.href),init);
    const target=URL.parse(req.url);
    if(!target || target.origin!==location.origin || !['GET','POST'].includes(req.method)) throw Error('Invalid device request');
    const body=await req.text();
    req.signal.throwIfAborted();
    if(!live) throw Error('Device offline');
    if(slot && epoch!==cardEpoch) throw Error('Card changed');
    const range=req.headers.get('Range');
    if(req.method==='GET' && target.pathname.startsWith('/models/') && (!range || /^bytes=\d+-$/.test(range))) {
      return modelStream(req,slot,epoch,range?Number(range.slice(6,-1)):undefined);
    }
    const wire=encoder.encode(`${req.method} ${target.pathname}${target.search} HTTP/1.1\r\nHost: localhost\r\n${range ? `Range: ${range}\r\n` : ''}Content-Type: application/json\r\nContent-Length: ${encoder.encode(body).length}\r\n\r\n${body}`);
    if(wire.length>4096) return new Response(null,{status:413});
    const id=++sequence;
    const cancel=()=>pending.get(id)?.reject(req.signal.reason);
    req.signal.addEventListener('abort',cancel,{once:true});
    try {
      const response=parse(await new Promise((resolve,reject)=>{
        pending.set(id,{resolve,reject}); worker.postMessage({id,slot,wire},[wire.buffer]);
      }));
      const path=target.pathname;
      if(activity && response.ok && (path==='/library'||path==='/search'||path.startsWith('/resources/'))) {
        const data=await response.clone().json();
        if(live && (!slot||epoch===cardEpoch)) {
          activity(slot,path,data);
          if(path==='/library') {
            clearTimeout(timers[slot]);
            if(data.busy) timers[slot]=setTimeout(()=>request('/library',undefined,slot,epoch).catch(error=>{
              if(live && (!slot||epoch===cardEpoch)) report('error',error.message);
            }),500);
          }
        }
      }
      return response;
    } finally {pending.delete(id);req.signal.removeEventListener('abort',cancel);}
  }
  async function attach(files,send=request) {
    const index=files.find(f=>f.name==='index.json');
    if(!index || index.size>16384) throw Error('Select a signed index.json and its object files.');
    let catalog;
    try {catalog=JSON.parse(await index.text()).index;}
    catch {throw Error('Cannot read signed index.json');}
    if(!/^[0-9a-f]{64}$/.test(catalog?.publisher)) throw Error('Invalid publisher');
    const url=`https://local.invalid/${catalog.publisher}`;
    const registry=[[`${url}/index.json`,index]];
    for(const file of files) {
      if(/^[0-9a-f]{64}$/.test(file.name)) registry.push([`${url}/objects/sha256/${file.name.slice(0,2)}/${file.name}`,file]);
      if(/^[0-9a-f]{64}\.json$/.test(file.name)) registry.push([`${url}/pages/${file.name}`,file]);
    }
    worker.postMessage({registry});
    const catalogResponse=await send('/library');
    if(!catalogResponse.ok) throw Error('Cannot read sources');
    const known=(await catalogResponse.json()).sources.some(source=>source.url===url);
    const result=await send('/library',{method:'POST',body:JSON.stringify({action:known?'refresh':'add',url})});
    if(!result.ok) throw Error(`Registry rejected (${result.status})`);
  }
  function storage(slot) {
    const epoch=cardEpoch;
    const send=(url,init)=>request(url,init,slot,epoch);
    async function reset() {
      if(!live || (slot && epoch!==cardEpoch))throw Error('Device storage changed.');
      clearTimeout(timers[slot]);
      const id=++sequence;
      await new Promise((resolve,reject)=>{
        pending.set(id,{resolve,reject});worker.postMessage({id,slot,reset:true});
      });
      activity?.(slot,'/library',null);
    }
    return {request:send,attach:files=>attach(files,send),reset,central};
  }
  return {request,stop,attach,mount,storage,setInternet,get central(){return central;}};
}
