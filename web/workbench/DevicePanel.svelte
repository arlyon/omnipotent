<script>
  import { onMount } from 'svelte';
  import { embed, observeRoute, panelRoute, traverse } from '../shared/device.ts';
  let {device, power, reason, retry, cardError, displayOnly, assembly, destination, target, expanded=$bindable()}=$props();
  const storage=$derived(power==='online'?device.storage(target):null);
  let route=$state(panelRoute());
  let note=$state('');
  let picker;
  let Library=$state.raw(null);
  let revision=$state(0);
  let resetting=$state(false);
  async function resetStorage(){
    const current=storage;
    if(!current || resetting)return;
    const volume=target?'the selected virtual microSD card':'the simulated device’s internal storage';
    if(!confirm(`Erase ${volume}? This removes installed collections, queued downloads, sources and the sharing identity from this volume in both Studio and Workbench. This cannot be undone.`))return;
    resetting=true;note='';
    try {await current.reset();if(current===storage)revision++;}
    catch(error){if(current===storage)note=error.message;}
    finally{resetting=false;}
  }
  let attempts=$state(0);
  onMount(()=>observeRoute(()=>route=panelRoute()));
  $effect(()=>{
    if(!storage) return;
    const current=storage;
    embed(current.request,current.central);
    let closed=false;
    import('../library/src/App.svelte').then(module=>{
      if(!closed) Library=module.default;
    }).catch(()=>{if(!closed) note='Library unavailable. Reload to retry.';});
    return ()=>{closed=true;Library=null;};
  });
  function reload(delta=0){
    if(power==='offline'){attempts++;return;}
    if(power==='error'){retry();return;}
    if(delta) traverse(delta);
    note='';revision++;
  }
  async function attach() {
    const current=storage;
    try {
      await current.attach(Array.from(picker.files));
      if(current!==storage) return;
      note=displayOnly?'':'Check Sources for verification, then choose a collection to install.';
      revision++;
    } catch(error) {note=error.message;}
    finally {picker.value='';}
  }
</script>
<section class="device-panel" aria-label="Virtual device" data-vaul-no-drag>
  <div class="device-tools" role="group" aria-label="Device browser">
    <button aria-label="Back" disabled={!route.back||power!=='online'} onclick={()=>reload(-1)}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M20 12H4m7-7-7 7 7 7"/></svg></button>
    <button aria-label="Forward" disabled={!route.forward||power!=='online'} onclick={()=>reload(1)}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 12h16m-7-7 7 7-7 7"/></svg></button>
    <button aria-label="Reload device" disabled={power==='starting'} onclick={()=>reload()}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M20 10a8 8 0 1 0 0 5m0-11v6h-6"/></svg></button>
    <div class="address" title="Simulated device address"><span class={{offline:power!=='online'}}></span><b>omnipotent.local</b><span>{route.path}</span></div>
    <button disabled={power!=='online'} aria-label="Open local registry" title="Open local registry" onclick={()=>picker.click()}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 19V5h7l2 3h9v3H7l-4 8h15l3-8"/></svg></button>
    <input bind:this={picker} hidden type="file" multiple aria-label="Signed index and object files" onchange={attach}>
    <button aria-label={expanded?'Show assembly':'Expand'} aria-pressed={expanded} onclick={()=>expanded=!expanded}><svg viewBox="0 0 24 24" aria-hidden="true"><path d={expanded?'M9 3v6H3m12-6v6h6M9 21v-6H3m12 6v-6h6':'M3 9V3h6m6 0h6v6M3 15v6h6m6 0h6v-6'}/></svg></button>
  </div>
  {#if power==='offline'}
    <div class="unreachable">
      <div>
        <svg width="80" height="64" viewBox="0 0 80 64" fill="none" aria-hidden="true">
          <g stroke="currentColor" stroke-width="2.5" stroke-linejoin="round" stroke-linecap="round">
            <rect x="5" y="12" width="45" height="45" rx="10" fill="var(--paper)"/>
            <path d="M12 12V4m4 18h23v19H16zM21 27l4 4m0-4-4 4m9-4 4 4m0-4-4 4m-9 5h13M23 49h9"/>
            <path d="M50 45h6q5 0 5-5V29m-6-10h12v10H55zM58 19v-5m6 5v-5"/>
          </g>
          <path stroke="var(--red)" stroke-width="3" d="M61 9V2m8 10 5-5m-21 5-5-5"/>
        </svg>
        {#if assembly}
          <h2>Device disconnected</h2>
          <p role="status">The board is off its power contacts. Assemble the device to start the firmware.</p>
          <button class="primary" onclick={()=>assembly.assemble(true)}>Turn on device</button>
        {:else}
          <h2>Device unreachable</h2>
          <p><strong>omnipotent.local</strong> has no power. Refit the mainboard under Inspect the hardware, or add a USB-C base to the computer.</p>
          <p role="status">{attempts?'Still offline. ':''}The library will reconnect when power returns.</p>
          <code>ERR_DEVICE_UNPOWERED</code>
          <button class="primary" onclick={()=>reload()}>Retry</button>
        {/if}
      </div>
    </div>
  {:else if power==='waiting'}
    <div class="unreachable" role="status"><div><h2>Device in use</h2><p role="status">Close the other Studio or Workbench device view. Your library will open here automatically.</p></div></div>
  {:else if power==='error'}
    <p role="alert">{reason} <button onclick={retry}>Retry</button></p>
  {:else if resetting}<p role="status">Resetting simulated storage…</p>
  {:else if !Library}<p>{note || 'Opening device storage…'}</p>
  {:else}
    {#if cardError}<p role="alert">{cardError}</p>{/if}
    {#if route.path.startsWith('/settings')}{@render destination?.()}{/if}
    {#if route.path==='/settings#storage'}
      <div class="media-choice"><span>{target?'Virtual microSD':'Simulated storage'}</span><button onclick={resetStorage}>Reset storage…</button></div>
    {/if}
    {#if note}<p role="status">{note}</p>{/if}
    <div id="device-scroll">
      {#key revision}<div id="app"><Library /></div>{/key}
    </div>
  {/if}
</section>
