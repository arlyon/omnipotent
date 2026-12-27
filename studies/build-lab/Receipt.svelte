<script>
  import {cards,products} from './order.mjs';
  import {Drawer} from 'vaul-svelte';
  let {s,cart,rows,actions,total}=$props();
  let card=$state('sd128');
  const lastCard=$derived(rows.filter(row=>row.size).at(-1));
  const labour=$derived(rows.find(row=>row.id==='labour')?.amount??0);
  const included=['Data','Protocol','Firmware','Software','CAD designs & drawings','Documentation'];
  let track=$state(),height=$state(0),level=$state(1);
  const handle=48;
  const peek=$derived(Math.round(handle+(height-handle)*2/3));
  const snaps=$derived([`${handle}px`,`${peek}px`,1]);
  const drawerHeight=$derived([handle,peek,height][level]);
  let lastWheel=0,lastDirection=0;
  function step(direction){level=Math.max(0,Math.min(2,level+direction));}
  function wheel(e){
    if(e.ctrlKey||e.metaKey||!e.deltaY)return;
    e.preventDefault();e.stopPropagation();
    const direction=-Math.sign(e.deltaY);
    // A precision trackpad sends a burst of momentum events for one gesture.
    if(direction!==lastDirection||e.timeStamp-lastWheel>160)step(direction);
    lastWheel=e.timeStamp;lastDirection=direction;
  }
  function arrow(e,direction){
    // Vaul ignores programmatic snaps during pointer release. Wait until
    // that release has settled, including after a touch swipe suppresses click.
    if(e.type==='click'){
      if(e.detail===0)step(direction);
    }else if(e.isPrimary&&e.button===0)requestAnimationFrame(()=>step(direction));
  }
  function key(e){
    const direction={ArrowUp:1,ArrowDown:-1,Home:-2,End:2,Escape:-2}[e.key];
    if(!direction)return;
    e.preventDefault();e.stopPropagation();step(direction);
  }
  const money=value=>`$${value.toFixed(2)}`;
  const offers=$derived([
    ['battery','sled','Sled'],['usb','base','USB-C'],['shell','shell','Standard'],['large','shell','Large'],['board','board','Board'],[card,'sd','Card']
  ].map(([id,image,label])=>({...products.find(p=>p.id===id),image,label})));
  function visibility(id){
    s.hidden=s.hidden.includes(id)?s.hidden.filter(key=>key!==id):[...s.hidden,id];
    if(s.selected===id){s.selected=null;s.isolate=false;}
  }
