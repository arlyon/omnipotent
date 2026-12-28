<script lang="ts">
  import { onDestroy } from 'svelte';
  import { readUsage } from './api.ts';
  import SettingsPage from './ui/SettingsPage.svelte';
  let {size,total}:{size:(bytes:number)=>string;total:number}=$props();
  let memory=$state(false);
  const controller=new AbortController();
  const usage=readUsage(controller.signal);
  onDestroy(()=>controller.abort());
</script>
{#await usage}<p>Reading device…</p>
{:then data}
  <dl>
    {#if data.device}<dt>Platform</dt><dd>{data.device.platform}</dd>{/if}
    {#if total}<dt>Storage capacity</dt><dd>{size(total)}</dd>{/if}
    {#if data.device}
      <dt>Software</dt><dd>{data.device.software}</dd>
      <dt>Version</dt><dd>{data.device.version}</dd>
      {#if data.device.image_sha256}<dt>Firmware image SHA-256</dt><dd><code>{data.device.image_sha256}</code></dd>{/if}
    {/if}
    <dt>Collection format</dt><dd>OMNIBIN v{data.format_version}</dd>
  </dl>
  <h3>Diagnostics</h3>
  <button onclick={()=>memory=true}>Search memory <span>{size(data.workspace_bytes+data.cache_bytes+data.decoder_bytes)} ›</span></button>
  {#if memory}<SettingsPage title="Search memory" close={()=>memory=false}>
    <p>Working memory reserved for search. This does not use collection storage.</p>
    <dl><dt>Vector workspace</dt><dd>{size(data.workspace_bytes)}</dd><dt>Routing cache</dt><dd>{size(data.cache_bytes)}</dd><dt>Article decoder</dt><dd>{size(data.decoder_bytes)}</dd></dl>
  </SettingsPage>{/if}
{:catch}<p role="alert">Could not read device information. Check the connection and reopen this screen.</p>{/await}
<style>
  dl{display:grid;grid-template-columns:auto minmax(0,1fr);align-items:baseline;margin:0}
  dt,dd,button{padding:1rem 0;border-bottom:1px solid var(--line)}
  dd{margin:0;text-align:right;padding-left:1rem;overflow-wrap:anywhere}
  dt,span,p{color:var(--muted)}h3{font-size:1rem;margin:1.8rem 0 0}
  button{border:0;background:none;font:inherit;color:inherit;cursor:pointer;display:flex;justify-content:space-between;width:100%}
  button:hover{color:var(--accent)}
</style>
