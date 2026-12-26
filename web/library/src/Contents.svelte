<script lang="ts">
  import { onMount } from 'svelte';

  let rail: HTMLElement;
  let sections = $state.raw<HTMLElement[]>([]);
  let active = $state(0);
  let dragging = $state(false);
  let start = 0;
  let dragged = false;
  let handle: Element;
  let frame = 0;

  function track() {
    if (dragging || frame) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      let i = sections.length - 1;
      while (i > 0 && sections[i].getBoundingClientRect().top > innerHeight * .2) i--;
      // A short final section may never reach the tracking line.
      active = scrollY > 0 && scrollY + innerHeight >= document.documentElement.scrollHeight - 1 ? sections.length - 1 : i;
    });
  }
  onMount(() => {
    const article = rail.nextElementSibling;
    if (!article) return;
    sections = [...article.querySelectorAll<HTMLElement>('h1, section[id]:has(> :is(h2,h3,h4,h5)), #reference-heading')];
    const resize = new ResizeObserver(track);
    resize.observe(article);
    window.addEventListener('scroll', track);
    return () => {
      resize.disconnect();
      window.removeEventListener('scroll', track);
      cancelAnimationFrame(frame);
    };
  });

  function scrub(event: PointerEvent) {
    if (!handle?.hasPointerCapture(event.pointerId) || (!dragging && Math.abs(event.clientY - start) < 4)) return;
    dragging = dragged = true;
    const rect = rail.getBoundingClientRect();
    const position = Math.max(0, Math.min(sections.length - 1, (event.clientY - rect.top) / rect.height * sections.length - .5));
    const i = Math.floor(position);
    const top = sections[i].getBoundingClientRect().top;
    const next = sections[i + 1]?.getBoundingClientRect().top ?? top;
    active = Math.round(position);
    const from = i === 0 ? 0 : scrollY + top - 24;
    const to = scrollY + next - 24;
    window.scrollTo(0, from + (to - from) * (position - i));
  }
</script>

<nav bind:this={rail} aria-label="In this article" class={{ dragging }}
  onpointerdown={event => {
    if (event.isPrimary && !event.button) {
      start = event.clientY;
      dragged = false;
      handle = event.target instanceof Element ? event.target.closest('a') ?? rail : rail;
      handle.setPointerCapture(event.pointerId);
    }
  }} onpointermove={scrub} onlostpointercapture={() => { dragging = false; track(); }}>
  {#each sections as section, i}
    {const label = $derived(i ? (section.firstElementChild ?? section).textContent ?? '' : 'Overview')}
    <a href={`#${section.id}`} aria-label={label} draggable="false" aria-current={active === i ? 'location' : undefined}
      onclick={event => { if (dragged && event.detail) event.preventDefault(); }}
      class={{ minor: section.matches('section:not(:has(> h2))') }}>
      <span>{#if dragging && active === i}<b>{i + 1} / {sections.length}</b>{/if}{label}</span>
    </a>
  {/each}
</nav>

<style>
  nav { position: fixed; z-index: 2; left: 0; top: 50%; transform: translateY(-50%); display: flex; flex-direction: column; max-height: 80dvh; width: 2.5rem; touch-action: none; user-select: none; }
  nav:has(a:only-child) { display: none; }
  a { display: flex; align-items: center; min-height: 0; height: 2rem; gap: 1rem; padding-left: .6rem; color: var(--muted); font-size: .85rem; text-decoration: none; cursor: ns-resize; }
  a::before { content: ''; flex: none; width: 1.2rem; height: 2px; background: currentColor; opacity: .55; transform-origin: left; }
  .minor::before { transform: scaleX(.55); }
  a:is([aria-current], :hover, :focus-visible) { color: var(--accent); }
  a[aria-current]::before { transform: scaleX(1.4); opacity: 1; }
  b { margin-right: .6rem; font-variant-numeric: tabular-nums; }
  span { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  @media (min-width: 88rem) { nav { left: max(1rem, 50vw - 41rem); width: 15rem; } span { max-height: 100%; } }
  @media (max-width: 87.99rem) {
    span { position: absolute; left: 100%; visibility: hidden; background: var(--paper); padding: .4rem .75rem; border-radius: .4rem; max-width: 75vw; }
    .dragging [aria-current] span, a:focus-visible span { visibility: visible; }
    @media (hover: hover) {
      nav:is(:hover, :has(:focus-visible), .dragging) {
        width: min(18rem, 95vw); background: var(--paper); border-radius: 0 .65rem .65rem 0;
        box-shadow: 0 0 0 .4rem var(--paper), 0 6px 24px #241b151c;
      }
      nav:is(:hover, :has(:focus-visible), .dragging) span {
        position: static; visibility: visible; padding: 0; max-height: 100%;
      }
    }
  }
  @media (prefers-reduced-motion: no-preference) { a, a::before { transition: color .16s, opacity .16s, transform .18s ease-out; } }
</style>
