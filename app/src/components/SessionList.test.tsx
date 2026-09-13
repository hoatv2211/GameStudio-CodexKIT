import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { FluentProvider, webLightTheme } from '@fluentui/react-components';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { I18nProvider } from '../i18n';
import type { WorkspaceBridge, SessionView, WorkspaceSettings } from '../types';
import { SessionList } from './SessionList';

const settings: WorkspaceSettings = {
  locale: 'en-US',
  defaultRuntime: 'codex-cli',
  safetyMode: 'governed_developer',
};

const sessions: SessionView[] = [
  {
    id: 'running', projectId: 'project-1', title: 'Build combat prototype', runtime: 'codex-cli', locale: 'en-US',
    status: 'running', activeTaskId: 'task-1', createdAt: '2026-09-10T00:00:00Z', updatedAt: '2026-09-10T01:00:00Z',
    revision: 1, pinnedAt: null, unread: false, archivedAt: null, forkedFromSessionId: null,
    messages: [{ role: 'user', content: 'Build it' }, { role: 'assistant', content: 'Working' }],
  },
  {
    id: 'failed', projectId: 'project-1', title: 'Review input bindings', runtime: 'codex-cli', locale: 'en-US',
    status: 'failed', activeTaskId: null, createdAt: '2026-09-09T00:00:00Z', updatedAt: '2026-09-09T02:00:00Z',
    revision: 1, pinnedAt: null, unread: false, archivedAt: null, forkedFromSessionId: null,
    messages: [],
  },
];

function actions() {
  return {
    onRename: vi.fn().mockResolvedValue(undefined),
    onTogglePinned: vi.fn().mockResolvedValue(undefined),
    onToggleUnread: vi.fn().mockResolvedValue(undefined),
    onToggleArchived: vi.fn().mockResolvedValue(undefined),
    onFork: vi.fn().mockResolvedValue(undefined),
    onDelete: vi.fn().mockResolvedValue(undefined),
  };
}

function bridge(initialSettings: WorkspaceSettings = settings): Pick<WorkspaceBridge, 'loadWorkspace' | 'updateSettings'> {
  return {
    loadWorkspace: vi.fn().mockResolvedValue({ schemaVersion: 2, settings: initialSettings, providers: [], projects: [], ideas: [] }),
    updateSettings: vi.fn().mockResolvedValue(initialSettings),
  };
}

function renderWithFluent(children: React.ReactNode) {
  return render(<FluentProvider theme={webLightTheme}>{children}</FluentProvider>);
}

