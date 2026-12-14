import { afterEach, expect, test } from 'bun:test';
import { saveBlob } from './download';

const realCreate = URL.createObjectURL;
afterEach(() => { URL.createObjectURL = realCreate; });

test('a blob is saved through a download link that is clicked and removed', () => {
  URL.createObjectURL = () => 'blob:test/1';
  const clicked: { href: string; download: string; attached: boolean }[] = [];
  const click = HTMLAnchorElement.prototype.click;
  HTMLAnchorElement.prototype.click = function (this: HTMLAnchorElement) {
    clicked.push({ href: this.href, download: this.download, attached: this.isConnected });
  };
  try {
    saveBlob(new Blob(['%PDF-1.7'], { type: 'application/pdf' }), 'Status-DRAFT.pdf');
  } finally {
    HTMLAnchorElement.prototype.click = click;
  }
  expect(clicked).toEqual([{ href: 'blob:test/1', download: 'Status-DRAFT.pdf', attached: true }]);
  expect(document.querySelector('a[download]')).toBeNull();
});
