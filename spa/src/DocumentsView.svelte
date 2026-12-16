<script lang="ts">
  import { Banner, Empty, LoadGate, SectionHeader } from '@tracon/ui/svelte';
  import { ICON } from '@tracon/ui/icons';
  import { tick, type Snippet } from 'svelte';
  import FieldInput from './FieldInput.svelte';
  import { api, message, type Approval, type HojaDocument, type TypeStatus } from './lib/api';
  import { age, authorText, focusInvalid, formOf, formValues, fromForm, href, isEmpty, missingRequired, patch, titleOf, when } from './lib/views';

  let { types, onchange, workspace = '', nav }: { types: TypeStatus[]; onchange: () => void; workspace?: string; nav?: Snippet } = $props();

  const usable = $derived(types.filter(t => t.config));
  let documents = $state<HojaDocument[]>([]);
  let error = $state('');
  let loaded = $state(false);
  let loadError = $state<string | null>(null);
  let creating = $state(false);
  let newType = $state('');
  let newTitle = $state('');
  let form = $state<Record<string, string | boolean>>({});
  let busy = $state(false);

  const newConfig = $derived(usable.find(t => t.name === newType)?.config ?? null);

  // Agents' cards on each document: suggestions waiting on you.
  let suggestions = $state<Map<string, number>>(new Map());
  // The documents under a pill header per type, in the order types are listed.
  const groups = $derived.by(() => {
    const order = [...types.map(t => t.name), ...documents.map(d => d.type)];
    const names = [...new Set(order)].filter(name => documents.some(d => d.type === name));
    return names.map(name => ({ name, title: titleOf(name, types.find(t => t.name === name)?.config ?? undefined), docs: documents.filter(d => d.type === name) }));
  });

  async function load() {
    try {
      api.approvals('pending').then((list: Approval[]) => {
        const counts = new Map<string, number>();
        for (const a of list) if (a.target_id && a.action.startsWith('document')) counts.set(a.target_id, (counts.get(a.target_id) ?? 0) + 1);
        suggestions = counts;
      }).catch(() => {});
      documents = await api.documents();
      loaded = true;
      loadError = null;
    } catch (e) { loadError = message(e, 'Could not load documents.'); }
  }

  function startNew() {
    creating = true;
    newType = usable[0]?.name ?? '';
    newTitle = '';
    missing = [];
    titleChecked = false;
  }

  $effect(() => { form = newConfig ? formOf(newConfig.document.fields, {}) : {}; missing = []; titleChecked = false; });

  // Fields left empty at the last press of Create; a mark clears once its field holds a value.
  let missing = $state<string[]>([]);
  let titleChecked = $state(false);
  const titleMissing = $derived(titleChecked && !newTitle.trim());

  async function create(event: SubmitEvent) {
    event.preventDefault();
    if (!newConfig) return;
    const formEl = event.currentTarget as HTMLFormElement;
    titleChecked = true;
    missing = missingRequired(newConfig.document.fields, formValues(newConfig.document.fields, form));
    if (missing.length || !newTitle.trim()) {
      await tick();
      focusInvalid(formEl);
      return;
    }
    busy = true;
    error = '';
    try {
      const doc = await api.createDocument(newType, newTitle, patch(newConfig.document.fields, {}, form));
      onchange();
      location.hash = href({ view: 'document', id: doc.id });
    } catch (e) { error = message(e, 'Could not create the document.'); }
    finally { busy = false; }
  }

  $effect(() => { load(); });
</script>

<header class="phead">
  <h1 class="h4">Documents <b>{documents.length} {documents.length === 1 ? 'document' : 'documents'}{workspace ? ` · workspace ${workspace}` : ''}</b></h1>
  <span class="grow"></span>
  <button class="btn p" onclick={startNew} disabled={!usable.length}>New document</button>
</header>
{@render nav?.()}

{#if error}<Banner tone="crit" role="alert">{error}</Banner>{/if}
{#if !usable.length}
  <Empty>No document types are accepted yet. Review them under <a class="lnk" href={href({ view: 'types' })}>Types</a>.</Empty>
{/if}

{#if creating && newConfig}
  <form class="card form" onsubmit={create}>
    <h2>New document</h2>
    <div class="fields">
      <div class="field">
        <label class="lbl-caps flabel" for="new-type">Type</label>
        <select class="select" id="new-type" bind:value={newType}>
          {#each usable as t (t.name)}<option value={t.name}>{titleOf(t.name, t.config ?? undefined)}</option>{/each}
        </select>
      </div>
      <div class="field">
        <label class="lbl-caps flabel" for="new-title">Title <span class="required">*</span></label>
        <input class="input" id="new-title" bind:value={newTitle}
          aria-invalid={titleMissing ? 'true' : undefined} aria-describedby={titleMissing ? 'new-title-note' : undefined} />
        {#if titleMissing}<small class="note crit" id="new-title-note">Required.</small>{/if}
      </div>
      {#each Object.entries(newConfig.document.fields) as [name, field] (name)}
        <FieldInput {name} {field} config={newConfig} bind:value={form[name]} disabled={busy}
          invalid={missing.includes(name) && isEmpty(fromForm(field, form[name] ?? ''))} />
      {/each}
    </div>
    <div class="form-actions">
      <button class="btn p" type="submit" disabled={busy}>Create</button>
      <button class="btn" type="button" onclick={() => creating = false}>Cancel</button>
    </div>
  </form>
{/if}

<LoadGate status={{ loaded, error: loadError }} what="documents" onretry={load}>
  {#each groups as group (group.name)}
    <section class="doc-group">
      <SectionHeader variant="pill" detail={group.docs.length}>{group.title.toLowerCase()}</SectionHeader>
      <ul class="doc-list">
        {#each group.docs as doc (doc.id)}
          {@const waiting = suggestions.get(doc.id) ?? 0}
          <!-- Amber when it waits on you: agents' suggestions, or a change since you approved it. -->
          <li>
            <a class="qrow gutter {waiting || (!doc.approved && doc.approved_at) ? 'tone-wait' : 'tone-none'}" href={href({ view: 'document', id: doc.id })}>
              <span class="age" title={`Updated ${when(doc.updated_at)}`}>{age(doc.updated_at)}</span>
              <span class="gi" aria-hidden="true">{ICON.read}</span>
              <span class="doc">
                <span class="ti label">{#if waiting}<em>{waiting} {waiting === 1 ? 'suggestion' : 'suggestions'}</em>{/if}{doc.title}</span>
                <span class="qrow-meta">
                  {#if doc.approved}<span class="chip solid ok">approved</span>{:else if doc.approved_at}<span class="chip solid wait">changed since approval</span>{:else}<span class="chip solid">draft</span>{/if}
                  <span class="badge author {doc.created_by?.author}">{authorText(doc.created_by)}</span>
                  <span>updated {when(doc.updated_at)}</span>
                </span>
              </span>
              <span class="side"><span class="lnk">Open</span></span>
            </a>
          </li>
        {/each}
      </ul>
    </section>
  {:else}
    <Empty>No documents yet.</Empty>
  {/each}
</LoadGate>
