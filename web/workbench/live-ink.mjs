// Project measured catalogue and API state onto the same four-ink WASM surface
// as Scenarios. No synthetic charge level, Wi-Fi signal or client count.
export function liveInk(display) {
  const catalogs=[];
  let power='starting',usb=false,client=false,connected=true,preview=false;
  let detail,timeout,previous,internet;
  function paint() {
    if(!connected || preview) return;
    const volumes=catalogs.filter(Boolean);
    const ids=new Set(volumes.flatMap(v=>v.installed.map(i=>i.release.id)));
    const total=volumes.reduce((sum,v)=>sum+v.capacity,0);
    const free=volumes.reduce((sum,v)=>sum+v.free,0);
    const active=volumes.find(v=>v.transfer)?.transfer;
    const link=internet===false?'Local only':client?'1 client':'No clients';
    const footer=`${usb?'USB':'Battery'} / ${link}`;
    const base={icon:'ready',header:'Library ready',title:`${ids.size} ${ids.size===1?'collection':'collections'}`,footer,
      detail:volumes.length?`${Math.floor(free/1024**2)} MiB free`:'Checking storage',
      used:total?Math.round(100*(total-free)/total):null};
    let frame=base;
    if(power!=='online') frame={...base,header:'Device',icon:power==='starting'?'starting':'unavailable',title:power==='starting'?'Starting':'Unavailable',detail:'',used:null};
    else if(active) {
      const percent=Math.floor(100*active.bytes/active.total);
      frame={...base,icon:'transfer',header:active.phase,title:`${percent}%`,detail:active.id,used:percent};
    } else if(detail) frame={...base,...detail};
    const signature=JSON.stringify(frame);
    if(previous!==signature) {
      previous=signature;
      display.setContent({...frame,label:[frame.header.toUpperCase(),frame.title.toUpperCase(),frame.detail,frame.footer.toUpperCase()].join(' · ')});
    }
  }
  function notice(next) {
    clearTimeout(timeout);detail=next;
    if(next) timeout=setTimeout(()=>{detail=null;paint();},6000);
  }
  return {
    sync(state,onUSB,inPanel,attached,testing,online) {
      internet=online;
      if(!attached || testing) previous=null;
      if(state==='offline') {catalogs.length=0;notice(null);}
      power=state;usb=onUSB;client=inPanel;connected=attached;preview=testing;paint();
    },
    activity(slot,path,data) {
      if(path==='/library') {
        const old=catalogs[slot];
        catalogs[slot]=data;
        if(!data) notice(null);
        else if(old?.busy && !data.busy && data.error) notice({icon:'interrupted',header:'Transfer',title:'Interrupted',detail:data.error});
        else if(old && data.installed.length>old.installed.length) {
          const added=data.installed.find(item=>!old.installed.some(i=>i.release.id===item.release.id));
          if(added) notice({icon:'installed',header:'Installed',title:added.release.id,detail:slot?'microSD':'Internal storage'});
        }
      } else if(path==='/search') {
        notice({icon:'search',header:'Search',title:`${data.hits.length} ${data.hits.length===1?'result':'results'}`,detail:data.hits[0]?.title || 'No matches'});
      } else if(path.startsWith('/resources/')) {
        notice({icon:'reading',header:'Reading',title:data.title,detail:data.description || 'Local article'});
      }
      paint();
    },
    dispose(){clearTimeout(timeout);},
  };
}
