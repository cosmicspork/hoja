<script lang="ts">
  import { Banner, Empty, SectionHeader, Toggle, WordDiff } from '@tracon/ui/svelte';
  import { ICON } from '@tracon/ui/icons';
  import type { Snippet } from 'svelte';
  import { untrack } from 'svelte';
  import FieldInput from './FieldInput.svelte';
  import { api, message, type Approval, type FieldConfig, type HojaRecord, type TypeStatus, type Value } from './lib/api';
  import { mergeApprovals, pendingShown } from './lib/approvals';
  import { age, fromForm, href, recordLabel, titleOf, toForm, valueDiff, viaText, when, type DiffPart } from './lib/views';

  // `pending` is the count the app polls for the sidebar, and `polled`
  // changes on each of its polls: the list reloads when the count differs
  // from the cards shown, so it follows the store without a timer of its own.
  let { types, onchange, pending: polledCount = null, polled = 0, nav }: {
    nav?: Snippet;
    types: TypeStatus[];
    onchange: () => void;
    pending?: number | null;
    polled?: number;
  } = $props();

  let approvals = $state<Approval[]>([]);
  let records = $state<HojaRecord[]>([]);
  let showDecided = $state(false);
  let error = $state('');
  let busy = $state('');
  let editing = $state<Record<string, Record<string, string | boolean>>>({});
  let reasons = $state<Record<string, string>>({});
  // Cards being edited here that were decided elsewhere: kept on screen.
  let gone = $state(new Set<string>());
  let loaded = $state(false);

  const pending = $derived(approvals.filter(a => a.state === 'pending'));
  const decided = $derived(approvals.filter(a => a.state !== 'pending').reverse().slice(0, 30));
  const byId = $derived(new Map(records.map(r => [r.id, r])));

  const actionText: Record<Approval['action'], string> = {
    'record.create': 'wants to create',
    'record.update': 'suggests a change to',
    'document.create': 'wants to create a document',
    'document.update': 'suggests a change to a document',
    'document.select': 'suggests a selection for'
  };

  function config(approval: Approval) {
    return types.find(t => t.name === approval.type)?.config ?? null;
  }

  function fieldConfigs(approval: Approval): Record<string, FieldConfig> {
    const c = config(approval);
    if (!c) return {};
    if (approval.action.startsWith('document')) return c.document.fields;
    const kind = approval.payload.kind ?? approval.current?.kind ?? '';
    return c.kinds[kind]?.fields ?? {};
  }

  function startEdit(approval: Approval) {
    const fields = fieldConfigs(approval);
    const form: Record<string, string | boolean> = {};
    for (const [name, value] of Object.entries(approval.payload.fields ?? {})) {
      if (fields[name]) form[name] = toForm(fields[name], value ?? undefined);
    }
    if (approval.payload.title !== undefined) form.__title = approval.payload.title;
    editing[approval.id] = form;
  }

  function editedPayload(approval: Approval): Approval['payload'] | undefined {
    const form = editing[approval.id];
    if (!form) return undefined;
    const fields = fieldConfigs(approval);
    const out: Approval['payload'] = { ...approval.payload };
    if (approval.payload.fields) {
      out.fields = Object.fromEntries(Object.keys(approval.payload.fields).map(name => [name, fromForm(fields[name], form[name] ?? '')])) as Record<string, Value>;
    }
    if (typeof form.__title === 'string') out.title = form.__title;
    return out;
  }

  // A refresh replaces the list with the store's, keeping a card being
  // edited in place; one decided elsewhere stays, marked. A failed refresh
  // keeps the list as it is.
  async function load() {
    try {
      const [fetched, fetchedRecords] = await Promise.all([api.approvals(), api.records()]);
      const merged = mergeApprovals(approvals, fetched, id => id in editing);
      approvals = merged.approvals;
      gone = merged.gone;
      records = fetchedRecords;
      loaded = true;
      error = '';
    } catch (e) { error = message(e, 'Could not load cards.'); }
  }

  $effect(() => {
    void polled;
    const count = polledCount;
    untrack(() => {
      // Never while a card is being decided: its request settles first.
      if (count === null || !loaded || busy) return;
      if (count !== pendingShown(approvals, gone)) load();
    });
  });

  function dismiss(approval: Approval) {
    delete editing[approval.id];
    approvals = approvals.filter(a => a.id !== approval.id);
    gone.delete(approval.id);
    gone = new Set(gone);
  }

  async function decide(approval: Approval, decision: 'accept' | 'reject' | 'request_changes') {
    busy = approval.id;
    error = '';
    try {
      const reason = reasons[approval.id]?.trim() || null;
      await api.decide(approval.id, decision, reason, decision === 'accept' ? editedPayload(approval) : undefined);
      delete editing[approval.id];
      await load();
      onchange();
    } catch (e) { error = message(e, 'Could not decide the card.'); }
    finally { busy = ''; }
  }

  function targetLabel(approval: Approval): string {
    const c = config(approval);
    if (approval.action.startsWith('record') && approval.target_id) {
      const record = byId.get(approval.target_id);
      return record ? recordLabel(c, record) : 'a deleted record';
    }
    if (approval.action === 'record.create') return `a ${approval.payload.kind} record`;
    return approval.current?.title ?? approval.payload.title ?? '';
  }

  function selectionLabel(id: string): string {
    const r = byId.get(id);
    return r ? recordLabel(types.find(t => t.name === r.type)?.config, r) : id;
  }

  function refLabel(value: Value | null | undefined): string | null {
    return typeof value === 'string' ? selectionLabel(value) : null;
  }

  $effect(() => { untrack(load); });
