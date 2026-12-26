<script lang="ts">
  let { label, checked, disabled, onCheckedChange }: {
    label: string; checked: boolean; disabled: boolean; onCheckedChange: (value: boolean) => void;
  } = $props();
</script>

<button data-slot="switch" role="switch" aria-label={label} type="button" aria-checked={checked} {disabled} onclick={() => onCheckedChange(!checked)}>
  <span data-slot="switch-thumb"></span>
</button>

<style>
  button {
    display: flex; align-items: center; padding: .2rem; border: none; cursor: pointer;
    width: 2.65rem; height: 1.55rem; border-radius: 1rem; background: var(--muted);
  }
  span { background: var(--paper); width: 1.15rem; height: 1.15rem; border-radius: 50%; }
  [aria-checked=true] { background: var(--accent); }
  [aria-checked=true] span { transform: translateX(1.1rem); }
  button:disabled { opacity: .64; cursor: default; }
  @media (prefers-reduced-motion: no-preference) { span { transition: transform .18s ease-out; } }
</style>
