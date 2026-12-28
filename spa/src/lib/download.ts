/**
 * Saves `blob` to the person's machine as `filename`. It is
 * a click on a blob link with `download` set.
 */
export function saveBlob(blob: Blob, filename: string): void {
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = filename;
  link.hidden = true;
  document.body.append(link);
  link.click();
  link.remove();
  // The download has its own reference by now; a minute is ample.
  setTimeout(() => URL.revokeObjectURL(url), 60_000);
}