</script>

{#snippet diff(parts: DiffPart[])}{#if parts.length && parts.every(p => p.kind === 'same')}<span class="muted">unchanged</span>{:else}<span class="diff">{#each parts as part, i (i)}<span class={part.kind}>{part.text}</span>{/each}</span>{/if}{/snippet}

{#snippet changes(approval: Approval, payload: Approval['payload'])}
  {@const fields = fieldConfigs(approval)}
  <table class="changes">
    <thead><tr><th>Field</th><th>{approval.current ? 'Change' : 'Proposed'}</th></tr></thead>
    <tbody>
      {#if payload.title !== undefined}
        <tr><td>Title</td><td><WordDiff before={approval.current?.title ?? ''} after={payload.title} /></td></tr>
      {/if}
      {#each Object.entries(payload.fields ?? {}) as [name, value] (name)}
        <tr>
          <td>{titleOf(name, fields[name])}{#if fields[name]?.type === 'ref'} <span class="muted">(record)</span>{/if}</td>
          <td>
            {#if fields[name]?.type === 'ref'}
              {@render diff(valueDiff(refLabel(approval.current?.fields?.[name]), refLabel(value)))}
            {:else if typeof value === 'string' && typeof (approval.current?.fields?.[name] ?? '') === 'string'}
              <WordDiff before={String(approval.current?.fields?.[name] ?? '')} after={value} />
            {:else}
              {@render diff(valueDiff(approval.current?.fields?.[name], value))}
            {/if}
            {#if (value === null || value === undefined) && approval.current?.fields?.[name] !== undefined}<span class="muted"> (cleared)</span>{/if}
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
{/snippet}

<header class="phead">
  <h1 class="h4">Approvals <b>{pending.length} waiting on you · cards from agents</b></h1>
  <span class="grow"></span>
  <div class="actions">
    <button class="lnk" onclick={load}>Reload</button>
    <Toggle checked={showDecided} title="Show decided" onchange={(v) => (showDecided = v)} />
  </div>
</header>
{@render nav?.()}

{#if error}<Banner tone="crit" role="alert">{error}</Banner>{/if}

{#each pending as approval (approval.id)}
  {@const form = editing[approval.id]}
  {@const fields = fieldConfigs(approval)}
  {@const c = config(approval)}
  {@const elsewhere = gone.has(approval.id)}
  <!-- Tracon's queue row: amber while it waits on you, quiet once stale. The
       answers sit in the fixed slots Home's decision cards use (open, no,
       yes), so Reject and Accept line up down the list. -->
  <article class="qrow gutter on-s1 approval {approval.stale ? 'tone-dim' : 'tone-wait'}">
    <span class="age" title={when(approval.created_at)}>{age(approval.created_at)}</span>
    <span class="gi" aria-hidden="true">{approval.action.startsWith('document') ? ICON.read : ICON.edit}</span>
    <div class="body">
    <div class="ti"><span class="badge author agent">{approval.agent}</span> {actionText[approval.action]} {targetLabel(approval)}</div>
    <div class="qrow-meta"><span>{titleOf(approval.type, c ?? undefined)}</span><span>{when(approval.created_at)}</span>{#if approval.via}<span title={approval.via.node}>{viaText(approval.via)}</span>{/if}</div>
    {#if approval.note}<p class="note">“{approval.note}”</p>{/if}
    {#if elsewhere}<Banner tone="crit">This card was already decided elsewhere, so your edit can't be used. <b>Dismiss it</b><i>Copy anything you want to keep first.</i></Banner>{/if}
    {#if approval.stale && !elsewhere}<Banner tone="crit">This changed since the agent read it, so it can't be accepted. <b>Reject it or request changes</b><i>The agent resubmits against the current version.</i></Banner>{/if}

    {#if approval.action === 'document.select'}
      {@const now = approval.current?.sections?.find(s => s.name === approval.payload.section)?.record_ids ?? []}
      {@const proposed = approval.payload.record_ids ?? []}
      <div class="compare">
        <div><h4>Now: {approval.payload.section}</h4><ol>{#each now as rid, i (i)}<li class:dropped={!proposed.includes(rid)}>{selectionLabel(rid)}</li>{:else}<li class="muted">empty</li>{/each}</ol></div>
        <div><h4>Proposed</h4><ol>{#each proposed as rid, i (i)}<li class:added={!now.includes(rid)}>{selectionLabel(rid)}</li>{:else}<li class="muted">empty</li>{/each}</ol></div>
      </div>
    {:else if form && c}
      <div class="fields">
        {#if form.__title !== undefined}
          <div class="field wide"><label class="lbl-caps flabel" for="t-{approval.id}">Title</label><input class="input" id="t-{approval.id}" bind:value={editing[approval.id].__title} /></div>
        {/if}
        {#each Object.keys(approval.payload.fields ?? {}) as name (name)}
          {#if fields[name]}<FieldInput {name} field={fields[name]} config={c} {records} bind:value={editing[approval.id][name]} />{/if}
        {/each}
      </div>
      {@const edited = editedPayload(approval)}
      <h4 class="subhead-small">Your edit against what's there now</h4>
      {@render changes(approval, edited ?? approval.payload)}
    {:else}
      {@render changes(approval, approval.payload)}
    {/if}

    <input class="input reason" placeholder="Reason or notes for the agent" bind:value={reasons[approval.id]} disabled={elsewhere} />
    </div>
    <div class="side">
      <div class="slots">
        <span class="slot">{#if approval.target_id && approval.action.startsWith('document')}<a class="lnk" href={href({ view: 'document', id: approval.target_id })} title="Open the document">Open</a>{/if}</span>
        <span class="slot"><button class="lnk d" onclick={() => decide(approval, 'reject')} disabled={busy === approval.id || elsewhere}>Reject</button></span>
        <span class="slot"><button class="btn p" onclick={() => decide(approval, 'accept')} disabled={busy === approval.id || approval.stale || elsewhere}>{form ? 'Accept with edits' : 'Accept'}</button></span>
        <div class="extra">
          {#if elsewhere}
            <button class="btn" onclick={() => dismiss(approval)}>Dismiss</button>
          {:else if approval.action !== 'document.select'}
            {#if form}<button class="lnk" onclick={() => delete editing[approval.id]}>Discard edits</button>{:else}<button class="lnk" onclick={() => startEdit(approval)} disabled={approval.stale}>Edit</button>{/if}
          {/if}
          <button class="lnk" onclick={() => decide(approval, 'request_changes')} disabled={busy === approval.id || elsewhere}>Request changes</button>
        </div>
      </div>
    </div>
  </article>
{:else}
  <Empty>No cards waiting. Agents' suggestions show up here.</Empty>
{/each}

{#if showDecided}
  <SectionHeader variant="pill" class="subhead" detail={decided.length}>decided</SectionHeader>
  <ul class="decided">
    {#each decided as approval (approval.id)}
      <li>
        <span class="badge {approval.state === 'accepted' ? 'ok' : approval.state === 'rejected' ? 'bad' : 'run'}">{approval.state.replace('_', ' ')}</span>
        <span class="badge author agent">{approval.agent}</span> {actionText[approval.action]} {targetLabel(approval)}
        {#if approval.edited}<span class="badge">edited</span>{/if}
        {#if approval.reason}<span class="muted">“{approval.reason}”</span>{/if}
        <span class="muted right">{when(approval.decided_at)}</span>
      </li>
    {:else}
      <li class="empty">Nothing decided yet.</li>
    {/each}
  </ul>
{/if}
