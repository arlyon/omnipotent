import { runAgentLoop } from '@earendil-works/pi-agent-core';
import type { AgentTool, StreamFn } from '@earendil-works/pi-agent-core';
import { AssistantMessageEventStream } from '@earendil-works/pi-ai/utils/event-stream';
import type { AssistantMessage, JsonObject, JsonValue, Model } from '@earendil-works/pi-ai';
import { compile } from '@earendil-works/pi-schema';

export type Turn = { role: 'user' | 'assistant' | 'system' | 'tool'; content: string };
type Tool = {
  name: string;
  description: string;
  parameters: Record<string, unknown>;
  execute: (args: Record<string, unknown>, signal: AbortSignal) => Promise<string>;
};

const START = '<|tool_call_start|>';
const END = '<|tool_call_end|>';
const MAX_TOOL_ROUNDS = 8;
const MAX_CALLS_PER_ROUND = 8;
// Metadata only: the custom stream function is the sole inference path.
const model: Model<'openai-completions'> = {
  id: 'local-lfm2.5', name: 'Local LFM2.5', api: 'openai-completions', provider: 'local',
  baseUrl: '', reasoning: false, input: ['text'], contextWindow: 4096, maxTokens: 256,
  cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0 },
};

function assistant(content: AssistantMessage['content'] = []): AssistantMessage {
  return {
    role: 'assistant', content, api: model.api, provider: model.provider, model: model.id,
    timestamp: Date.now(), stopReason: 'stop',
    usage: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, totalTokens: 0,
      cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, total: 0 } },
  };
}

/** Only a complete native call list is executable; values must be JSON, never expressions. */
function parseCalls(raw: string, tools: Tool[]): { name: string; arguments: JsonObject }[] | undefined {
  const text = raw.trim();
  if (!text.includes('<|tool_call')) return undefined;
  if (!text.startsWith(START) || !text.endsWith(END)) throw new Error('Malformed tool call envelope');
  const body = text.slice(START.length, -END.length).trim();
  let i = 0;
  const fail = (): never => { throw new Error('Malformed native tool call'); };
  const space = () => { while (/\s/.test(body[i] ?? '') && i < body.length) i++; };
  const take = (token: string) => { space(); if (!body.startsWith(token, i)) fail(); i += token.length; };
  const identifier = () => {
    space();
    const match = /^[A-Za-z_][A-Za-z0-9_]*/.exec(body.slice(i));
    if (!match) return fail();
    i += match[0].length;
    return match[0];
  };
  const value = (): JsonValue => {
    space();
    // LFM's native template uses single-quoted strings, not JS expressions.
    if (body[i] === "'") {
      i++;
      let result = '';
      while (i < body.length) {
        const c = body[i++];
        if (c === "'") return result;
        if (c !== '\\') result += c;
        else {
          const escaped = body[i++];
          if (escaped === 'n') result += '\n';
          else if (escaped === 'r') result += '\r';
          else if (escaped === "'" || escaped === '\\') result += escaped;
          else fail();
        }
      }
      return fail();
    }
    const start = i;
    const stack: string[] = [];
    let quoted = false;
    let escaped = false;
    for (; i < body.length; i++) {
      const c = body[i];
      if (quoted) {
        if (escaped) escaped = false;
        else if (c === '\\') escaped = true;
        else if (c === '"') quoted = false;
      } else if (c === '"') quoted = true;
      else if ((c === ',' || c === ')') && stack.length === 0) break;
      else if (c === '[' || c === '{') stack.push(c === '[' ? ']' : '}');
      else if (c === ']' || c === '}') { if (stack.pop() !== c) fail(); }
    }
    if (quoted || stack.length) fail();
    try { return JSON.parse(body.slice(start, i)); } catch { return fail(); }
  };
  const calls: { name: string; arguments: JsonObject }[] = [];
  take('[');
  do {
    const name = identifier();
    take('(');
    const args: JsonObject = Object.create(null);
    space();
    if (body[i] === '"' || body[i] === "'") {
      // LFM may omit the keyword for a single string argument. Only bind it
      // when the local schema has exactly one possible parameter.
      const properties = tools.find(tool => tool.name === name)?.parameters.properties;
      const keys = properties && typeof properties === 'object' ? Object.keys(properties) : [];
      if (keys.length !== 1) fail();
      args[keys[0]] = value();
    } else if (body[i] !== ')') {
      while (true) {
        const key = identifier();
        if (Object.hasOwn(args, key) || ['__proto__', 'constructor', 'prototype'].includes(key)) fail();
        take('=');
        args[key] = value();
        space();
        if (body[i] !== ',') break;
        i++;
      }
    }
    take(')');
    calls.push({ name, arguments: args });
    if (calls.length > MAX_CALLS_PER_ROUND) throw new Error('Too many tool calls');
    space();
    if (body[i] !== ',') break;
    i++;
  } while (true);
  take(']');
  space();
  if (i !== body.length) fail();
  return calls;
}

