<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Banner } from '@tracon/ui/svelte';
  import { ICON } from '@tracon/ui/icons';
  import { api, message, type HojaDocument, type PreviewPages, type TemplateChange, type TemplateStatus, type TypeChange, type TypeStatus } from './lib/api';
  import { saveBlob } from './lib/download';
  import { omitted, pageImages } from './lib/preview';
  import { collapse, lineDiff, titleOf, when } from './lib/views';

  let { types, typesError, templates, templatesError, onchange, nav }: {
    nav?: Snippet;
    types: TypeStatus[];
    typesError: string | null;
    templates: TemplateStatus[];
    templatesError: string | null;
    onchange: () => void;
  } = $props();

  let open = $state<TypeChange | null>(null);
  let openTemplate = $state<TemplateChange | null>(null);
  let error = $state('');
  let busy = $state(false);

  // Template preview: which type renders it, and from which data.
  let previewType = $state('');
  let previewSource = $state('');
  let previewDocs = $state<HojaDocument[]>([]);
  let pages = $state<PreviewPages | null>(null);
  let previewError = $state('');
  let previewing = $state(false);
  let downloading = $state(false);

  const stateText: Record<TypeStatus['state'], string> = {
    accepted: 'accepted',
    new: 'new file, not accepted',
    changed: 'file changed since you accepted it',
    missing: 'file removed; the accepted copy still applies'
  };

  // Types a template preview can render with: those using it, else any type
  // (a new template usually arrives with a new type file not accepted yet).
  const previewTypes = $derived(openTemplate
    ? (openTemplate.used_by.length ? openTemplate.used_by : types.map(t => t.name))
    : []);

  async function review(name: string) {
    try {
      openTemplate = null;
      open = await api.typeChange(name);
      error = '';
    } catch (e) { error = message(e, 'Could not read the type file.'); }
  }

  async function accept() {
    if (!open?.file_hash) return;
    busy = true;
    try {
      await api.acceptType(open.name, open.file_hash);
      open = null;
      onchange();
    } catch (e) { error = message(e, 'Could not accept the type.'); }
    finally { busy = false; }
  }

  async function reviewTemplate(path: string) {
    try {
      open = null;
      clearPreview();
      openTemplate = await api.templateChange(path);
      previewType = previewTypes[0] ?? '';
      previewSource = '';
      error = '';
      await loadPreviewDocs();
      if (previewType && openTemplate.file_hash && !openTemplate.error) await renderPreview();
    } catch (e) { error = message(e, 'Could not read the template.'); }
  }

  async function loadPreviewDocs() {
    previewDocs = previewType ? await api.documents(previewType).catch(() => []) : [];
  }

  function clearPreview() {
    pages = null;
    previewError = '';
  }

  // Page images rather than a framed PDF: Chrome runs no PDF viewer in a
  // sandboxed frame, which is how Tracon shows this page.
  async function renderPreview() {
    if (!openTemplate?.file_hash || !previewType) return;
    previewing = true;
    try {
      const next = await api.templatePreviewPages(openTemplate.path, openTemplate.file_hash, previewType, previewSource || undefined);
      clearPreview();
      pages = next;
    } catch (e) {
      clearPreview();
      previewError = message(e, 'Could not render the preview.');
    } finally { previewing = false; }
  }

  async function downloadPdf() {
    if (!openTemplate?.file_hash || !previewType) return;
    downloading = true;
    try {
      saveBlob(await api.templatePreview(openTemplate.path, openTemplate.file_hash, previewType, previewSource || undefined), 'template-preview.pdf');
    } catch (e) { previewError = message(e, 'Could not render the PDF.'); }
    finally { downloading = false; }
  }

  async function acceptTemplate() {
    if (!openTemplate?.file_hash) return;
    busy = true;
    try {
      await api.acceptTemplate(openTemplate.path, openTemplate.file_hash);
      openTemplate = null;
      clearPreview();
      onchange();
    } catch (e) { error = message(e, 'Could not accept the template.'); }
    finally { busy = false; }
  }

  function size(bytes: number | null): string {
    if (bytes === null) return 'none';
    return bytes < 1024 ? `${bytes} bytes` : `${(bytes / 1024).toFixed(1)} KiB`;
  }


  /** A row waits on you while its file is new or changed, and is critical once it is gone. */
  function rowTone(state: string): string {
    if (state === 'new' || state === 'changed') return 'tone-wait';
    if (state === 'missing') return 'tone-crit';
    return 'tone-none';
  }
</script>

