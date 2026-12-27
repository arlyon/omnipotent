<script>
  import {finishes} from '/js/bench-labels.mjs';
  let {s,actions,viewport,tray,film,inspector}=$props();
  const names=Object.keys(finishes);
  const neighbour=by=>names[(names.indexOf(s.finish)+by+names.length)%names.length];
</script>
<main class={{shop:true,inspecting:!!s.selected||!!s.spread}}>
  <section class="gallery">
    {#key s.finish}<h1>{s.finish}<span>.</span></h1>{/key}
    <div class="prints"><h2>E-paper</h2>{@render film()}</div>
    <div class="hero-model">
      {@render viewport()}
      <div class="rotate">↔ &nbsp; Drag to turn</div>
      {#each [-1,1] as sign}
        <button class={{'next-finish':true,next:sign===1}} title={neighbour(sign)} aria-label={sign===1?'Next finish':'Previous finish'} onclick={()=>actions.finish(neighbour(sign))}>{sign===1?'→':'←'}</button>
      {/each}
    </div>
    <section class="your-order">
      {#if s.selected||s.hidden.length}
        {@render inspector()}
      {:else}
        <h2>Your build</h2>
        <div class="receipt"><p>Computer<b>1</b></p>{#if s.count}<p>Battery sled<b>{s.count}</b></p>{/if}{#if s.usb}<p>USB-C base<b>1</b></p>{/if}</div>
        <button class="text-action" onclick={()=>actions.pick('board')}>Look inside ↗</button>
      {/if}
    </section>
  </section>
  <footer class="counter">
    <div><h2>Make it yours<span>.</span></h2><p>Drag a module onto the device.</p></div>
    {@render tray()}
    <button class="buy" onclick={actions.review}>Review build →</button>
  </footer>
</main>
