<script lang="ts">
  import type { Bootstrap, LibraryAction } from './api.ts';
  import { preferences } from './preferences.svelte.ts';
  import Button from './ui/Button.svelte';
  import Switch from './ui/Switch.svelte';
  import Input from './ui/Input.svelte';
  import SettingsPage from './ui/SettingsPage.svelte';
  let { catalog, run, browse, busy, refreshing, error, editor=$bindable(), url=$bindable(), sourceFilter=$bindable() }: {
    catalog:Bootstrap['catalog']; run:(action:LibraryAction)=>Promise<void>; browse:(url:string)=>void;
    busy:boolean; refreshing:string; error:string; editor:string; url:string; sourceFilter:string;
  }=$props();
  const disabled=$derived(busy||preferences.offline);
</script>
<div class="heading"><h2>Sources</h2><button onclick={()=>editor='add'}>+ Add source</button></div>
{#if editor==='add'}
  <SettingsPage title="Add source" close={()=>editor=''}>
    <form onsubmit={e=>{e.preventDefault();if(!disabled)void run({action:'add',url:url.trim()});}}>
      <label for="source">Index URL<small>Only add an address you trust. The first valid signature pins the source key.</small></label>
      <Input id="source" type="url" required bind:value={url} placeholder="https://example.org/index.json" maxlength={1500}/>
      <Button type="submit" class="primary" {disabled}>Add</Button>
    </form>
    {#if error}<p role="alert">{error}</p>{/if}
  </SettingsPage>
{/if}
<div class="row"><div>Share collections<small>Anyone who can reach this device can download installed collections that publishers allow you to share.</small></div>
  <Switch label="Share collections" checked={catalog.sharing} disabled={busy} onCheckedChange={enabled=>void run({action:'sharing',enabled})}/>
</div>
{#if preferences.offline}<p>Turn off Offline only to connect to sources.</p>{/if}
{#each catalog.sources as source (source.url)}
  {const native=$derived(source.url===catalog.native?.url && source.publisher===catalog.native?.publisher)}
  {const name=$derived(native?'Omnipotent Central':source.url.replace(/^https?:\/\//,''))}
  <div class="row" data-row={source.url}>
    <div>
      <button class="name" onclick={()=>browse(source.url)}>{name}</button>
      {#if native}<small class="verified">✓ Built-in · Verified publisher</small>{/if}
      <small role="status">{refreshing===source.url?'Refreshing…':source.sequence===null?'Awaiting verification':'Signature verified'} · {catalog.available.filter(o=>o.source===source.url).length} collections</small>
    </div>
    <button aria-label={`Refresh ${source.url}`} {disabled} onclick={()=>run({action:'refresh',url:source.url})}>
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M20 10a8 8 0 1 0-1.3 7M20 4v6h-6"/></svg>
    </button>
    <button aria-label={`Options for ${source.url}`} onclick={()=>editor=source.url}>•••</button>
  </div>
  {#if editor===source.url}
    <SettingsPage title={name} close={()=>editor=''}>
      <p>{source.url}/index.json</p><small>Source key · {source.publisher}</small>
      <p>Installed collections will stay on this device.</p>
      <Button disabled={busy} onclick={()=>{editor='';sourceFilter='';void run({action:'forget',url:source.url})}}>{native?'Disable source':'Remove source'}</Button>
    </SettingsPage>
  {/if}
{:else}<p>No sources yet. Add a signed index to browse downloads.</p>{/each}
{#if catalog.native && !catalog.sources.some(s=>s.url===catalog.native.url)}
  <div class="row"><div>Omnipotent Central<small>Built-in · Disabled</small></div><Button {disabled} onclick={()=>run({action:'add',url:catalog.native.url})}>Enable source</Button></div>
{/if}
<style>
  .heading,.row{display:flex;align-items:center;justify-content:space-between;flex-wrap:wrap}
  h2{font-size:1.6rem;letter-spacing:-.04em;margin:0}
  .row{border-bottom:1px solid var(--line);padding:1rem 0}.row>div{flex:1;min-width:0;overflow-wrap:anywhere}
  button{font:inherit;cursor:pointer;color:inherit;background:none;border:none;min-width:44px;min-height:44px;padding:0}
  button:disabled{opacity:.5;cursor:default}button:hover,.heading button,.verified{color:var(--accent)}
  .name{font-weight:600;text-align:left;overflow-wrap:anywhere;max-width:100%}
  small,p{display:block;font-size:.875rem;color:var(--muted)}svg{width:20px;fill:none;stroke:currentColor;stroke-width:1.6}
  form{display:grid;gap:1rem;grid-template-columns:minmax(0,1fr)}
</style>
