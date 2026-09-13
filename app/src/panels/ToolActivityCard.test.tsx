import { cleanup, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { I18nProvider } from '../i18n';
import type { Workspace, WorkspaceBridge, WorkspaceSettings } from '../types';
import { ToolActivityCard } from './ToolActivityCard';

const settings: WorkspaceSettings = { locale: 'en-US', defaultRuntime: 'codex-cli', safetyMode: 'governed_developer' };
const i18nBridge: Pick<WorkspaceBridge, 'loadWorkspace' | 'updateSettings'> = {
  loadWorkspace: vi.fn(() => new Promise<Workspace>(() => {})),
  updateSettings: vi.fn().mockImplementation(async (next: WorkspaceSettings) => next),
};

function renderCard() {
  return render(
    <I18nProvider bridge={i18nBridge}>
      <ToolActivityCard task={{
        taskId: 'task-1', status: 'running', sequence: 4, text: '', fileChanges: [], commands: [], warnings: [],
        toolActivities: [
          { callId: 'call-list', label: 'list_project_files', toolName: 'list_project_files', status: 'finished', durationMs: 46, argumentsSummary: '{"depth":2}', resultSummary: '<img src=x onerror=alert(1)>Assets/Player.cs', diffPreview: '@@ -1 +1 @@', truncated: true },
          { callId: 'call-check', label: 'run_project_check', toolName: 'run_project_check', status: 'started', argumentsSummary: '{"checkId":"cargo_test_workspace"}' },
        ],
      } as never} />
    </I18nProvider>,
  );
}

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe('ToolActivityCard', () => {
  it('renders every broker activity from its stable call identity', () => {
    renderCard();

    expect(screen.getByRole('region', { name: 'Tool activity' })).toBeVisible();
    expect(document.querySelector('[data-call-id="call-list"]')).toBeVisible();
    expect(document.querySelector('[data-call-id="call-check"]')).toBeVisible();
    expect(screen.getByText('List project files')).toBeVisible();
    expect(screen.getByText('Run project check')).toBeVisible();
  });

  it('reveals only safe bounded activity details when explicitly expanded', async () => {
    const user = userEvent.setup();
    renderCard();
    const card = document.querySelector<HTMLElement>('[data-call-id="call-list"]');
    if (!card) throw new Error('Expected list activity card');

    await user.click(within(card).getByRole('button', { name: 'Show details' }));

    expect(within(card).getByText('Arguments')).toBeVisible();
    expect(within(card).getByText('{"depth":2}')).toBeVisible();
    expect(within(card).getByText('Result')).toBeVisible();
    expect(within(card).getByText('<img src=x onerror=alert(1)>Assets/Player.cs')).toBeVisible();
    expect(within(card).getByText('Diff')).toBeVisible();
    expect(within(card).getByText('@@ -1 +1 @@')).toBeVisible();
    expect(within(card).getByText(/Output truncated/)).toBeVisible();
    expect(card.querySelector('img')).toBeNull();
  });

  it('automatically reveals diagnostic details when an activity fails', () => {
    render(
      <I18nProvider bridge={i18nBridge}>
        <ToolActivityCard task={{
          taskId: 'task-1', status: 'failed', sequence: 5, text: '', fileChanges: [], commands: [], warnings: [],
          toolActivities: [{
            callId: 'call-check', label: 'run_project_check', toolName: 'run_project_check', status: 'failed',
            argumentsSummary: '{"checkId":"cargo_test_workspace"}', resultSummary: 'The check exited with code 1.',
          }],
        } as never} />
      </I18nProvider>,
    );

    const card = document.querySelector<HTMLElement>('[data-call-id="call-check"]');
    if (!card) throw new Error('Expected failed tool activity card');
    expect(within(card).getByRole('button', { name: 'Hide details' })).toHaveAttribute('aria-expanded', 'true');
    expect(within(card).getByText('The check exited with code 1.')).toBeVisible();
  });

  it('keeps broker activity alongside command, file, artifact, and warning evidence', () => {
    render(
      <I18nProvider bridge={i18nBridge}>
        <ToolActivityCard task={{
          taskId: 'task-1', status: 'running', sequence: 6, text: '',
          tool: { label: 'cargo test', status: 'running' },
          toolActivities: [{ callId: 'call-check', label: 'run_project_check', toolName: 'run_project_check', status: 'finished' }],
          commands: [{ command: 'cargo test', exitCode: 0, artifactPath: 'target/report.json' }],
          fileChanges: [{ path: 'src/lib.rs', kind: 'modified' }],
          warnings: [{ code: 'snapshot_stale', message: 'Refresh the snapshot before approval.' }],
        } as never} />
      </I18nProvider>,
    );

    const activity = screen.getByRole('region', { name: 'Tool activity' });
    expect(within(activity).getByText('Run project check')).toBeVisible();
    expect(within(activity).getAllByText('cargo test')).toHaveLength(2);
    expect(within(activity).getByText('target/report.json')).toBeVisible();
    expect(within(activity).getByText('src/lib.rs')).toBeVisible();
    expect(within(activity).getByText('Refresh the snapshot before approval.')).toBeVisible();
  });

  it('redacts Windows and POSIX absolute paths in every externally supplied evidence row', () => {
    render(
      <I18nProvider bridge={i18nBridge}>
        <ToolActivityCard task={{
          taskId: 'task-1', status: 'failed', sequence: 7, text: '',
          tool: { label: 'C:\\Users\\MAD\\Private Folder\\tool.exe', status: 'failed at /mnt/c/Private Folder/tool.log' },
          toolActivities: [{
            callId: 'call-check', label: 'run_project_check', toolName: 'run_project_check', status: 'failed',
            argumentsSummary: 'Read C:\\Users\\MAD\\Private Folder\\secret.txt',
            resultSummary: 'Read /home/mad/Private Folder/result.txt',
            diffPreview: 'Read /mnt/c/Private Folder/change.patch',
          }],
          commands: [{ command: 'type C:\\Users\\MAD\\Private Folder\\command.txt', exitCode: 1, artifactPath: '/home/mad/Private Folder/report.json' }],
          fileChanges: [{ path: '/mnt/c/Private Folder/Player.cs', kind: 'modified' }],
          warnings: [{ code: 'path_warning', message: 'Inspect C:\\Users\\MAD\\Private Folder\\warning.txt' }],
        } as never} />
      </I18nProvider>,
    );

    expect(screen.getAllByText(/\[redacted path\]/).length).toBeGreaterThanOrEqual(8);
    expect(screen.queryByText(/Private Folder/)).not.toBeInTheDocument();
    expect(screen.queryByText(/C:\\Users\\MAD/)).not.toBeInTheDocument();
    expect(screen.queryByText(/\/home\/mad/)).not.toBeInTheDocument();
    expect(screen.queryByText(/\/mnt\/c/)).not.toBeInTheDocument();
  });
});