/** Race uncooperative callbacks too; late settlement cannot advance this turn. */
function cancellable<T>(work: () => Promise<T>, signal: AbortSignal): Promise<T> {
  signal.throwIfAborted();
  return new Promise((resolve, reject) => {
    const abort = () => reject(signal.reason);
    signal.addEventListener('abort', abort, { once: true });
    Promise.resolve().then(() => { signal.throwIfAborted(); return work(); }).then(resolve, reject)
      .finally(() => signal.removeEventListener('abort', abort));
  });
}

export async function runTurn(
  history: Turn[], question: string,
  generate: (messages: Turn[], signal: AbortSignal) => Promise<string>,
  tools: Tool[], signal: AbortSignal,
): Promise<string> {
  signal.throwIfAborted();
  const transcript: Turn[] = [...history.map(turn => ({ ...turn })), { role: 'user', content: question }];
  const definitions = new Map<string, { tool: Tool; validate: ReturnType<typeof compile> }>();
  for (const tool of tools) {
    if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(tool.name) || definitions.has(tool.name)) {
      throw new Error('Invalid or duplicate tool name');
    }
    definitions.set(tool.name, { tool, validate: compile(tool.parameters, { coerce: false, unresolvedRefs: 'reject' }) });
  }
  let failure: unknown;
  let failed = false;
  let answer: string | undefined;
  let rounds = 0;
  const executable: AgentTool[] = tools.map(tool => ({
    ...tool, label: tool.name,
    execute: async (_id, args) => {
      if (failed) throw failure;
      try {
        const result = await cancellable(() => tool.execute(args as Record<string, unknown>, signal), signal);
        signal.throwIfAborted();
        if (typeof result !== 'string') throw new Error('Tool result must be text');
        transcript.push({ role: 'tool', content: result });
        return { content: [{ type: 'text', text: result }], details: undefined };
      } catch (error) {
        failed = true;
        failure = error;
        throw error;
      }
    },
  }));
  const streamFn: StreamFn = async () => {
    const stream = new AssistantMessageEventStream();
    const message = assistant();
    try {
      const raw = await cancellable(() => generate(transcript.map(turn => ({ ...turn })), signal), signal);
      signal.throwIfAborted();
      if (typeof raw !== 'string' || !raw.trim()) throw new Error('Empty assistant response');
      const calls = parseCalls(raw, tools);
      if (calls) {
        if (++rounds > MAX_TOOL_ROUNDS) throw new Error('Tool round limit exceeded');
        // Validate the entire batch before allowing any side effect.
        for (const call of calls) {
          const definition = definitions.get(call.name);
          if (!definition) throw new Error(`Unknown tool: ${call.name}`);
          if (!definition.validate.check(call.arguments)) throw new Error(`Invalid arguments: ${call.name}`);
        }
        message.content = calls.map((call, index) => ({ type: 'toolCall', id: `${rounds}-${index}`, ...call }));
        message.stopReason = 'toolUse';
      } else {
        message.content = [{ type: 'text', text: raw }];
        answer = raw;
      }
      transcript.push({ role: 'assistant', content: raw });
      stream.push({ type: 'done', reason: message.stopReason as 'stop' | 'toolUse', message });
    } catch (error) {
      failed = true;
      failure = error;
      message.stopReason = signal.aborted ? 'aborted' : 'error';
      message.errorMessage = error instanceof Error ? error.message : String(error);
      stream.push({ type: 'error', reason: message.stopReason, error: message });
    }
    return stream;
  };
  await runAgentLoop([{ role: 'user', content: question, timestamp: Date.now() }],
    { messages: [], tools: executable },
    { model, convertToLlm: messages => messages, toolExecution: 'sequential',
      finishTurn: ({ toolResults }) => {
        if (toolResults.some(result => result.isError)) {
          failed = true;
          failure ??= new Error('Tool execution failed');
          return { action: 'end' };
        }
      } },
    () => {}, signal, streamFn);
  signal.throwIfAborted();
  if (failed) throw failure;
  if (answer === undefined) throw new Error('No final assistant response');
  return answer;
}
