<script lang="ts">
  import { articleUrl } from './routes.ts';
  import type { Source } from './research.ts';
  let { text, sources, navigate }: { text: string; sources: Source[]; navigate: (event: MouseEvent) => void } = $props();
  const references = $derived(sources.map((source, i) => ({...source, number: i + 1})));
  const cited = $derived(references.filter(ref => text.includes(`[${ref.number}]`)));
</script>

<div class="answer">
  {#each text.split(/(\[\d+\]|\*\*[^*]+\*\*|`[^`]+`)/g) as piece}
    {const number = $derived(/^\[\d+\]$/.test(piece) ? Number(piece.slice(1,-1)) : 0)}
    {const source = $derived(sources[number - 1])}
    {#if source}<a class="citation" href={articleUrl(source.route)} onclick={navigate} title={source.title} aria-label={`Source ${number}: ${source.title}`}>{number}</a>{:else if piece.startsWith('**') && piece.endsWith('**')}<strong>{piece.slice(2,-2)}</strong>{:else if piece.startsWith('`') && piece.endsWith('`')}<code>{piece.slice(1,-1)}</code>{:else if !number}{piece}{/if}
  {/each}
</div>
{#if sources.length}
  <ol aria-label={cited.length ? 'Cited sources' : 'Library context'}>
    {#each cited.length ? cited : references as source}
      <li value={source.number}><a href={articleUrl(source.route)} onclick={navigate}><span>{source.number}</span> {source.title}</a></li>
    {/each}
  </ol>
{/if}

<style>
  .answer { white-space: pre-wrap; overflow-wrap: anywhere; margin-block: .7rem; line-height: 1.65; }
  ol { list-style: none; display: flex; flex-wrap: wrap; gap: .25rem .9rem; padding: 0; margin: .65rem 0 1rem; }
  li { max-width: 100%; overflow-wrap: anywhere; }
  a { font-size: .87rem; text-decoration: none; }
  a:hover { text-decoration: underline; }
  span, .citation { display: inline-block; background: color-mix(in oklch,var(--accent) 9%,var(--paper)); font-size: .75rem; text-align: center; min-width: 1.25rem; border-radius: .35rem; margin-right: .25rem; }
  .citation { vertical-align: super; }
</style>
