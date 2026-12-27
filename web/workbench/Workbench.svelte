<script>
  import {onMount} from 'svelte';
  import BuildPanel from './BuildPanel.svelte';
  import ScenariosPanel from './ScenariosPanel.svelte';
  import DevicePanel from './DevicePanel.svelte';
  import {startDevice,temporary} from './device.mjs';
  import {loadShelf,saveShelf,cardName} from './cards.mjs';
  import {liveInk} from './live-ink.mjs';
  import {createEpaperSurface,displayAvailable} from '../../js/epaper.mjs';
  import {benchView} from '../../js/bench-view.mjs';
  import {components,boards,blocker,togglePart} from '../../js/bench-state.mjs';
  import {label,finishes,description} from '../../js/bench-labels.mjs';
  import {stackBuilder} from '../../js/stack.mjs';
  import {scenarios} from '../../js/scenarios.mjs';

  import {applyFinish, preferredFinish, field} from '../../js/finish.mjs';
  const displayOnly=temporary && window.frameElement?.dataset.view==='d';
  const assembly=displayOnly ? window.frameElement?.machine : null;
  let contacts=$state.raw(assembly?.state), unwatch;
  document.documentElement.dataset.storage=temporary?'temporary':'persistent';
  const modes={build:'Configure',device:'Use device',inspect:'Inspect',scenarios:'Scenarios'};
  const query=new URLSearchParams(location.hash.slice(1));
  const undo=$state([]),redo=$state([]);
  let mode=$state('build'),removed=$state.raw(new Set()),selected=$state(null),isolated=$state(null);
  let stack=$state.raw(['head','battery']),hideShell=$state(false),expanded=$state(false);
  const initialFinish=preferredFinish(query.get('colour'));
  let light=$state('studio'),colour=$state(initialFinish),message=$state('Loading CAD assembly…');
  let interest, previewed=$state(false);
  applyFinish(initialFinish);
  let scene,aside,framebuffer,ui,builder,view,viewpoint='hero',request=0;
  let ready=$state(false),failed=$state(false);
  let device=$state.raw(null),power=$state('starting'),reason=$state('');
  let shelf=$state.raw(loadShelf()),capacity=$state(512),target=$state(0);
  let mounted=$state(''),cardError=$state(''),mountVersion=0,live,preview=false;
  const card=$derived(shelf?.cards[shelf.selected]);
  function chooseCard(index){
    if(!removed.has('sdCard') || !shelf) return;
    const cards=[...shelf.cards];
    if(index===cards.length){
      if(!Number.isInteger(capacity)||capacity<1||capacity>3072) return;
      cards.push({id:crypto.randomUUID(),mib:capacity});
    }
    try {shelf=saveShelf({cards,selected:index,inserted:false});cardError='';}
    catch {cardError='Cannot save card selection. Check browser storage.';}
  }
  function updateInk(){live?.sync(power,stack.includes('usb'),mode==='device',displayConnected,preview,contacts?.online);}
  async function syncCard(){
    const host=device,version=++mountVersion;
    mounted='';target=0;live?.activity(1,'/library',null);
    if(!shelf){cardError='Card list unavailable. Check browser storage.';return;}
    const inserted=!removed.has('sdCard');
    if(inserted!==shelf.inserted){
      try {shelf=saveShelf({...shelf,inserted});}
      catch {cardError='Unable to save the card position.';}
    }
    if(power!=='online') return;
    try {
      await host.mount(inserted?card:null);
      if(version!==mountVersion||host!==device)return;
      if(inserted){
        await host.storage(1).request('/library');
        if(version!==mountVersion||host!==device)return;
        mounted=cardName(card,shelf.selected);
      }
      cardError='';
    } catch(error) {if(version===mountVersion&&host===device)cardError=error.message;}
  }
  // The sled carries the computer out of the shell. Only the display stays behind.
  const cartridges=$derived(stack.filter(module=>module==='battery').length);
  const hasCells=$derived(cartridges>1 || ['cell1','cell2','cell3'].some(id=>!removed.has(id)));
  const batteryConnected=$derived(cartridges>0 && hasCells && !removed.has('board') && !removed.has('contacts'));
  const powered=$derived(contacts?.powered!==false && stack.includes('head') && (batteryConnected || stack.includes('usb')));
  const displayConnected=$derived(powered && contacts?.attached!==false && !removed.has('sled') && !removed.has('screen') && !removed.has('displayPort'));
  function boot(){
    if(!powered) return;
    power='starting';
    try {
      const host=startDevice((status,error)=>{
        if(device!==host) return;
        power=status;reason=error;
        if(status==='online') {
          host.request('/library').catch(error=>{if(device===host)reason=error.message;});
          syncCard();
        }
        updateInk();
      },(slot,path,data)=>{if(device===host)live?.activity(slot,path,data);},contacts?.online);
      device=host;
    } catch(error) {power='error';reason=error.message;}
  }
  function syncPower(){
    if(!powered){
      device?.stop();device=null;power='offline';mounted='';target=0;
    } else if(!device) boot();
    if(displayConnected && ui?.frozen) {ui.reconnect();preview=mode==='scenarios';}
    if(!displayConnected && ui && !ui.frozen) ui.disconnect();
    updateInk();
  }
  function pose(name){viewpoint=name;view?.pose(name);}
  function refresh(move){
    const layers=mode==='build'||mode==='device'?builder.show(stack):null;
    view?.update({removed,selected,isolated,hideShell,stack:layers,reading:mode==='scenarios'},move);
  }
  function verb(id){
    const out=removed.has(id);
    if(id==='sdLid')return out?'Close':'Open';
    if(id==='sdCard')return out?'Insert':'Lift out';
    return out?'Refit':'Remove';
  }
  function focus(id){
    request++;selected=id;isolated=null;hideShell=false;
    if(id==='cap') pose('base');
    else if(id==='cover'||id==='screen') pose('front');
    else if(['board','sdCard','sdLid','contacts','displayPort','radioPort','lora','radioClips','jack','coax'].includes(id)){
      hideShell=true;pose(['jack','coax'].includes(id)?'hero':'top');
    }
    refresh();aside.scrollTop=0;
    if(id){
      const required=components[id][1] && blocker(id,removed);
      message=required?`${verb(required)} ${label(required)} first.`:label(id);
    }
  }
  function apply(next,id){
    const swap=removed.has('sdCard')!==next.has('sdCard');
    removed=next;selected=isolated=null;hideShell=false;syncPower();
    if(swap)syncCard();
    const out=removed.has(id);
    if(id==='cap' && out) pose('base');
    else if(id==='sled'||id==='cover'||!removed.size) pose('hero');
    refresh(id);
    if(id==='sdLid'){
      const empty=removed.has('sdCard');
      message=out?(empty?'Retainer open · insert the microSD card':'Retainer open · lift out the microSD card'):(empty?'Retainer closed · reader empty':'Retainer closed');return;
    }
    if(id==='sdCard'){message=out?'Card removed · select it to insert':'Card inserted · close the retainer';return;}
    message=id==='cap' && out?'Click the base to extract the stack · assumes U.FL disconnected':!removed.size?'Reassembled':`${id?label(id):'Previous assembly'} ${out?'removed':'restored'}${ui?.frozen?' · Ink retained':''}`;
  }
  function operate(id){
    if(id && (!components[id]?.[1] || blocker(id,removed))) return focus(id);
    const next=id?togglePart(id,removed):new Set(removed.has('sdCard')?['sdCard']:[]);
    if(id || removed.size) {undo.push({before:removed,after:next,id});redo.length=0;}
    apply(next,id);
  }
  function replay(from,to,key){const op=from.pop();to.push(op);apply(op[key],op.id);}
  function pick(id){
    if(mode==='build') {
      selected=id ?? null;
      message=id ? label(id) : 'Drag to rotate · select a part to inspect';
      aside.scrollTop=0;
      return;
    }
    if(mode!=='inspect'||boards[id]) return;
    if(!id||isolated) return focus(null);
    if(!removed.has('sled')&&['sled','board','cover','contacts','cell1','cell2','cell3'].includes(id)) id='sled';
    operate(id);
  }
  async function study(id){
    const token=++request;
    try {await view.boards();} catch {message='Board study unavailable. Select it again to retry.';return;}
    if(token!==request)return;
    selected=isolated=id;hideShell=false;pose(id==='power'?'base':'top');refresh();
    message='Board study · drag to inspect both sides';aside.scrollTop=0;
  }
  function change(name){
    if(mode==='scenarios')ui?.pause();
    request++;mode=name;selected=isolated=null;hideShell=expanded=false;
    if(name==='scenarios'){preview=true;ui?.preview();}
    else if(name==='device'||name==='build')preview=false;
    updateInk();
    pose(name==='scenarios'?'front':'hero');refresh();aside.scrollTop=0;
    message=!ui?'Display unavailable. The model remains interactive.':name==='build'?'Drag modules in or out · orbit on empty space':!powered?'Ink retained · restore power to reconnect':!displayConnected?'Computer powered · display disconnected · ink retained':name==='scenarios'?'Edit a frame or play the timeline':name==='device'?'Local device · no server required':'Drag to orbit · click a part to remove or refit';
  }
  async function configure(value){
    const token=++request;
    if(value.includes('usb')){try{await view?.boards();}catch{message='Could not load USB base. Try again.';return;}}
    if(token!==request)return;
    selected=null;stack=value;syncPower();pose(value.includes('battery')?'hero':value.includes('usb')?'dock':'top');refresh();
  }
  function palette(name){colour=name;applyFinish(name);view?.palette(...finishes[name]);}
  function lighting(name){light=name;document.body.dataset.light=name;view.lighting(name);}
  async function share(){
    const hash=new URLSearchParams({mode,colour,light,view:viewpoint,out:[...removed].join(','),stack,part:selected||'',case:document.getElementById('housing').checked?'1':'0'});
    try{await navigator.clipboard.writeText(`${location.href.split('#')[0]}#${hash}`);message='View link copied · custom frames stay local';}
    catch{location.hash=hash.toString();message='Copy the address bar to share this view.';}
  }
  function fallback(){failed=true;ready=false;scene.querySelector('canvas')?.remove();message='3D unavailable. Reload to retry or download the FreeCAD study.';}
  async function start(){
    const display=displayAvailable?createEpaperSurface({state:'blank'}):null;
    if(assembly)display?.subscribe(canvas=>assembly.show(canvas));
    if(display){ui=scenarios(display,()=>mode==='scenarios');live=liveInk(display);framebuffer.append(display.canvas);}
    builder=stackBuilder(configure);
    if(!displayOnly)view=await benchView(scene,display,pick,fallback,builder.remove);
    const out=(query.get('out')||'').split(',');
    // A shared view describes the final pose, not the order of operations.
    if(out.includes('sdCard')||(!query.has('out')&&!shelf?.inserted))removed=new Set(['sdCard']);
    for(const id of out) if(id!=='sdCard') removed=togglePart(id,removed);
    const modules=query.get('stack')?.split(',')??[];
    let start=0;
    if(modules.length&&modules.every(id=>{start=['head','battery','battery','usb'].indexOf(id,start)+1;return start>0;})){
      if(modules.includes('usb'))await view?.boards();stack=modules;
    }
    document.getElementById('housing').checked=query.get('case')!=='0';
    if(assembly){
      unwatch=assembly.watch(next=>{
        if(contacts.online!==next.online)device?.setInternet(next.online);
        contacts=next;
        syncPower();
      });
      window.addEventListener('pagehide',event=>{if(!event.persisted)unwatch();});
    }else syncPower();
    ready=true;
    change(Object.hasOwn(modes,query.get('mode'))?query.get('mode'):'build');
    palette(colour);
    if(['day','night'].includes(query.get('light')))lighting(query.get('light'));
    const part=query.get('part');
    if(mode==='inspect'&&Object.hasOwn(boards,part))await study(part);
    else if(mode==='inspect'&&Object.hasOwn(components,part))focus(part);
    if(['front','back','base','top','hero','dock'].includes(query.get('view')))pose(query.get('view'));
  }
  onMount(()=>{start().catch(error=>{console.error(error);fallback();});return ()=>{unwatch?.();live?.dispose();device?.stop();};});
