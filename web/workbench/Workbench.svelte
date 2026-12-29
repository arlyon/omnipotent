<script>
  import {onMount,tick} from 'svelte';
  import {MediaQuery} from 'svelte/reactivity';
  import {Drawer} from 'vaul-svelte';
  import BuildPanel from './BuildPanel.svelte';
  import ScenariosPanel from './ScenariosPanel.svelte';
  import DevicePanel from './DevicePanel.svelte';
  import {startDevice,embedded} from './device.mjs';
  import {loadShelf,saveShelf,cardName} from './cards.mjs';
  import {liveInk} from './live-ink.mjs';
  import {createEpaperSurface,displayAvailable} from '../../js/epaper.mjs';
  import {benchView} from '../../js/bench-view.mjs';
  import {components,boards,blocker,togglePart} from '../../js/bench-state.mjs';
  import {label,finishes,description} from '../../js/bench-labels.mjs';
  import {stackBuilder,moduleNames} from '../../js/stack.mjs';
  import {scenarios} from '../../js/scenarios.mjs';

  import {applyFinish, preferredFinish, field} from '../../js/finish.mjs';
  const displayOnly=embedded && window.frameElement?.dataset.view==='d';
  const assembly=displayOnly ? window.frameElement?.machine : null;
  let contacts=$state.raw(assembly?.state), unwatch;
  document.documentElement.dataset.storage='persistent';
  const recipient='alex@arlyon.dev';
  const query=new URLSearchParams(location.hash.slice(1));
  const undo=$state([]),redo=$state([]);
  let mode=$state('build'),removed=$state.raw(new Set()),selected=$state(null),isolated=$state(null);
  let stack=$state.raw(['head','battery']),hideShell=$state(false),expanded=$state(false);
  const initialFinish=preferredFinish(query.get('colour'));
  let light=$state('studio'),colour=$state(initialFinish),message=$state('Loading your device…');
  const mobile=new MediaQuery('(max-width: 820px)');
  let review,inspection,scenarioPanel;
  let showingDevice=$state(embedded);
  const summary=$derived(stack.map(id=>moduleNames[id]).join(' + '));
  const buildLink=$derived(`${location.href.split('#')[0]}#${new URLSearchParams({colour,stack:stack.join(',')})}`);
  const inquiry=$derived(`mailto:${recipient}?subject=${encodeURIComponent('Omnipotent order inquiry')}&body=${encodeURIComponent(`Hello Alex,\n\nCould you confirm pricing and availability for this Omnipotent build?\n\nFinish: ${colour}\nModules: ${summary}\n${buildLink}\n\nThanks!`)}`);
  function setDeviceOpen(open){
    showingDevice=open;
    if(open)ui?.pause();
    preview=!open && mode==='scenarios';
    updateInk();
    if(preview)ui?.preview();
  }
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
  function updateInk(){live?.sync(power,stack.includes('usb'),showingDevice,displayConnected,preview,contacts?.online);}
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
        const handedOff=power==='waiting' && status==='online';
        power=status;reason=error;
        if(handedOff){
          shelf=loadShelf();
          if(shelf && !query.has('out')){
            const parts=new Set(removed);
            if(shelf.inserted)parts.delete('sdCard');else parts.add('sdCard');
            removed=parts;
          }
        }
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
    const layers=mode==='build'?builder.show(stack):null;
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
    refresh();if(id) reveal(inspection);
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
      if(!id)return;
      change('inspect');
      if(boards[id])study(id);else focus(id);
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
    message='Board study · drag to inspect both sides';reveal(inspection);
  }
  async function reveal(panel){
    await tick();panel.scrollIntoView({block:'start'});
  }
  function change(name){
    if(mode==='scenarios')ui?.pause();
    request++;mode=name;selected=isolated=null;hideShell=false;
    // Keep the last e-paper frame on the assembly during teardown.
    if(name==='scenarios'){preview=true;ui?.preview();}
    if(name==='build')preview=false;
    updateInk();
    pose(name==='scenarios'?'front':'hero');refresh();
    message=!ui?'Display unavailable. The model remains interactive.':name==='build'?'Drag to rotate · select a part to inspect':!powered?'Ink retained · restore power to reconnect':!displayConnected?'Computer powered · display disconnected · ink retained':name==='scenarios'?'Edit a frame or play the timeline':'Select a part to remove or refit';
  }
  function explore(panel){
    if(mode!==panel.id)change(panel.id);
    reveal(panel);
  }
  async function configure(value){
    const token=++request;
    if(value.includes('usb')){try{await view?.boards();}catch{message='Could not load USB base. Try again.';return;}}
    if(token!==request)return;
    if(mode!=='build')change('build');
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
    const initial=query.get('mode');
    change(initial==='inspect'||initial==='scenarios'?initial:'build');
    if(mode!=='build')reveal(mode==='inspect'?inspection:scenarioPanel);
    if(initial==='device'&&!embedded)setDeviceOpen(true);
    palette(colour);
    if(['day','night'].includes(query.get('light')))lighting(query.get('light'));
    const part=query.get('part');
    if(mode==='inspect'&&Object.hasOwn(boards,part))await study(part);
    else if(mode==='inspect'&&Object.hasOwn(components,part))focus(part);
    if(['front','back','base','top','hero','dock'].includes(query.get('view')))pose(query.get('view'));
  }
  onMount(()=>{
    start().catch(error=>{console.error(error);fallback();});
    // A suspended page in the back/forward cache must not keep the device lock.
    function leave(){device?.stop();device=null;power='offline';mounted='';target=0;}
    function restore(event){if(event.persisted)syncPower();}
    window.addEventListener('pagehide',leave);
    window.addEventListener('pageshow',restore);
    return ()=>{window.removeEventListener('pagehide',leave);window.removeEventListener('pageshow',restore);unwatch?.();live?.dispose();device?.stop();};
  });
