<script lang="ts">
  import type { HTMLTableAttributes } from 'svelte/elements';
  let { children, ...restProps }: HTMLTableAttributes = $props();
</script>

<div data-slot="table-container">
  <table data-slot="table" {...restProps}>
    {@render children?.()}
  </table>
</div>

<style>
  div {
    max-width: 100%; overflow: auto; margin: 1.35rem 0 1.8rem;
    overscroll-behavior-x: contain; scrollbar-color: var(--muted) transparent;
  }
  table {
    min-width: 100%; border-collapse: collapse;
    font-size: .91rem; line-height: 1.45; font-variant-numeric: tabular-nums;
    overflow-wrap: normal; text-align: start;
  }
  table :global(caption) { text-align: start; font-weight: 600; padding-bottom: .7rem; }
  table :global(:is(td, th)) {
    max-width: min(24rem, 72vw); padding: .72rem .9rem;
    text-align: start; vertical-align: top; overflow-wrap: break-word;
    border-bottom: 1px solid var(--line);
  }
  table :global(th) { background: oklch(94% .008 235); font-weight: 600; vertical-align: bottom; }
  table :global(th[colspan]:not([colspan="1"])) { text-align: center; }
  table :global(tbody tr:hover) { background: oklch(96% .006 235); }
  table :global(a) { text-underline-offset: .15em; }
</style>
