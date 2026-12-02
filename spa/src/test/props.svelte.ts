// Props a test can change after mounting, as a parent's state would.
export function reactive<T extends Record<string, unknown>>(initial: T): T {
  const props = $state(initial);
  return props;
}
