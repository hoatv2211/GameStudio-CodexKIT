import { afterEach, describe, expect, it, vi } from 'vitest';
import type { TaskEvent } from './studio/types';

const ipc = vi.hoisted(() => ({ invoke: vi.fn(), listen: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: ipc.invoke }));
vi.mock('@tauri-apps/api/event', () => ({ listen: ipc.listen }));

afterEach(() => {
  delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
  vi.resetModules(); vi.clearAllMocks();
});

describe('typed task bridge', () => {
  it('builds only the native StartTaskRequest fields and never forwards UI attachments', async () => {
    const { createStartTaskRequest } = await import('./bridge');
    const request = createStartTaskRequest({
      sessionId: 's',
      prompt: 'Inspect',
      skillIds: [],
      providerId: undefined,
      model: undefined,
      credential: undefined,
    });
    expect(request).toEqual({ sessionId: 's', prompt: 'Inspect' });
    expect(request).not.toHaveProperty('attachments');
  });

  it('preview reports unavailable without IPC or external effects', async () => {
    const { bridge } = await import('./bridge');
    await expect(bridge.listSkillCatalog()).rejects.toMatchObject({ code: 'skill_catalog_unavailable' });
    await expect(bridge.listSessions()).resolves.toEqual([]);
    await expect(bridge.createSession({ projectId: 'p', title: 'T', runtime: 'codex-cli', locale: 'en-US' })).rejects.toMatchObject({ code: 'preview_unavailable' });
    await expect(bridge.updateSession({ sessionId: 's', expectedRevision: 1, mutation: { type: 'setUnread', unread: true } })).rejects.toMatchObject({ code: 'preview_unavailable' });
    await expect(bridge.forkSession({ sourceSessionId: 's', expectedRevision: 1 })).rejects.toMatchObject({ code: 'preview_unavailable' });
    await expect(bridge.deleteSession({ sessionId: 's', expectedRevision: 1 })).rejects.toMatchObject({ code: 'preview_unavailable' });
    expect((await bridge.listRuntimes()).every(r => r.status === 'unavailable')).toBe(true);
    const unlisten = await bridge.subscribeTaskEvents(vi.fn()); unlisten();
    expect(ipc.invoke).not.toHaveBeenCalled(); expect(ipc.listen).not.toHaveBeenCalled();
  });

  it('loads a complete schema-two workspace before any preview mutation', async () => {
    const { bridge } = await import('./bridge');

    await expect(bridge.loadWorkspace()).resolves.toEqual({
      schemaVersion: 2,
      settings: {
        locale: 'en-US',
        defaultRuntime: 'codex-cli',
        safetyMode: 'governed_developer',
      },
      providers: [],
      projects: [],
      ideas: [],
    });
    expect(ipc.invoke).not.toHaveBeenCalled();
  });

  it('keeps browser preview useful with safe role projections and in-memory schedules', async () => {
    const { bridge } = await import('./bridge');

    const roles = await bridge.listExpertRoles();
    expect(roles.length).toBeGreaterThan(0);
    expect(roles.every((role) => role.availability === 'unavailable')).toBe(true);
    expect(roles.every((role) => !('developerInstructions' in role) && !('systemPrompt' in role) && !('credential' in role))).toBe(true);

    const created = await bridge.createScheduledTask({
      title: 'Weekday validation',
      prompt: 'Run the local validation gates.',
      cadence: { type: 'daily', hour: 9, minute: 0, utcOffsetMinutes: 420 },
      enabled: true,
      scope: { type: 'workspace' },
      runtime: 'codex-cli',
    });
    expect(created).toMatchObject({ title: 'Weekday validation', revision: 1, status: 'active' });
    expect(created).not.toHaveProperty('prompt');

    const paused = await bridge.updateScheduledTask({
      id: created.id,
      expectedRevision: 1,
      enabled: false,
    });
    expect(paused).toMatchObject({ id: created.id, revision: 2, status: 'paused', enabled: false });

    const cancelled = await bridge.cancelScheduledTask({ id: created.id, expectedRevision: 2 });
    expect(cancelled).toMatchObject({ id: created.id, revision: 3, status: 'cancelled', enabled: false, nextRunAt: null });
    await expect(bridge.listScheduledTasks()).resolves.toEqual([cancelled]);
    expect(ipc.invoke).not.toHaveBeenCalled();
  });

  it('preserves the exact private preview prompt across metadata-only edits', async () => {
    const bridgeModule = await import('./bridge');
    const longPrompt = `Inspect the private schedule payload. ${'bounded context '.repeat(20)}PRIVATE_EXACT_TAIL`;
    const created = await bridgeModule.bridge.createScheduledTask({
      title: 'Private prompt preservation',
      prompt: longPrompt,
      cadence: { type: 'daily', hour: 9, minute: 0, utcOffsetMinutes: 420 },
      enabled: true,
      scope: { type: 'workspace' },
      runtime: 'codex-cli',
    });

    expect(created.promptSummary.length).toBeLessThanOrEqual(200);
    expect(created.promptSummary).not.toContain('PRIVATE_EXACT_TAIL');
    const updated = await bridgeModule.bridge.updateScheduledTask({
      id: created.id,
      expectedRevision: created.revision,
      title: 'Metadata-only rename',
    });

    const testSeam = (bridgeModule as unknown as {
      previewScheduleTestSeam?: { promptEquals: (id: string, expected: string) => boolean };
    }).previewScheduleTestSeam;
    expect(testSeam?.promptEquals(updated.id, longPrompt)).toBe(true);
    expect(updated).not.toHaveProperty('prompt');
    await expect(bridgeModule.bridge.listScheduledTasks()).resolves.toEqual([updated]);
  });

  it('preview updates settings only in its in-memory workspace', async () => {
    const { bridge } = await import('./bridge');
    await expect(bridge.updateSettings({
      locale: 'fr-FR',
      safetyMode: 'governed_developer',
      defaultRuntime: 'codex-cli',
    } as never)).rejects.toMatchObject({ code: 'settings_invalid' });
    await expect(bridge.updateSettings({
      locale: 'vi-VN',
      safetyMode: 'governed_developer',
      defaultRuntime: 'openai-compatible',
    })).resolves.toEqual({
      locale: 'vi-VN',
      safetyMode: 'governed_developer',
      defaultRuntime: 'openai-compatible',
    });
    await expect(bridge.loadWorkspace()).resolves.toMatchObject({
      schemaVersion: 2,
      settings: { locale: 'vi-VN', safetyMode: 'governed_developer', defaultRuntime: 'openai-compatible' },
    });
    expect(ipc.invoke).not.toHaveBeenCalled();
  });

  it('invokes the named command with a nested camelCase request', async () => {
    Object.assign(window, { __TAURI_INTERNALS__: {} });
    const { bridge } = await import('./bridge');
    ipc.invoke.mockResolvedValue({ taskId: 't', sessionId: 's' });
    await expect(bridge.sendSessionTurn({ sessionId: 's', prompt: 'Continue' })).resolves.toEqual({ taskId: 't', sessionId: 's' });
    expect(ipc.invoke).toHaveBeenCalledWith('send_session_turn', { request: { sessionId: 's', prompt: 'Continue' } });
  });

  it('uses only typed session management commands', async () => {
    Object.assign(window, { __TAURI_INTERNALS__: {} });
    const { bridge } = await import('./bridge');
    ipc.invoke.mockResolvedValue({ id: 'session-1', revision: 2 });
    const update = {
      sessionId: 'session-1',
      expectedRevision: 1,
      mutation: { type: 'rename' as const, title: 'Renamed session' },
    };
    await bridge.updateSession(update);
    expect(ipc.invoke).toHaveBeenLastCalledWith('update_session', { request: update });

    const fork = { sourceSessionId: 'session-1', expectedRevision: 2 };
    await bridge.forkSession(fork);
    expect(ipc.invoke).toHaveBeenLastCalledWith('fork_session', { request: fork });

    const remove = { sessionId: 'session-1', expectedRevision: 2 };
    await bridge.deleteSession(remove);
    expect(ipc.invoke).toHaveBeenLastCalledWith('delete_session', { request: remove });
  });

  it('uses only typed packet recovery and artifact commands', async () => {
    Object.assign(window, { __TAURI_INTERNALS__: {} });
    const { bridge } = await import('./bridge');
    ipc.invoke.mockResolvedValue([]);
    await bridge.listWorkPackets({ projectId: 'project-1' });
    expect(ipc.invoke).toHaveBeenLastCalledWith('list_work_packets', { request: { projectId: 'project-1' } });

    ipc.invoke.mockResolvedValue({ taskId: 'task-2', sessionId: 'session-1' });
    const retry = { projectId: 'project-1', packetId: 'packet-1', expectedRevision: 2, sessionId: 'session-1' };
    await bridge.retryWorkPacket(retry);
    expect(ipc.invoke).toHaveBeenLastCalledWith('retry_work_packet', { request: retry });

    ipc.invoke.mockResolvedValue({ text: 'report', binary: false, truncated: false });
    const artifact = { projectId: 'project-1', packetId: 'packet-1', sessionId: 'session-1', artifactPath: 'evidence/report.txt' };
    await bridge.readPacketArtifact(artifact);
    expect(ipc.invoke).toHaveBeenLastCalledWith('read_packet_artifact', { request: artifact });
  });

  it('forwards only the immutable typed approval decision to the native command', async () => {
    Object.assign(window, { __TAURI_INTERNALS__: {} });
    const { bridge } = await import('./bridge');
    ipc.invoke.mockResolvedValue(undefined);
    const request = {
      approvalId: 'approval-1', taskId: 'task-1', sessionId: 'session-1',
      projectId: 'project-1', planDigest: 'sha256-digest', revision: 7,
      choice: 'approve' as const,
    };

    await expect(bridge.respondToolApproval(request)).resolves.toBeUndefined();
    expect(ipc.invoke).toHaveBeenLastCalledWith('respond_tool_approval', { request });
    expect(JSON.stringify(ipc.invoke.mock.calls.at(-1))).not.toContain('arguments');
    expect(JSON.stringify(ipc.invoke.mock.calls.at(-1))).not.toContain('credential');
  });

  it('keeps provider tool approval unavailable and side-effect-free in preview mode', async () => {
    const { bridge } = await import('./bridge');
    await expect(bridge.respondToolApproval({
      approvalId: 'approval-1', taskId: 'task-1', sessionId: 'session-1',
      projectId: 'project-1', planDigest: 'sha256-digest', revision: 1, choice: 'deny',
    })).rejects.toMatchObject({ code: 'preview_unavailable' });
    expect(ipc.invoke).not.toHaveBeenCalled();
  });

  it('invokes the backend health command without a request payload', async () => {
    Object.assign(window, { __TAURI_INTERNALS__: {} });
    const { bridge } = await import('./bridge');
    ipc.invoke.mockResolvedValue({});
    await bridge.getBackendHealth();
    expect(ipc.invoke).toHaveBeenLastCalledWith('get_backend_health');
  });

  it('preview reports truthful unavailable backend health and only in-memory provider metadata', async () => {
    const { bridge } = await import('./bridge');

    const empty = await bridge.getBackendHealth();
    expect(empty.source).toBe('preview');
    expect(empty.storage).toEqual({
      status: 'unavailable', code: 'previewUnavailable', schemaVersion: null, ownerLock: 'unavailable',
    });
    expect(empty.queue).toEqual({
      state: 'unavailable', activeTaskCount: null, queuedCount: null, runningCount: null,
      waitingInputCount: null, waitingApprovalCount: null, interruptedCount: null,
    });
    expect(empty.policy).toEqual({ status: 'unavailable', code: 'previewUnavailable', mode: null });
    expect(empty.providerConfigured).toBe(false);
    expect(empty.runtimes).toEqual([
      { id: 'codex-cli', status: 'unavailable', code: 'previewUnavailable', toolsAvailable: false },
      { id: 'openai-compatible', status: 'unavailable', code: 'previewUnavailable', toolsAvailable: false },
      { id: 'hermes', status: 'unavailable', code: 'previewUnavailable', toolsAvailable: false },
    ]);

    await bridge.saveProvider({
      name: 'Preview provider', baseUrl: 'https://example.invalid', model: 'preview', protocol: 'openai-compatible',
    });
    expect((await bridge.getBackendHealth()).providerConfigured).toBe(true);
    expect(ipc.invoke).not.toHaveBeenCalled();
    expect(ipc.listen).not.toHaveBeenCalled();
  });

  it('uses only narrow native role and schedule commands', async () => {
    Object.assign(window, { __TAURI_INTERNALS__: {} });
    const { bridge } = await import('./bridge');
    ipc.invoke.mockResolvedValue([]);
    await bridge.listExpertRoles();
    expect(ipc.invoke).toHaveBeenLastCalledWith('list_expert_roles');
    await bridge.listScheduledTasks();
    expect(ipc.invoke).toHaveBeenLastCalledWith('list_scheduled_tasks');
    await bridge.getBackendHealth();
    expect(ipc.invoke).toHaveBeenLastCalledWith('get_backend_health');

    const create = {
      title: 'Validate',
      prompt: 'Run tests',
      cadence: { type: 'once' as const, runAt: '2026-09-10T02:00:00Z' },
      enabled: true,
      scope: { type: 'workspace' as const },
      runtime: 'codex-cli' as const,
    };
    await bridge.createScheduledTask(create);
    expect(ipc.invoke).toHaveBeenLastCalledWith('create_scheduled_task', { request: create });

    const update = { id: 'task-id', expectedRevision: 1, title: 'Validate all' };
    await bridge.updateScheduledTask(update);
    expect(ipc.invoke).toHaveBeenLastCalledWith('update_scheduled_task', { request: update });

    const cancel = { id: 'task-id', expectedRevision: 2 };
    await bridge.cancelScheduledTask(cancel);
    expect(ipc.invoke).toHaveBeenLastCalledWith('cancel_scheduled_task', { request: cancel });
    expect(JSON.stringify(ipc.invoke.mock.calls)).not.toContain('credential');
  });

  it('invokes only the typed settings command for native persistence', async () => {
    Object.assign(window, { __TAURI_INTERNALS__: {} });
    const { bridge } = await import('./bridge');
    const request = {
      locale: 'vi-VN' as const,
      safetyMode: 'governed_developer' as const,
      defaultRuntime: 'codex-cli' as const,
    };
    ipc.invoke.mockResolvedValue(request);
    await expect(bridge.updateSettings(request)).resolves.toEqual(request);
    expect(ipc.invoke).toHaveBeenCalledWith('update_settings', { request });
  });

  it('unwraps only normalized payloads and drops callbacks after unsubscribe', async () => {
    Object.assign(window, { __TAURI_INTERNALS__: {} });
    let deliver: (event: { payload: TaskEvent }) => void = () => {};
    const nativeUnlisten = vi.fn();
    ipc.listen.mockImplementation(async (channel, callback) => { expect(channel).toBe('game-studio://task-event'); deliver = callback; return nativeUnlisten; });
    const { bridge } = await import('./bridge');
    const listener = vi.fn();
    const off = await bridge.subscribeTaskEvents(listener);
    const payload: TaskEvent = { schemaVersion: 1, taskId: 't', sessionId: 's', sequence: 1, timestamp: 'now', runtime: 'codex-cli', kind: { type: 'taskStarted' } };
    deliver({ payload }); expect(listener).toHaveBeenCalledWith(payload);
    off(); off(); deliver({ payload: { ...payload, sequence: 2 } });
    expect(listener).toHaveBeenCalledTimes(1); expect(nativeUnlisten).toHaveBeenCalledTimes(1);
  });
});