</script>
<svelte:window onkeydown={e=>{if(e.key==='Escape'){expanded=false;document.body.classList.remove('focus');}}}/>
<header>
  <a class="wordmark" href={field?'index.html?variant=field':'index.html'}>omnipotent<span class="wordmark-dot">.</span></a>
  <nav aria-label="Workbench">{#each Object.entries(modes) as [key,name]}<button disabled={!ready} data-mode={key} aria-pressed={key===mode} onclick={()=>change(key)}>{name}</button>{/each}</nav>
  <div class="row"><button id="share" disabled={!ready} onclick={share}>Copy view</button><button id="capture" disabled={!ready} onclick={()=>view.capture()}>Save PNG ↓</button></div>
</header>
<main class={{device:mode==='device',configuring:mode==='build',expanded}}>
  <section class="stage" aria-label="3D assembly">
    <div class="stamp"><span class="kicker" id="section">0{Object.keys(modes).indexOf(mode)+1} / {modes[mode]}</span>
      <h1 id="title">{selected?label(selected):mode==='build'?colour:mode==='scenarios'?'E-paper':'Omnipotent'}</h1>
      <span id="power-state" role="status" data-state={power}>{({online:'Online',offline:'Offline · No power',starting:'Starting…',error:'Device unavailable'})[power]}</span>
    </div>
    <div class="zoom" hidden={!ready}>
      <button id="plus" aria-label="Zoom in" onclick={()=>view.zoom(1.25)}>+</button><button id="minus" aria-label="Zoom out" onclick={()=>view.zoom(.8)}>−</button>
      <button id="reset" aria-label="Reset view" onclick={()=>{pose(mode==='scenarios'?'front':'hero');if(mode==='inspect')focus(null);}}>↺</button>
      <button id="full" aria-label="Toggle focus view" onclick={()=>document.body.classList.toggle('focus')}>⛶</button>
    </div>
    <div bind:this={scene} id="scene" role="group" aria-label="Drag or use arrow keys to orbit. Click a part to remove it. Home resets the view."><img id="preview" hidden={ready} src="assets/images/model-poster.webp" alt="Computer, keyed cartridge, cap and screws"></div>
    <div class="foot"><p id="message" role="status">{message}</p>
      <div class="row" id="views" hidden={!ready}>{#each ['front','back','base','top'] as name}<button data-view={name} onclick={()=>pose(name)}>{name[0].toUpperCase()+name.slice(1)}</button>{/each}
        <button id="inside" hidden={mode!=='inspect'||!!isolated} aria-pressed={hideShell} onclick={()=>{hideShell=!hideShell;selected=null;refresh();}}>{hideShell?'Show':'Hide'} shell</button>
      </div>
    </div>
  </section>
  <aside bind:this={aside} hidden={mode==='device'} inert={!ready&&!failed}>
    {#if mode==='build'&&!failed}
      <div class="customize">
        <h2>Build yours.</h2>
        {#if selected}
          <p>{description(selected)}</p>
          <button class="primary" onclick={()=>{const id=selected;change('inspect');if(boards[id])study(id);else focus(id);}}>Inspect {label(selected)} ↗</button>
        {:else}
          <p>Choose a finish, then fit the parts. Try your build with the firmware running in this browser.</p>
        {/if}
      </div>
    {/if}
    <div id="inspect" hidden={mode!=='inspect'||failed}>
      <span class="kicker">Assembly / B</span><h2>Take it apart.</h2><p>Start with the bottom cap. Click a part to remove or refit it. Its screws move with it.</p>
      <div class="row tools"><button id="undo" disabled={!undo.length} onclick={()=>replay(undo,redo,'before')}>Undo</button><button id="redo" disabled={!redo.length} onclick={()=>replay(redo,undo,'after')}>Redo</button><button class="primary" id="restore" onclick={()=>operate(null)}>Reassemble</button></div>
      {#if selected}
        <div id="selection"><strong id="part-name">{label(selected)}</strong><p id="description">{description(selected)}</p>
          {#if selected==='sdCard'}
            {#if cardError}<p role="alert">{cardError}</p>{/if}
            {#if shelf && removed.has('sdCard')}
              <label>Card on bench<select id="card-picker" value={shelf.selected} onchange={e=>chooseCard(Number(e.currentTarget.value))}>
                {#each shelf.cards as item,i}<option value={i}>{cardName(item,i)}</option>{/each}
              </select></label>
              <form class="row" onsubmit={e=>{e.preventDefault();chooseCard(shelf.cards.length);}}>
                <label>Capacity (MiB)<input id="card-size" type="number" required min="1" max="3072" bind:value={capacity}></label>
                <button id="new-card">New card</button>
              </form>
            {:else if card}<p>{cardName(card,shelf.selected)} · inserted</p>{/if}
          {/if}
          <div class="row">
          {#if components[selected]?.[1]}<button id="toggle" onclick={()=>operate(selected)}>{verb(selected)}</button>{/if}
          {#if !boards[selected]}<button id="isolate" onclick={()=>{isolated=isolated?null:selected;hideShell=false;pose(['board','contacts'].includes(selected)?'top':selected==='cap'?'base':'hero');refresh();}}>{isolated?'In assembly':'Isolate'}</button>{/if}
          <button id="clear" onclick={()=>{focus(null);pose('hero');}}>Show all</button>
        </div></div>
      {/if}
      <div id="parts">{#each Object.keys(components) as id}<button data-id={id} data-out={String(removed.has(id))} aria-pressed={selected===id} onclick={()=>focus(id)}>{label(id)}<small>{id==='sdLid'?(removed.has(id)?'Open':'Closed'):removed.has(id)?'Out':components[id][1]?'Fitted':'Inspect'}</small></button>{/each}</div>
      <h3>Board studies</h3><p>Inspect the KiCad exports separately. Not all boards fit this enclosure.</p>
      <div id="boards">{#each Object.keys(boards) as id}<button data-id={id} aria-pressed={selected===id} onclick={()=>study(id)}>{label(id)}<small>Study ↗</small></button>{/each}</div>
    </div>
    <div id="build" hidden={mode!=='build'||failed}><BuildPanel /></div>
    <div id="scenarios" hidden={mode!=='scenarios'}><ScenariosPanel /></div>
    <figure bind:this={framebuffer} id="framebuffer" hidden={!displayAvailable || (mode!=='scenarios'&&selected!=='screen')}><figcaption>Native ink · 296 × 128 <button id="pixels">PNG ↓</button></figcaption></figure>
    <details id="finish" open hidden={failed}><summary>Finish · {colour}</summary>
      <div id="colours" class="row">{#each Object.entries(finishes) as [name,[a,b]]}<button title={name} aria-label={name} aria-pressed={colour===name} data-colour={name} style:background={`linear-gradient(125deg,${a} 50%,${b} 50%)`} onclick={()=>palette(name)}></button>{/each}</div>
      <div class="row" id="lights">{#each Object.entries({studio:'Studio',day:'Daylight',night:'Dark'}) as [key,name]}<button data-light={key} aria-pressed={light===key} onclick={()=>lighting(key)}>{name}</button>{/each}</div>
    </details>
    {#if mode==='build'&&!failed}
      <div class="purchase">
        <button class="primary" onclick={()=>change('device')}>Try this device ↗</button>
        <button onclick={()=>{previewed=false;interest.showModal();}}>Register interest</button>
      </div>
    {/if}
    <footer><a href="assets/models/omnipotent/assembly.glb" download>Assembly GLB ↓</a> · <a href="docs/cad/assembly/Workbench.FCStd" download>FreeCAD ↓</a><p>Reference hardware, not for fabrication. Fasteners, antenna, screen and cells are provisional.</p></footer>
  </aside>
  {#if mode==='device'}<DevicePanel {device} {displayOnly} {assembly} {power} {reason} retry={boot} card={mounted} {cardError} bind:target bind:expanded />{/if}
</main>
<dialog class="interest" bind:this={interest} aria-labelledby="interest-title" onclose={()=>interest.querySelector('form').reset()}>
  <h2 id="interest-title">Register interest</h2>
  <p>{colour} · {stack.map(id=>({head:'Computer',battery:'21700 cartridge',usb:'USB-C base'})[id]).join(' + ')}</p>
  <p>Preview only. Registration isn’t open yet. Nothing is sent or saved.</p>
  <form method="dialog" autocomplete="off" onsubmit={event=>{event.preventDefault();previewed=true;}}>
    <label>Email<input required type="email" placeholder="you@example.com" /></label>
    <div class="row"><button class="primary">Register interest</button><button type="button" onclick={()=>interest.close()}>Close</button></div>
    <p role="status">{previewed?'Preview complete. No registration was made.':''}</p>
  </form>
</dialog>
