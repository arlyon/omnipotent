<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { Bootstrap, LibraryAction } from './api.ts';
  import { preferences } from './preferences.svelte.ts';
  import Button from './ui/Button.svelte';
  type Catalog=Bootstrap['catalog'];
  type Row=Catalog['queue']['items'][number];
  let {catalog,size,run,loading,collectionName,progress,browse}:{
    catalog:Catalog; size:(bytes:number)=>string; run:(action:LibraryAction)=>Promise<void>;
    loading:boolean; collectionName:(id:string,generation?:number)=>string;
    progress:Snippet<[NonNullable<Catalog['transfer']>]>; browse:()=>void;
  }=$props();
  const queue=$derived(catalog.queue);
  const active=$derived(catalog.transfer);
  const waiting=$derived(queue.items.filter(i=>i.target.id!==active?.id));
  const remaining=$derived(queue.items.reduce((sum,i)=>sum+Math.max(0,i.bytes-(active?.id===i.target.id?active.bytes:i.progress)),0));
  function edit(row:Row,operation:Extract<LibraryAction,{action:'edit_download'}>['operation']) {
    if(operation==='remove' && row.progress && !confirm('Discard this incomplete download?')) return;
    void run({action:'edit_download',target:row.target,operation});
  }
</script>
{#if queue.items.length || active || queue.paused}
  <div class="tools">
    <strong>{queue.paused?'Queue paused · ':''}{size(remaining)} remaining</strong>
    <Button disabled={loading || (queue.paused && preferences.offline)} onclick={()=>run({action:'pause_queue',paused:!queue.paused})}>{queue.paused?'Resume all':'Pause all'}</Button>
    {#if waiting.length}<Button disabled={loading} onclick={()=>{if(confirm('Remove all waiting downloads and their partial files? The active transfer will continue.')) void run({action:'clear_queue'});}}>Clear queue</Button>{/if}
  </div>
  {#if active}
    <h3>{collectionName(active.id,active.generation)}</h3>
    {@render progress(active)}
  {/if}
  {#each waiting as row,i (row.target.id)}
    {const name=$derived(collectionName(row.target.id,row.target.generation))}
    <div class="item" data-row={row.target.id}>
      <div class="description"><strong>{name}</strong>
        <small>{row.error?`Failed · ${row.error}`:row.paused?'Paused':queue.paused?'On hold':'Queued'} · {row.progress?`${size(row.progress)} of `:''}{size(row.bytes)}</small>
        {#if row.error && !catalog.available.some(a=>a.publisher===row.target.publisher && a.release.id===row.target.id && a.release.generation===row.target.generation && a.release.sha256===row.target.sha256)}<small>Release unavailable. Remove it and review the current catalogue.</small>{/if}
      </div>
      <div class="actions">
        {#if waiting.length>1}
          <Button aria-label={`Move ${name} earlier`} disabled={loading || !i} onclick={()=>edit(row,'earlier')}>↑</Button>
          <Button aria-label={`Move ${name} later`} disabled={loading || i===waiting.length-1} onclick={()=>edit(row,'later')}>↓</Button>
        {/if}
        {#if row.paused || row.error}<Button disabled={loading || preferences.offline} onclick={()=>edit(row,'retry')}>{row.error?'Retry':'Resume'}</Button>
        {:else}<Button disabled={loading} aria-label={`Pause ${name}`} onclick={()=>edit(row,'pause')}>Pause</Button>{/if}
        <Button disabled={loading} aria-label={`Remove ${name} from queue`} onclick={()=>edit(row,'remove')}>×</Button>
      </div>
    </div>
  {/each}
{:else}<p>No downloads in progress.</p>{/if}
<Button onclick={browse}>Browse collections</Button>
<style>
  .tools,.item,.actions{display:flex;flex-wrap:wrap;gap:.5rem;align-items:center}
  .tools,.item{padding:.9rem 0;border-bottom:1px solid var(--line);margin-bottom:.8rem}
  .tools strong,.description{margin-right:auto;overflow-wrap:anywhere}
  .description{flex:1 1 12rem}h3,strong{font-size:1rem}h3{overflow-wrap:anywhere}
  .actions :global(button){min-width:2.75rem}small,p{color:var(--muted)}small{display:block;margin-top:.3rem}
</style>
