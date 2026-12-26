<script lang="ts">
  import type { Block } from './reader.ts';
  let { images }: { images: Extract<Block, { kind: 'image' }>[] } = $props();
  let track = $state<HTMLDivElement>();
  let index = $state(0);
  let failed = $state<string[]>([]);
  const slides = $derived(images.filter(image => !failed.includes(image.src)));
  function move(step: number) {
    track?.scrollBy({ left: step * track.clientWidth });
  }
</script>

{#if slides.length}
  <section aria-label="Article images" aria-roledescription="carousel">
    <div class="track" bind:this={track} onscroll={({ currentTarget }) => index = Math.round(currentTarget.scrollLeft / currentTarget.clientWidth)}>
      {#each slides as image, i (image)}
        <figure>
          <img src={image.src.replace(/\/\d+px-(?=[^/]+$)/, '/960px-')} alt={image.caption || `Image ${i + 1} of ${slides.length}`} loading="lazy" referrerpolicy="no-referrer" onerror={event => {
            const img = event.currentTarget;
            if (img instanceof HTMLImageElement && img.src !== image.src) img.src = image.src;
            else failed.push(image.src);
          }} />
          {#if image.caption}<figcaption>{image.caption}</figcaption>{/if}
        </figure>
      {/each}
    </div>
    {#if slides.length > 1}
      <div class="controls">
        <button aria-label="Previous image" disabled={!index} onclick={() => move(-1)}>←</button>
        <span aria-live="polite">{index + 1} / {slides.length}</span>
        <button aria-label="Next image" disabled={index >= slides.length - 1} onclick={() => move(1)}>→</button>
      </div>
    {/if}
  </section>
{/if}

<style>
  .track { display: flex; overflow-x: auto; scroll-snap-type: x mandatory; scrollbar-width: none; overscroll-behavior-x: contain; }
  figure { margin: 0; flex: 0 0 100%; min-width: 0; scroll-snap-align: start; }
  img { display: block; width: 100%; height: min(48vw, 22rem, 45vh); object-fit: contain; border-radius: .5rem; background: oklch(94% .008 235); }
  figcaption, .controls { font-size: .88rem; color: var(--muted); }
  .controls { display: flex; align-items: center; justify-content: center; gap: .7rem; font-variant-numeric: tabular-nums; }
  button { width: 44px; height: 44px; border: 0; background: none; color: var(--ink); font-size: 1.3rem; cursor: pointer; }
  button:hover { color: var(--accent); }
  button:disabled { opacity: .35; cursor: default; }
  @media (prefers-reduced-motion: no-preference) { .track { scroll-behavior: smooth; } }
</style>
