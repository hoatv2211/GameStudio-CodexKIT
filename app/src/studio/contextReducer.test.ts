import { describe, expect, it } from 'vitest';
import { initialContextState, reduceContext } from './contextReducer';
describe('studio context reducer', () => {
  it('keeps typed loading empty error ready states', () => {
    const loading = reduceContext(initialContextState, { type: 'filesLoading' });
    expect(loading.files.status).toBe('loading');
    expect(reduceContext(loading, { type: 'filesReady', data: [] }).files.status).toBe('empty');
    expect(reduceContext(loading, { type: 'filesError', error: 'denied' }).files).toEqual({ status: 'error', error: 'denied' });
    expect(reduceContext(loading, { type: 'filesReady', data: [{ path: 'a', size: 1, directory: false, binary: false }] }).files.status).toBe('ready');
  });

  it('preserves optional rename and bounded diff metadata in ready changes', () => {
    const data = [{
      path: 'Assets/NewHero.ts',
      previousPath: 'Assets/OldHero.ts',
      kind: 'modifiedBySession' as const,
      diff: { text: 'bounded', binary: false, truncated: true },
    }];
    const state = reduceContext(initialContextState, { type: 'changesReady', data });
    expect(state.changes).toEqual({ status: 'ready', data });
  });

  it('resets all context evidence when the active selection changes', () => {
    const populated = {
      files: { status: 'ready' as const, data: [{ path: 'Hero.ts', size: 1, directory: false, binary: false }] },
      changes: { status: 'error' as const, error: 'old' },
      results: { status: 'loading' as const },
    };
    expect(reduceContext(populated, { type: 'contextReset' })).toEqual(initialContextState);
  });
});