</script>
{#snippet capacity(id,choose)}
  <select aria-label={id?`Size of ${id} card`:'New card size'} onchange={e=>choose(e.currentTarget.value)}>
    {#each cards as option}<option value={option.id} selected={option.id===(id||card)}>{option.size}</option>{/each}
  </select>
{/snippet}
<aside class="tree" aria-label="Build receipt">
  <div class="bom" style:--drawer={`${drawerHeight}px`}>
    <div class="line receipt-head"><h1>Your build</h1><span>{s.finish}</span></div>
    {#each rows as row (row.id)}
      <section class="purchase-group" data-sku={row.id}>
        <div class="group-head">
          {#if row.size}
            <div class="card-size">
              <button aria-pressed={s.selected==='sdCard'&&s.cardId===row.id} onclick={()=>{s.cardId=row.id;actions.pick('sdCard');}}>microSD</button>
              {@render capacity(row.id,id=>actions.revise(row.id,row.qty,id))}
            </div>
          {:else}<h2>{row.name}</h2>{/if}
          <div class="quantity">
            <button disabled={row.qty===row.minimum} aria-label={`Decrease ${row.label}`} onclick={()=>actions.revise(row.id,row.qty-1)}>−</button>
            <output aria-label={`${row.label} quantity`}>{row.qty}</output>
            <button aria-label={`Increase ${row.label}`} onclick={()=>actions.revise(row.id,row.qty+1)}>+</button>
          </div>
          {#if !row.minimum}
            <button class="delete" aria-label={`Delete ${row.label}`} onclick={()=>actions.revise(row.id,0)}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 6h18M9 6V3h6v3M5 6l1 15h12l1-15M10 10v7m4-7v7"/></svg></button>
          {:else}<span></span>{/if}
          <strong>{money(row.amount)}</strong>
        </div>
        {#if row.id==='labour'&&row.qty>1}<small>{money(row.unit)} per assembly</small>
        {:else if !row.size&&row.id!=='labour'}
          {#each row.lines as line}
            <div class={{node:true,chosen:s.selected===line.id,invisible:s.hidden.includes(line.id)}}>
              <button aria-label={line.name} onclick={()=>actions.pick(line.id)} aria-pressed={s.selected===line.id}>
                {line.name}{#if s.removed.includes(line.id)}<small>{line.id==='sdLid'?'Open':'Out'}</small>{/if}
              </button>
              <button aria-label={`${s.hidden.includes(line.id)?'Show':'Hide'} ${line.name}`} onclick={()=>visibility(line.id)}>
                <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" aria-hidden="true"><path d="M1 10Q10 -2 19 10Q10 22 1 10Z"/><circle cx="10" cy="10" r="3"/>{#if s.hidden.includes(line.id)}<path d="M2 2L18 18"/>{/if}</svg>
              </button>
              <span class="amount">{#if row.qty>1}<small>{row.qty} × ${line.unit}</small>{/if} {money(line.amount)}</span>
            </div>
          {/each}
        {/if}
        {#if row.id==='large'}<small>Two-sled enclosure · concept preview</small>{/if}
        {#if row===(lastCard??rows.find(item=>item.id==='board'))}<label class="new-card">Next card {@render capacity(null,id=>card=id)}</label>{/if}
      </section>
    {/each}
    {#if !cart.labour}<button class="add-service" onclick={()=>actions.revise('labour',1)}>+ Add assembly & testing</button>{/if}
    <dl class="charges included">
      {#each included as name}<div><dt>{name}</dt><dd>FREE</dd></div>{/each}
    </dl>
    <dl class="charges">
      <div><dt>Parts</dt><dd>{money(total-labour)}</dd></div>
      <div><dt>Labour</dt><dd>{money(labour)}</dd></div>
      <div><dt>VAT</dt><dd>TBD</dd></div>
    </dl>
    <div class="line total"><span>Estimated total <small>USD</small></span><strong aria-live="polite">{money(total)}</strong></div>
  </div>
  <div class="drawer-track" bind:this={track} bind:clientHeight={height}>
    {#if track&&height}
      {#key height}
        <Drawer.Root open modal={false} dismissible={false} container={track} direction="bottom" handleOnly
          snapPoints={snaps} bind:activeSnapPoint={()=>snaps[level],value=>{const index=snaps.indexOf(value);if(index>=0)level=index;}}>
          <Drawer.Content class="additions" data-level={level} trapFocus={false} escapeKeydownBehavior="ignore" onwheel={wheel} onkeydown={key}>
            <div class="drawer-head">
              <Drawer.Handle preventCycle />
              <Drawer.Title>Components</Drawer.Title>
              <button disabled={level===0} aria-label="Lower component drawer" onpointerup={e=>arrow(e,-1)} onclick={e=>arrow(e,-1)}>↓</button>
              <button disabled={level===2} aria-label="Raise component drawer" onpointerup={e=>arrow(e,1)} onclick={e=>arrow(e,1)}>↑</button>
            </div>
            <div class="stock" role="group" aria-label="Drag or tap to add components">
              {#each offers as offer,i (offer.id)}
                <button class="module" data-offer={offer.id} inert={level===0||level===1&&i>=4} aria-label={`Add ${offer.name}${offer.size?' '+offer.size:''}`} {@attach button=>actions.dragPart(button,offer.id)}>
                  <svg class="illustration" aria-hidden="true"><use href={`/studies/build-lab/${offer.image}.svg#part`}/></svg>
                  <span>{offer.label}</span>
                </button>
              {/each}
            </div>
          </Drawer.Content>
        </Drawer.Root>
      {/key}
    {/if}
  </div>
</aside>
