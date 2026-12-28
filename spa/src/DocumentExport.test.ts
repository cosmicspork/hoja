import { afterEach, beforeEach, expect, test } from 'bun:test';
import { flushSync, mount, tick, unmount } from 'svelte';
import DocumentView from './DocumentView.svelte';
import { attachmentName, type DocumentView as View, type TypeConfig } from './lib/api';

// The document page's Export buttons, with the server behind a fake fetch.
// The file must reach the browser rather than the workspace's out/.

const config: TypeConfig = {
  first_draft: 'agent', agent_direct: true, template: 'report.typ', filename: '{title}', exports: ['pdf', 'md'],
  kinds: {}, document: { fields: {}, sections: [] }
};

const view: View = {
  document: {
    id: 'd1', type: 'report', title: 'October', fields: {}, sections: [], approved: false, approved_at: null,
    version: 1, created_at: '', updated_at: '', created_by: null, updated_by: null
  },
  content_hash: 'h', lints: [], blocking: 0,
  exports: [{ format: 'pdf', filename: 'October-DRAFT.pdf' }, { format: 'md', filename: 'October-DRAFT.md' }],
  has_template: true, revisions: [],
  provenance: { baseline: false, title: [], fields: [], sections: [], summary: { agent_words: 0, accepted_words: 0, changed_words: 0, removed_words: 0 } }
};

let requests: { path: string; method: string }[];
let saved: { href: string; download: string }[];
let target: HTMLElement;
let mounted: Record<string, unknown> | undefined;
const realFetch = globalThis.fetch;
const realCreate = URL.createObjectURL;
const realClick = HTMLAnchorElement.prototype.click;

beforeEach(() => {
  requests = [];
  saved = [];
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const path = String(input);
    requests.push({ path, method: init?.method ?? 'GET' });
    if (path === 'api/documents/d1') return Response.json(view);
    if (path.startsWith('api/records')) return Response.json([]);
    if (path.startsWith('api/documents/d1/download')) {
      const format = new URL(path, 'http://x/').searchParams.get('format');
      return new Response(format === 'pdf' ? '%PDF-1.7' : '# October', {
        headers: { 'Content-Type': format === 'pdf' ? 'application/pdf' : 'text/markdown', 'Content-Disposition': `attachment; filename="Sam_October_2026-12-14-DRAFT.${format}"` }
      });
    }
    return new Response('{}', { status: 404 });
  }) as typeof fetch;
  URL.createObjectURL = () => 'blob:test/file';
  HTMLAnchorElement.prototype.click = function (this: HTMLAnchorElement) { saved.push({ href: this.href, download: this.download }); };
  target = document.createElement('div');
  document.body.append(target);
});

afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = undefined;
  target.remove();
  globalThis.fetch = realFetch;
  URL.createObjectURL = realCreate;
  HTMLAnchorElement.prototype.click = realClick;
});

async function settle() {
  for (let i = 0; i < 5; i++) {
    await new Promise(r => setTimeout(r, 0));
    await tick();
    flushSync();
  }
}

const button = (label: string) => [...target.querySelectorAll('button')].find(b => b.textContent?.trim() === label) as HTMLButtonElement;

async function open() {
  mounted = mount(DocumentView, { target, props: { id: 'd1', config, configs: { report: config }, onchange: () => {} } });
  await settle();
}

test('Export downloads the file under the name the server gives it, writing nothing', async () => {
  await open();
  button('Export PDF').click();
  await settle();
  expect(requests.filter(r => r.path.includes('/download') || r.path.includes('/export'))).toEqual([{ path: 'api/documents/d1/download?format=pdf', method: 'GET' }]);
  expect(saved).toEqual([{ href: 'blob:test/file', download: 'Sam_October_2026-12-14-DRAFT.pdf' }]);
  expect(target.querySelector('[role="status"]')?.textContent).toContain('Downloaded Sam_October_2026-12-14-DRAFT.pdf');

  button('Export MD').click();
  await settle();
  expect(saved[1]).toEqual({ href: 'blob:test/file', download: 'Sam_October_2026-12-14-DRAFT.md' });
});

test('the attachment name is read from Content-Disposition', () => {
  expect(attachmentName('attachment; filename="A_B-DRAFT.pdf"')).toBe('A_B-DRAFT.pdf');
  expect(attachmentName('attachment')).toBeNull();
  expect(attachmentName(null)).toBeNull();
});
