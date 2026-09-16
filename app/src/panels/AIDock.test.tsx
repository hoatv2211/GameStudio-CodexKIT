import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { FluentProvider, webLightTheme } from '@fluentui/react-components';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { bridge } from '../bridge';
import { I18nProvider } from '../i18n';
import type { StudioMessage } from '../studio/store';
import type { TaskView } from '../studio/types';
import type { ProviderPreset, RuntimeInfo, SkillCatalogEntry, Workspace, WorkspaceBridge, WorkspaceSettings } from '../types';
import { AIDock } from './AIDock';

const settings: WorkspaceSettings = { locale: 'en-US', defaultRuntime: 'codex-cli', safetyMode: 'governed_developer' };
const i18nBridge: Pick<WorkspaceBridge, 'loadWorkspace' | 'updateSettings'> = {
  loadWorkspace: vi.fn(() => new Promise<Workspace>(() => {})),
  updateSettings: vi.fn().mockImplementation(async (next: WorkspaceSettings) => next),
};
const runtimes: RuntimeInfo[] = [
  { id: 'codex-cli', status: 'unverified', code: 'runtime_not_probed', toolsAvailable: true },
  { id: 'openai-compatible', status: 'unverified', code: 'provider_not_probed', toolsAvailable: false },
  { id: 'hermes', status: 'unavailable', code: 'runtime_unavailable', toolsAvailable: false },
];
const providers: ProviderPreset[] = [{ id: 'provider-1', name: 'Studio Gateway', baseUrl: 'https://gateway.example/v1', model: 'studio-model', protocol: 'openai-compatible', updatedAt: '2026-09-09T00:00:00Z' }];
const skills: SkillCatalogEntry[] = [1, 2].map((index) => ({
  id: `skill-${index}`,
  name: `skill-${index}`,
  description: `Use skill ${index}`,
  risk: 'read-only',
  maturity: 'beta',
  localeText: {
    'en-US': { name: `Skill ${index}`, description: `English purpose ${index}` },
    'vi-VN': { name: `Kỹ năng ${index}`, description: `Mục đích ${index}` },
  },
}));

