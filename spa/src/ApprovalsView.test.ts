import { afterEach, beforeEach, expect, test } from 'bun:test';
import { flushSync, mount, tick, unmount } from 'svelte';
import ApprovalsView from './ApprovalsView.svelte';
import type { Approval, TypeStatus } from './lib/api';
import { reactive } from './test/props.svelte';

// The Approvals view as App mounts it, with the store behind a fake fetch.
// App's 15 second poll is played by setting `pending` and `polled`.

function card(id: string, state: Approval['state'] = 'pending'): Approval {
  return {
    id, action: 'record.update', type: 't', target_id: 'r1', base_version: 1, payload: { fields: { name: `name ${id}` } },
    agent: 'agent', note: `note ${id}`, state, reason: null, edited: false, result: null,
    created_at: '2026-12-01T10:00:00Z', decided_at: state === 'pending' ? null : '2026-12-01T10:05:00Z', stale: false,
    current: { kind: 'item', title: `record ${id}`, fields: { name: 'before' }, version: 1 }
  };
}

const types: TypeStatus[] = [{
  name: 't', state: 'accepted', file_hash: null, accepted_hash: null, accepted_at: null, error: null,
  config: {
    first_draft: 'human', agent_direct: false, filename: 't', exports: [],
    kinds: { item: { fields: { name: { type: 'string', required: false, person_only: false } } } },
    document: { fields: {}, sections: [] }
  }
}];

let store: Approval[] = [];
let failing = false;
let target: HTMLElement;
let view: Record<string, unknown>;
let props: { types: TypeStatus[]; onchange: () => void; pending: number | null; polled: number };
const realFetch = globalThis.fetch;

beforeEach(() => {
  store = [card('a'), card('b')];
  failing = false;
  globalThis.fetch = (async (input: RequestInfo | URL) => {
    const path = String(input);
    if (failing) return new Response(JSON.stringify({ error: 'internal_error', message: 'hoja is not answering' }), { status: 503 });
    if (path.startsWith('api/approvals')) return Response.json(store.map(a => ({ ...a })));
    if (path.startsWith('api/records')) return Response.json([]);
    return new Response('{}', { status: 404 });
  }) as typeof fetch;
  target = document.createElement('div');
  document.body.append(target);
});

afterEach(() => {
  if (view) unmount(view);
  target.remove();
  globalThis.fetch = realFetch;
});

async function settle() {
  for (let i = 0; i < 5; i++) {
    await new Promise(r => setTimeout(r, 0));
    await tick();
    flushSync();
  }
}

async function open() {
  props = reactive({ types, onchange: () => {}, pending: store.length, polled: 0 });
  view = mount(ApprovalsView, { target, props });
  await settle();
}

/** App polls: the store's pending count, and a new poll. */
async function poll() {
  props.pending = store.filter(a => a.state === 'pending').length;
  props.polled += 1;
  await settle();
}

const article = (id: string) => [...target.querySelectorAll('article.approval')].find(a => a.querySelector('.note')?.textContent?.includes(`note ${id}`))!;
const button = (a: Element, label: string) => [...a.querySelectorAll('button')].find(b => b.textContent?.trim() === label) as HTMLButtonElement;

test('a card raised while the view is open appears on the next poll', async () => {
  await open();
  expect(target.querySelectorAll('article.approval')).toHaveLength(2);
  store.push(card('c'));
  await poll();
  expect(target.querySelectorAll('article.approval')).toHaveLength(3);
  expect(article('c')).toBeDefined();
});

test('a card decided elsewhere leaves on the same refresh', async () => {
  await open();
  store[0] = card('a', 'accepted');
  await poll();
  expect(target.querySelectorAll('article.approval')).toHaveLength(1);
  expect(target.textContent).not.toContain('note a');
});

test('a poll whose count matches the cards shown does not reload', async () => {
  await open();
  let calls = 0;
  const counting = globalThis.fetch;
  globalThis.fetch = ((...args: Parameters<typeof fetch>) => { calls += 1; return counting(...args); }) as typeof fetch;
  await poll();
  expect(calls).toBe(0);
});

test('a card being edited keeps its values, focus and node across a refresh', async () => {
  await open();
  button(article('a'), 'Edit').click();
  await settle();
  const input = article('a').querySelector('input[type="text"]') as HTMLInputElement;
  input.value = 'my edit';
  input.dispatchEvent(new Event('input', { bubbles: true }));
  input.focus();
  await settle();

  store.push(card('c'));
  await poll();
  expect(target.querySelectorAll('article.approval')).toHaveLength(3);
  const after = article('a').querySelector('input[type="text"]') as HTMLInputElement;
  expect(after).toBe(input);
  expect(after.value).toBe('my edit');
  expect(document.activeElement).toBe(input);
});

test('a card being edited that was decided elsewhere stays, says so, and cannot be decided', async () => {
  await open();
  button(article('a'), 'Edit').click();
  await settle();
  store[0] = card('a', 'rejected');
  await poll();
  const a = article('a');
  expect(a).toBeDefined();
  expect(a.textContent).toContain('already decided elsewhere');
  expect(button(a, 'Accept with edits').disabled).toBe(true);
  expect(button(a, 'Request changes').disabled).toBe(true);
  expect(button(a, 'Reject').disabled).toBe(true);
  // The store no longer counts it, so the next poll leaves it be.
  await poll();
  expect(article('a')).toBeDefined();
  button(a, 'Dismiss').click();
  await settle();
  expect(target.textContent).not.toContain('note a');
});

test('a failed refresh keeps the list, shows the error, and the next poll tries again', async () => {
  await open();
  store.push(card('c'));
  failing = true;
  await poll();
  expect(target.querySelectorAll('article.approval')).toHaveLength(2);
  expect(target.querySelector('[role="alert"]')?.textContent).toContain('hoja is not answering');
  failing = false;
  await poll();
  expect(target.querySelectorAll('article.approval')).toHaveLength(3);
  expect(target.querySelector('[role="alert"]')).toBeNull();
});
