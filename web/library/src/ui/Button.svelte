<script lang="ts">
  import type { HTMLButtonAttributes } from 'svelte/elements';
  let { type = 'button', children, ...restProps }: HTMLButtonAttributes = $props();
</script>

<button data-slot="button" {type} {...restProps}>
  {@render children?.()}
</button>

<style>
  button {
    display: inline-flex; align-items: center; justify-content: center; gap: .5rem;
    font: inherit; color: inherit; cursor: pointer; min-height: 2.75rem;
    background: var(--paper); border: 1px solid var(--line); border-radius: .55rem; padding: .42rem .8rem;
  }
  button:disabled { opacity: .64; cursor: default; }
  button:hover:not(:disabled) { background: var(--hover); }
  button.primary { background: var(--accent); color: var(--paper); border-color: var(--accent); }
  button.primary:hover:not(:disabled) { background: color-mix(in oklab, var(--accent) 78%, var(--ink)); }
  @media (prefers-reduced-motion: no-preference) {
    button { transition: background-color .2s, transform .15s; }
    button:active:not(:disabled) { transform: scale(.96); }
  }
</style>
