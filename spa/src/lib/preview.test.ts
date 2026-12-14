import { describe, expect, test } from 'bun:test';
import { omitted, pageImages } from './preview';

describe('preview pages', () => {
  test('each page is a PNG data URL named by its place', () => {
    const images = pageImages({ ppi: 144, page_count: 2, pages: ['iVBORw0KGgo=', 'iVBORw0KGgp='] });
    expect(images).toEqual([
      { src: 'data:image/png;base64,iVBORw0KGgo=', alt: 'Page 1 of 2' },
      { src: 'data:image/png;base64,iVBORw0KGgp=', alt: 'Page 2 of 2' }
    ]);
  });

  test('pages left out are named, and nothing is said when all are there', () => {
    expect(omitted({ ppi: 144, page_count: 2, pages: ['a', 'b'] })).toBe('');
    expect(omitted({ ppi: 72, page_count: 3, pages: ['a', 'b'] })).toContain('last page is');
    expect(omitted({ ppi: 72, page_count: 5, pages: ['a'] })).toContain('last 4 pages');
    expect(pageImages({ ppi: 72, page_count: 5, pages: ['a'] })[0].alt).toBe('Page 1 of 5');
  });
});