describe('SessionList', () => {
  it('shows localized status and message-count metadata without changing the session accessible name', () => {
    renderWithFluent(
      <I18nProvider bridge={bridge()}>
        <SessionList sessions={sessions} activeSessionId="running" onSelect={vi.fn()} actions={actions()} />
      </I18nProvider>,
    );

    expect(screen.getByText('Running')).toBeVisible();
    expect(screen.getByText('2 messages')).toBeVisible();
    expect(screen.getByText('Failed')).toBeVisible();
    expect(screen.getByText('0 messages')).toBeVisible();
    expect(screen.getByRole('button', { name: 'Build combat prototype' })).toHaveAttribute('aria-current', 'true');
  });

  it('keeps status metadata localized when the compact Vietnamese shell is used', async () => {
    const user = userEvent.setup();
    renderWithFluent(
      <I18nProvider bridge={bridge()} initialLocale="vi-VN">
        <SessionList sessions={sessions} activeSessionId={null} onSelect={vi.fn()} actions={actions()} />
      </I18nProvider>,
    );

    expect(screen.getByText('Đang chạy')).toBeVisible();
    expect(screen.getByText('2 tin nhắn')).toBeVisible();
    expect(screen.getByText('Thất bại')).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Build combat prototype' }));
  });

  it('groups pinned, recent and archived sessions in deterministic order', () => {
    const grouped: SessionView[] = [
      { ...sessions[0], id: 'recent', title: 'Recent task', status: 'idle', activeTaskId: null },
      { ...sessions[1], id: 'archived', title: 'Archived task', archivedAt: '2026-09-11T00:00:00Z' },
      { ...sessions[1], id: 'pinned-old', title: 'Pinned old', pinnedAt: '2026-09-10T00:00:00Z' },
      { ...sessions[1], id: 'pinned-new', title: 'Pinned new', pinnedAt: '2026-09-12T00:00:00Z' },
    ];
    renderWithFluent(
      <I18nProvider bridge={bridge()}>
        <SessionList sessions={grouped} activeSessionId={null} onSelect={vi.fn()} actions={actions()} />
      </I18nProvider>,
    );

    expect(screen.getByRole('heading', { name: 'Pinned' })).toBeVisible();
    expect(screen.getByRole('heading', { name: 'Recent' })).toBeVisible();
    expect(screen.getByRole('heading', { name: 'Archived' })).toBeVisible();
    const pinnedGroup = screen.getByRole('group', { name: 'Pinned' });
    expect(within(pinnedGroup).getAllByTestId('session-title').map((node) => node.textContent)).toEqual(['Pinned new', 'Pinned old']);
  });

  it('opens the same real actions from ellipsis and right-click and submits rename', async () => {
    const user = userEvent.setup();
    const callbacks = actions();
    renderWithFluent(
      <I18nProvider bridge={bridge()}>
        <SessionList sessions={sessions} activeSessionId={null} onSelect={vi.fn()} actions={callbacks} />
      </I18nProvider>,
    );

    await user.click(screen.getByRole('button', { name: 'Session actions for Build combat prototype' }));
    expect(screen.getByRole('menuitem', { name: 'Pin' })).toBeVisible();
    expect(screen.getByRole('menuitem', { name: 'Mark as unread' })).toBeVisible();
    expect(screen.getByRole('menuitem', { name: 'Archive' })).toBeVisible();
    expect(screen.getByRole('menuitem', { name: 'Fork' })).toBeVisible();
    expect(screen.getByRole('menuitem', { name: 'Delete permanently' })).toHaveAttribute('aria-disabled', 'true');
    await user.click(screen.getByRole('menuitem', { name: 'Rename' }));
    const title = await screen.findByRole('textbox', { name: 'Session name' }, { timeout: 2000 });
    await user.clear(title);
    await user.type(title, 'Renamed combat task');
    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(callbacks.onRename).toHaveBeenCalledWith(sessions[0], 'Renamed combat task');
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());

    fireEvent.contextMenu(await screen.findByRole('button', { name: 'Review input bindings' }));
    expect(screen.getByRole('menuitem', { name: 'Pin' })).toBeVisible();
    await user.click(screen.getByRole('menuitem', { name: 'Pin' }));
    expect(callbacks.onTogglePinned).toHaveBeenCalledWith(sessions[1]);
    await waitFor(() => expect(screen.queryByRole('menuitem')).not.toBeInTheDocument());
  });

  it('keeps a failed rename retryable and shows the bounded error inside the dialog', async () => {
    const user = userEvent.setup();
    const callbacks = actions();
    callbacks.onRename.mockRejectedValue(new Error('private rename details'));
    renderWithFluent(
      <I18nProvider bridge={bridge()}>
        <SessionList sessions={sessions} activeSessionId={null} onSelect={vi.fn()} actions={callbacks} />
      </I18nProvider>,
    );

    await user.click(screen.getByRole('button', { name: 'Session actions for Build combat prototype' }));
    await user.click(screen.getByRole('menuitem', { name: 'Rename' }));
    const title = await screen.findByRole('textbox', { name: 'Session name' }, { timeout: 2000 });
    await user.clear(title);
    await user.type(title, 'Retryable title');
    await user.click(screen.getByRole('button', { name: 'Save' }));

    expect(await screen.findByText('The session could not be renamed. Check the durable session state and try again.')).toBeVisible();
    expect(screen.getByRole('dialog')).toBeVisible();
    expect(title).toHaveValue('Retryable title');
    expect(screen.queryByText('private rename details')).not.toBeInTheDocument();
  });

  it('requires confirmation before permanently deleting an archived session', async () => {
    const user = userEvent.setup();
    const callbacks = actions();
    const archived = { ...sessions[1], archivedAt: '2026-09-12T00:00:00Z' };
    renderWithFluent(
      <I18nProvider bridge={bridge()}>
        <SessionList sessions={[archived]} activeSessionId={archived.id} onSelect={vi.fn()} actions={callbacks} />
      </I18nProvider>,
    );

    await user.click(screen.getByRole('button', { name: 'Session actions for Review input bindings' }));
    const remove = screen.getByRole('menuitem', { name: 'Delete permanently' });
    expect(remove).not.toHaveAttribute('aria-disabled', 'true');
    await user.click(remove);
    const dialog = await screen.findByRole('dialog', { name: 'Delete session permanently?' });
    expect(within(dialog).getByText(/cannot be undone/i)).toBeVisible();
    expect(callbacks.onDelete).not.toHaveBeenCalled();

    await user.click(screen.getByRole('button', { name: 'Delete permanently' }));

    expect(callbacks.onDelete).toHaveBeenCalledWith(archived);
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
  });

  it('keeps a failed permanent delete retryable and hides raw errors', async () => {
    const user = userEvent.setup();
    const callbacks = actions();
    callbacks.onDelete
      .mockRejectedValueOnce(new Error('private storage path'))
      .mockResolvedValueOnce(undefined);
    const archived = { ...sessions[1], archivedAt: '2026-09-12T00:00:00Z' };
    const view = renderWithFluent(
      <I18nProvider bridge={bridge()}>
        <SessionList sessions={[archived]} activeSessionId={null} onSelect={vi.fn()} actions={callbacks} />
      </I18nProvider>,
    );

    await user.click(screen.getByRole('button', { name: 'Session actions for Review input bindings' }));
    await user.click(screen.getByRole('menuitem', { name: 'Delete permanently' }));
    const dialog = await screen.findByRole('dialog', { name: 'Delete session permanently?' });
    await user.click(screen.getByRole('button', { name: 'Delete permanently' }));

    expect(await within(dialog).findByText('The session could not be deleted. Check the durable session state and try again.')).toBeVisible();
    expect(dialog).toBeVisible();
    expect(screen.queryByText('private storage path')).not.toBeInTheDocument();

    const refreshed = { ...archived, revision: archived.revision + 1 };
    view.rerender(
      <FluentProvider theme={webLightTheme}>
        <I18nProvider bridge={bridge()}>
          <SessionList sessions={[refreshed]} activeSessionId={null} onSelect={vi.fn()} actions={callbacks} />
        </I18nProvider>
      </FluentProvider>,
    );
    await user.click(within(dialog).getByRole('button', { name: 'Delete permanently' }));

    expect(callbacks.onDelete).toHaveBeenLastCalledWith(refreshed);
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
  });

  it('localizes management groups and actions in Vietnamese', async () => {
    const user = userEvent.setup();
    renderWithFluent(
      <I18nProvider bridge={bridge({ ...settings, locale: 'vi-VN' })} initialLocale="vi-VN">
        <SessionList sessions={[{ ...sessions[0], pinnedAt: '2026-09-12T00:00:00Z', archivedAt: '2026-09-12T01:00:00Z' }]} activeSessionId={null} onSelect={vi.fn()} actions={actions()} />
      </I18nProvider>,
    );

    expect(screen.getByRole('heading', { name: 'Đã lưu trữ' })).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Tác vụ cho phiên Build combat prototype' }));
    expect(screen.getByRole('menuitem', { name: 'Bỏ ghim' })).toBeVisible();
    expect(screen.getByRole('menuitem', { name: 'Đánh dấu chưa đọc' })).toBeVisible();
    expect(screen.getByRole('menuitem', { name: 'Xóa vĩnh viễn' })).toBeVisible();
  });
});
