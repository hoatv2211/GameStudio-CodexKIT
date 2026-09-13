import { act, cleanup, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { I18nProvider } from '../i18n';
import type { Workspace, WorkspaceBridge, WorkspaceSettings } from '../types';
import { Composer, seedComposerRoleDraft, seedComposerWorkflowDraft } from './Composer';

const settings: WorkspaceSettings = {
  locale: 'en-US',
  defaultRuntime: 'codex-cli',
  safetyMode: 'governed_developer',
};

const i18nBridge: Pick<WorkspaceBridge, 'loadWorkspace' | 'updateSettings'> = {
  loadWorkspace: vi.fn(() => new Promise<Workspace>(() => {})),
  updateSettings: vi.fn().mockImplementation(async (next: WorkspaceSettings) => next),
};

let composerNumber = 0;

function renderComposer(overrides: Partial<React.ComponentProps<typeof Composer>> = {}) {
  const props: React.ComponentProps<typeof Composer> = {
    sessionKey: `new:project-${++composerNumber}`,
    status: 'idle',
    disabled: false,
    onSend: vi.fn().mockResolvedValue(undefined),
    onCancel: vi.fn().mockResolvedValue(undefined),
    onSkills: vi.fn(),
    onContext: vi.fn(),
    ...overrides,
  };
  return {
    props,
    view: render(<I18nProvider bridge={i18nBridge}><Composer {...props} /></I18nProvider>),
  };
}

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe('Composer', () => {
  it('prepares an editable workflow without sending or replacing existing work', async () => {
    const key = 'workflow-preparation';
    const { props } = renderComposer({ sessionKey: key });
    act(() => { expect(seedComposerWorkflowDraft(key, 'Inspect project and plan a prototype.')).toBe(true); });
    expect(screen.getByRole('textbox', { name: 'Message' })).toHaveValue('Inspect project and plan a prototype.');
    expect(props.onSend).not.toHaveBeenCalled();
    act(() => { expect(seedComposerWorkflowDraft(key, 'Replace draft')).toBe(false); });
    expect(screen.getByRole('textbox', { name: 'Message' })).toHaveValue('Inspect project and plan a prototype.');
    expect(seedComposerWorkflowDraft('invalid-workflow', 'x'.repeat(16001))).toBe(false);
    expect(seedComposerWorkflowDraft('', 'Plan')).toBe(false);
  });

  it('keeps empty prompts and unavailable runtimes unsendable', () => {
    renderComposer();
    expect(screen.getByRole('button', { name: 'Send' })).toBeDisabled();
    cleanup();
    renderComposer({ disabled: true, disabledReason: 'Unavailable' });
    expect(screen.getByRole('button', { name: 'Send' })).toBeDisabled();
    expect(screen.getByText('Unavailable')).toBeVisible();
  });

  it('submits with Ctrl+Enter and locks duplicate sends while the first send is queued', async () => {
    const user = userEvent.setup();
    let finish!: () => void;
    const pending = new Promise<void>((resolve) => { finish = resolve; });
    const onSend = vi.fn(() => pending);
    renderComposer({ onSend });

    await user.type(screen.getByRole('textbox', { name: 'Message' }), 'Fix camera{Control>}{Enter}{/Control}');
    expect(onSend).toHaveBeenCalledOnce();
    expect(onSend).toHaveBeenCalledWith({ prompt: 'Fix camera', attachments: [], skillIds: [] });
    expect(screen.getByRole('button', { name: 'Send' })).toBeDisabled();
    await user.click(screen.getByRole('button', { name: 'Send' }));
    expect(onSend).toHaveBeenCalledOnce();

    finish();
    await pending;
  });

  it('grows the message editor with its draft before falling back to internal scrolling', async () => {
    const user = userEvent.setup();
    renderComposer();
    const composer = screen.getByRole('textbox', { name: 'Message' });
    let naturalHeight = 74;
    Object.defineProperty(composer, 'scrollHeight', { configurable: true, get: () => naturalHeight });

    naturalHeight = 168;
    await user.type(composer, 'A detailed task that needs more vertical room.');
    expect(composer).toHaveStyle({ height: '168px', overflowY: 'hidden' });

    naturalHeight = 280;
    await user.type(composer, ' More detail.');
    expect(composer).toHaveStyle({ height: '210px', overflowY: 'auto' });
  });

  it('opens the skill seam for /skills without sending a native task', async () => {
    const user = userEvent.setup();
    const onSkills = vi.fn();
    const onSend = vi.fn().mockResolvedValue(undefined);
    renderComposer({ onSkills, onSend });

    await user.type(screen.getByRole('textbox', { name: 'Message' }), '/skills');

    expect(onSkills).toHaveBeenCalledOnce();
    expect(onSend).not.toHaveBeenCalled();
  });

  it('does not offer attachments while task requests cannot carry them', () => {
    renderComposer();
    expect(screen.queryByRole('button', { name: 'Attach' })).not.toBeInTheDocument();
    expect(screen.queryByRole('textbox', { name: 'Project-relative attachment path' })).not.toBeInTheDocument();
  });

  it('does not let an old session send completion clear or error the current draft', async () => {
    const user = userEvent.setup();
    let finishOld!: () => void;
    const oldSend = new Promise<void>((resolve) => { finishOld = resolve; });
    const onSend = vi.fn(() => oldSend);
    const { view, props } = renderComposer({ sessionKey: 'session-old', onSend });
    await user.type(screen.getByRole('textbox', { name: 'Message' }), 'old draft');
    await user.click(screen.getByRole('button', { name: 'Send' }));

    view.rerender(<I18nProvider bridge={i18nBridge}><Composer {...props} sessionKey="session-new" onSend={vi.fn().mockResolvedValue(undefined)} /></I18nProvider>);
    await user.type(screen.getByRole('textbox', { name: 'Message' }), 'new draft');
    await act(async () => { finishOld(); await oldSend; });

    expect(screen.getByRole('textbox', { name: 'Message' })).toHaveValue('new draft');
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });

  it('retries the failed last submission without retyping it', async () => {
    const user = userEvent.setup();
    const onCancel = vi.fn().mockResolvedValue(undefined);
    const onSend = vi.fn().mockResolvedValue(undefined);
    const { view, props } = renderComposer({ status: 'running', onCancel, onSend });
    await user.click(screen.getByRole('button', { name: 'Stop' }));
    expect(onCancel).toHaveBeenCalledOnce();

    view.rerender(<I18nProvider bridge={i18nBridge}><Composer {...props} status="idle" /></I18nProvider>);
    await user.type(screen.getByRole('textbox', { name: 'Message' }), 'Retry the failed inspection');
    await user.click(screen.getByRole('button', { name: 'Send' }));
    await waitFor(() => expect(onSend).toHaveBeenCalledWith({ prompt: 'Retry the failed inspection', attachments: [], skillIds: [] }));

    view.rerender(<I18nProvider bridge={i18nBridge}><Composer {...props} status="failed" /></I18nProvider>);
    expect(screen.getByRole('button', { name: 'Retry' })).toBeEnabled();
    await user.click(screen.getByRole('button', { name: 'Retry' }));
    expect(onSend).toHaveBeenLastCalledWith({ prompt: 'Retry the failed inspection', attachments: [], skillIds: [] });
  });

  it('sends an edited failed-mode draft and skills instead of the stale retry payload', async () => {
    const user = userEvent.setup();
    const onSend = vi.fn().mockResolvedValue(undefined);
    const { view, props } = renderComposer({ onSend, skillIds: ['previous-skill'] });

    await user.type(screen.getByRole('textbox', { name: 'Message' }), 'Inspect the previous build');
    await user.click(screen.getByRole('button', { name: 'Send' }));
    await waitFor(() => expect(onSend).toHaveBeenLastCalledWith({ prompt: 'Inspect the previous build', attachments: [], skillIds: ['previous-skill'] }));

    view.rerender(<I18nProvider bridge={i18nBridge}><Composer {...props} status="failed" skillIds={['current-skill']} /></I18nProvider>);
    await user.type(screen.getByRole('textbox', { name: 'Message' }), 'Inspect the replacement build');
    await user.click(screen.getByRole('button', { name: 'Retry' }));

    expect(onSend).toHaveBeenLastCalledWith({
      prompt: 'Inspect the replacement build',
      attachments: [],
      skillIds: ['current-skill'],
    });
  });

  it('seeds only a valid role command and preserves an existing cached draft', async () => {
    const user = userEvent.setup();
    const sessionKey = `new:role-${++composerNumber}`;
    renderComposer({ sessionKey });
    const composer = screen.getByRole('textbox', { name: 'Message' });

    await act(async () => { expect(seedComposerRoleDraft(sessionKey, 'qa-verifier')).toBe(true); });
    expect(composer).toHaveValue('/role qa-verifier');

    await user.type(composer, ' keep this note');
    await act(async () => { expect(seedComposerRoleDraft(sessionKey, 'backend-service-engineer')).toBe(true); });
    expect(composer).toHaveValue('/role qa-verifier keep this note');

    await act(async () => { expect(seedComposerRoleDraft(sessionKey, '../prompt-body')).toBe(false); });
    expect(composer).not.toHaveValue(expect.stringContaining('prompt-body'));
  });
});
