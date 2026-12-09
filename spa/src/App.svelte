<script lang="ts">
  import { framed } from '@tracon/ui';
  import { Banner, Empty, SectionNav } from '@tracon/ui/svelte';
  import { onMount } from 'svelte';
  import ApprovalsView from './ApprovalsView.svelte';
  import DocumentView from './DocumentView.svelte';
  import DocumentsView from './DocumentsView.svelte';
  import RecordsView from './RecordsView.svelte';
  import TypesView from './TypesView.svelte';
  import { api, message, type AppState } from './lib/api';
  import { href, kindGroups, parseRoute, sectionOf, titleOf, type Route, type Section } from './lib/views';

  let app = $state<AppState | null>(null);
  let route = $state<Route>(parseRoute(location.hash));
  let loadError = $state('');
  let documentType = $state<string | null>(null);
  // Counts this page's polls, so a view can follow each one.
  let polls = $state(0);

  const accepted = $derived((app?.types ?? []).filter(t => t.config));
  const pendingTypes = $derived([...(app?.types ?? []), ...(app?.templates ?? [])].filter(t => t.state === 'new' || t.state === 'changed').length);

  async function refresh() {
    try {
      app = await api.state();
      polls += 1;
      loadError = '';
    } catch (e) { loadError = message(e, 'Could not reach hoja.'); }
  }

  function configOf(name: string | null) {
    return accepted.find(t => t.name === name)?.config ?? null;
  }

  $effect(() => {
    const r = route;
    if (r.view !== 'document') { documentType = null; return; }
    api.document(r.id).then(v => { documentType = v.document.type; }).catch(() => { documentType = null; });
  });

  onMount(() => {
    const onHash = () => { route = parseRoute(location.hash); };
    window.addEventListener('hashchange', onHash);
    refresh();
    // Agents open cards while the page is open; keep the count current.
    const timer = window.setInterval(refresh, 15000);
    return () => { window.removeEventListener('hashchange', onHash); window.clearInterval(timer); };
  });

  const groups = $derived(kindGroups(accepted));
  // The workspace as the page head names it: its folder's name.
  const workspace = $derived(app ? app.workspace.replace(/\/+$/, '').split('/').pop() || app.workspace : '');
  // The last record kind opened, so Records goes back to it.
  let lastKind = $state<{ type: string; kind: string } | null>(null);
  $effect(() => { if (route.view === 'records') lastKind = { type: route.type, kind: route.kind }; });

  function goSection(section: Section) {
    if (section === 'records') {
      const first = lastKind ?? (groups[0] ? { type: groups[0].type, kind: groups[0].kinds[0].kind } : null);
      if (first) location.hash = href({ view: 'records', ...first });
      return;
    }
    location.hash = href({ view: section } as Route);
  }

  function active(test: Partial<Route> & { view: Route['view'] }): boolean {
    if (test.view === 'documents') return route.view === 'documents' || route.view === 'document';
    if (route.view !== test.view) return false;
    if (test.view === 'records' && route.view === 'records') {
      const t = test as { type?: string; kind?: string };
      return route.type === t.type && route.kind === t.kind;
    }
    return true;
  }
</script>

