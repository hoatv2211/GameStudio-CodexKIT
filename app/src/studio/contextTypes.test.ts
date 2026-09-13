import { describe, expect, it } from 'vitest';
import type { AsyncState, ChangeRecord, ResultRecord } from './contextTypes';

describe('studio context types', () => {
  it('keeps change evidence and command results as structured records', () => {
    const change: ChangeRecord = { path: 'Assets/Hero.cs', kind: 'modifiedBySession' };
    const result: ResultRecord = { commandLabel: 'cargo test', exitCode: 1, durationMs: 15, summary: 'test failed' };
    const state: AsyncState<ResultRecord[]> = { status: 'ready', data: [result] };
    expect(change.kind).toBe('modifiedBySession');
    expect(state.status).toBe('ready');
  });
});
