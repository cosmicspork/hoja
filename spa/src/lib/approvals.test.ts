import { describe, expect, test } from 'bun:test';
import type { Approval } from './api';
import { mergeApprovals, pendingShown } from './approvals';

function card(id: string, state: Approval['state'] = 'pending', note = ''): Approval {
  return {
    id, action: 'record.update', type: 't', target_id: 'r1', base_version: 1, payload: { fields: { name: id } },
    agent: 'agent', note, state, reason: null, edited: false, result: null,
    created_at: '2026-12-01T10:00:00Z', decided_at: state === 'pending' ? null : '2026-12-01T10:05:00Z', stale: false, current: null
  };
}

const none = () => false;

describe('mergeApprovals', () => {
  test('takes what the store has now', () => {
    const { approvals, gone } = mergeApprovals([card('a')], [card('a'), card('b')], none);
    expect(approvals.map(a => a.id)).toEqual(['a', 'b']);
    expect(gone.size).toBe(0);
    expect(mergeApprovals([card('a'), card('b')], [card('a', 'accepted'), card('b')], none).approvals.find(a => a.id === 'a')?.state).toBe('accepted');
  });

  test('keeps a held card decided elsewhere in place, as it was, and names it', () => {
    const shown = [card('a', 'pending', 'mine'), card('b')];
    const { approvals, gone } = mergeApprovals(shown, [card('a', 'rejected'), card('b'), card('c')], id => id === 'a');
    expect(approvals.map(a => [a.id, a.state])).toEqual([['a', 'pending'], ['b', 'pending'], ['c', 'pending']]);
    expect(approvals[0]).toBe(shown[0]);
    expect([...gone]).toEqual(['a']);
    expect(pendingShown(approvals, gone)).toBe(2);
  });

  test('keeps a held card the store no longer lists', () => {
    const { approvals, gone } = mergeApprovals([card('a')], [card('b')], () => true);
    expect(approvals.map(a => a.id)).toEqual(['b', 'a']);
    expect([...gone]).toEqual(['a']);
  });

  test('a held card still pending is taken fresh', () => {
    const fresh = { ...card('a'), stale: true };
    const { approvals, gone } = mergeApprovals([card('a')], [fresh], () => true);
    expect(approvals[0]).toBe(fresh);
    expect(gone.size).toBe(0);
  });
});
