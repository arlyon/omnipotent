import assert from 'node:assert/strict';
import test from 'node:test';
import { runTurn } from './agent-loop.ts';
import type { Turn } from './agent-loop.ts';

const call = (body: string) => `<|tool_call_start|>[${body}]<|tool_call_end|>`;
const signal = () => new AbortController().signal;
const schema = { type: 'object', properties: { query: { type: 'string' } }, required: ['query'], additionalProperties: false };
const search = (execute: (args: Record<string, unknown>, signal: AbortSignal) => Promise<string>) => ({
  name: 'search_library', description: 'Search local articles', parameters: schema, execute,
});

test('runTurn returns plain text and preserves history without adding a system prompt', async () => {
  const history: Turn[] = [{ role: 'system', content: 'Parent prompt' }, { role: 'user', content: 'Earlier' },
    { role: 'assistant', content: 'Previous' }, { role: 'tool', content: 'Existing result' }];
  const original = structuredClone(history);
  assert.equal(await runTurn(history, 'Question', async messages => {
    assert.deepEqual(messages, [...original, { role: 'user', content: 'Question' }]);
    messages[0].content = 'mutated copy';
    return 'Answer';
  }, [], signal()), 'Answer');
  assert.deepEqual(history, original);
});

test('local chat loop executes native search and read calls and replays exact raw turns', async () => {
  const raw = call('search_library(query="maps, \\"historic\\" (local)")');
  const read = call("read_article(source='1')");
  const transcript: Turn[] = [{ role: 'user', content: 'Find maps' }];
  let generations = 0;
  const abort = signal();
  const result = await runTurn([], 'Find maps', async (messages, receivedSignal) => {
    assert.equal(receivedSignal, abort);
    assert.deepEqual(messages, transcript);
    if (generations++ === 0) {
      transcript.push({ role: 'assistant', content: raw }, { role: 'tool', content: 'Source 1' });
      return raw;
    }
    if (generations === 2) {
      transcript.push({ role: 'assistant', content: read }, { role: 'tool', content: 'Article text' });
      return read;
    }
    return 'Grounded answer';
  }, [search(async (args, receivedSignal) => {
    assert.equal(receivedSignal, abort);
    assert.deepEqual({ ...args }, { query: 'maps, "historic" (local)' });
    return 'Source 1';
  }), { name: 'read_article', description: 'Read local source',
    parameters: { type: 'object', properties: { source: { type: 'string' } }, required: ['source'], additionalProperties: false },
    execute: async args => { assert.equal(args.source, '1'); return 'Article text'; } }], abort);
  assert.equal(result, 'Grounded answer');
  assert.equal(generations, 3);
});

test('LFM positional search followed by a named read uses the returned source', async () => {
  const events: string[] = [];
  const raw = call('search_library("heat pump"), read_article(source="1")');
  const answer = await runTurn([], 'Q', async () => events.length ? 'Done' : raw, [
    search(async args => { events.push(String(args.query)); return 'Source 1'; }),
    { name: 'read_article', description: 'Read', parameters: { ...schema, properties: { source: { type: 'string' } }, required: ['source'] },
      execute: async args => { events.push(String(args.source)); return 'Heat pump'; } },
  ], signal());
  assert.deepEqual(events, ['heat pump', '1']);
  assert.equal(answer, 'Done');
});

test('multiple calls execute sequentially, preserving source order', async () => {
  let generation = 0;
  const queries: unknown[] = [];
  await runTurn([], 'Q', async messages => {
    if (generation++ === 0) return call('search_library(query="a"), search_library(query="b")');
    assert.deepEqual(messages.slice(-2), [{ role: 'tool', content: 'a' }, { role: 'tool', content: 'b' }]);
    return 'Done';
  }, [search(async args => { queries.push(args.query); return String(args.query); })], signal());
  assert.deepEqual(queries, ['a', 'b']);
});

