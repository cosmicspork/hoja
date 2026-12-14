import type { PreviewPages } from './api';

export interface PageImage { src: string; alt: string }

/** The preview's pages as images the page can show: data: URLs, which the
 *  page's CSP allows where it allows no PDF viewer. */
export function pageImages(preview: PreviewPages): PageImage[] {
  return preview.pages.map((png, i) => ({
    src: `data:image/png;base64,${png}`,
    alt: `Page ${i + 1} of ${preview.page_count}`
  }));
}

/** What the preview leaves out to stay small enough to send, or '' when
 *  every page is there. */
export function omitted(preview: PreviewPages): string {
  const missing = preview.page_count - preview.pages.length;
  if (missing <= 0) return '';
  return missing === 1
    ? 'The last page is too large to show here. Download the PDF to see it.'
    : `The last ${missing} pages are too large to show here. Download the PDF to see them.`;
}
