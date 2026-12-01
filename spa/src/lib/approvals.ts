import type { Approval } from './api';

/**
 * The cards the Approvals view shows after a refresh: `fetched` as the
 * store has them now, except that a card the operator is still working on
 * (`held`: being edited) and that was decided elsewhere, or is gone, stays
 * where it was, as it was, and is named in `gone` so the view can say so.
 */
export function mergeApprovals(
  shown: Approval[],
  fetched: Approval[],
  held: (id: string) => boolean
): { approvals: Approval[]; gone: Set<string> } {
  const approvals = fetched.slice();
  const gone = new Set<string>();
  const at = new Map(approvals.map((a, i) => [a.id, i]));
  for (const card of shown) {
    if (card.state !== 'pending' || !held(card.id)) continue;
    const i = at.get(card.id);
    if (i !== undefined && approvals[i].state === 'pending') continue;
    gone.add(card.id);
    if (i === undefined) approvals.push(card);
    else approvals[i] = card;
  }
  return { approvals, gone };
}

/** The pending cards the store still has among those shown. */
export function pendingShown(approvals: Approval[], gone: Set<string>): number {
  return approvals.filter(a => a.state === 'pending' && !gone.has(a.id)).length;
}
