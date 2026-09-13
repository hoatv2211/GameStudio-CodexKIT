import { afterEach, expect, it, vi } from 'vitest';
import { milestoneBridge } from './bridge';
const ipc = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke: ipc }));
afterEach(() => { delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__; vi.clearAllMocks(); });
it('uses native commands with request envelopes', async () => {
  (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
  ipc.mockResolvedValue({});
  await milestoneBridge.load('project');
  expect(ipc).toHaveBeenLastCalledWith('get_milestone_plan', { request: { projectId: 'project' } });
  const request = { projectId: 'project', expectedRevision: 3, milestones: [] };
  await milestoneBridge.save(request);
  expect(ipc).toHaveBeenLastCalledWith('save_milestone_plan', { request });
});
it('refuses fake browser persistence', async () => {
  await expect(milestoneBridge.load('p')).rejects.toMatchObject({ code: 'preview_unavailable' });
  await expect(milestoneBridge.save({ projectId: 'p', expectedRevision: 0, milestones: [] })).rejects.toMatchObject({ code: 'preview_unavailable' });
  expect(ipc).not.toHaveBeenCalled();
});
