import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { StrictMode } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from './App';
import { bridge, replaceProviderPreset } from './bridge';
import { ConnectionsPanel } from './features/connections';
import { I18nProvider } from './i18n';
import type { ExpertRoleProjection, ProviderPreset, SafeResult, ScheduledTaskView, Workspace, WorkspaceSettings } from './types';

const settings: WorkspaceSettings = {
  locale: 'en-US',
  defaultRuntime: 'codex-cli',
  safetyMode: 'governed_developer',
};

const emptyWorkspace: Workspace = { schemaVersion: 2, settings, providers: [], projects: [], ideas: [] };

const sessionManagementDefaults = {
  revision: 1,
  pinnedAt: null,
  unread: false,
  archivedAt: null,
  forkedFromSessionId: null,
} as const;

function renderApp(workspace: Workspace = emptyWorkspace) {
  vi.mocked(bridge.loadWorkspace).mockResolvedValue(workspace);
  return render(
    <I18nProvider bridge={bridge}>
      <App />
    </I18nProvider>,
  );
}

function renderConnections(overrides: Partial<React.ComponentProps<typeof ConnectionsPanel>> = {}) {
  const props: React.ComponentProps<typeof ConnectionsPanel> = {
    providers: [],
    projects: [],
    native: false,
    onSaveProvider: vi.fn(),
    onProbeProvider: vi.fn(),
    onProbeMcp: vi.fn(),
    onStatusChange: vi.fn(),
    ...overrides,
  };
  return { view: render(<ConnectionsPanel {...props} />), props };
}

