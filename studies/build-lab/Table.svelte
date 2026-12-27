<script>
  let {s,actions,viewport,tray,film,inspector}=$props();
</script>
<main class="bench">
  <div class="bench-title"><h1>Piece by piece<span>.</span></h1><button class="buy" onclick={actions.review}>Review build →</button></div>
  <section class="worktop">
    {@render viewport()}
    <div class="bench-controls"><button onclick={actions.reset}>Reset view</button><label>Separate <input type="range" aria-label="Separate components" min="0" max="1" step=".01" bind:value={s.spread} oninput={()=>s.isolate=false}></label></div>
    {#if s.selected||s.hidden.length}<div class="floating">{@render inspector()}</div>{/if}
  </section>
  <div class="shelf"><section><h2>On the display</h2>{@render film()}</section><section><div class="line"><h2>Power</h2><span>Drag onto the table</span></div>{@render tray()}</section></div>
</main>