for (const invalid of [
  '<|tool_call_start|>[search_library(query="a")]',
  '<|tool_call_end|>',
  'Preface ' + call('search_library(query="a")'),
  call('search_library(query="a")') + ' trailing',
  call('search_library(query="a")') + call('search_library(query="b")'),
  call(''), call('search_library(query="a"),'),
  call('search_library(query="a", query="b")'),
  call('search_library(query="a",)'), call('search_library("a", "b")'),
  call('search_library(query=globalThis.alert(1))'),
  call("search_library(query='unterminated)"),
  call('search_library(query=NaN)'),
  call('search_library(query="a", __proto__={})'),
  call('search_library(query="a"); search_library(query="b")'),
  call('search_library(query="a"), unknown(query="b")'),
  call('search_library(query="a"), search_library(query=12)'),
  call('search_library()'), call('search_library(query="a", extra=true)'),
  call(Array(9).fill('search_library(query="a")').join(',')),
]) {
  test(`fails closed before any execution: ${invalid}`, async () => {
    let executions = 0;
    await assert.rejects(runTurn([], 'Q', async () => invalid,
      [search(async () => { executions++; return 'no'; })], signal()));
    assert.equal(executions, 0);
  });
}

test('JSON values support nested containers and escaped delimiters without evaluation', async () => {
  let generations = 0;
  const args = { value: { text: '),] \\ "', items: [1, true, null, { nested: false }] } };
  assert.equal(await runTurn([], 'Q', async () => generations++ === 0
    ? call(`inspect(value=${JSON.stringify(args.value)})`) : 'Done', [{ name: 'inspect', description: 'Inspect',
    parameters: { type: 'object', properties: { value: { type: 'object' } }, required: ['value'] },
    execute: async received => { assert.deepEqual(received, args); return 'ok'; } }], signal()), 'Done');
});

test('tool rounds are bounded and excess calls never execute', async () => {
  let generations = 0;
  let executions = 0;
  await assert.rejects(runTurn([], 'Q', async () => { generations++; return call('search_library(query="a")'); },
    [search(async () => { executions++; return 'again'; })], signal()), /round limit/);
  assert.equal(generations, 9);
  assert.equal(executions, 8);
});

test('tool failure stops the batch and prevents further generation', async () => {
  let executions = 0;
  let generations = 0;
  await assert.rejects(runTurn([], 'Q', async () => { generations++; return call('search_library(query="a"), search_library(query="b")'); },
    [search(async () => { executions++; throw new Error('Offline error'); })], signal()), /Offline error/);
  assert.equal(executions, 1);
  assert.equal(generations, 1);
});

test('generation failure and blank output reject', async () => {
  const error = new Error('Inference failed');
  await assert.rejects(runTurn([], 'Q', async () => { throw error; }, [], signal()), error);
  await assert.rejects(runTurn([], 'Q', async () => '  ', [], signal()), /Empty assistant/);
});

test('already aborted runs never generate', async () => {
  const controller = new AbortController();
  controller.abort();
  await assert.rejects(runTurn([], 'Q', async () => { assert.fail('must not generate'); }, [], controller.signal), { name: 'AbortError' });
});

test('abort interrupts uncooperative generation without executing a late call', async () => {
  const controller = new AbortController();
  let release!: (value: string) => void;
  let entered!: () => void;
  const started = new Promise<void>(resolve => { entered = resolve; });
  let executions = 0;
  const pending = runTurn([], 'Q', async () => { entered(); return new Promise<string>(resolve => { release = resolve; }); },
    [search(async () => { executions++; return 'no'; })], controller.signal);
  await started;
  controller.abort();
  await assert.rejects(pending, { name: 'AbortError' });
  release(call('search_library(query="a")'));
  await new Promise(resolve => setTimeout(resolve, 0));
  assert.equal(executions, 0);
});

test('abort interrupts uncooperative tool execution and suppresses subsequent calls', async () => {
  const controller = new AbortController();
  let release!: (value: string) => void;
  let entered!: () => void;
  const started = new Promise<void>(resolve => { entered = resolve; });
  let generations = 0;
  let executions = 0;
  const pending = runTurn([], 'Q', async () => { generations++; return call('search_library(query="a"), search_library(query="b")'); },
    [search(async (_args, receivedSignal) => {
      assert.equal(receivedSignal, controller.signal);
      executions++;
      entered();
      return new Promise<string>(resolve => { release = resolve; });
    })], controller.signal);
  await started;
  controller.abort();
  await assert.rejects(pending, { name: 'AbortError' });
  release('late');
  await new Promise(resolve => setTimeout(resolve, 0));
  assert.equal(generations, 1);
  assert.equal(executions, 1);
});

test('duplicate and invalid tool definitions reject before generation', async () => {
  const tool = search(async () => 'ok');
  for (const tools of [[tool, tool], [{ ...tool, name: 'not-valid!' }]]) {
    await assert.rejects(runTurn([], 'Q', async () => { assert.fail('must not generate'); }, tools, signal()), /tool name/);
  }
});