describe('Game Studio workspace', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    vi.spyOn(bridge, 'loadWorkspace').mockResolvedValue(emptyWorkspace);
    vi.spyOn(bridge, 'listSessions').mockResolvedValue([]);
    vi.spyOn(bridge, 'listRuntimes').mockResolvedValue([
      { id: 'codex-cli', status: 'unverified', code: 'runtime_not_probed', toolsAvailable: true },
      { id: 'openai-compatible', status: 'unverified', code: 'provider_not_probed', toolsAvailable: false },
      { id: 'hermes', status: 'unavailable', code: 'runtime_unavailable', toolsAvailable: false },
    ]);
    vi.spyOn(bridge, 'listExpertRoles').mockResolvedValue([]);
    vi.spyOn(bridge, 'listScheduledTasks').mockResolvedValue([]);
    vi.spyOn(bridge, 'createScheduledTask').mockRejectedValue(new Error('unexpected create'));
    vi.spyOn(bridge, 'updateScheduledTask').mockRejectedValue(new Error('unexpected update'));
    vi.spyOn(bridge, 'cancelScheduledTask').mockRejectedValue(new Error('unexpected cancel'));
    vi.spyOn(bridge, 'updateSession').mockRejectedValue(new Error('unexpected session update'));
    vi.spyOn(bridge, 'forkSession').mockRejectedValue(new Error('unexpected session fork'));
    vi.spyOn(bridge, 'deleteSession').mockRejectedValue(new Error('unexpected session delete'));
    vi.spyOn(bridge, 'updateSettings').mockImplementation(async (next) => next);
    vi.spyOn(bridge, 'subscribeTaskEvents').mockResolvedValue(vi.fn());
    vi.spyOn(bridge, 'getSessionChanges').mockResolvedValue([]);
    vi.spyOn(bridge, 'getSessionResults').mockResolvedValue([]);
    vi.spyOn(bridge, 'listProjectFiles').mockResolvedValue([]);
    vi.spyOn(bridge, 'readProjectFile').mockResolvedValue({ text: '', binary: false, truncated: false });
    vi.spyOn(bridge, 'respondToolApproval').mockRejectedValue(new Error('unexpected approval'));
  });

  afterEach(() => {
    cleanup();
  });

  it('opens in the English shell with an honest empty project state', async () => {
    renderApp();
    expect(await screen.findByRole('button', { name: 'New Task' })).toBeVisible();
    expect(screen.getByText('Register a local project to see its sessions and context.')).toBeVisible();
    expect(screen.getByRole('list', { name: 'Getting started' })).toBeVisible();
    expect(screen.getByText('Create a scoped work packet')).toBeVisible();
  });

  it('presents project planning history as a named Fluent control beside the execution workspace', async () => {
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    renderApp({ ...emptyWorkspace, projects: [project] });

    expect(await screen.findByRole('button', { name: 'Planning history' })).toBeVisible();
    expect(screen.getByRole('region', { name: 'Scoped execution workspace' })).toBeVisible();
  });

  it('loads project files and selected-session evidence through typed bridge calls', async () => {
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const session = {
      ...sessionManagementDefaults,
      id: 'session-1', projectId: project.id, title: 'Combat', runtime: 'codex-cli' as const, locale: 'en-US' as const,
      status: 'idle' as const, activeTaskId: null, createdAt: '2026-09-09T00:00:00Z', updatedAt: '2026-09-09T00:00:00Z', messages: [],
    };
    vi.mocked(bridge.listSessions).mockResolvedValue([session]);
    vi.mocked(bridge.listProjectFiles).mockResolvedValue([{ path: 'Assets/Hero.ts', size: 20, directory: false, binary: false }]);
    vi.mocked(bridge.getSessionChanges).mockResolvedValue([{ path: 'Assets/Hero.ts', kind: 'modifiedBySession' }]);
    vi.mocked(bridge.getSessionResults).mockResolvedValue([{ commandLabel: 'npm test', exitCode: 0, durationMs: 15, summary: 'Focused tests completed.' }]);
    renderApp({ ...emptyWorkspace, projects: [project] });

    await vi.waitFor(() => expect(bridge.listProjectFiles).toHaveBeenCalledWith({ projectId: project.id }));
    await userEvent.click(await screen.findByRole('button', { name: 'Assets' }));
    expect(await screen.findByRole('button', { name: 'Hero.ts' })).toBeVisible();
    await userEvent.click(screen.getByRole('tab', { name: 'Changes' }));
    expect(await screen.findByText('Modified by session')).toBeVisible();
    expect(bridge.getSessionChanges).toHaveBeenCalledWith({ sessionId: session.id });
    await userEvent.click(screen.getByRole('tab', { name: 'Results' }));
    expect(await screen.findByText('Focused tests completed.')).toBeVisible();
    expect(bridge.getSessionResults).toHaveBeenCalledWith({ sessionId: session.id });
  });

  it('opens a new Codex surface when the recovered provider session is unusable and root Codex is ready', async () => {
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const providerSession = {
      ...sessionManagementDefaults,
      id: 'session-provider', projectId: project.id, title: 'Legacy provider task', runtime: 'openai-compatible' as const, locale: 'en-US' as const,
      status: 'idle' as const, activeTaskId: null, createdAt: '2026-09-09T00:00:00Z', updatedAt: '2026-09-09T00:00:00Z', messages: [],
    };
    vi.mocked(bridge.listSessions).mockResolvedValue([providerSession]);
    vi.mocked(bridge.listRuntimes).mockResolvedValue([
      { id: 'codex-cli', status: 'ready', code: 'runtime_ready', toolsAvailable: true },
      { id: 'openai-compatible', status: 'unverified', code: 'provider_not_probed', toolsAvailable: true },
      { id: 'hermes', status: 'unavailable', code: 'runtime_unavailable', toolsAvailable: false },
    ]);
    vi.spyOn(bridge, 'listWorkPackets').mockResolvedValue([]);
    renderApp({
      ...emptyWorkspace,
      settings: { ...settings, defaultRuntime: 'openai-compatible' },
      projects: [project],
      providers: [],
    });

    const runtime = await screen.findByRole('combobox', { name: 'Runtime' });
    expect(runtime).toHaveValue('codex-cli');
    expect(runtime).toBeEnabled();
    expect(screen.getByRole('button', { name: 'Legacy provider task' })).toBeVisible();
    expect(screen.queryByLabelText('Session credential')).not.toBeInTheDocument();
  });

  it('moves a studio workflow into an editable scoped packet without starting execution', async () => {
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    vi.spyOn(bridge, 'listWorkPackets').mockResolvedValue([]);
    vi.spyOn(bridge, 'createWorkPacket').mockRejectedValue(new Error('must remain a draft'));
    renderApp({ ...emptyWorkspace, projects: [project] });

    await userEvent.click(await screen.findByRole('button', { name: 'Use in execution packet' }));

    expect(screen.getByRole('textbox', { name: 'Title' })).toHaveValue('Concept');
    expect(screen.getByRole('textbox', { name: 'Execution goal' })).toHaveProperty('value', expect.stringContaining('planning only'));
    expect(screen.getByRole('textbox', { name: 'Allowed files' })).toHaveValue('');
    expect(screen.getByRole('textbox', { name: 'Title' })).toHaveFocus();
    expect(bridge.createWorkPacket).not.toHaveBeenCalled();
    expect(screen.getByRole('button', { name: 'Create packet' })).toBeDisabled();
  });

  it('retries a terminal packet in a fresh session instead of reusing its completed task slot', async () => {
    const user = userEvent.setup();
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const priorSession = {
      ...sessionManagementDefaults,
      id: 'session-old', projectId: project.id, title: 'Failed attempt', runtime: 'openai-compatible' as const, locale: 'en-US' as const,
      status: 'failed' as const, activeTaskId: 'task-old', createdAt: '2026-09-09T00:00:00Z', updatedAt: '2026-09-09T00:00:00Z', messages: [],
    };
    const newSession = { ...priorSession, id: 'session-retry', title: 'Fix reward', status: 'idle' as const, activeTaskId: null };
    const packet = {
      schemaVersion: 1, id: 'packet-retry', projectId: project.id, revision: 4, title: 'Fix reward', prompt: 'Repair then check.',
      allowedPaths: ['reward.py'], checkIds: ['python_unittest'], runtime: 'openai-compatible' as const, status: 'failed' as const, reasonCode: 'check_failed',
      attemptId: 'task-old', attempts: 1, lastSequence: 3, evidence: [],
    };
    const provider = { id: 'provider-1', name: 'Local', baseUrl: 'http://127.0.0.1:8080/v1', model: 'fake', protocol: 'openai-compatible' as const, updatedAt: '2026-09-09T00:00:00Z' };
    vi.mocked(bridge.listSessions).mockResolvedValue([priorSession]);
    vi.spyOn(bridge, 'listWorkPackets').mockResolvedValue([packet]);
    vi.spyOn(bridge, 'createSession').mockResolvedValue(newSession);
    vi.spyOn(bridge, 'retryWorkPacket').mockResolvedValue({ taskId: 'task-retry', sessionId: newSession.id });
    renderApp({ ...emptyWorkspace, projects: [project], providers: [provider] });

    await user.click(await screen.findByRole('button', { name: 'Edit provider connection' }));
    await user.type(await screen.findByLabelText('Session credential'), 'session-token');
    await user.click(await screen.findByRole('button', { name: 'Retry as new attempt' }));

    await vi.waitFor(() => expect(bridge.createSession).toHaveBeenCalledWith({ projectId: project.id, title: packet.title, runtime: packet.runtime, locale: 'en-US' }));
    expect(bridge.retryWorkPacket).toHaveBeenCalledWith(expect.objectContaining({ packetId: packet.id, sessionId: newSession.id, expectedRevision: 4, providerId: provider.id, model: provider.model, credential: 'session-token' }));
  });

  it('ignores late project-file responses after the selected project changes', async () => {
    const user = userEvent.setup();
    const first = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const second = { ...first, id: 'project-2', name: 'Racer', canonicalPath: 'D:\\Games\\Racer' };
    let resolveFirst!: (value: import('./studio/contextTypes').FileEntry[]) => void;
    vi.mocked(bridge.listProjectFiles).mockImplementation(({ projectId }) => projectId === first.id
      ? new Promise((resolve) => { resolveFirst = resolve; })
      : Promise.resolve([{ path: 'Racer.cs', size: 5, directory: false, binary: false }]));
    renderApp({ ...emptyWorkspace, projects: [first, second] });
    await vi.waitFor(() => expect(bridge.listProjectFiles).toHaveBeenCalledWith({ projectId: first.id }));

    await user.selectOptions(screen.getByRole('combobox', { name: 'Select project' }), second.id);
    expect(await screen.findByRole('button', { name: 'Racer.cs' })).toBeVisible();
    await act(async () => {
      resolveFirst([{ path: 'StaleArena.cs', size: 5, directory: false, binary: false }]);
      await Promise.resolve();
    });
    expect(screen.queryByRole('button', { name: 'StaleArena.cs' })).not.toBeInTheDocument();
  });

  it('registers a project through the typed bridge without showing its path in the shell', async () => {
    const user = userEvent.setup();
    vi.spyOn(bridge, 'registerProject').mockResolvedValue({
      id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-09T00:00:00Z',
    });
    renderApp();

    await user.click(await screen.findByRole('button', { name: 'Register project' }));
    const dialog = await screen.findByRole('dialog', { name: 'Register project' });
    await user.type(within(dialog).getByRole('textbox', { name: 'Project path' }), 'D:\\Games\\Arena');
    await user.click(within(dialog).getByRole('button', { name: 'Register project' }));

    expect(bridge.registerProject).toHaveBeenCalledWith('D:\\Games\\Arena');
    expect((await screen.findAllByText('Arena')).length).toBeGreaterThanOrEqual(1);
    expect(screen.queryByText('D:\\Games\\Arena')).not.toBeInTheDocument();
  });

  it('opens the shared project registration dialog from the primary empty-state action', async () => {
    const user = userEvent.setup();
    renderApp();

    const registerActions = await screen.findAllByRole('button', { name: 'Register project' });
    expect(registerActions).toHaveLength(1);
    await user.click(registerActions[0]);

    const dialog = await screen.findByRole('dialog', { name: 'Register project' });
    expect(dialog).toBeVisible();
    expect(await within(dialog).findByRole('textbox', { name: 'Project path' })).toBeEnabled();
  });

  it('surfaces workspace load failures without silently resetting data', async () => {
    vi.mocked(bridge.loadWorkspace).mockRejectedValue(new Error('corrupt state'));
    render(
      <I18nProvider bridge={bridge}>
        <App />
      </I18nProvider>,
    );
    expect(await screen.findByRole('alert')).toHaveTextContent('Workspace could not be loaded.');
    expect(screen.queryByText('corrupt state')).not.toBeInTheDocument();
  });

  it.each(['listSessions', 'listRuntimes'] as const)('surfaces and retries %s load failures', async (method) => {
    vi.mocked(bridge[method]).mockRejectedValueOnce(new Error('private catalog failure'));
    renderApp();
    expect(await screen.findByRole('alert')).toHaveTextContent('Workspace could not be loaded.');
    expect(screen.queryByText('private catalog failure')).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole('button', { name: 'Retry' }));
    expect(await screen.findByRole('button', { name: 'New Task' })).toBeVisible();
    expect(bridge[method]).toHaveBeenCalledTimes(2);
  });

  it('keeps the provider credential session-only', async () => {
    const user = userEvent.setup();
    const onSaveProvider = vi.fn();
    const onProbeProvider = vi.fn().mockResolvedValue({ status: 'connected', detail: 'ok', capabilities: [] });
    renderConnections({ onSaveProvider, onProbeProvider });

    await user.type(screen.getByLabelText(/tên preset/i), 'Studio Gateway');
    await user.type(screen.getByLabelText(/base url/i), 'https://gateway.example/v1');
    await user.type(screen.getByLabelText(/^model/i), 'studio-coder');
    await user.type(screen.getByLabelText(/credential phiên/i), 'session-secret');
    await user.click(screen.getByRole('button', { name: /lưu preset/i }));

    expect(onSaveProvider).toHaveBeenCalledWith({ name: 'Studio Gateway', baseUrl: 'https://gateway.example/v1', model: 'studio-coder', protocol: 'openai-compatible' });
    await user.click(screen.getByRole('button', { name: /kiểm tra provider/i }));
    expect(onProbeProvider).toHaveBeenCalledWith({ baseUrl: 'https://gateway.example/v1', model: 'studio-coder', credential: 'session-secret', generationProbe: false });
  });

  it('resets stale MCP success when endpoint or selected project changes', async () => {
    const user = userEvent.setup();
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    renderConnections({ projects: [project], onProbeMcp: vi.fn().mockResolvedValue({ status: 'connected', detail: 'Identity and tools observed.', capabilities: ['tools'] }) });
    await user.click(screen.getByRole('tab', { name: /unity mcp/i }));
    await user.type(screen.getByLabelText(/mcp endpoint/i), 'http://127.0.0.1:8080/mcp');
    await user.selectOptions(screen.getByLabelText(/project cần đối chiếu/i), 'project-1');
    await user.click(screen.getByRole('button', { name: /kiểm tra unity mcp/i }));
    expect(await screen.findByText('Đã kết nối')).toBeVisible();
    await user.type(screen.getByLabelText(/mcp endpoint/i), '/changed');
    expect(screen.getByText(/cấu hình mcp đã đổi/i)).toBeVisible();
    expect(screen.queryByText('Đã kết nối')).not.toBeInTheDocument();
  });

  it('lets the user cancel an in-flight provider diagnostic and become usable again', async () => {
    const user = userEvent.setup();
    renderConnections({ onProbeProvider: vi.fn().mockReturnValue(new Promise(() => {})) });
    await user.type(screen.getByLabelText(/base url/i), 'https://gateway.example/v1');
    await user.type(screen.getByLabelText(/^model/i), 'studio-coder');
    await user.click(screen.getByRole('button', { name: /kiểm tra provider/i }));
    await user.click(await screen.findByRole('button', { name: /hủy kiểm tra/i }));
    expect(screen.getByRole('button', { name: /kiểm tra provider/i })).toBeEnabled();
    expect(screen.getByText(/đã hủy/i)).toBeVisible();
  });

  it('ignores an in-flight provider success after the endpoint changes', async () => {
    const user = userEvent.setup();
    let resolveProbe!: (value: SafeResult) => void;
    renderConnections({ onProbeProvider: vi.fn().mockReturnValue(new Promise((resolve) => { resolveProbe = resolve; })) });
    await user.type(screen.getByLabelText(/base url/i), 'https://gateway.example/v1');
    await user.type(screen.getByLabelText(/^model/i), 'studio-coder');
    await user.click(screen.getByRole('button', { name: /kiểm tra provider/i }));
    await user.type(screen.getByLabelText(/base url/i), '/changed');
    resolveProbe({ status: 'connected', detail: 'late success', capabilities: ['toolCalling'] });
    await Promise.resolve();
    expect(screen.getByText(/cấu hình đã đổi/i)).toBeVisible();
    expect(screen.queryByText('late success')).not.toBeInTheDocument();
  });

  it('clears the transient provider credential when the endpoint changes', async () => {
    const user = userEvent.setup();
    const onProbeProvider = vi.fn().mockResolvedValue({ status: 'connected', detail: 'ok', capabilities: [] });
    renderConnections({ onProbeProvider });
    await user.type(screen.getByLabelText(/base url/i), 'https://gateway.example/v1');
    await user.type(screen.getByLabelText(/^model/i), 'studio-coder');
    await user.type(screen.getByLabelText(/credential phiên/i), 'old-secret');
    await user.click(screen.getByRole('button', { name: /kiểm tra provider/i }));
    expect(onProbeProvider).toHaveBeenLastCalledWith(expect.objectContaining({ credential: 'old-secret' }));
    await user.clear(screen.getByLabelText(/base url/i));
    await user.type(screen.getByLabelText(/base url/i), 'https://new-gateway.example/v1');
    expect(screen.getByLabelText(/credential phiên/i)).toHaveValue('');
  });

  it('ignores an in-flight MCP success after the endpoint changes', async () => {
    const user = userEvent.setup();
    let resolveProbe!: (value: SafeResult) => void;
    renderConnections({ onProbeMcp: vi.fn().mockReturnValue(new Promise((resolve) => { resolveProbe = resolve; })) });
    await user.click(screen.getByRole('tab', { name: /unity mcp/i }));
    await user.type(screen.getByLabelText(/mcp endpoint/i), 'http://127.0.0.1:8080/mcp');
    await user.click(screen.getByRole('button', { name: /kiểm tra unity mcp/i }));
    await user.type(screen.getByLabelText(/mcp endpoint/i), '/changed');
    resolveProbe({ status: 'connected', detail: 'late MCP success', capabilities: ['tools'] });
    await Promise.resolve();
    expect(screen.getByText(/cấu hình mcp đã đổi/i)).toBeVisible();
    expect(screen.queryByText('late MCP success')).not.toBeInTheDocument();
  });

  it('replaces provider presets case-insensitively', () => {
    const existing: ProviderPreset = { id: 'old', name: 'Studio Gateway', baseUrl: 'https://old.example/v1', model: 'old-model', protocol: 'openai-compatible', updatedAt: '2026-09-08T00:00:00Z' };
    const replacement: ProviderPreset = { ...existing, id: 'new', name: 'studio gateway', baseUrl: 'https://new.example/v1' };
    expect(replaceProviderPreset([existing], replacement)).toEqual([replacement]);
  });

  it('invalidates deferred diagnostics when the connections panel unmounts', async () => {
    let resolveProbe!: (value: SafeResult) => void;
    const deferred = new Promise<SafeResult>((resolve) => { resolveProbe = resolve; });
    const onStatusChange = vi.fn();
    const { view } = renderConnections({ onProbeProvider: vi.fn(() => deferred), onStatusChange });
    await userEvent.type(screen.getByLabelText(/base url/i), 'https://gateway.example/v1');
    await userEvent.type(screen.getByLabelText(/^model/i), 'studio-coder');
    await userEvent.click(screen.getByRole('button', { name: /kiểm tra provider/i }));
    onStatusChange.mockClear();
    view.unmount();
    await act(async () => { resolveProbe({ status: 'connected', detail: 'late success', capabilities: ['toolCalling'] }); await deferred; });
    expect(onStatusChange).not.toHaveBeenCalled();
  });

  it('creates the first session then starts a task while locking duplicate sends', async () => {
    const user = userEvent.setup();
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const created = {
      ...sessionManagementDefaults,
      id: 'session-1', projectId: project.id, title: 'Fix camera', runtime: 'codex-cli' as const, locale: 'en-US' as const,
      status: 'idle' as const, activeTaskId: null, createdAt: '2026-09-09T00:00:00Z', updatedAt: '2026-09-09T00:00:00Z', messages: [],
    };
    let finishStart!: (value: { taskId: string; sessionId: string }) => void;
    const pendingStart = new Promise<{ taskId: string; sessionId: string }>((resolve) => { finishStart = resolve; });
    vi.spyOn(bridge, 'createSession').mockResolvedValue(created);
    vi.spyOn(bridge, 'startTask').mockReturnValue(pendingStart);
    renderApp({ ...emptyWorkspace, projects: [project] });

    const composer = await screen.findByRole('textbox', { name: 'Message' });
    await user.type(composer, 'Fix camera');
    const send = screen.getByRole('button', { name: 'Send' });
    await user.click(send);
    await user.click(send);

    expect(bridge.subscribeTaskEvents).toHaveBeenCalledOnce();
    expect(bridge.createSession).toHaveBeenCalledOnce();
    expect(bridge.createSession).toHaveBeenCalledWith({ projectId: project.id, title: 'Fix camera', runtime: 'codex-cli', locale: 'en-US' });
    expect(bridge.startTask).toHaveBeenCalledWith({ sessionId: created.id, prompt: 'Fix camera' });
    expect(bridge.startTask).toHaveBeenCalledOnce();
    finishStart({ taskId: 'task-1', sessionId: created.id });
    await pendingStart;
  });

  it('subscribes before start, accepts a synchronous started event, and refreshes terminal history/results', async () => {
    const user = userEvent.setup();
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const session = {
      ...sessionManagementDefaults,
      id: 'session-1', projectId: project.id, title: 'Combat', runtime: 'codex-cli' as const, locale: 'en-US' as const,
      status: 'idle' as const, activeTaskId: null, createdAt: '2026-09-09T00:00:00Z', updatedAt: '2026-09-09T00:00:00Z', messages: [],
    };
    let deliver!: (event: import('./studio/types').TaskEvent) => void;
    vi.mocked(bridge.subscribeTaskEvents).mockImplementation(async (listener) => { deliver = listener; return () => undefined; });
    vi.spyOn(bridge, 'sendSessionTurn').mockImplementation(async () => {
      deliver({ schemaVersion: 1, taskId: 'task-1', sessionId: session.id, sequence: 1, timestamp: '2026-09-09T00:00:01Z', runtime: 'codex-cli', kind: { type: 'taskStarted' } });
      return { taskId: 'task-1', sessionId: session.id };
    });
    vi.mocked(bridge.listSessions).mockResolvedValueOnce([session]).mockResolvedValueOnce([{ ...session, status: 'completed', messages: [{ role: 'assistant', content: 'Done' }] }]);
    renderApp({ ...emptyWorkspace, projects: [project] });
    expect(await screen.findByRole('heading', { name: 'Combat' })).toBeVisible();

    await user.type(screen.getByRole('textbox', { name: 'Message' }), 'Continue');
    await user.click(screen.getByRole('button', { name: 'Send' }));
    await act(async () => {
      deliver({ schemaVersion: 1, taskId: 'task-1', sessionId: session.id, sequence: 2, timestamp: '2026-09-09T00:00:02Z', runtime: 'codex-cli', kind: { type: 'taskCompleted' } });
    });

    expect(bridge.sendSessionTurn).toHaveBeenCalledWith({ sessionId: session.id, prompt: 'Continue' });
    expect(bridge.listSessions).toHaveBeenCalledTimes(2);
    expect(bridge.getSessionChanges).toHaveBeenCalledWith({ sessionId: session.id });
    expect(bridge.getSessionResults).toHaveBeenCalledWith({ sessionId: session.id });
    expect(await screen.findByText('Done')).toBeVisible();
  });

  it('keeps approval side-effect-free in the web preview', async () => {
    const user = userEvent.setup();
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const provider = { id: 'provider-1', name: 'Preview Gateway', baseUrl: 'http://127.0.0.1:8080/v1', model: 'fake', protocol: 'openai-compatible' as const, updatedAt: '2026-09-09T00:00:00Z' };
    const session = {
      ...sessionManagementDefaults,
      id: 'session-1', projectId: project.id, title: 'Broker task', runtime: 'openai-compatible' as const, locale: 'en-US' as const,
      status: 'idle' as const, activeTaskId: null, createdAt: '2026-09-09T00:00:00Z', updatedAt: '2026-09-09T00:00:00Z', messages: [],
    };
    let deliver!: (event: import('./studio/types').TaskEvent) => void;
    vi.mocked(bridge.subscribeTaskEvents).mockImplementation(async (listener) => { deliver = listener; return () => undefined; });
    vi.mocked(bridge.listSessions).mockResolvedValue([session]);
    vi.spyOn(bridge, 'sendSessionTurn').mockResolvedValue({ taskId: 'task-1', sessionId: session.id });
    vi.mocked(bridge.respondToolApproval).mockResolvedValue(undefined);
    renderApp({
      ...emptyWorkspace,
      settings: { ...settings, defaultRuntime: 'openai-compatible' },
      projects: [project],
      providers: [provider],
    });
    expect(await screen.findByRole('heading', { name: 'Broker task' })).toBeVisible();

    await user.type(screen.getByRole('textbox', { name: 'Message' }), 'Inspect project');
    await user.click(screen.getByRole('button', { name: 'Send' }));
    await act(async () => {
      deliver({ schemaVersion: 1, taskId: 'task-1', sessionId: session.id, sequence: 1, timestamp: '2026-09-09T00:00:01Z', runtime: 'openai-compatible', kind: { type: 'taskStarted' } });
      deliver({
        schemaVersion: 1, taskId: 'task-1', sessionId: session.id, sequence: 2, timestamp: '2026-09-09T00:00:02Z', runtime: 'openai-compatible',
        kind: {
          type: 'approvalRequested', action: 'Read src/main.ts', risk: 'projectRead',
          approvalId: 'approval-1', callId: 'call-1', toolName: 'read_project_text',
          planDigest: 'digest-1', revision: 1, expiresAt: '2026-09-09T00:05:00Z',
          targetPaths: ['src/main.ts'], preview: 'src/main.ts · 256 bytes',
        },
      });
    });

    expect(await screen.findByText('Approval is unavailable in preview mode')).toBeVisible();
    await user.click(await screen.findByRole('button', { name: 'Approve once' }));
    expect(bridge.respondToolApproval).not.toHaveBeenCalled();
  });

  it('resolves the current provider before the first turn even when the dock callback has not settled', async () => {
    const user = userEvent.setup();
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const session = {
      ...sessionManagementDefaults,
      id: 'session-provider', projectId: project.id, title: 'Provider task', runtime: 'openai-compatible' as const, locale: 'en-US' as const,
      status: 'idle' as const, activeTaskId: null, createdAt: '2026-09-09T00:00:00Z', updatedAt: '2026-09-09T00:00:00Z', messages: [],
    };
    const provider = { id: 'provider-1', name: 'Local Gateway', baseUrl: 'http://127.0.0.1:8080/v1', model: 'fake', protocol: 'openai-compatible' as const, updatedAt: '2026-09-09T00:00:00Z' };
    vi.mocked(bridge.listSessions).mockResolvedValue([session]);
    vi.spyOn(bridge, 'sendSessionTurn').mockResolvedValue({ taskId: 'task-provider', sessionId: session.id });
    renderApp({ ...emptyWorkspace, projects: [project], providers: [provider], settings: { ...settings, defaultRuntime: 'openai-compatible' } });

    await user.type(await screen.findByRole('textbox', { name: 'Message' }), 'Inspect project');
    await user.click(screen.getByRole('button', { name: 'Send' }));

    await vi.waitFor(() => expect(bridge.sendSessionTurn).toHaveBeenCalledWith({
      sessionId: session.id,
      prompt: 'Inspect project',
      providerId: provider.id,
      model: provider.model,
    }));
  });

  it('shows safe terminal context errors instead of false empty evidence', async () => {
    const user = userEvent.setup();
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const session = {
      ...sessionManagementDefaults,
      id: 'session-1', projectId: project.id, title: 'Combat', runtime: 'codex-cli' as const, locale: 'en-US' as const,
      status: 'idle' as const, activeTaskId: null, createdAt: '2026-09-09T00:00:00Z', updatedAt: '2026-09-09T00:00:00Z', messages: [],
    };
    let deliver!: (event: import('./studio/types').TaskEvent) => void;
    vi.mocked(bridge.subscribeTaskEvents).mockImplementation(async (listener) => { deliver = listener; return () => undefined; });
    vi.spyOn(bridge, 'sendSessionTurn').mockImplementation(async () => {
      deliver({ schemaVersion: 1, taskId: 'task-1', sessionId: session.id, sequence: 1, timestamp: '2026-09-09T00:00:01Z', runtime: 'codex-cli', kind: { type: 'taskStarted' } });
      return { taskId: 'task-1', sessionId: session.id };
    });
    vi.mocked(bridge.listSessions).mockResolvedValue([session]);
    vi.mocked(bridge.getSessionChanges)
      .mockResolvedValueOnce([])
      .mockRejectedValueOnce(new Error('private changes failure'));
    vi.mocked(bridge.getSessionResults)
      .mockResolvedValueOnce([])
      .mockRejectedValueOnce(new Error('private results failure'));
    renderApp({ ...emptyWorkspace, projects: [project] });
    expect(await screen.findByRole('heading', { name: 'Combat' })).toBeVisible();

    await user.type(screen.getByRole('textbox', { name: 'Message' }), 'Continue');
    await user.click(screen.getByRole('button', { name: 'Send' }));
    await act(async () => {
      deliver({ schemaVersion: 1, taskId: 'task-1', sessionId: session.id, sequence: 2, timestamp: '2026-09-09T00:00:02Z', runtime: 'codex-cli', kind: { type: 'taskCompleted' } });
    });

    await user.click(screen.getByRole('tab', { name: 'Changes' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Context could not be loaded.');
    expect(screen.queryByText('No changes observed.')).not.toBeInTheDocument();
    expect(screen.queryByText('private changes failure')).not.toBeInTheDocument();

    await user.click(screen.getByRole('tab', { name: 'Results' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Context could not be loaded.');
    expect(screen.queryByText('No results recorded.')).not.toBeInTheDocument();
    expect(screen.queryByText('private results failure')).not.toBeInTheDocument();
  });

  it('publishes terminal context evidence without waiting for session history', async () => {
    const user = userEvent.setup();
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const session = {
      ...sessionManagementDefaults,
      id: 'session-1', projectId: project.id, title: 'Combat', runtime: 'codex-cli' as const, locale: 'en-US' as const,
      status: 'idle' as const, activeTaskId: null, createdAt: '2026-09-09T00:00:00Z', updatedAt: '2026-09-09T00:00:00Z', messages: [],
    };
    let deliver!: (event: import('./studio/types').TaskEvent) => void;
    vi.mocked(bridge.subscribeTaskEvents).mockImplementation(async (listener) => { deliver = listener; return () => undefined; });
    vi.spyOn(bridge, 'sendSessionTurn').mockImplementation(async () => {
      deliver({ schemaVersion: 1, taskId: 'task-1', sessionId: session.id, sequence: 1, timestamp: '2026-09-09T00:00:01Z', runtime: 'codex-cli', kind: { type: 'taskStarted' } });
      return { taskId: 'task-1', sessionId: session.id };
    });
    vi.mocked(bridge.listSessions)
      .mockResolvedValueOnce([session])
      .mockReturnValueOnce(new Promise(() => {}));
    vi.mocked(bridge.getSessionResults)
      .mockResolvedValueOnce([])
      .mockResolvedValueOnce([{ commandLabel: 'npm test', exitCode: 0, durationMs: 20, summary: 'Terminal evidence ready.' }]);
    renderApp({ ...emptyWorkspace, projects: [project] });
    expect(await screen.findByRole('heading', { name: 'Combat' })).toBeVisible();

    await user.type(screen.getByRole('textbox', { name: 'Message' }), 'Continue');
    await user.click(screen.getByRole('button', { name: 'Send' }));
    await act(async () => {
      deliver({ schemaVersion: 1, taskId: 'task-1', sessionId: session.id, sequence: 2, timestamp: '2026-09-09T00:00:02Z', runtime: 'codex-cli', kind: { type: 'taskCompleted' } });
    });
    await user.click(screen.getByRole('tab', { name: 'Results' }));

    expect(await screen.findByText('Terminal evidence ready.')).toBeVisible();
  });

  it('does not let an older terminal Results read overwrite a newer manual refresh', async () => {
    const user = userEvent.setup();
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const session = {
      ...sessionManagementDefaults,
      id: 'session-1', projectId: project.id, title: 'Combat', runtime: 'codex-cli' as const, locale: 'en-US' as const,
      status: 'idle' as const, activeTaskId: null, createdAt: '2026-09-09T00:00:00Z', updatedAt: '2026-09-09T00:00:00Z', messages: [],
    };
    let deliver!: (event: import('./studio/types').TaskEvent) => void;
    let resolveTerminal!: (value: import('./studio/contextTypes').ResultRecord[]) => void;
    vi.mocked(bridge.subscribeTaskEvents).mockImplementation(async (listener) => { deliver = listener; return () => undefined; });
    vi.spyOn(bridge, 'sendSessionTurn').mockImplementation(async () => {
      deliver({ schemaVersion: 1, taskId: 'task-1', sessionId: session.id, sequence: 1, timestamp: '2026-09-09T00:00:01Z', runtime: 'codex-cli', kind: { type: 'taskStarted' } });
      return { taskId: 'task-1', sessionId: session.id };
    });
    vi.mocked(bridge.listSessions).mockResolvedValue([session]);
    vi.mocked(bridge.getSessionResults)
      .mockResolvedValueOnce([])
      .mockReturnValueOnce(new Promise((resolve) => { resolveTerminal = resolve; }))
      .mockResolvedValueOnce([{ commandLabel: 'npm test', exitCode: 0, durationMs: 10, summary: 'New manual evidence.' }]);
    renderApp({ ...emptyWorkspace, projects: [project] });
    expect(await screen.findByRole('heading', { name: 'Combat' })).toBeVisible();

    await user.type(screen.getByRole('textbox', { name: 'Message' }), 'Continue');
    await user.click(screen.getByRole('button', { name: 'Send' }));
    await act(async () => {
      deliver({ schemaVersion: 1, taskId: 'task-1', sessionId: session.id, sequence: 2, timestamp: '2026-09-09T00:00:02Z', runtime: 'codex-cli', kind: { type: 'taskCompleted' } });
    });
    await user.click(screen.getByRole('tab', { name: 'Results' }));
    await user.click(screen.getByRole('button', { name: 'Refresh' }));
    expect(await screen.findByText('New manual evidence.')).toBeVisible();

    await act(async () => { resolveTerminal([{ commandLabel: 'npm test', exitCode: 0, durationMs: 30, summary: 'Old terminal evidence.' }]); });
    expect(screen.queryByText('Old terminal evidence.')).not.toBeInTheDocument();
    expect(screen.getByText('New manual evidence.')).toBeVisible();
  });

  it('does not let an older manual Results read overwrite a newer terminal refresh', async () => {
    const user = userEvent.setup();
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const session = {
      ...sessionManagementDefaults,
      id: 'session-1', projectId: project.id, title: 'Combat', runtime: 'codex-cli' as const, locale: 'en-US' as const,
      status: 'idle' as const, activeTaskId: null, createdAt: '2026-09-09T00:00:00Z', updatedAt: '2026-09-09T00:00:00Z', messages: [],
    };
    let deliver!: (event: import('./studio/types').TaskEvent) => void;
    let resolveManual!: (value: import('./studio/contextTypes').ResultRecord[]) => void;
    vi.mocked(bridge.subscribeTaskEvents).mockImplementation(async (listener) => { deliver = listener; return () => undefined; });
    vi.spyOn(bridge, 'sendSessionTurn').mockImplementation(async () => {
      deliver({ schemaVersion: 1, taskId: 'task-1', sessionId: session.id, sequence: 1, timestamp: '2026-09-09T00:00:01Z', runtime: 'codex-cli', kind: { type: 'taskStarted' } });
      return { taskId: 'task-1', sessionId: session.id };
    });
    vi.mocked(bridge.listSessions).mockResolvedValue([session]);
    vi.mocked(bridge.getSessionResults)
      .mockResolvedValueOnce([])
      .mockReturnValueOnce(new Promise((resolve) => { resolveManual = resolve; }))
      .mockResolvedValueOnce([{ commandLabel: 'npm test', exitCode: 0, durationMs: 10, summary: 'New terminal evidence.' }]);
    renderApp({ ...emptyWorkspace, projects: [project] });
    expect(await screen.findByRole('heading', { name: 'Combat' })).toBeVisible();
    await user.click(screen.getByRole('tab', { name: 'Results' }));
    await user.click(screen.getByRole('button', { name: 'Refresh' }));

    await user.type(screen.getByRole('textbox', { name: 'Message' }), 'Continue');
    await user.click(screen.getByRole('button', { name: 'Send' }));
    await act(async () => {
      deliver({ schemaVersion: 1, taskId: 'task-1', sessionId: session.id, sequence: 2, timestamp: '2026-09-09T00:00:02Z', runtime: 'codex-cli', kind: { type: 'taskCompleted' } });
    });
    expect(await screen.findByText('New terminal evidence.')).toBeVisible();

    await act(async () => { resolveManual([{ commandLabel: 'npm test', exitCode: 0, durationMs: 30, summary: 'Old manual evidence.' }]); });
    expect(screen.queryByText('Old manual evidence.')).not.toBeInTheDocument();
    expect(screen.getByText('New terminal evidence.')).toBeVisible();
  });

  it('keeps a running task owned across session navigation for events and cancellation', async () => {
    const user = userEvent.setup();
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const first = {
      ...sessionManagementDefaults,
      id: 'session-1', projectId: project.id, title: 'Combat', runtime: 'codex-cli' as const, locale: 'en-US' as const,
      status: 'idle' as const, activeTaskId: null, createdAt: '2026-09-09T00:00:00Z', updatedAt: '2026-09-09T00:00:00Z', messages: [],
    };
    const second = { ...first, id: 'session-2', title: 'Camera' };
    let deliver!: (event: import('./studio/types').TaskEvent) => void;
    vi.mocked(bridge.subscribeTaskEvents).mockImplementation(async (listener) => { deliver = listener; return () => undefined; });
    vi.mocked(bridge.listSessions).mockResolvedValue([first, second]);
    vi.spyOn(bridge, 'sendSessionTurn').mockResolvedValue({ taskId: 'task-1', sessionId: first.id });
    vi.spyOn(bridge, 'cancelTask').mockResolvedValue(undefined);
    renderApp({ ...emptyWorkspace, projects: [project] });
    expect(await screen.findByRole('heading', { name: 'Combat' })).toBeVisible();

    await user.type(screen.getByRole('textbox', { name: 'Message' }), 'Keep working');
    await user.click(screen.getByRole('button', { name: 'Send' }));
    await act(async () => { deliver({ schemaVersion: 1, taskId: 'task-1', sessionId: first.id, sequence: 1, timestamp: '2026-09-09T00:00:01Z', runtime: 'codex-cli', kind: { type: 'taskStarted' } }); });
    await user.click(screen.getByRole('button', { name: 'Camera' }));
    await user.click(screen.getByRole('button', { name: 'Combat' }));
    await act(async () => { deliver({ schemaVersion: 1, taskId: 'task-1', sessionId: first.id, sequence: 2, timestamp: '2026-09-09T00:00:02Z', runtime: 'codex-cli', kind: { type: 'assistantDelta', text: 'Still running' } }); });

    expect(await screen.findByText('Still running')).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Stop' }));
    expect(bridge.cancelTask).toHaveBeenCalledWith({ taskId: 'task-1' });
  });

  it('selects an unread session immediately and persists the read state', async () => {
    const user = userEvent.setup();
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const current = {
      ...sessionManagementDefaults,
      id: 'session-1', projectId: project.id, title: 'Current task', runtime: 'codex-cli' as const, locale: 'en-US' as const,
      status: 'idle' as const, activeTaskId: null, createdAt: '2026-09-10T00:00:00Z', updatedAt: '2026-09-10T00:00:00Z', messages: [],
    };
    const unread = { ...current, id: 'session-2', title: 'Unread task', unread: true, updatedAt: '2026-09-09T00:00:00Z' };
    vi.mocked(bridge.listSessions).mockResolvedValue([current, unread]);
    vi.mocked(bridge.updateSession).mockResolvedValue({ ...unread, unread: false, revision: 2 });
    renderApp({ ...emptyWorkspace, projects: [project] });
    expect(await screen.findByRole('heading', { name: 'Current task' })).toBeVisible();

    await user.click(screen.getByRole('button', { name: 'Unread task' }));

    expect(await screen.findByRole('heading', { name: 'Unread task' })).toBeVisible();
    expect(bridge.updateSession).toHaveBeenCalledWith({
      sessionId: unread.id,
      expectedRevision: unread.revision,
      mutation: { type: 'setUnread', unread: false },
    });
  });

  it('reloads durable sessions and shows a bounded error when a mutation fails', async () => {
    const user = userEvent.setup();
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const session = {
      ...sessionManagementDefaults,
      id: 'session-1', projectId: project.id, title: 'Local title', runtime: 'codex-cli' as const, locale: 'en-US' as const,
      status: 'idle' as const, activeTaskId: null, createdAt: '2026-09-09T00:00:00Z', updatedAt: '2026-09-09T00:00:00Z', messages: [],
    };
    const durable = { ...session, title: 'Durable title', revision: 2 };
    vi.mocked(bridge.listSessions).mockResolvedValueOnce([session]).mockResolvedValueOnce([durable]);
    vi.mocked(bridge.updateSession).mockRejectedValue(new Error('private conflict details'));
    renderApp({ ...emptyWorkspace, projects: [project] });
    expect(await screen.findByRole('heading', { name: 'Local title' })).toBeVisible();

    await user.click(screen.getByRole('button', { name: 'Session actions for Local title' }));
    await user.click(screen.getByRole('menuitem', { name: 'Pin' }));

    expect(await screen.findByRole('alert')).toHaveTextContent('The session could not be changed. Durable data was reloaded.');
    expect(await screen.findByRole('button', { name: 'Durable title' })).toBeVisible();
    expect(screen.queryByText('private conflict details')).not.toBeInTheDocument();
  });

  it('does not claim durable reload when both mutation and refresh fail', async () => {
    const user = userEvent.setup();
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const session = {
      ...sessionManagementDefaults,
      id: 'session-1', projectId: project.id, title: 'Local title', runtime: 'codex-cli' as const, locale: 'en-US' as const,
      status: 'idle' as const, activeTaskId: null, createdAt: '2026-09-09T00:00:00Z', updatedAt: '2026-09-09T00:00:00Z', messages: [],
    };
    vi.mocked(bridge.listSessions).mockResolvedValueOnce([session]).mockRejectedValueOnce(new Error('private reload details'));
    vi.mocked(bridge.updateSession).mockRejectedValue(new Error('private mutation details'));
    renderApp({ ...emptyWorkspace, projects: [project] });
    expect(await screen.findByRole('heading', { name: 'Local title' })).toBeVisible();

    await user.click(screen.getByRole('button', { name: 'Session actions for Local title' }));
    await user.click(screen.getByRole('menuitem', { name: 'Pin' }));

    expect(await screen.findByRole('alert')).toHaveTextContent('The session could not be changed, and durable data could not be reloaded. Existing local data was preserved.');
    expect(screen.queryByText(/private (reload|mutation) details/)).not.toBeInTheDocument();
  });

  it('selects the backend-created fork and keeps its lineage', async () => {
    const user = userEvent.setup();
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const session = {
      ...sessionManagementDefaults,
      id: 'session-1', projectId: project.id, title: 'Combat task', runtime: 'codex-cli' as const, locale: 'en-US' as const,
      status: 'idle' as const, activeTaskId: null, createdAt: '2026-09-09T00:00:00Z', updatedAt: '2026-09-09T00:00:00Z', messages: [],
    };
    const fork = { ...session, id: 'session-fork', title: 'Combat task (fork)', forkedFromSessionId: session.id };
    vi.mocked(bridge.listSessions).mockResolvedValue([session]);
    vi.mocked(bridge.forkSession).mockResolvedValue(fork);
    renderApp({ ...emptyWorkspace, projects: [project] });
    expect(await screen.findByRole('heading', { name: 'Combat task' })).toBeVisible();

    await user.click(screen.getByRole('button', { name: 'Session actions for Combat task' }));
    await user.click(screen.getByRole('menuitem', { name: 'Fork' }));

    expect(bridge.forkSession).toHaveBeenCalledWith({ sourceSessionId: session.id, expectedRevision: session.revision });
    expect(await screen.findByRole('heading', { name: 'Combat task (fork)' })).toBeVisible();
    expect(screen.getByRole('button', { name: 'Combat task (fork)' })).toHaveAttribute('aria-current', 'true');
  });

  it('permanently deletes an archived session only after confirmation', async () => {
    const user = userEvent.setup();
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const live = {
      ...sessionManagementDefaults,
      id: 'session-live', projectId: project.id, title: 'Live task', runtime: 'codex-cli' as const, locale: 'en-US' as const,
      status: 'idle' as const, activeTaskId: null, createdAt: '2026-09-10T00:00:00Z', updatedAt: '2026-09-10T00:00:00Z', messages: [],
    };
    const archived = { ...live, id: 'session-archived', title: 'Old task', archivedAt: '2026-09-11T00:00:00Z', revision: 3 };
    vi.mocked(bridge.listSessions).mockResolvedValue([live, archived]);
    vi.mocked(bridge.deleteSession).mockResolvedValue(undefined);
    renderApp({ ...emptyWorkspace, projects: [project] });
    expect(await screen.findByRole('heading', { name: 'Live task' })).toBeVisible();

    await user.click(screen.getByRole('button', { name: 'Session actions for Old task' }));
    await user.click(screen.getByRole('menuitem', { name: 'Delete permanently' }));
    const dialog = await screen.findByRole('dialog', { name: 'Delete session permanently?' });
    await user.click(screen.getByRole('button', { name: 'Delete permanently' }));

    expect(bridge.deleteSession).toHaveBeenCalledWith({ sessionId: archived.id, expectedRevision: archived.revision });
    await vi.waitFor(() => expect(screen.queryByRole('button', { name: 'Old task' })).not.toBeInTheDocument());
    expect(screen.getByRole('heading', { name: 'Live task' })).toBeVisible();
  });

  it('reloads durable sessions and keeps delete confirmation retryable after failure', async () => {
    const user = userEvent.setup();
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const live = {
      ...sessionManagementDefaults,
      id: 'session-live', projectId: project.id, title: 'Live task', runtime: 'codex-cli' as const, locale: 'en-US' as const,
      status: 'idle' as const, activeTaskId: null, createdAt: '2026-09-10T00:00:00Z', updatedAt: '2026-09-10T00:00:00Z', messages: [],
    };
    const archived = { ...live, id: 'session-archived', title: 'Old task', archivedAt: '2026-09-11T00:00:00Z', revision: 3 };
    vi.mocked(bridge.listSessions).mockResolvedValueOnce([live, archived]).mockResolvedValueOnce([live, archived]);
    vi.mocked(bridge.deleteSession).mockRejectedValue(new Error('private delete failure'));
    renderApp({ ...emptyWorkspace, projects: [project] });
    expect(await screen.findByRole('heading', { name: 'Live task' })).toBeVisible();

    await user.click(screen.getByRole('button', { name: 'Session actions for Old task' }));
    await user.click(screen.getByRole('menuitem', { name: 'Delete permanently' }));
    const dialog = await screen.findByRole('dialog', { name: 'Delete session permanently?' });
    await user.click(screen.getByRole('button', { name: 'Delete permanently' }));

    expect(await within(dialog).findByText('The session could not be deleted. Check the durable session state and try again.')).toBeVisible();
    expect(await screen.findByRole('alert')).toHaveTextContent('The session could not be changed. Durable data was reloaded.');
    expect(bridge.listSessions).toHaveBeenCalledTimes(2);
    expect(screen.getByRole('button', { name: 'Old task' })).toBeVisible();
    expect(screen.queryByText('private delete failure')).not.toBeInTheDocument();
  });

  it('does not restore an archived session as the startup selection', async () => {
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const archived = {
      ...sessionManagementDefaults,
      id: 'session-archived', projectId: project.id, title: 'Archived task', runtime: 'codex-cli' as const, locale: 'en-US' as const,
      status: 'idle' as const, activeTaskId: null, createdAt: '2026-09-10T00:00:00Z', updatedAt: '2026-09-10T00:00:00Z', archivedAt: '2026-09-11T00:00:00Z', messages: [],
    };
    const live = { ...archived, id: 'session-live', title: 'Live task', archivedAt: null, updatedAt: '2026-09-09T00:00:00Z' };
    vi.mocked(bridge.listSessions).mockResolvedValue([archived, live]);

    renderApp({ ...emptyWorkspace, projects: [project] });

    expect(await screen.findByRole('heading', { name: 'Live task' })).toBeVisible();
    expect(screen.getByRole('button', { name: 'Archived task' })).not.toHaveAttribute('aria-current', 'true');
  });

  it('keeps event ownership aligned when the selected runtime is reselected', async () => {
    const user = userEvent.setup();
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const session = {
      ...sessionManagementDefaults,
      id: 'session-1', projectId: project.id, title: 'Fix camera', runtime: 'codex-cli' as const, locale: 'en-US' as const,
      status: 'idle' as const, activeTaskId: null, createdAt: '2026-09-09T00:00:00Z', updatedAt: '2026-09-09T00:00:00Z', messages: [],
    };
    let deliver!: (event: import('./studio/types').TaskEvent) => void;
    vi.mocked(bridge.subscribeTaskEvents).mockImplementation(async (listener) => { deliver = listener; return () => undefined; });
    vi.spyOn(bridge, 'createSession').mockResolvedValue(session);
    vi.spyOn(bridge, 'startTask').mockImplementation(async () => {
      deliver({ schemaVersion: 1, taskId: 'task-1', sessionId: session.id, sequence: 1, timestamp: '2026-09-09T00:00:01Z', runtime: 'codex-cli', kind: { type: 'taskStarted' } });
      return { taskId: 'task-1', sessionId: session.id };
    });
    renderApp({ ...emptyWorkspace, projects: [project] });

    const selector = await screen.findByRole('combobox', { name: 'Runtime' });
    fireEvent.change(selector, { target: { value: 'codex-cli' } });
    await user.type(screen.getByRole('textbox', { name: 'Message' }), 'Fix camera');
    await user.click(screen.getByRole('button', { name: 'Send' }));

    expect(await screen.findByRole('button', { name: 'Stop' })).toBeVisible();
  });

  it('does not let a retired taskStarted event hijack the next attempt', async () => {
    const user = userEvent.setup();
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const session = {
      ...sessionManagementDefaults,
      id: 'session-1', projectId: project.id, title: 'Combat', runtime: 'codex-cli' as const, locale: 'en-US' as const,
      status: 'idle' as const, activeTaskId: null, createdAt: '2026-09-09T00:00:00Z', updatedAt: '2026-09-09T00:00:00Z', messages: [],
    };
    let deliver!: (event: import('./studio/types').TaskEvent) => void;
    let finishSecond!: (value: { taskId: string; sessionId: string }) => void;
    const second = new Promise<{ taskId: string; sessionId: string }>((resolve) => { finishSecond = resolve; });
    vi.mocked(bridge.subscribeTaskEvents).mockImplementation(async (listener) => { deliver = listener; return () => undefined; });
    vi.mocked(bridge.listSessions).mockResolvedValueOnce([session]).mockResolvedValue([]);
    vi.spyOn(bridge, 'sendSessionTurn')
      .mockResolvedValueOnce({ taskId: 'task-1', sessionId: session.id })
      .mockReturnValueOnce(second);
    renderApp({ ...emptyWorkspace, projects: [project] });
    expect(await screen.findByRole('heading', { name: 'Combat' })).toBeVisible();

    await user.type(screen.getByRole('textbox', { name: 'Message' }), 'First');
    await user.click(screen.getByRole('button', { name: 'Send' }));
    await act(async () => {
      deliver({ schemaVersion: 1, taskId: 'task-1', sessionId: session.id, sequence: 1, timestamp: '2026-09-09T00:00:01Z', runtime: 'codex-cli', kind: { type: 'taskStarted' } });
      deliver({ schemaVersion: 1, taskId: 'task-1', sessionId: session.id, sequence: 2, timestamp: '2026-09-09T00:00:02Z', runtime: 'codex-cli', kind: { type: 'taskCompleted' } });
    });

    const composer = screen.getByRole('textbox', { name: 'Message' });
    await user.type(composer, 'Second');
    await user.click(screen.getByRole('button', { name: 'Send' }));
    deliver({ schemaVersion: 1, taskId: 'task-1', sessionId: session.id, sequence: 3, timestamp: '2026-09-09T00:00:03Z', runtime: 'codex-cli', kind: { type: 'taskStarted' } });
    finishSecond({ taskId: 'task-2', sessionId: session.id });
    await second;
    await act(async () => {
      deliver({ schemaVersion: 1, taskId: 'task-2', sessionId: session.id, sequence: 1, timestamp: '2026-09-09T00:00:04Z', runtime: 'codex-cli', kind: { type: 'taskStarted' } });
      deliver({ schemaVersion: 1, taskId: 'task-2', sessionId: session.id, sequence: 2, timestamp: '2026-09-09T00:00:05Z', runtime: 'codex-cli', kind: { type: 'assistantDelta', text: 'Fresh result' } });
    });

    expect(await screen.findByText('Fresh result')).toBeVisible();
  });

  it('drops task events after unmount and calls the subscription cleanup', async () => {
    let deliver!: (event: import('./studio/types').TaskEvent) => void;
    const unsubscribe = vi.fn();
    vi.mocked(bridge.subscribeTaskEvents).mockImplementation(async (listener) => { deliver = listener; return unsubscribe; });
    const view = renderApp();
    await screen.findByRole('button', { name: 'New Task' });
    view.unmount();
    await act(async () => { await Promise.resolve(); });
    deliver({ schemaVersion: 1, taskId: 'late', sessionId: 'late', sequence: 1, timestamp: '2026-09-09T00:00:00Z', runtime: 'codex-cli', kind: { type: 'taskStarted' } });
    expect(unsubscribe).toHaveBeenCalledOnce();
  });

  it('loads safe expert-role projections and seeds the composer with only the stable role ID', async () => {
    const user = userEvent.setup();
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const role = {
      id: 'qa-verifier',
      name: 'QA Verifier',
      description: 'Safe catalog summary',
      kind: 'core',
      sandboxMode: 'read-only',
      reasoningEffort: 'high',
      requiredSkills: [],
      ownedScopePatterns: [],
      readScopePatterns: ['**'],
      forbiddenActions: [],
      validationCommands: ['npm test'],
      domainTags: ['qa'],
      supportedEngines: ['any'],
      availability: 'available',
      localeText: {},
      promptBody: 'PRIVATE ROLE BODY MUST NOT ENTER COMPOSER',
    } satisfies ExpertRoleProjection & { promptBody: string };
    vi.mocked(bridge.listExpertRoles).mockResolvedValue([role]);

    renderApp({ ...emptyWorkspace, projects: [project] });
    await user.click(await screen.findByRole('button', { name: 'Expert Roles' }));
    expect(await screen.findByRole('heading', { name: 'Expert Roles' })).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Compose with QA Verifier' }));

    expect(await screen.findByRole('textbox', { name: 'Message' })).toHaveValue('/role qa-verifier');
    expect(screen.queryByText('PRIVATE ROLE BODY MUST NOT ENTER COMPOSER')).not.toBeInTheDocument();
    expect(screen.getByRole('main', { name: 'Sessions' })).toBeVisible();
  });

  it('withholds role composition until a project exists, then seeds the first real composer without replacing its draft', async () => {
    const user = userEvent.setup();
    const role = {
      id: 'qa-verifier', name: 'QA Verifier', description: 'Safe summary', kind: 'core', sandboxMode: 'read-only', reasoningEffort: 'high',
      requiredSkills: [], ownedScopePatterns: [], readScopePatterns: [], forbiddenActions: [], validationCommands: [], domainTags: ['qa'], supportedEngines: ['any'], availability: 'available', localeText: {},
      promptBody: 'PRIVATE ROLE BODY MUST NOT ENTER COMPOSER',
    } satisfies ExpertRoleProjection & { promptBody: string };
    const secondRole: ExpertRoleProjection = { ...role, id: 'backend-engineer', name: 'Backend Engineer' };
    const malformedRole: ExpertRoleProjection = { ...role, id: '../unsafe-role', name: 'Unsafe Role' };
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-09T00:00:00Z' };
    vi.mocked(bridge.listExpertRoles).mockResolvedValue([role, secondRole, malformedRole]);

    renderApp();
    await user.click(await screen.findByRole('button', { name: 'Expert Roles' }));
    expect((await screen.findAllByText('QA Verifier')).length).toBeGreaterThan(0);
    expect(screen.queryByRole('button', { name: 'Compose with QA Verifier' })).not.toBeInTheDocument();
    expect(screen.queryByText('Unsafe Role')).not.toBeInTheDocument();

    cleanup();
    renderApp({ ...emptyWorkspace, projects: [project] });
    await user.click(await screen.findByRole('button', { name: 'Expert Roles' }));
    await user.click(await screen.findByRole('button', { name: 'Compose with QA Verifier' }));
    const composer = await screen.findByRole('textbox', { name: 'Message' });
    expect(composer).toHaveValue('/role qa-verifier');
    expect(screen.queryByText(role.promptBody)).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Expert Roles' }));
    await user.click(screen.getByRole('button', { name: 'Select Backend Engineer' }));
    await user.click(screen.getByRole('button', { name: 'Compose with Backend Engineer' }));
    expect(await screen.findByRole('textbox', { name: 'Message' })).toHaveValue('/role qa-verifier');
  });

  it('recreates catalog request gates during StrictMode replay so both catalogs reach ready state', async () => {
    const user = userEvent.setup();
    const role: ExpertRoleProjection = {
      id: 'strict-verifier', name: 'Strict Verifier', description: 'Safe summary', kind: 'core', sandboxMode: 'read-only', reasoningEffort: 'high',
      requiredSkills: [], ownedScopePatterns: [], readScopePatterns: [], forbiddenActions: [], validationCommands: [], domainTags: ['qa'], supportedEngines: ['any'], availability: 'available', localeText: {},
    };
    const task: ScheduledTaskView = {
      id: 'strict-schedule', title: 'Strict schedule', promptSummary: 'Safe summary', cadence: { type: 'daily', hour: 9, minute: 5, utcOffsetMinutes: 0 },
      enabled: true, scope: { type: 'workspace' }, runtime: 'codex-cli', status: 'active', revision: 1,
      nextRunAt: '2026-09-10T09:05:00Z', lastRunAt: null, createdAt: '2026-09-09T00:00:00Z', updatedAt: '2026-09-09T00:00:00Z',
    };
    vi.mocked(bridge.listExpertRoles).mockResolvedValue([role]);
    vi.mocked(bridge.listScheduledTasks).mockResolvedValue([task]);

    render(<StrictMode><I18nProvider bridge={bridge}><App /></I18nProvider></StrictMode>);
    await user.click(await screen.findByRole('button', { name: 'Expert Roles' }));
    expect((await screen.findAllByText('Strict Verifier')).length).toBeGreaterThan(0);
    await user.click(screen.getByRole('button', { name: 'Scheduled Tasks' }));
    expect(await screen.findByText('Strict schedule')).toBeVisible();
    expect(bridge.listExpertRoles).toHaveBeenCalledTimes(2);
    expect(bridge.listScheduledTasks).toHaveBeenCalledTimes(2);
  });

  it('keeps catalog failures sanitized and retryable without losing a valid workspace', async () => {
    const user = userEvent.setup();
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const role: ExpertRoleProjection = {
      id: 'qa-verifier', name: 'QA Verifier', description: 'Safe summary', kind: 'core', sandboxMode: 'read-only', reasoningEffort: 'high',
      requiredSkills: [], ownedScopePatterns: [], readScopePatterns: [], forbiddenActions: [], validationCommands: [], domainTags: ['qa'], supportedEngines: ['any'], availability: 'available', localeText: {},
    };
    vi.mocked(bridge.listExpertRoles)
      .mockRejectedValueOnce(new Error('C:\\secrets\\role.toml provider-token'))
      .mockResolvedValueOnce([role]);

    renderApp({ ...emptyWorkspace, projects: [project] });
    await user.click(await screen.findByRole('button', { name: 'Expert Roles' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('The expert role catalog could not be loaded.');
    expect(screen.queryByText(/provider-token|role\.toml/i)).not.toBeInTheDocument();
    expect(screen.getByRole('combobox', { name: 'Select project' })).toHaveValue('project-1');

    await user.click(screen.getByRole('button', { name: 'Retry' }));
    expect((await screen.findAllByText('QA Verifier')).length).toBeGreaterThan(0);
  });

  it('projects scheduled cadence and scope while toggle and confirmed cancel use the current revision', async () => {
    const user = userEvent.setup();
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const base: ScheduledTaskView = {
      id: 'daily', title: 'Daily checks', promptSummary: 'Run checks', cadence: { type: 'daily', hour: 9, minute: 5, utcOffsetMinutes: 420 },
      enabled: true, scope: { type: 'project', projectId: 'project-1' }, runtime: 'codex-cli', status: 'active', revision: 7,
      nextRunAt: '2026-09-10T02:05:00Z', lastRunAt: null, createdAt: '2026-09-09T00:00:00Z', updatedAt: '2026-09-09T00:00:00Z',
    };
    vi.mocked(bridge.listScheduledTasks).mockResolvedValue([
      { ...base, id: 'once', title: 'One check', cadence: { type: 'once', runAt: '2026-09-10T09:30:00Z' }, scope: { type: 'workspace' } },
      base,
      { ...base, id: 'weekly', title: 'Weekly checks', cadence: { type: 'weekly', weekdays: [1, 3, 5], hour: 22, minute: 15, utcOffsetMinutes: -300 } },
    ]);
    vi.mocked(bridge.updateScheduledTask).mockImplementation(async (request) => ({ ...base, id: request.id, enabled: request.enabled ?? base.enabled, status: request.enabled === false ? 'paused' : 'active', revision: 8 }));
    vi.mocked(bridge.cancelScheduledTask).mockResolvedValue({ ...base, status: 'cancelled', enabled: false, revision: 8, nextRunAt: null });

    renderApp({ ...emptyWorkspace, projects: [project] });
    await user.click(await screen.findByRole('button', { name: 'Scheduled Tasks' }));
    expect(await screen.findByText(/Once at/)).toBeVisible();
    expect(screen.getByText('Daily at 09:05 UTC+07:00')).toBeVisible();
    expect(screen.getByText('Weekly on Mon, Wed, Fri at 22:15 UTC-05:00')).toBeVisible();
    expect(screen.getByText('Entire workspace')).toBeVisible();
    expect(screen.getAllByText('Arena').length).toBeGreaterThan(0);

    await user.click(screen.getByRole('switch', { name: 'Pause Daily checks' }));
    expect(bridge.updateScheduledTask).toHaveBeenCalledWith({ id: 'daily', expectedRevision: 7, enabled: false });

    await user.click(screen.getByRole('button', { name: 'Cancel Weekly checks' }));
    expect(bridge.cancelScheduledTask).not.toHaveBeenCalled();
    const dialog = await screen.findByRole('dialog', { name: 'Cancel scheduled task' });
    await user.click(within(dialog).getByRole('button', { name: 'Confirm cancellation' }));
    expect(bridge.cancelScheduledTask).toHaveBeenCalledWith({ id: 'weekly', expectedRevision: 7 });
  });

  it('keeps the prior scheduled-task view and safe feedback when a toggle revision conflicts', async () => {
    const user = userEvent.setup();
    const existing: ScheduledTaskView = {
      id: 'schedule-1', title: 'Nightly checks', promptSummary: 'Safe summary', cadence: { type: 'daily', hour: 9, minute: 5, utcOffsetMinutes: 0 },
      enabled: true, scope: { type: 'workspace' }, runtime: 'codex-cli', status: 'active', revision: 4,
      nextRunAt: '2026-09-10T09:05:00Z', lastRunAt: null, createdAt: '2026-09-09T00:00:00Z', updatedAt: '2026-09-09T00:00:00Z',
    };
    vi.mocked(bridge.listScheduledTasks).mockResolvedValue([existing]);
    vi.mocked(bridge.updateScheduledTask).mockRejectedValue(new Error('revision conflict: C:\\private\\schedule.json'));

    renderApp();
    await user.click(await screen.findByRole('button', { name: 'Scheduled Tasks' }));
    const toggle = await screen.findByRole('switch', { name: 'Pause Nightly checks' });
    expect(toggle).toBeChecked();
    await user.click(toggle);

    expect(bridge.updateScheduledTask).toHaveBeenCalledWith({ id: 'schedule-1', expectedRevision: 4, enabled: false });
    expect(await screen.findByRole('alert')).toHaveTextContent('The scheduled task could not be changed. Existing data was preserved.');
    expect(screen.getByRole('switch', { name: 'Pause Nightly checks' })).toBeChecked();
    expect(screen.queryByText(/revision conflict|schedule\.json/i)).not.toBeInTheDocument();
  });

  it('wires create and edit dialogs to typed schedule requests while an empty edit prompt is omitted', async () => {
    const user = userEvent.setup();
    const existing: ScheduledTaskView = {
      id: 'schedule-1', title: 'Nightly checks', promptSummary: 'Stored prompt summary', cadence: { type: 'daily', hour: 9, minute: 5, utcOffsetMinutes: 0 },
      enabled: true, scope: { type: 'workspace' }, runtime: 'codex-cli', status: 'active', revision: 4,
      nextRunAt: '2026-09-10T09:05:00Z', lastRunAt: null, createdAt: '2026-09-09T00:00:00Z', updatedAt: '2026-09-09T00:00:00Z',
    };
    vi.mocked(bridge.listScheduledTasks).mockResolvedValue([existing]);
    vi.mocked(bridge.createScheduledTask).mockImplementation(async (request) => ({ ...existing, id: 'created', title: request.title, promptSummary: request.prompt, cadence: request.cadence, scope: request.scope, runtime: request.runtime, enabled: request.enabled, revision: 1 }));
    vi.mocked(bridge.updateScheduledTask).mockImplementation(async (request) => ({ ...existing, title: request.title ?? existing.title, revision: 5 }));

    renderApp();
    await user.click(await screen.findByRole('button', { name: 'Scheduled Tasks' }));
    await user.click(await screen.findByRole('button', { name: 'Create scheduled task' }));
    const createDialog = await screen.findByRole('dialog', { name: 'Create scheduled task' });
    await user.type(within(createDialog).getByRole('textbox', { name: 'Title' }), 'One-time audit');
    await user.type(within(createDialog).getByRole('textbox', { name: 'Prompt' }), 'Run safe audit');
    await user.click(within(createDialog).getByRole('button', { name: 'Save scheduled task' }));
    expect(bridge.createScheduledTask).toHaveBeenCalledWith(expect.objectContaining({ title: 'One-time audit', prompt: 'Run safe audit', cadence: expect.objectContaining({ type: 'once' }), scope: { type: 'workspace' }, runtime: 'codex-cli' }));
    await vi.waitFor(() => expect(screen.queryByRole('dialog', { name: 'Create scheduled task' })).not.toBeInTheDocument());

    await user.click(screen.getByRole('button', { name: 'Edit Nightly checks' }));
    const editDialog = screen.getByRole('dialog', { name: 'Edit scheduled task' });
    const title = within(editDialog).getByRole('textbox', { name: 'Title' });
    await user.clear(title);
    await user.type(title, 'Morning checks');
    await user.click(within(editDialog).getByRole('button', { name: 'Save scheduled task' }));
    const request = vi.mocked(bridge.updateScheduledTask).mock.calls.at(-1)?.[0];
    expect(request).toEqual(expect.objectContaining({ id: 'schedule-1', expectedRevision: 4, title: 'Morning checks' }));
    expect(request).not.toHaveProperty('prompt');
  });

  it('passes Settings native, project, and provider seams and adopts saved provider metadata', async () => {
    const user = userEvent.setup();
    const project = { id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' };
    const saved: ProviderPreset = { id: 'provider-1', name: 'Studio Gateway', baseUrl: 'https://gateway.example/v1', model: 'studio-coder', protocol: 'openai-compatible', updatedAt: '2026-09-09T00:00:00Z' };
    vi.spyOn(bridge, 'saveProvider').mockResolvedValue(saved);
    vi.spyOn(bridge, 'probeProvider').mockResolvedValue({ status: 'connected', detail: 'private detail', capabilities: [] });

    renderApp({ ...emptyWorkspace, projects: [project] });
    await user.click(await screen.findByRole('button', { name: 'Settings' }));
    await user.click(screen.getByRole('tab', { name: 'Provider Channels' }));
    await user.type(screen.getByRole('textbox', { name: 'Channel name' }), saved.name);
    await user.type(screen.getByRole('textbox', { name: 'Base URL' }), saved.baseUrl);
    await user.type(screen.getByRole('textbox', { name: 'Provider model' }), saved.model);
    await user.click(screen.getByRole('button', { name: 'Save channel' }));
    expect(bridge.saveProvider).toHaveBeenCalledWith({ name: saved.name, baseUrl: saved.baseUrl, model: saved.model, protocol: 'openai-compatible' });

    await user.click(screen.getByRole('button', { name: 'Backend' }));
    await user.click(screen.getByRole('button', { name: 'Settings' }));
    await user.click(screen.getByRole('tab', { name: 'Provider Channels' }));
    expect(screen.getByRole('combobox', { name: 'Saved preset' })).toHaveValue('provider-1');
    await user.click(screen.getByRole('tab', { name: 'MCP diagnostics' }));
    expect(within(screen.getByRole('tabpanel', { name: 'MCP diagnostics' })).getByRole('option', { name: 'Arena' })).toBeInTheDocument();
    expect(screen.getByText('MCP probing is unavailable in the web preview.')).toBeVisible();
  });

  it('renders complete Vietnamese Settings copy without falling back to English section text', async () => {
    const user = userEvent.setup();
    const viSettings: WorkspaceSettings = { ...settings, locale: 'vi-VN' };
    renderApp({ ...emptyWorkspace, settings: viSettings });
    await user.click(await screen.findByRole('button', { name: 'Cài đặt' }));

    expect(screen.getByRole('tab', { name: 'Kênh nhà cung cấp' })).toBeVisible();
    expect(screen.getByRole('tab', { name: 'Chẩn đoán MCP' })).toBeVisible();
    expect(screen.getByRole('tab', { name: 'Phím tắt' })).toBeVisible();
    expect(screen.queryByText('Provider Channels')).not.toBeInTheDocument();

    await user.click(screen.getByRole('tab', { name: 'Kênh nhà cung cấp' }));
    expect(screen.getByRole('heading', { name: 'Kênh nhà cung cấp' })).toBeVisible();
    expect(screen.queryByText('Store reusable endpoint metadata while keeping credentials in this view only.')).not.toBeInTheDocument();
    await user.click(screen.getByRole('tab', { name: 'Phím tắt' }));
    expect(screen.getByRole('heading', { name: 'Phím tắt bàn phím' })).toBeVisible();
  });

  it('suppresses late catalog results after unmount', async () => {
    let resolveRoles!: (roles: ExpertRoleProjection[]) => void;
    let resolveSchedules!: (tasks: ScheduledTaskView[]) => void;
    vi.mocked(bridge.listExpertRoles).mockReturnValue(new Promise((resolve) => { resolveRoles = resolve; }));
    vi.mocked(bridge.listScheduledTasks).mockReturnValue(new Promise((resolve) => { resolveSchedules = resolve; }));
    const view = renderApp();
    await screen.findByRole('button', { name: 'New Task' });
    view.unmount();

    await act(async () => {
      resolveRoles([]);
      resolveSchedules([]);
      await Promise.resolve();
    });
    expect(document.body).not.toHaveTextContent('Expert role catalog');
    expect(document.body).not.toHaveTextContent('Scheduled Tasks');
  });
});
