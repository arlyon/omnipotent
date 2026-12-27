<script lang="ts">
  import { onMount } from 'svelte';
  import { generate } from './chat-model.ts';
  import { evidence, overviewPrompt, type Hits, type Overview } from './research.ts';
  import Answer from './Answer.svelte';
  import Button from './ui/Button.svelte';

  let { hits, question, started, summary = $bindable(), follow, navigate }: {
    hits: Hits; question: string; started: number; summary?: Overview; follow: (value: Overview) => void; navigate: (event: MouseEvent) => void;
  } = $props();
  let job = $state<AbortController>();
  let status = $state('');
  let draft = $state('');
  let error = $state('');
  const passages = $derived(evidence(hits.filter(hit => hit.excerpt?.trim())));
  onMount(() => {
    if (!summary && passages.text) void start();
    return () => job?.abort();
  });
  async function start() {
    if (job) return;
    const controller = new AbortController();
    job = controller;
    const since = error ? performance.now() : started;
    draft = error = '';
    try {
      const answer = await generate(overviewPrompt(question, passages.text), controller.signal,
        message => status = message, text => draft = text, since);
      controller.signal.throwIfAborted();
      if (!answer || answer.includes('<|tool_call')) throw new Error('Could not produce an overview.');
      summary = { ...passages, question, answer };
    } catch (cause) {
      error = controller.signal.aborted ? 'Overview stopped.' : cause instanceof Error ? cause.message : 'Overview unavailable.';
      draft = '';
    } finally { job = undefined; }
  }
</script>

{#if passages.text}
  <section aria-label="AI Overview">
    <header><h2><span aria-hidden="true">✦</span> AI Overview</h2>
      {#if job}<button onclick={() => job?.abort()}>Stop</button>{/if}
    </header>
    {#if error}<small>{error} <button onclick={start}>Retry</button></small>
    {:else if summary}
      <Answer text={summary.answer} sources={summary.sources} {navigate} />
      <Button onclick={() => summary && follow(summary)}>Ask a follow-up <span aria-hidden="true">→</span></Button>
    {:else}
      {#if draft}<p>{draft}</p>{/if}
      <small role="status">{status}</small>
    {/if}
  </section>
{/if}

<style>
  section { padding: .8rem 0 1.6rem; margin-bottom: 1.5rem; border-bottom: 1px solid var(--line); }
  header { display: flex; align-items: center; justify-content: space-between; }
  h2 { font-size: 1.08rem; font-weight: 600; margin: 0; }
  span { color: var(--accent); }
  small { display: block; margin-top: .65rem; color: var(--muted); }
  button { padding: .45rem; font: inherit; font-size: .9rem; color: var(--accent); background: none; border: none; cursor: pointer; }
  p { white-space: pre-wrap; overflow-wrap: anywhere; }
</style>