</script>
<svelte:window onkeydown={e=>{if(e.key==='Escape'&&!showingDevice)document.body.classList.remove('focus');}}/>
{#snippet destination()}
  <label class="media-choice">Download to
    <select bind:value={target}>
      <option value={0}>Internal · 3 GiB</option>
      <option value={1} disabled={!mounted}>{mounted?`microSD · ${mounted}`:'microSD · empty'}</option>
    </select>
  </label>
{/snippet}
{#snippet gui()}
  <DevicePanel {device} {displayOnly} {assembly} {power} {reason} retry={boot} {cardError} {target} destination={embedded&&!displayOnly?destination:undefined} bind:expanded />
{/snippet}
<header>
  <a class="wordmark" href={field?'index.html?variant=field':'index.html'}>omnipotent<span class="wordmark-dot">.</span></a>
  <div class="row"><button id="share" disabled={!ready} onclick={share}>Copy view</button><button id="capture" disabled={!ready} onclick={()=>view.capture()}>Save PNG ↓</button></div>
</header>
<main>
  <section class="stage" aria-label="3D assembly">
    <div class="stamp"><span class="kicker">Omnipotent / Workbench</span>
      <h1 id="title">{selected?label(selected):mode==='build'?colour:mode==='scenarios'?'E-paper':'Omnipotent'}</h1>
      <span id="power-state" role="status" data-state={power}>{({online:'Online',offline:'Offline · No power',starting:'Starting…',waiting:'In use in another view',error:'Device unavailable'})[power]}</span>
    </div>
    <div class="zoom" hidden={!ready}>
      <button id="plus" aria-label="Zoom in" onclick={()=>view.zoom(1.25)}>+</button><button id="minus" aria-label="Zoom out" onclick={()=>view.zoom(.8)}>−</button>
      <button id="reset" aria-label="Reset view" onclick={()=>{pose(mode==='scenarios'?'front':'hero');if(mode==='inspect')focus(null);}}>↺</button>
      <button id="full" aria-label="Toggle focus view" onclick={()=>document.body.classList.toggle('focus')}>⛶</button>
    </div>
    <div bind:this={scene} id="scene" role="group" aria-label="Drag or use arrow keys to orbit. Click a part to remove it. Home resets the view."><img id="preview" hidden={ready} src="assets/images/model-poster.webp" alt="Computer, keyed cartridge, cap and screws"></div>
    <div class="foot"><p id="message" role="status">{message}</p>
      {#if mode!=='build'}<button class="back" onclick={()=>{change('build');aside.scrollTop=0;}}>← Your build</button>{/if}
      <div class="row" id="views" hidden={!ready}>{#each ['front','back','base','top'] as name}<button data-view={name} onclick={()=>pose(name)}>{name[0].toUpperCase()+name.slice(1)}</button>{/each}
        <button id="preview-display" hidden={!displayAvailable||mode==='scenarios'} onclick={()=>explore(scenarioPanel)}>E-paper ↗</button>
        <button id="inside" hidden={mode!=='inspect'||!!isolated} aria-pressed={hideShell} onclick={()=>{hideShell=!hideShell;selected=null;refresh();}}>{hideShell?'Show':'Hide'} shell</button>
      </div>
    </div>
  </section>
  <aside bind:this={aside} inert={!ready&&!failed}>
    <h2>Build yours<span>.</span></h2>
    <div id="finish" hidden={failed}>
      <h3>Finish <span>{colour}</span></h3>
      <div id="colours" class="row">{#each Object.entries(finishes) as [name,[a,b]]}<button title={name} aria-label={name} aria-pressed={colour===name} data-colour={name} style:background={`linear-gradient(125deg,${a} 50%,${b} 50%)`} onclick={()=>palette(name)}></button>{/each}</div>
      <div class="row" id="lights">{#each Object.entries({studio:'Studio',day:'Daylight',night:'Dark'}) as [key,name]}<button data-light={key} aria-pressed={light===key} onclick={()=>lighting(key)}>{name}</button>{/each}</div>
    </div>
    <div id="build" hidden={failed}><BuildPanel /></div>
    {#if stack.includes('usb')}<p class="notice">The USB-C base supplies power only. It does not charge batteries. Do not connect it to cells.</p>{/if}
    <div class="row explore" hidden={failed}>
      <button id="inspect-hardware" onclick={()=>explore(inspection)}>Inspect hardware ↗</button>
      <button id="edit-display" hidden={!displayAvailable} onclick={()=>explore(scenarioPanel)}>Try screen layouts ↗</button>
    </div>
    <section id="inspect" bind:this={inspection} hidden={mode!=='inspect'||failed}>
      <h3>Inside Omnipotent</h3>
      <p>Start with the bottom cap. Removing parts from the reference assembly won’t change your order.</p>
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
            {#if !embedded}{@render destination()}{/if}
          {/if}
          <div class="row">
          {#if components[selected]?.[1]}<button id="toggle" onclick={()=>operate(selected)}>{verb(selected)}</button>{/if}
          {#if !boards[selected]}<button id="isolate" onclick={()=>{isolated=isolated?null:selected;hideShell=false;pose(['board','contacts'].includes(selected)?'top':selected==='cap'?'base':'hero');refresh();}}>{isolated?'In assembly':'Isolate'}</button>{/if}
          <button id="clear" onclick={()=>{focus(null);pose('hero');}}>Show all</button>
        </div></div>
      {/if}
      <div id="parts">{#each Object.keys(components) as id}<button data-id={id} data-out={String(removed.has(id))} aria-pressed={selected===id} onclick={()=>focus(id)}>{label(id)}<small>{id==='sdLid'?(removed.has(id)?'Open':'Closed'):removed.has(id)?'Out':components[id][1]?'Fitted':'Inspect'}</small></button>{/each}</div>
      <h3>Explore the boards</h3>
      <div id="boards">{#each Object.keys(boards) as id}<button data-id={id} aria-pressed={selected===id} onclick={()=>study(id)}>{label(id)}<small>Study ↗</small></button>{/each}</div>
    </section>
    <section id="scenarios" bind:this={scenarioPanel} hidden={mode!=='scenarios'||!displayAvailable||failed}>
      <h3>Preview the e-paper display</h3>
      <ScenariosPanel />
    </section>
    <figure bind:this={framebuffer} id="framebuffer" hidden={!displayAvailable || (mode!=='scenarios'&&selected!=='screen')}><figcaption>Native ink · 296 × 128 <button id="pixels">PNG ↓</button></figcaption></figure>
    {#if failed}<a href="docs/cad/assembly/Workbench.FCStd" download>Download the FreeCAD study</a>{/if}
    {#if !failed}
      <div class="purchase">
        {#if !embedded}
          <Drawer.Root open={showingDevice} onOpenChange={setDeviceOpen} direction={mobile.current?'bottom':'right'} autoFocus onAnimationEnd={open=>{if(!open&&!showingDevice)expanded=false;}}>
            <Drawer.Trigger id="try-device">Try the live interface ↗</Drawer.Trigger>
            <Drawer.Portal>
              <Drawer.Overlay class="drawer-overlay" />
              <Drawer.Content class={expanded?'drawer expanded':'drawer'} data-slot="drawer-content">
                <div class="drawer-bar">
                  <div class="drawer-grip" aria-hidden="true"></div>
                  <Drawer.Title>Try Omnipotent live</Drawer.Title>
                  <Drawer.Close id="close-device" aria-label="Close live interface">Close ×</Drawer.Close>
                  <Drawer.Description>This is the library you’ll see when you connect to Omnipotent over Wi-Fi. The firmware runs here in your browser. Try a search or browse collections.</Drawer.Description>
                </div>
                {@render gui()}
              </Drawer.Content>
            </Drawer.Portal>
          </Drawer.Root>
        {/if}
        <button class="primary" aria-haspopup="dialog" onclick={()=>review.showModal()}>Review build</button>
      </div>
    {/if}
  </aside>
  {#if embedded}
    {@render gui()}
  {/if}
</main>
<dialog class="review" bind:this={review} aria-labelledby="review-title">
  <h2 id="review-title">Your build</h2>
  <p>{colour} · {summary}</p>
  <p>Request pricing and availability. Your email app will open with a link to this build. No order is placed.</p>
  <p>{recipient}</p>
  <div class="row"><a class="primary" href={inquiry}>Email order inquiry ↗</a><button onclick={()=>review.close()}>Edit build</button></div>
</dialog>
