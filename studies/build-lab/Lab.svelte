<script>
  import {onMount,tick} from 'svelte';
  import {MediaQuery} from 'svelte/reactivity';
  import {Drawer} from 'vaul-svelte';
  import {finishes} from '/js/bench-labels.mjs';
  import {items} from '../sections/catalogue.mjs';
  import {powerModules,bindModule} from '/js/module-tray.mjs';
  import {createEpaperSurface,displayAvailable} from '/js/epaper.mjs';
  import {screenStates} from '/js/state.mjs';
  import {studio} from './scene.mjs';
  import {fly} from 'svelte/transition';
  import {service,nextOperation} from './assembly.mjs';
  import {cardCount,estimate,initialCart,orderText,receipt,revise,writeCart} from './order.mjs';
  import {colourEngine} from '../sections/colour.mjs';
  import {applyType} from '../sections/type.mjs';
  import {syncTheme} from './theme.mjs';
  import {parts,faces} from './parts.mjs';
  import Studio from './Studio.svelte';
  import Table from './Table.svelte';
  import Showroom from './Showroom.svelte';

  const variants={A:'CAD studio',B:'Assembly table',C:'Showroom'};
  const names=Object.keys(finishes);
  const query=new URLSearchParams(location.search);
  const selectedItems=query.get('items')?.split(',')??[];
  const content=items.filter(item=>selectedItems.includes(item)).join(', ');
  const comparison=document.getElementById('lab').hasAttribute('data-comparison');
  const initial=comparison&&Object.hasOwn(variants,query.get('variant'))?query.get('variant'):'A';
  const config=new URLSearchParams(location.hash.slice(1));
  if(config.has('colour'))query.set('finish',config.get('colour'));
  if(config.has('stack')){
    const modules=config.get('stack').split(',');
    query.set('battery',modules.filter(id=>id==='battery').length);
    query.set('usb',modules.filter(id=>id==='usb').length);
  }
  const compact=new MediaQuery('(max-width: 800px)');
  // Lift the same running iframe above the drawing on phones. Reparenting
  // it would reset the simulated device and lose the current selection.
  function fitBrowser(node){
    $effect(()=>{
      if(compact.current){node.popover='manual';node.showPopover();}
      else if(node.popover){node.hidePopover();node.removeAttribute('popover');}
    });
  }
  const motion=new MediaQuery('(prefers-reduced-motion: no-preference)');
  const surface=displayAvailable?createEpaperSurface({state:'ready'}):null;
  const firstFinish=Object.hasOwn(finishes,query.get('finish'))?query.get('finish'):initial==='C'?'Marine':'Original';
  applyType(query);
  const colours=colourEngine(firstFinish);
  let s=$state({variant:initial,finish:firstFinish,count:1,usb:false,selected:null,hidden:[],isolate:false,macro:false,face:'ready',spread:initial==='B'?1:0,removed:[],canUndo:false,canRedo:false});
  let cart=$state.raw(initialCart(query));
  const assembly=service(s,()=>cart);
  const isStudio=$derived(s.variant==='A');
  const rows=$derived(receipt(cart));
  const total=$derived(estimate(cart));
  const selectedLine=$derived(rows.filter(row=>s.selected!=='sdCard'||!s.cardId||row.id===s.cardId).flatMap(row=>row.lines).find(line=>line.id===s.selected));
  const operation=$derived(nextOperation(s.selected,s.removed,cart));
  let view=$state.raw(null),host=$state(),review,failed=$state(''),dragging=$state(false),live=$state(false),notice=$state('');
  let deviceReady=$state(false),toastTimer,ghost,chosen=query.has('finish');
  const modules=$derived(powerModules.map(part=>({...part,qty:part.id==='battery'?s.count:Number(s.usb),full:part.id==='battery'?s.count===2:s.usb})));
  const selection=$derived(s.selected?parts[s.selected]:null);
  const dims=$derived(view&&selection?view.dimensions(s.selected):null);
  // The emulator models one computer. Extra purchases are spares, not active peripherals.
  const fitted=$derived(isStudio?Math.min(cart.battery,!cart.shell&&cart.large?2:1):s.count);
  const stack=$derived(['head',...Array(fitted).fill('battery'),...((isStudio?cart.usb:s.usb)?['usb']:[])]);
  const shareURL=$derived.by(()=>{
    const url=new URL(location.href);
    url.hash='';
    if(comparison)url.searchParams.set('variant',s.variant);
    else url.searchParams.delete('variant');
    url.searchParams.set('finish',s.finish);
    writeCart(url.searchParams,cart);
    return url.href;
  });
  const link=$derived(isStudio?shareURL:`${location.origin}/build/#colour=${s.finish}&stack=${stack.join(',')}`);
  const order=$derived(['Computer',s.count+` battery sled${s.count===1?'':'s'}`,...(s.usb?['USB-C base']:[])]);
  const inquiry=$derived(`mailto:alex@arlyon.dev?subject=Omnipotent%20order%20inquiry&body=${encodeURIComponent(`Hello Alex,\n\nCould you confirm pricing and availability for this build?\n${s.finish}\n${isStudio?`${content?`Content interests: ${content}\n`:''}${orderText(rows)}\nPreliminary estimate: $${total} USD`:order.join(' + ')}\n${link}`)}`);
  onMount(()=>{
    studio(surface,{pick,detach,pull,settled:assembly.settled}).then(result=>{view=result;colours.add(result);}).catch(error=>{console.error(error);failed='3D unavailable. Enable WebGL and reload.';});
  });
  $effect(()=>{if(host&&view)view.attach(host);});
  $effect(()=>{if(s.finish!==document.documentElement.dataset.finish)colours.finish(s.finish);});
  $effect(()=>{if(view)view.update({...$state.snapshot(s),...(isStudio?{cart,count:cart.battery,usb:!!cart.usb,live}:{} )});});
  $effect(()=>{surface?.setState(s.face);});
  $effect(()=>{history.replaceState(null,'',shareURL);});
  function changeOrder(id,qty,replacement){
    const next=revise(cart,id,qty,replacement);
    if(next===cart)return;
    if(!!next.battery!==!!cart.battery||!!(next.shell+next.large)!==!!(cart.shell+cart.large)||!!cardCount(next)!==!!cardCount(cart))assembly.reset();
    cart=next;s.cardId=null;
    s.selected=null;s.macro=false;s.isolate=false;s.hidden=[];
  }
  function pull(id){
    const operation=nextOperation(id,s.removed,cart);
    if(!operation)return;
    live=false;
    assembly.change(id);
  }
  function announce(text){notice=text;clearTimeout(toastTimer);toastTimer=setTimeout(()=>notice='',2100);}
  function cycle(by){
    const keys=Object.keys(variants);
    assembly.reset();
    s.variant=keys[(keys.indexOf(s.variant)+by+keys.length)%keys.length];
    if(!chosen)s.finish=s.variant==='C'?'Marine':'Original';
    reset();document.querySelector('.page').scrollTop=0;
  }
  function keys(e){
    if(live&&isStudio&&e.key==='Escape'){live=false;return;}
    if(live||review?.open||e.defaultPrevented||e.altKey||e.ctrlKey||e.metaKey)return;
    if(e.key==='Escape'){if(s.macro)pick('exit');else reset();return;}
    if(e.target.closest('input,select,textarea,[contenteditable],canvas,iframe'))return;
    if(comparison&&(e.key==='ArrowLeft'||e.key==='ArrowRight')){e.preventDefault();cycle(e.key==='ArrowLeft'?-1:1);}
  }
  function reset(){
    s.selected=null;s.isolate=false;s.macro=false;s.hidden=[];s.spread=s.variant==='B'||s.count!==1||s.usb?1:0;notice='';view?.pose('hero');
  }
  function pick(id){
    if(s.movingPart)return;
    if(id==='exit'){s.macro=false;return;}
    if(!id){reset();return;}
    s.hidden=s.hidden.filter(k=>k!==id);
    if(id==='extra'&&!isStudio&&s.count<2)return;
    live=false;
    s.selected=id;s.isolate=false;s.macro=id==='screen';
    if(isStudio)return;
    if(!s.macro && !['antenna','cap','shell','jack','coax'].includes(id))s.spread=1;
    if(s.variant==='C'&&!s.macro)s.spread=1;
    if(s.macro&&compact.current)host.scrollIntoView({block:'center',behavior:motion.current?'smooth':'instant'});
  }
  function finish(name){
    chosen=true;s.finish=name;
    if(motion.current && s.variant==='C' && !s.macro)host.animate([{transform:'translateX(4%)',opacity:.65},{transform:'none',opacity:1}],{duration:340,easing:'ease-out'});
  }
  function adjust(id,delta){
    if(isStudio){changeOrder(id,cart[id]+delta);return;}
    const before=s.count;
    if(id==='battery')s.count=Math.max(s.usb?0:1,Math.min(2,s.count+delta));
    else if(delta===1||s.count)s.usb=delta===1;
    if(id==='battery'&&before===s.count)return;
    s.macro=s.isolate=false;s.selected=null;s.hidden=[];
    s.spread=s.variant==='B'||s.usb||s.count!==1?1:0;
    announce(`${id==='usb'?'USB-C base':'Battery sled'} ${delta>0?'added':'removed'}`);
  }
  function detach(id){
    if(s.count+Number(s.usb)===1){announce('Keep one power source fitted');return;}
    adjust(id==='power'?'usb':'battery',-1);
  }
  function dragPart(button,id){
    bindModule(button,{
      begin(){return !button.disabled&&!dragging;},
      move(e,first){
        if(first){
          dragging=true;ghost=button.querySelector('.illustration, img').cloneNode(true);ghost.setAttribute('class','flying');document.body.append(ghost);
        }
        const over=!!document.elementFromPoint(e.clientX,e.clientY)?.closest('.viewport');
        ghost.style.left=`${e.clientX}px`;ghost.style.top=`${e.clientY}px`;ghost.classList.toggle('over',over);
      },
      end(tap,e){
        const fit=!e||e.type==='pointerup'&&(tap||!!document.elementFromPoint(e.clientX,e.clientY)?.closest('.viewport'));
        ghost?.remove();dragging=false;if(fit)adjust(id,1);
      }
    });
  }
  function thumb(canvas,id){
    if(!surface)return;
    const frame=createEpaperSurface({canvas,state:id});
    return ()=>frame.dispose();
  }
  let draft=$state('');
  function editTitle(event){
    draft=event.currentTarget.value;
    if(surface)surface.setContent({...screenStates[s.face],title:draft});
  }
  async function showFace(id){
    draft='';s.face=id;pick('screen');await tick();surface?.setState(id);
  }
  function embed(event){
    const doc=event.currentTarget.contentDocument;
    if(!doc?.getElementById('workbench'))return;
    doc.documentElement.dataset.embed='d';
    syncTheme(doc);
    const css=doc.createElement('link');css.rel='stylesheet';css.href='/studies/sections/device/embed.css';doc.head.append(css);
    const check=()=>{
      if(doc.querySelector('#app, .unreachable, .device-panel [role=alert]')){deviceReady=true;observer.disconnect();}
    };
    const observer=new MutationObserver(check);
    observer.observe(doc.body,{subtree:true,childList:true});check();
  }
  const actions={pick,reset,adjust,finish,dragPart,revise:changeOrder,service:assembly,pose:name=>view?.pose(name),zoom:n=>view?.zoom(n),review:()=>review.showModal()};
