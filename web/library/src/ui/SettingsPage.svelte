<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  let { title, close, children }: { title:string; close:()=>void; children:Snippet } = $props();
  let dialog: HTMLDialogElement;
  onMount(() => {
    dialog.showModal();
    return () => dialog.close();
  });
</script>

<dialog bind:this={dialog} aria-label={title} oncancel={close}>
  <header><h2>{title}</h2><button aria-label="Close" onclick={close}>×</button></header>
  <div>{@render children()}</div>
</dialog>

<style>
  dialog { background:var(--paper); color:var(--ink); padding:0; width:min(32rem,94vw); max-height:90dvh; border:1px solid var(--line); border-radius:1rem; overscroll-behavior:contain; overflow-wrap:anywhere; }
  dialog::backdrop { background:oklch(18% .01 240 / .42) }
  header { position:sticky; top:0; z-index:1; display:flex; align-items:center; justify-content:space-between; background:var(--paper); padding:.5rem .6rem .5rem 1.25rem; border-bottom:1px solid var(--line) }
  h2 { font-size:1.2rem; margin:0; letter-spacing:-.03em }
  button { font:inherit; font-size:1.5rem; color:inherit; background:none; border:none; cursor:pointer; width:44px; height:44px; flex:none }
  div { padding:1.25rem }
  @media(max-width:34rem) { dialog { margin:0; width:100%; max-width:none; height:100%; max-height:none; border:none; border-radius:0 } }
  @media(prefers-reduced-motion:no-preference) { dialog[open] { animation:arrive .16s ease-out } }
  @keyframes arrive { from { opacity:0;transform:translateY(.5rem) } }
</style>
