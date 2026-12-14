import { afterEach, beforeEach, expect, test } from 'bun:test';
import { flushSync, mount, tick, unmount } from 'svelte';
import DocumentView from './DocumentView.svelte';
import type { DocumentView as View, PreviewPages, TypeConfig } from './lib/api';

// The document page's PDF tab, with the server behind a fake fetch. Inside
// Tracon the page is a sandboxed frame where Chrome runs no PDF viewer, so
// the preview must be images and the PDF a download.

const config: TypeConfig = {
  first_draft: 'agent', agent_direct: true, template: 'report.typ', filename: '{title}', exports: ['pdf'],
  kinds: {}, document: { fields: {}, sections: [] }
};

const view: View = {
  document: {
    id: 'd1', type: 'report', title: 'October', fields: {}, sections: [], approved: false, approved_at: null,
    version: 1, created_at: '', updated_at: '', created_by: null, updated_by: null
  },
  content_hash: 'h', lints: [], blocking: 0, exports: [{ format: 'pdf', filename: 'October-DRAFT.pdf' }],
  has_template: true, revisions: [],
  provenance: { baseline: false, title: [], fields: [], sections: [], summary: { agent_words: 0, accepted_words: 0, changed_words: 0, removed_words: 0 } }
};

let pages: PreviewPages;
let requests: string[];
let target: HTMLElement;
let mounted: Record<string, unknown> | undefined;
const realFetch = globalThis.fetch;
const realCreate = URL.createObjectURL;
const realClick = HTMLAnchorElement.prototype.click;

beforeEach(() => {
  pages = { ppi: 144, page_count: 2, pages: ['iVBORw0KGgo=', 'iVBORw0KGgp='] };
  requests = [];
  globalThis.fetch = (async (input: RequestInfo | URL) => {
    const path = String(input);
    requests.push(path);
    if (path === 'api/documents/d1') return Response.json(view);
    if (path.startsWith('api/records')) return Response.json([]);
    if (path === 'api/documents/d1/preview/pages') return Response.json(pages);
    if (path === 'api/documents/d1/preview.pdf') return new Response('%PDF-1.7', { headers: { 'Content-Type': 'application/pdf' } });
    return new Response('{}', { status: 404 });
  }) as typeof fetch;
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

async function openPdfTab() {
  mounted = mount(DocumentView, { target, props: { id: 'd1', config, configs: { report: config }, onchange: () => {} } });
  await settle();
  button('PDF').click();
  await settle();
}

test('the PDF tab shows the pages as images, not a framed PDF', async () => {
  await openPdfTab();
  expect(requests).toContain('api/documents/d1/preview/pages');
  expect(requests).not.toContain('api/documents/d1/preview.pdf');
  expect(target.querySelector('iframe')).toBeNull();
  const images = [...target.querySelectorAll('.pages img')] as HTMLImageElement[];
  expect(images.map(i => i.getAttribute('src'))).toEqual(['data:image/png;base64,iVBORw0KGgo=', 'data:image/png;base64,iVBORw0KGgp=']);
  expect(images.map(i => i.alt)).toEqual(['Page 1 of 2', 'Page 2 of 2']);
  expect(target.textContent).not.toContain('too large to show');
});

test('pages left out of a large preview are named', async () => {
  pages = { ppi: 72, page_count: 3, pages: ['iVBORw0KGgo='] };
  await openPdfTab();
  expect(target.querySelectorAll('.pages img')).toHaveLength(1);
  expect(target.textContent).toContain('The last 2 pages are too large to show here');
});

test('the PDF downloads under its export name', async () => {
  await openPdfTab();
  const saved: { href: string; download: string }[] = [];
  URL.createObjectURL = () => 'blob:test/pdf';
  HTMLAnchorElement.prototype.click = function (this: HTMLAnchorElement) { saved.push({ href: this.href, download: this.download }); };
  button('Download this PDF').click();
  await settle();
  expect(requests).toContain('api/documents/d1/preview.pdf');
  expect(saved).toEqual([{ href: 'blob:test/pdf', download: 'October-DRAFT.pdf' }]);
});