function renderDock(overrides: Partial<React.ComponentProps<typeof AIDock>> = {}) {
  const props: React.ComponentProps<typeof AIDock> = {
    sessionId: 'session-1',
    sessionTitle: 'Combat prototype',
    projectId: 'project-1',
    projectName: 'Arena',
    runtime: 'codex-cli',
    runtimes,
    providers,
    messages: [],
    taskStatus: 'idle',
    onSend: vi.fn().mockResolvedValue(undefined),
    onCancel: vi.fn().mockResolvedValue(undefined),
    onApproval: vi.fn(),
    onUserInput: vi.fn(),
    onRuntimeChange: vi.fn(),
    onSkills: vi.fn(),
    onContext: vi.fn(),
    ...overrides,
  };
  const view = render(
    <FluentProvider theme={webLightTheme}>
      <I18nProvider bridge={i18nBridge}><AIDock {...props} /></I18nProvider>
    </FluentProvider>,
  );
  return {
    props,
    view: {
      ...view,
      rerender: (children: React.ReactNode) => view.rerender(<FluentProvider theme={webLightTheme}>{children}</FluentProvider>),
    },
  };
}

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe('AIDock', () => {
  it('prepares a lifecycle task in the composer without starting the runtime', async () => {
    const user = userEvent.setup();
    const { props } = renderDock({ sessionId: null, projectId: 'workflow-integration' });
    await user.click(screen.getByRole('button', { name: 'Prepare task' }));
    expect(screen.getByRole('textbox', { name: 'Message' })).not.toHaveValue('');
    expect(props.onSend).not.toHaveBeenCalled();
  });

  it('renders streamed assistant text as one safe message without interpreting HTML', () => {
    const messages: StudioMessage[] = [
      { id: 'user-1', role: 'user', content: 'Inspect camera' },
      { id: 'assistant-1', role: 'assistant', content: '<img src=x onerror=alert(1)>merged delta', taskId: 'task-1' },
    ];
    const { view } = renderDock({ messages });
    expect(screen.getAllByText('<img src=x onerror=alert(1)>merged delta')).toHaveLength(1);
    expect(view.container.querySelector('img')).toBeNull();
  });

  it('surfaces a provider failure in the chat surface', () => {
    renderDock({
      runtime: 'openai-compatible',
      taskStatus: 'failed',
      task: {
        taskId: 'task-1', status: 'failed', sequence: 2, text: '', toolActivities: [], fileChanges: [], commands: [], warnings: [],
        error: { code: 'provider_auth', message: 'Provider rejected the credential.' },
      } satisfies TaskView,
    });

    expect(screen.getByRole('alert')).toHaveTextContent('Provider rejected the credential.');
  });

  it('keeps a bottom-pinned conversation following streamed content', () => {
    const initial: StudioMessage[] = [{ id: 'assistant-1', role: 'assistant', content: 'Working', taskId: 'task-1' }];
    const { view, props } = renderDock({ messages: initial, taskStatus: 'running' });
    const stream = view.container.querySelector<HTMLElement>('.ai-dock-scroll');
    if (!stream) throw new Error('Expected the AI dock scroll surface');
    Object.defineProperty(stream, 'clientHeight', { configurable: true, value: 200 });
    Object.defineProperty(stream, 'scrollHeight', { configurable: true, value: 1000 });
    stream.scrollTop = 800;
    fireEvent.scroll(stream);

    Object.defineProperty(stream, 'scrollHeight', { configurable: true, value: 1200 });
    view.rerender(
      <I18nProvider bridge={i18nBridge}>
        <AIDock {...props} messages={[{ ...initial[0], content: 'Working\nStreaming another line' }]} />
      </I18nProvider>,
    );

    expect(stream.scrollTop).toBe(1200);
  });

  it('preserves the reading position when streamed content arrives above the bottom', () => {
    const initial: StudioMessage[] = [{ id: 'assistant-1', role: 'assistant', content: 'Working', taskId: 'task-1' }];
    const { view, props } = renderDock({ messages: initial, taskStatus: 'running' });
    const stream = view.container.querySelector<HTMLElement>('.ai-dock-scroll');
    if (!stream) throw new Error('Expected the AI dock scroll surface');
    Object.defineProperty(stream, 'clientHeight', { configurable: true, value: 200 });
    Object.defineProperty(stream, 'scrollHeight', { configurable: true, value: 1000 });
    stream.scrollTop = 240;
    fireEvent.scroll(stream);

    Object.defineProperty(stream, 'scrollHeight', { configurable: true, value: 1200 });
    view.rerender(
      <I18nProvider bridge={i18nBridge}>
        <AIDock {...props} messages={[{ ...initial[0], content: 'Working\nStreaming another line' }]} />
      </I18nProvider>,
    );

    expect(stream.scrollTop).toBe(240);
  });

  it('shows tool, command, file and artifact evidence from typed task records', () => {
    const task: TaskView = {
      taskId: 'task-1', status: 'running', sequence: 4, text: '',
      tool: { label: 'cargo test', status: 'running' },
      toolActivities: [],
      fileChanges: [{ path: 'src/lib.rs', kind: 'modified' }],
      commands: [{ command: 'cargo test', exitCode: 0, artifactPath: 'target/report.json' }],
      warnings: [],
    };
    renderDock({ taskStatus: 'running', task });
    const activity = screen.getByRole('region', { name: 'Tool activity' });
    expect(within(activity).getAllByText('cargo test')).toHaveLength(2);
    expect(within(activity).getByText('src/lib.rs')).toBeVisible();
    expect(within(activity).getByText('target/report.json')).toBeVisible();
  });

  it('keeps identity-less approval requests unavailable while preserving the input waiting state', () => {
    const task: TaskView = {
      taskId: 'task-1', status: 'waitingApproval', sequence: 2, text: '',
      approval: { action: 'write file', risk: 'medium', targetPaths: [], state: 'unavailable' }, toolActivities: [], fileChanges: [], commands: [], warnings: [],
    };
    const { view, props } = renderDock({ taskStatus: 'waitingApproval', task });
    expect(screen.getByText('Approval response unavailable')).toBeVisible();
    expect(screen.getByRole('button', { name: 'Approve once' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Deny' })).toBeDisabled();

    view.rerender(<I18nProvider bridge={i18nBridge}><AIDock {...props} taskStatus="waitingInput" task={{ ...task, status: 'waitingInput', approval: undefined, inputPrompt: 'Choose target' }} /></I18nProvider>);
    expect(screen.getByText('Choose target')).toBeVisible();
    expect(screen.getByRole('button', { name: 'Input response unavailable' })).toBeDisabled();
  });

  it('does not submit an approval from web preview mode', async () => {
    const user = userEvent.setup();
    const onApproval = vi.fn().mockResolvedValue(undefined);
    renderDock({
      taskStatus: 'waitingApproval',
      onApproval,
      task: {
        taskId: 'task-1', status: 'waitingApproval', sequence: 2, text: '', fileChanges: [], commands: [], warnings: [],
        approval: {
          action: 'Write the reviewed project file', risk: 'projectWrite', toolName: 'write_project_text', approvalId: 'approval-1', callId: 'call-1',
          planDigest: 'a'.repeat(64), revision: 2, expiresAt: '2026-09-10T00:10:00Z', targetPaths: ['Assets/Player.cs'], state: 'pending',
        },
      } as never,
    });

    expect(screen.getByText('Approval is unavailable in preview mode')).toBeVisible();
    const approve = screen.getByRole('button', { name: 'Approve once' });
    expect(approve).toBeDisabled();
    await user.click(approve);
    expect(onApproval).not.toHaveBeenCalled();
  });

  it('submits one immutable approval decision in a native runtime', async () => {
    const user = userEvent.setup();
    vi.resetModules();
    vi.doMock('../bridge', async (importOriginal) => ({
      ...await importOriginal<typeof import('../bridge')>(),
      runtimeMode: 'native' as const,
    }));
    const { AIDock: NativeAIDock } = await import('./AIDock');
    const { I18nProvider: NativeI18nProvider } = await import('../i18n');
    const onApproval = vi.fn().mockResolvedValue(undefined);

    render(
      <NativeI18nProvider bridge={i18nBridge}>
        <NativeAIDock
          sessionId="session-1" sessionTitle="Combat prototype" projectId="project-1" projectName="Arena"
          runtime="codex-cli" runtimes={runtimes} providers={providers} messages={[]} taskStatus="waitingApproval"
          task={{
            taskId: 'task-1', status: 'waitingApproval', sequence: 2, text: '', fileChanges: [], commands: [], warnings: [], toolActivities: [],
            approval: {
              action: 'Write the reviewed project file', risk: 'projectWrite', toolName: 'write_project_text', approvalId: 'approval-1', callId: 'call-1',
              planDigest: 'a'.repeat(64), revision: 2, expiresAt: '2026-09-10T00:10:00Z', targetPaths: ['Assets/Player.cs'], preview: '@@ -1 +1 @@', state: 'pending',
            },
          } as never}
          onSend={vi.fn().mockResolvedValue(undefined)} onCancel={vi.fn().mockResolvedValue(undefined)} onApproval={onApproval}
          onUserInput={vi.fn()} onRuntimeChange={vi.fn()} onSkills={vi.fn()} onContext={vi.fn()}
        />
      </NativeI18nProvider>,
    );

    expect(screen.getByText('Write project text')).toBeVisible();
    expect(screen.getByText('Project write')).toBeVisible();
    expect(screen.getByText('Request: Write project text · Project write')).toBeVisible();
    expect(screen.getByText('Targets: Assets/Player.cs')).toBeVisible();
    expect(screen.getByText(/Expires/)).toBeVisible();
    expect(screen.getByText('Diff preview')).toBeVisible();
    expect(screen.getByText('@@ -1 +1 @@')).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Approve once' }));

    expect(onApproval).toHaveBeenCalledWith({
      approvalId: 'approval-1', taskId: 'task-1', sessionId: 'session-1', projectId: 'project-1',
      planDigest: 'a'.repeat(64), revision: 2, choice: 'approve',
    });
  });

  it('derives the Vietnamese approval summary from stable tool and risk data instead of backend prose', () => {
    render(
      <I18nProvider bridge={i18nBridge} initialLocale="vi-VN">
        <AIDock
          sessionId="session-1" sessionTitle="Combat prototype" projectId="project-1" projectName="Arena"
          runtime="codex-cli" runtimes={runtimes} providers={providers} messages={[]} taskStatus="waitingApproval"
          task={{
            taskId: 'task-1', status: 'waitingApproval', sequence: 2, text: '', fileChanges: [], commands: [], warnings: [], toolActivities: [],
            approval: { action: 'Backend English prose must not render', risk: 'projectWrite', toolName: 'write_project_text', targetPaths: [], state: 'pending' },
          } as never}
          onSend={vi.fn().mockResolvedValue(undefined)} onCancel={vi.fn().mockResolvedValue(undefined)} onApproval={vi.fn()}
          onUserInput={vi.fn()} onRuntimeChange={vi.fn()} onSkills={vi.fn()} onContext={vi.fn()}
        />
      </I18nProvider>,
    );

    expect(screen.getByText('Yêu cầu: Ghi văn bản dự án · Ghi dự án')).toBeVisible();
    expect(screen.queryByText('Backend English prose must not render')).not.toBeInTheDocument();
  });

  it('fails closed for native approvals with absent or unrecognized stable tool or risk codes', async () => {
    const user = userEvent.setup();
    vi.resetModules();
    vi.doMock('../bridge', async (importOriginal) => ({
      ...await importOriginal<typeof import('../bridge')>(),
      runtimeMode: 'native' as const,
    }));
    const { AIDock: NativeAIDock } = await import('./AIDock');
    const { I18nProvider: NativeI18nProvider } = await import('../i18n');
    const onApproval = vi.fn().mockResolvedValue(undefined);
    const props = {
      sessionId: 'session-1', sessionTitle: 'Combat prototype', projectId: 'project-1', projectName: 'Arena', runtime: 'codex-cli' as const,
      runtimes, providers, messages: [], taskStatus: 'waitingApproval' as const, onSend: vi.fn().mockResolvedValue(undefined), onCancel: vi.fn().mockResolvedValue(undefined),
      onApproval, onUserInput: vi.fn(), onRuntimeChange: vi.fn(), onSkills: vi.fn(), onContext: vi.fn(),
    };
    const task = (toolName: string | undefined, risk: string) => ({
      taskId: 'task-1', status: 'waitingApproval' as const, sequence: 2, text: '', fileChanges: [], commands: [], warnings: [], toolActivities: [],
      approval: { action: 'Unsafe backend prose', risk, toolName, approvalId: 'approval-1', callId: 'call-1', planDigest: 'a'.repeat(64), revision: 2, targetPaths: [], state: 'pending' as const },
    });
    const view = render(<NativeI18nProvider bridge={i18nBridge} initialLocale="vi-VN"><NativeAIDock {...props} task={task('unrecognized_tool', 'projectWrite') as never} /></NativeI18nProvider>);

    expect(screen.getByText('Chưa hỗ trợ phản hồi phê duyệt')).toBeVisible();
    expect(screen.getByRole('button', { name: 'Phê duyệt một lần' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Từ chối' })).toBeDisabled();
    await user.click(screen.getByRole('button', { name: 'Phê duyệt một lần' }));
    expect(onApproval).not.toHaveBeenCalled();

    view.rerender(<NativeI18nProvider bridge={i18nBridge} initialLocale="vi-VN"><NativeAIDock {...props} task={task(undefined, 'unrecognized_risk') as never} /></NativeI18nProvider>);
    expect(screen.getByText('Chưa hỗ trợ phản hồi phê duyệt')).toBeVisible();
    expect(screen.getByRole('button', { name: 'Phê duyệt một lần' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Từ chối' })).toBeDisabled();
  });

  it('focuses the approval card when status transitions to waiting approval with the same request identity', () => {
    const task: TaskView = {
      taskId: 'task-1', status: 'waitingApproval', sequence: 2, text: '', fileChanges: [], commands: [], warnings: [], toolActivities: [],
      approval: { action: 'Backend prose', risk: 'projectWrite', toolName: 'write_project_text', approvalId: 'approval-1', callId: 'call-1', planDigest: 'a'.repeat(64), revision: 2, targetPaths: [], state: 'pending' },
    };
    const { view, props } = renderDock({ taskStatus: 'running', task });

    view.rerender(<I18nProvider bridge={i18nBridge}><AIDock {...props} taskStatus="waitingApproval" task={task} /></I18nProvider>);

    expect(screen.getByRole('region', { name: 'Approval required' })).toHaveFocus();
  });

  it('does not apply a late approval response to its replacement request', async () => {
    const user = userEvent.setup();
    vi.resetModules();
    vi.doMock('../bridge', async (importOriginal) => ({
      ...await importOriginal<typeof import('../bridge')>(),
      runtimeMode: 'native' as const,
    }));
    const { AIDock: NativeAIDock } = await import('./AIDock');
    const { I18nProvider: NativeI18nProvider } = await import('../i18n');
    let resolveApproval!: () => void;
    const onApproval = vi.fn(() => new Promise<void>((resolve) => { resolveApproval = resolve; }));
    const props = {
      sessionId: 'session-1', sessionTitle: 'Combat prototype', projectId: 'project-1', projectName: 'Arena', runtime: 'codex-cli' as const,
      runtimes, providers, messages: [], taskStatus: 'waitingApproval' as const, onSend: vi.fn().mockResolvedValue(undefined), onCancel: vi.fn().mockResolvedValue(undefined),
      onApproval, onUserInput: vi.fn(), onRuntimeChange: vi.fn(), onSkills: vi.fn(), onContext: vi.fn(),
    };
    const request = (approvalId: string): TaskView => ({
      taskId: 'task-1', status: 'waitingApproval' as const, sequence: 2, text: '', fileChanges: [], commands: [], warnings: [], toolActivities: [],
      approval: { action: 'Write the reviewed project file', risk: 'projectWrite', toolName: 'write_project_text', approvalId, callId: `call-${approvalId}`, planDigest: approvalId.repeat(64).slice(0, 64), revision: 2, targetPaths: ['Assets/Player.cs'], state: 'pending' as const },
    });
    const view = render(<NativeI18nProvider bridge={i18nBridge}><NativeAIDock {...props} task={request('a')} /></NativeI18nProvider>);

    await user.click(screen.getByRole('button', { name: 'Approve once' }));
    expect(screen.getByText('Submitting approval…')).toBeVisible();
    view.rerender(<NativeI18nProvider bridge={i18nBridge}><NativeAIDock {...props} task={request('b')} /></NativeI18nProvider>);
    resolveApproval();

    await waitFor(() => expect(screen.queryByText('Approved')).not.toBeInTheDocument());
    expect(screen.getByRole('button', { name: 'Approve once' })).toBeEnabled();
  });

  it('offers Codex and provider runtimes, disables Hermes and locks switching during active work', async () => {
    const user = userEvent.setup();
    const onRuntimeChange = vi.fn();
    const { view, props } = renderDock({ sessionId: null, onRuntimeChange });
    const selector = screen.getByRole('combobox', { name: 'Runtime' });
    expect(within(selector).getByRole('option', { name: /Hermes.*Unavailable/ })).toBeDisabled();
    await user.selectOptions(selector, 'openai-compatible');
    expect(onRuntimeChange).toHaveBeenCalledWith('openai-compatible');

    view.rerender(<I18nProvider bridge={i18nBridge}><AIDock {...props} taskStatus="running" /></I18nProvider>);
    expect(screen.getByRole('combobox', { name: 'Runtime' })).toBeDisabled();
  });

  it('keeps preset endpoints read-only and clears transient credentials when model or runtime changes', async () => {
    const user = userEvent.setup();
    const { view, props } = renderDock({ sessionId: null, runtime: 'openai-compatible' });
    await user.click(screen.getByRole('button', { name: 'Edit provider connection' }));
    expect(screen.getByRole('textbox', { name: 'Provider endpoint' })).toHaveAttribute('readonly');
    await user.clear(screen.getByRole('textbox', { name: 'Provider model' }));
    await user.type(screen.getByRole('textbox', { name: 'Provider model' }), 'studio-model');
    await user.type(screen.getByLabelText('Session credential'), 'session-secret');
    await user.type(screen.getByRole('textbox', { name: 'Provider model' }), '-new');
    expect(screen.getByLabelText('Session credential')).toHaveValue('');

    await user.type(screen.getByLabelText('Session credential'), 'other-secret');
    view.rerender(<I18nProvider bridge={i18nBridge}><AIDock {...props} runtime="codex-cli" /></I18nProvider>);
    expect(screen.queryByDisplayValue('other-secret')).not.toBeInTheDocument();
  });

  it('isolates new-task drafts for projects that share the same display name', async () => {
    const user = userEvent.setup();
    const { view, props } = renderDock({ sessionId: null, projectId: 'project-1', projectName: 'Arena' });
    await user.type(screen.getByRole('textbox', { name: 'Message' }), 'Project one draft');

    view.rerender(
      <I18nProvider bridge={i18nBridge}>
        <AIDock {...props} sessionId={null} projectId="project-2" projectName="Arena" />
      </I18nProvider>,
    );

    expect(screen.getByRole('textbox', { name: 'Message' })).toHaveValue('');
  });

  it('isolates and submits selected skills by stable project ID when display names match', async () => {
    const user = userEvent.setup();
    vi.spyOn(bridge, 'listSkillCatalog').mockResolvedValue(skills);
    const { view, props } = renderDock({ sessionId: null, projectId: 'project-1', projectName: 'Arena' });

    await user.click(screen.getByRole('button', { name: 'Skills' }));
    let dialog = await screen.findByRole('dialog', { name: 'Select skills' });
    await user.click(await within(dialog).findByRole('checkbox', { name: 'Skill 1' }));
    await user.click(within(dialog).getByRole('button', { name: 'Close' }));
    await waitFor(() => expect(document.querySelector('body > div[aria-hidden="true"]')).toBeNull());
    expect(screen.getByRole('button', { name: 'Remove Skill 1' })).toBeVisible();

    view.rerender(
      <I18nProvider bridge={i18nBridge}>
        <AIDock {...props} sessionId={null} projectId="project-2" projectName="Arena" />
      </I18nProvider>,
    );

    expect(screen.queryByRole('button', { name: 'Remove Skill 1' })).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Skills' }));
    dialog = await screen.findByRole('dialog', { name: 'Select skills' });
    expect(await within(dialog).findByRole('checkbox', { name: 'Skill 1' })).not.toBeChecked();
    await user.click(await within(dialog).findByRole('checkbox', { name: 'Skill 2' }));
    await user.click(within(dialog).getByRole('button', { name: 'Close' }));
    await waitFor(() => expect(document.querySelector('body > div[aria-hidden="true"]')).toBeNull());
    await user.type(screen.getByRole('textbox', { name: 'Message' }), 'Review project two');
    await user.click(screen.getByRole('button', { name: 'Send' }));

    await waitFor(() => expect(props.onSend).toHaveBeenCalledOnce());
    expect(vi.mocked(props.onSend).mock.calls[0][0]).toMatchObject({
      prompt: 'Review project two',
      skillIds: ['skill-2'],
    });
  });
});
