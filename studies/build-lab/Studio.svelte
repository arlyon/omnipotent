<script>
  import Receipt from './Receipt.svelte';
  let {s,actions,viewport,film,editing,total,cart,rows}=$props();
  // Local face axes map each of the nine hit regions to a CAD view.
  const faces=[
    ['Front','rotateY(0deg)',(x,y)=>[x,y,1]],
    ['Back','rotateY(180deg)',(x,y)=>[-x,y,-1]],
    ['Right','rotateY(90deg)',(x,y)=>[1,y,-x]],
    ['Left','rotateY(-90deg)',(x,y)=>[-1,y,x]],
    ['Top','rotateX(90deg)',(x,y)=>[x,1,-y]],
    ['Base','rotateX(-90deg)',(x,y)=>[x,-1,y]],
  ];
</script>
<main class="cad">
  <Receipt {s} {cart} {rows} {total} {actions}/>
  <section class={{drawing:true,inspecting:!!s.selected||!!s.removed.length}} aria-label="Interactive assembly">
    {#key s.finish}<div aria-hidden="true" class="edition" style:--letters={s.finish.length}>{s.finish}.</div>{/key}
    {@render viewport()}
    {#if s.macro}
      <button class="back-model" onclick={()=>actions.pick('exit')}>← Back to assembly</button>
      <div class="screen-tools">{@render editing()}{@render film()}</div>
    {:else}
      <div class="orientation">
        <button class="home" title="Home view" aria-label="Home view" onclick={actions.reset}>
          <svg viewBox="0 0 24 24" width="19" height="19" fill="none" stroke="currentColor" stroke-width="1.7"><path d="m2 11 10-9 10 9M5 9v12h5v-7h4v7h5V9"/></svg>
        </button>
        <div class="cube" role="group" aria-label="View cube">
          {#each faces as [name,rotation,direction]}
            <div class="face" style:transform={`${rotation} translateZ(var(--radius))`}>
              <span>{name}</span>
              {#each [1,0,-1] as y}{#each [-1,0,1] as x}
                <button aria-label={`${name}${y>0?' upper':y<0?' lower':''}${x>0?' right':x<0?' left':''} view`} tabindex={x||y?-1:0} onclick={()=>actions.pose(direction(x,y))}></button>
              {/each}{/each}
            </div>
          {/each}
        </div>
        <div class="scale" aria-busy={!!s.movingPart}>
          <button aria-label="Zoom in" onclick={()=>actions.zoom(1.24)}>+</button><button aria-label="Zoom out" onclick={()=>actions.zoom(1/1.24)}>−</button>
          {#if s.canUndo||s.canRedo}
            <button title="Undo" aria-label="Undo" disabled={!s.canUndo} onclick={actions.service.undo}>↶</button>
            <button title="Redo" aria-label="Redo" disabled={!s.canRedo} onclick={actions.service.redo}>↷</button>
            <button title="Reassemble" aria-label="Reassemble" disabled={!!s.movingPart||!s.removed.length} onclick={()=>actions.service.change(null)}>⟲</button>
          {/if}
        </div>
      </div>
    {/if}
  </section>
</main>
