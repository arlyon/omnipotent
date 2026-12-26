<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';
  let { type = 'text', value = $bindable(''), ...restProps }: Omit<HTMLInputAttributes, 'type' | 'value'> & {
    type?: 'text' | 'url' | 'search' | 'password'; value?: string;
  } = $props();
</script>

<input data-slot="input" {type} bind:value {...restProps} />

<style>
  input {
    font: inherit; color: inherit; min-width: 0; width: 100%; min-height: 2.75rem;
    background: oklch(99.7% .002 235); border: 1px solid var(--line); border-radius: .55rem; padding: .42rem .75rem;
  }
  input[type=search] { flex: 1; padding: 0; font-size: 1.08rem; background: none; border: none; outline: none; }
</style>