<!-- Framed by Tracon, its rail is the only one: the sections are one compact
     nav under each page head, and a record kind is a pick beside it. Opened
     on its own, hoja keeps its sidebar. -->
{#snippet sectionNav()}
  <SectionNav
    label="Sections"
    sections={[
      { value: 'documents', label: 'Documents' },
      { value: 'approvals', label: 'Approvals', count: app?.pending_approvals || undefined, wait: Boolean(app?.pending_approvals) },
      { value: 'records', label: 'Records' },
      { value: 'types', label: 'Types', count: pendingTypes || undefined, wait: pendingTypes > 0 }
    ] satisfies { value: Section; label: string; count?: number; wait?: boolean }[]}
    value={sectionOf(route)}
    onchange={goSection}
  >
    {#if route.view === 'records' && groups.length}
      {@const r = route}
      <label class="pick"><span>kind</span><select class="select" aria-label="Record kind" value={`${r.type}/${r.kind}`} onchange={(e) => { const [type, kind] = e.currentTarget.value.split('/'); location.hash = href({ view: 'records', type, kind }); }}>
        {#each groups as g (g.type)}
          <optgroup label={g.title}>{#each g.kinds as k (k.kind)}<option value={`${g.type}/${k.kind}`}>{k.title}</option>{/each}</optgroup>
        {/each}
      </select></label>
    {/if}
  </SectionNav>
{/snippet}

<div class="app-shell" class:framed>
  {#if !framed}
  <nav class="sidebar" aria-label="Sections">
    <a class="nav" class:active={active({ view: 'documents' })} href={href({ view: 'documents' })}>Documents</a>
    <a class="nav" class:active={active({ view: 'approvals' })} href={href({ view: 'approvals' })}>
      Approvals {#if app?.pending_approvals}<span class="count" title="Waiting on you">{app.pending_approvals}</span>{/if}
    </a>
    {#each accepted as t (t.name)}
      <p class="nav-group">{titleOf(t.name, t.config ?? undefined)}</p>
      {#each Object.entries(t.config?.kinds ?? {}) as [kind, kindConfig] (kind)}
        <a class="nav sub" class:active={active({ view: 'records', type: t.name, kind } as Route)} href={href({ view: 'records', type: t.name, kind })}>{titleOf(kind, kindConfig)}</a>
      {/each}
    {/each}
    <a class="nav settings" class:active={active({ view: 'types' })} href={href({ view: 'types' })}>
      Types {#if pendingTypes}<span class="count" title="Waiting on you">{pendingTypes}</span>{/if}
    </a>
    {#if app}<p class="workspace" title={app.workspace}>{app.owner ?? 'Workspace'}<br /><span>{app.workspace}</span></p>{/if}
  </nav>
  {/if}

  <main class="content">
    <!-- A failed poll keeps the page under its error, so work in progress survives it. -->
    {#if loadError}
      <Banner tone="crit" role="alert">{loadError}</Banner>
    {/if}
    {#if app?.read_only}
      <Banner tone="info" role="status" detail="changes are made in hoja's page on the node that owns the data">A read copy of data another Tracon node owns</Banner>
    {/if}
    {#if !app}
      {#if !loadError}<Empty loading>Loading…</Empty>{/if}
    {:else if route.view === 'documents'}
      <DocumentsView types={app.types} {workspace} onchange={refresh} nav={framed ? sectionNav : undefined} />
    {:else if route.view === 'document'}
      {@const config = configOf(documentType)}
      {#if config}
        {#key route.id}<DocumentView nav={framed ? sectionNav : undefined} id={route.id} {config} configs={Object.fromEntries(accepted.map(t => [t.name, t.config!]))} onchange={refresh} />{/key}
      {:else}
        <Empty loading>Loading…</Empty>
      {/if}
    {:else if route.view === 'records'}
      {@const config = configOf(route.type)}
      {#if config?.kinds[route.kind]}
        <RecordsView nav={framed ? sectionNav : undefined} typeName={route.type} kind={route.kind} {config} selectedId={route.id} onchange={refresh} />
      {:else}
        <p class="empty">That record kind isn't in an accepted type.</p>
      {/if}
    {:else if route.view === 'approvals'}
      <ApprovalsView nav={framed ? sectionNav : undefined} types={app.types} onchange={refresh} pending={app.pending_approvals} polled={polls} />
    {:else if route.view === 'types'}
      <TypesView nav={framed ? sectionNav : undefined} types={app.types} typesError={app.types_error} templates={app.templates} templatesError={app.templates_error} onchange={refresh} />
    {/if}
  </main>
</div>