</script>
<svelte:window onkeydown={keys}/>
{#snippet swatches()}
  <div class="swatches" role="group" aria-label="Housing finish">
    {#each names as name}
      <button aria-label={name} title={name} aria-pressed={s.finish===name} onclick={()=>finish(name)} style:--a={finishes[name][0]} style:--b={finishes[name][1]}></button>
    {/each}
  </div>
{/snippet}
{#snippet film()}
  <div class="film" role="group" aria-label="E-paper previews">
    {#each Object.entries(faces) as [id,name]}
      <button aria-pressed={s.face===id} onclick={()=>showFace(id)}><canvas {@attach canvas=>thumb(canvas,id)}></canvas><span>{name}</span></button>
    {/each}
  </div>
{/snippet}
{#snippet tray()}
  <div class="tray">
    {#each modules as part (part.id)}
      <div class="item">
        <button class="module" {@attach button=>dragPart(button,part.id)} disabled={part.full} aria-label={`Fit ${part.name}`}><img src={part.image} alt="" draggable="false"><span>{part.name}<small>{part.detail}</small></span></button>
        <div class="quantity">
          <button disabled={!part.qty||s.count+Number(s.usb)===1} aria-label={`Remove ${part.name}`} onclick={()=>adjust(part.id,-1)}>−</button>
          <output aria-label={part.name}>{part.qty}</output>
          <button disabled={part.full} aria-label={`Add ${part.name}`} onclick={()=>adjust(part.id,1)}>+</button>
        </div>
      </div>
    {/each}
  </div>
{/snippet}
{#snippet inspector()}
  {#if selection}
    {#key s.selected}
      <div class="inspector">
        <div class="line"><span class="caption">{s.removed.includes(s.selected)?(s.selected==='sdLid'?'Open':'Removed'):'Component'}</span><button class="quiet" aria-label="Clear selection" onclick={()=>{s.selected=null;s.isolate=false;}}>×</button></div>
        <h2>{selection[0]}{#if isStudio&&selectedLine} <span>${selectedLine.unit}</span>{/if}</h2><p>{selection[1]}</p>
        {#if dims}<dl class="sizes">{#each ['Width','Height','Depth'] as label,i}<div><dt>{label}</dt><dd>{dims[i]} mm</dd></div>{/each}</dl>{/if}
        {#if isStudio&&operation}<button class="operate" disabled={!!s.movingPart} onclick={()=>assembly.change(operation.id)}>{#if s.movingPart}{parts[s.movingPart][0]}…{:else}{operation.label}{operation.steps.length>1?` · ${operation.steps.length} steps`:''} →{/if}</button>{/if}
        <div class="tools"><button disabled={!!s.movingPart} onclick={()=>s.isolate=!s.isolate} aria-pressed={s.isolate}>{s.isolate?'Show assembly':'Isolate'}</button>
        {#if s.selected==='screen'}<button onclick={()=>pick('screen')}>Zoom in</button>{:else}<button onclick={()=>{s.hidden=[...s.hidden,s.selected];s.selected=null;s.isolate=false;}}>Hide part</button>{/if}</div>
      </div>
    {/key}
  {:else if s.hidden.length}
    <button class="text-action" onclick={()=>s.hidden=[]}>Show hidden parts ({s.hidden.length})</button>
  {/if}
{/snippet}
{#snippet editing()}
  <div class="editing"><label>Display title {#key s.face}<input maxlength="12" value={draft||screenStates[s.face].title} oninput={editTitle}>{/key}</label><button onclick={()=>view?.flash()}>↻ Refresh ink</button></div>
{/snippet}
{#snippet browser()}
  <div class="browser-body">
    {#if !deviceReady}
      <div class="boot" role="status"><span>omnipotent.local</span><span>Turning on…</span></div>
    {/if}
    <iframe title="Live device library" data-vaul-no-drag data-view="d" class={{ready:deviceReady}} onload={embed} src={`/build/device/#mode=device&colour=${s.finish}&stack=${stack.join(',')}${isStudio&&!cardCount(cart)?'&out=sdCard':''}`}></iframe>
  </div>
{/snippet}
{#snippet viewport()}
  <div class={{viewport:true,dragging,macro:s.macro}} bind:this={host}>
    {#if !view}<img class="poster" src="/assets/images/model-ready.webp" alt="Omnipotent"><span class="loading">{failed||'Opening assembly…'}</span>{/if}
    {#if isStudio&&!s.macro}
      <button class="signal" data-anchor="antenna" aria-label="Try the live interface" title="Try the live interface" aria-expanded={live} onclick={()=>{if(!live){deviceReady=false;s.selected=null;s.isolate=false;}live=!live;}}>
        <svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" aria-hidden="true"><path d="M2.1 8.1a15 15 0 0 1 19.8 0M5.4 11.7a10 10 0 0 1 13.2 0M8.7 15.3a5 5 0 0 1 6.6 0"/><circle cx="12" cy="19" r="1.45" fill="currentColor" stroke="none"/></svg>
      </button>
      {#if live}
        <section class="demo studio-live" use:fitBrowser aria-label="Live firmware browser" transition:fly={{x:80,duration:motion.current?240:0}}>
          <div class="intro"><h2>Try Omnipotent live</h2><button aria-label="Close demo" onclick={()=>live=false}>Close ×</button>
            <p>The library you’ll use over Wi-Fi. Downloads stay in this browser and are shared with Workbench.</p></div>
          {@render browser()}
        </section>
      {:else if selection}
        <svg class="connector" aria-hidden="true"><path/><circle r="4"/></svg>
        <section class="part-card" aria-label="Component inspector" transition:fly={{x:65,duration:motion.current?210:0}}>{@render inspector()}</section>
      {/if}
    {/if}
    {#if view&&!s.isolate&&!s.macro}
      {#if s.variant==='B'}
        {#each ['antenna','screen','cap','board','sled','extra','power'] as id}
          <button class={{leader:true,left:['screen','cap','antenna'].includes(id)}} data-anchor={id} hidden aria-pressed={s.selected===id} onclick={()=>pick(id)}><span>{parts[id][0]}</span></button>
        {/each}
      {:else if s.variant==='C'}
        <button class="spot" data-anchor="screen" hidden onclick={()=>pick('screen')} aria-label="Zoom into e-paper">+</button>
      {/if}
    {/if}
    {#if dragging}<div class="drop">Release to fit</div>{/if}
    {#if notice}<div class="toast" role="status">{notice}</div>{/if}
  </div>
{/snippet}
<div class={{page:true,reading:s.macro,connected:live}} data-study={s.variant}>
  <header>
    <a class="brand" href="/"><svg viewBox="0 0 32 32" aria-hidden="true"><path d="M4 25V7h6v12h5V7h6v12h5V7h2v18H4Z"/></svg>Omnipotent</a>
    {@render swatches()}
    {#if isStudio}
      <button class="buy checkout" onclick={actions.review}>Checkout · ${total} →</button>
    {:else}
    <Drawer.Root bind:open={live} onOpenChange={open=>{if(open)deviceReady=false;}} direction={compact.current?'bottom':'right'} autoFocus>
      <Drawer.Trigger class="try">Try it live ↗</Drawer.Trigger>
      <Drawer.Portal>
        <Drawer.Overlay class="veil"/>
        <Drawer.Content class="demo">
          <div class="intro"><Drawer.Title>Try Omnipotent live</Drawer.Title><Drawer.Close aria-label="Close demo">Close ×</Drawer.Close>
          <Drawer.Description>This is the library you’ll use over Wi-Fi. Downloads stay in this browser and are shared with Workbench.</Drawer.Description></div>
          {@render browser()}
        </Drawer.Content>
      </Drawer.Portal>
    </Drawer.Root>
    {/if}
  </header>
  {#if isStudio}
    <Studio {s} {actions} {viewport} {cart} {rows} {film} {editing} {total}/>
  {:else if s.macro}
    <main class="reader">
      <div class="line"><button class="return" onclick={()=>pick('exit')}>← Back to device</button><span>296 × 128 · E-paper</span></div>
      {@render viewport()}
      {@render editing()}
      {@render film()}
    </main>

  {:else if s.variant==='B'}
    <Table {s} {actions} {viewport} {tray} {film} {inspector}/>
  {:else}
    <Showroom {s} {actions} {viewport} {tray} {film} {inspector}/>
  {/if}
  {#if !isStudio}<div class="switcher" role="group" aria-label="Compare design studies">
    <button aria-label="Previous design" onclick={()=>cycle(-1)}>←</button>
    <span>{s.variant} / {variants[s.variant]}</span>
    <button aria-label="Next design" onclick={()=>cycle(1)}>→</button>
  </div>{/if}
  <dialog bind:this={review} aria-label="Review build">
    <div class="line"><h2>Your build<span>.</span></h2><button onclick={()=>review.close()}>Edit ×</button></div>
    <div class="receipt">
      {#if isStudio}
        <p>Finish <b>{s.finish}</b></p>
        {#if content}<p>Content interests <b>{content}</b></p>{/if}
        {#each rows as row}
          <p>{row.label} × {row.qty}<b>${row.amount}</b></p>
          {#if row.lines.length>1}{#each row.lines as line}<div class="subtotal">{line.name} × {row.qty}<span>${line.amount}</span></div>{/each}{/if}
        {/each}
        <p>Preliminary estimate<b>${total} USD</b></p>
      {:else}
        <p>Computer · {s.finish}<b>1</b></p>{#if s.count}<p>Battery sled<b>{s.count}</b></p>{/if}{#if s.usb}<p>USB-C base<b>1</b></p>{/if}
      {/if}
    </div>
    {#if !isStudio&&s.count>1}<p>Two sleds require a longer enclosure.</p>{/if}
    <a class="buy" href={inquiry}>Email order inquiry ↗</a>
  </dialog>
</div>