<header class="phead">
  <h1 class="h4">Types <b>types/*.toml and templates/</b></h1>
</header>
{@render nav?.()}

{#if typesError}<Banner tone="crit" role="alert">{typesError}</Banner>{/if}
{#if error}<Banner tone="crit" role="alert">{error}</Banner>{/if}

<!-- One row each; amber while a file waits on you, red when it is gone.
     Accepted is the normal state and carries no badge. -->
<ul class="type-list">
  {#each types as t (t.name)}
    <li>
      <div class="qrow gutter {rowTone(t.state)}">
        <span class="age"></span>
        <span class="gi" aria-hidden="true">{ICON.read}</span>
        <span class="doc">
          <span class="ti">{titleOf(t.name, t.config ?? undefined)} <code>{t.name}</code></span>
          <span class="qrow-meta">
            {#if t.state !== 'accepted'}<span class="badge {t.state === 'missing' ? 'bad' : 'warn'}">{stateText[t.state]}</span>{/if}
            {#if t.config}
              <span>First draft: {t.config.first_draft === 'human' ? 'yours' : 'an agent’s'} ·
                kinds: {Object.keys(t.config.kinds).join(', ')} ·
                exports: {t.config.exports.join(', ')}{#if t.config.template} · template: {t.config.template}{/if}{#if t.accepted_at} · accepted {when(t.accepted_at)}{/if}</span>
            {/if}
          </span>
          {#if t.error}<pre class="error">{t.error}</pre>{/if}
        </span>
        <span class="side">
          {#if t.state === 'new' || t.state === 'changed'}
            <button class="btn" onclick={() => review(t.name)}>Review changes</button>
          {/if}
        </span>
      </div>
    </li>
  {:else}
    <li class="empty">No type files in this workspace's types/ directory.</li>
  {/each}
</ul>

{#if open}
  <section class="card diff">
    <div class="form-head">
      <h2>{open.name}.toml</h2>
      <div class="actions">
        <button class="btn p" onclick={accept} disabled={busy || !!open.error || !open.file_hash}>Accept this file</button>
        <button class="lnk" onclick={() => open = null}>Close</button>
      </div>
    </div>
    {#if open.error}<pre class="error">{open.error}</pre>{/if}
    <pre class="lines">{#each collapse(lineDiff(open.accepted_body ?? '', open.file_body ?? '')) as line, i (i)}<span class={line.kind}>{line.kind === 'add' ? '+ ' : line.kind === 'remove' ? '- ' : line.kind === 'skip' ? '⋯ ' : '  '}{line.text}
</span>{/each}</pre>
  </section>
{/if}

<h2 class="subhead">Templates</h2>
{#if templatesError}<Banner tone="crit" role="alert">{templatesError}</Banner>{/if}
<ul class="type-list">
  {#each templates as t (t.path)}
    <li>
      <div class="qrow gutter {rowTone(t.state)}">
        <span class="age"></span>
        <span class="gi" aria-hidden="true">{ICON.read}</span>
        <span class="doc">
          <span class="ti"><code>templates/{t.path}</code></span>
          <span class="qrow-meta">
            {#if t.state !== 'accepted'}<span class="badge {t.state === 'missing' ? 'bad' : 'warn'}">{stateText[t.state]}</span>{/if}
            <span>{#if t.used_by.length}Renders {t.used_by.map(n => titleOf(n, types.find(x => x.name === n)?.config ?? undefined)).join(', ')}{:else}Not used by an accepted type{/if}{#if t.accepted_at} · accepted {when(t.accepted_at)}{/if}</span>
          </span>
          {#if t.error}<pre class="error">{t.error}</pre>{/if}
        </span>
        <span class="side">
          {#if t.state === 'new' || t.state === 'changed'}
            <button class="btn" onclick={() => reviewTemplate(t.path)}>Review changes</button>
          {/if}
        </span>
      </div>
    </li>
  {:else}
    <li class="empty">No files in this workspace's templates/ directory.</li>
  {/each}
</ul>

{#if openTemplate}
  <section class="card diff">
    <div class="form-head">
      <h2>templates/{openTemplate.path}</h2>
      <div class="actions">
        {#if openTemplate.used_by.length}<span class="hint">Accepting returns the approved documents it renders to draft.</span>{/if}
        <button class="btn p" onclick={acceptTemplate} disabled={busy || !!openTemplate.error || !openTemplate.file_hash}>Accept this file</button>
        <button class="lnk" onclick={() => { openTemplate = null; clearPreview(); }}>Close</button>
      </div>
    </div>
    {#if openTemplate.error}<pre class="error">{openTemplate.error}</pre>{/if}
    <div class="template-review">
      <div>
        {#if openTemplate.binary}
          <p class="muted">Binary file: {size(openTemplate.accepted_size)} accepted, {size(openTemplate.file_size)} on disk.</p>
        {:else}
          <pre class="lines">{#each collapse(lineDiff(openTemplate.accepted_text ?? '', openTemplate.file_text ?? '')) as line, i (i)}<span class={line.kind}>{line.kind === 'add' ? '+ ' : line.kind === 'remove' ? '- ' : line.kind === 'skip' ? '⋯ ' : '  '}{line.text}
</span>{/each}</pre>
        {/if}
      </div>
      <div class="preview">
        <div class="form-head">
          <h3>Preview with this file</h3>
          <div class="actions">
            <select class="select" aria-label="Type" bind:value={previewType} onchange={async () => { previewSource = ''; await loadPreviewDocs(); renderPreview(); }}>
              {#each previewTypes as name (name)}<option value={name}>{titleOf(name, types.find(x => x.name === name)?.config ?? undefined)}</option>{/each}
            </select>
            <select class="select" aria-label="Data" bind:value={previewSource} onchange={renderPreview}>
              <option value="">Sample data</option>
              {#each previewDocs as d (d.id)}<option value={d.id}>{d.title}</option>{/each}
            </select>
            <button class="btn" onclick={renderPreview} disabled={previewing || !previewType}>{previewing ? 'Rendering…' : 'Render'}</button>
          </div>
        </div>
        <p class="hint">Rendered with every other template as accepted, and with the type file as it is on disk.</p>
        {#if previewError}<pre class="error">{previewError}</pre>{/if}
        {#if pages}
          {@const left = omitted(pages)}
          {#if left}<p class="hint">{left}</p>{/if}
          <div class="pages">
            {#each pageImages(pages) as page, i (i)}<img src={page.src} alt={page.alt} />{/each}
          </div>
          <button class="lnk" onclick={downloadPdf} disabled={downloading}>{downloading ? 'Rendering…' : 'Download this PDF'}</button>
        {/if}
      </div>
    </div>
  </section>
{/if}
