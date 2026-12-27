// Project measured catalogue and API state onto the same four-ink WASM surface
// as Scenarios. No synthetic charge level, Wi-Fi signal or client count.
export function liveInk(display) {
  const catalogs=[];
  let power='starting',usb=false,client=false,connected=true,preview=false;
  let detail,timeout,previous;
  function paint() {
    if(!connected || preview) return;
    const volumes=catalogs.filter(Boolean);
    const ids=new Set(volumes.flatMap(v=>v.installed.map(i=>i.release.id)));
    const total=volumes.reduce((sum,v)=>sum+v.capacity,0);
    const free=volumes.reduce((sum,v)=>sum+v.free,0);
    const active=volumes.find(v=>v.transfer)?.transfer;
    const footer=`${usb?'USB':'BATTERY'} / ${client?'1 CLIENT':'NO CLIENTS'}`;
    const base={icon:'books',header:'DEVICE',title:'LIBRARY READY',footer,
      detail:`${ids.size} COLLECTION${ids.size===1?'':'S'} / ${Math.floor(free/1024**2)} MiB FREE`,
      used:total?Math.round(100*(total-free)/total):null};
    let frame=base;
    if(power!=='online') frame={...base,icon:'battery',title:power==='starting'?'STARTING':'UNAVAILABLE',detail:'',used:null};
    else if(active) {
      const percent=Math.floor(100*active.bytes/active.total);
      frame={...base,header:active.phase.toUpperCase(),title:`${percent}%`,detail:active.id,used:percent};
    } else if(detail) frame={...base,...detail};
    const signature=JSON.stringify(frame);
    if(previous!==signature) {
      previous=signature;
      display.setContent({...frame,label:[frame.header,frame.title,frame.detail,frame.footer].join(' · ')});
    }
  }
  function notice(next) {
    clearTimeout(timeout);detail=next;
    if(next) timeout=setTimeout(()=>{detail=null;paint();},6000);
  }
  return {
    sync(state,onUSB,inPanel,attached,testing) {
      if(!attached || testing) previous=null;
      if(state==='offline') {catalogs.length=0;notice(null);}
      power=state;usb=onUSB;client=inPanel;connected=attached;preview=testing;paint();
    },
    activity(slot,path,data) {
      if(path==='/library') {
        const old=catalogs[slot];
        catalogs[slot]=data;
        if(!data) notice(null);
        else if(old?.busy && !data.busy && data.error) notice({header:'TRANSFER',title:'INTERRUPTED',detail:data.error});
        else if(old && data.installed.length>old.installed.length) {
          const added=data.installed.find(item=>!old.installed.some(i=>i.release.id===item.release.id));
          if(added) notice({header:'INSTALLED',title:added.release.id,detail:slot?'microSD':'INTERNAL'});
        }
      } else if(path==='/search') {
        notice({header:'SEARCH',title:`${data.hits.length} RESULTS`,detail:data.hits[0]?.title || 'NO MATCHES'});
      } else if(path.startsWith('/resources/')) {
        notice({header:'READING',title:data.title,detail:data.description || 'LOCAL ARTICLE'});
      }
      paint();
    },
    dispose(){clearTimeout(timeout);},
  };
}
