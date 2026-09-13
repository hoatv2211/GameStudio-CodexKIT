import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { I18nProvider } from '../i18n';
import type { AsyncState, ChangeRecord } from '../studio/contextTypes';
import { createInitialStudioState, useStudioStore } from '../studio/store';
import type { ProjectRecord, SessionView, WorkspaceBridge, WorkspaceSettings } from '../types';
import { AppShell, type ShellView } from './AppShell';
import type { SessionListProps } from './SessionList';

const settings: WorkspaceSettings = {
  locale: 'en-US',
  defaultRuntime: 'codex-cli',
  safetyMode: 'governed_developer',
};

const projects: ProjectRecord[] = [
  { id: 'p1', name: 'Orchid', canonicalPath: 'D:\\Games\\Orchid', unityVersion: '6000.3', registeredAt: '2026-09-08T00:00:00Z' },
  { id: 'p2', name: 'Harbor', canonicalPath: 'D:\\Games\\Harbor', unityVersion: '6000.3', registeredAt: '2026-09-09T00:00:00Z' },
];

const sessions: SessionView[] = [
  {
    id: 's1', projectId: 'p1', title: 'Fix movement camera', runtime: 'codex-cli', locale: 'en-US',
    status: 'idle', activeTaskId: null, createdAt: '2026-09-08T00:00:00Z', updatedAt: '2026-09-09T00:00:00Z', messages: [],
    revision: 1, pinnedAt: null, unread: false, archivedAt: null, forkedFromSessionId: null,
  },
];

function i18nBridge(initialSettings = settings): Pick<WorkspaceBridge, 'loadWorkspace' | 'updateSettings'> {
  return {
    loadWorkspace: vi.fn().mockResolvedValue({ schemaVersion: 2, settings: initialSettings, providers: [], projects: [], ideas: [] }),
    updateSettings: vi.fn().mockImplementation(async (next: WorkspaceSettings) => next),
  };
}

function ShellHarness({
  initialProjects = [],
  initialSessions = [],
  initialCollapsed = false,
  initialChanges = { status: 'empty' },
  onNewTask = vi.fn(),
  activeView = 'sessions',
  onNavigate = vi.fn(),
  sessionActions = {
    onRename: vi.fn(),
    onTogglePinned: vi.fn(),
    onToggleUnread: vi.fn(),
    onToggleArchived: vi.fn(),
    onFork: vi.fn(),
    onDelete: vi.fn(),
  },
}: {
  initialProjects?: ProjectRecord[];
  initialSessions?: SessionView[];
  initialCollapsed?: boolean;
  initialChanges?: AsyncState<ChangeRecord[]>;
  onNewTask?: () => void;
  activeView?: ShellView;
  onNavigate?: (view: ShellView) => void;
  sessionActions?: SessionListProps['actions'];
}) {
  const store = useStudioStore(createInitialStudioState({
    sessions: initialSessions,
    changes: initialChanges,
    sidebar: { collapsed: initialCollapsed, mobileOpen: false },
  }));
  return (
    <AppShell
      store={store}
      projects={initialProjects}
      activeView={activeView}
      onNavigate={onNavigate}
      onNewTask={onNewTask}
      center={<div>Center work surface</div>}
      rightPane={<div>Context content</div>}
      settings={settings}
      runtimes={[]}
      sessionActions={sessionActions}
    />
  );
}

describe('AppShell', () => {
  it('renders the English cockpit navigation in the approved order', () => {
    render(<I18nProvider bridge={i18nBridge()}><ShellHarness /></I18nProvider>);

    const navigation = screen.getByRole('navigation', { name: 'Workspace' });
    const labels = within(navigation).getAllByRole('button').map((button) => button.textContent?.trim());
    expect(labels).toEqual(['Sessions', 'Expert Roles', 'Scheduled Tasks', 'Settings', 'Backend']);
    expect(screen.getByText('Center work surface')).toBeVisible();
    expect(screen.getByRole('complementary', { name: 'Project context' })).toBeVisible();
  });

  it('keeps honest empty project and session states visible', () => {
    render(<I18nProvider bridge={i18nBridge()}><ShellHarness /></I18nProvider>);

    expect(screen.getAllByText('No project selected').length).toBeGreaterThanOrEqual(1);
    expect(screen.getByText('No sessions yet')).toBeVisible();
    expect(screen.getByText('Create a session to start working with your project.')).toBeVisible();
  });

  it.each([
    ['en-US' as const, { status: 'loading' } as const, 'Changed files', 'Pending'],
    ['en-US' as const, { status: 'error', error: 'changes_unavailable' } as const, 'Changed files', 'Unavailable'],
    ['vi-VN' as const, { status: 'loading' } as const, 'File thay đổi', 'Đang tải'],
    ['vi-VN' as const, { status: 'error', error: 'changes_unavailable' } as const, 'File thay đổi', 'Không khả dụng'],
  ])('reports %s non-ready changed-file evidence honestly', (locale, initialChanges, label, expected) => {
    const localizedSettings = { ...settings, locale };
    render(
      <I18nProvider bridge={i18nBridge(localizedSettings)} initialLocale={locale}>
        <ShellHarness initialChanges={initialChanges} />
      </I18nProvider>,
    );

    const changedFiles = screen.getByText(label).parentElement;
    expect(changedFiles).not.toBeNull();
    expect(within(changedFiles as HTMLElement).getByText(expected)).toBeVisible();
    expect(within(changedFiles as HTMLElement).queryByText('0')).not.toBeInTheDocument();
  });

  it('activates New Task from the keyboard and keeps an active session selectable', async () => {
    const user = userEvent.setup();
    const onNewTask = vi.fn();
    render(
      <I18nProvider bridge={i18nBridge()}>
        <ShellHarness initialProjects={projects} initialSessions={sessions} onNewTask={onNewTask} />
      </I18nProvider>,
    );

    const newTask = screen.getByRole('button', { name: 'New Task' });
    newTask.focus();
    await user.keyboard('{Enter}');
    expect(onNewTask).toHaveBeenCalledOnce();

    await user.click(screen.getByRole('button', { name: 'Fix movement camera' }));
    expect(screen.getByRole('button', { name: 'Fix movement camera' })).toHaveAttribute('aria-current', 'true');
  });

  it('navigates to Sessions when selecting a history item from another view', async () => {
    const onNavigate = vi.fn();
    render(<I18nProvider bridge={i18nBridge()}><ShellHarness initialProjects={projects} initialSessions={sessions} activeView="settings" onNavigate={onNavigate} /></I18nProvider>);

    await userEvent.click(screen.getByRole('button', { name: 'Fix movement camera' }));

    expect(onNavigate).toHaveBeenCalledWith('sessions');
    expect(screen.getByRole('button', { name: 'Fix movement camera' })).toHaveAttribute('aria-current', 'true');
  });

  it('forwards durable session management actions to the grouped session list', async () => {
    const user = userEvent.setup();
    const sessionActions: SessionListProps['actions'] = {
      onRename: vi.fn(),
      onTogglePinned: vi.fn(),
      onToggleUnread: vi.fn(),
      onToggleArchived: vi.fn(),
      onFork: vi.fn(),
      onDelete: vi.fn(),
    };
    render(
      <I18nProvider bridge={i18nBridge()}>
        <ShellHarness initialProjects={projects} initialSessions={sessions} sessionActions={sessionActions} />
      </I18nProvider>,
    );

    await user.click(screen.getByRole('button', { name: 'Session actions for Fix movement camera' }));
    await user.click(screen.getByRole('menuitem', { name: 'Pin' }));

    expect(sessionActions.onTogglePinned).toHaveBeenCalledWith(sessions[0]);
  });

  it('keeps localized accessible names when the compact sidebar hides visible labels', () => {
    const compactSettings = { ...settings, locale: 'vi-VN' as const };
    const { container } = render(
      <I18nProvider bridge={i18nBridge(compactSettings)} initialLocale="vi-VN">
        <ShellHarness initialCollapsed />
      </I18nProvider>,
    );

    expect(container.querySelector('.studio-shell')).toHaveAttribute('data-sidebar-collapsed', 'true');
    container.querySelectorAll<HTMLElement>('.sidebar-label').forEach((label) => { label.style.display = 'none'; });
    expect(container.querySelector('.new-task-button')).toHaveAccessibleName('Tác vụ mới');

    const navigationButtons = container.querySelectorAll('.nav-button');
    const expectedNames = ['Phiên làm việc', 'Vai trò chuyên gia', 'Tác vụ đã lên lịch', 'Cài đặt', 'Backend'];
    expectedNames.forEach((name, index) => expect(navigationButtons[index]).toHaveAccessibleName(name));
  });

  it('opens and closes the narrow-window context drawer with named controls', async () => {
    const user = userEvent.setup();
    render(<I18nProvider bridge={i18nBridge()}><ShellHarness /></I18nProvider>);

    await user.click(screen.getByRole('button', { name: 'Open context pane' }));
    expect(screen.getByRole('dialog', { name: 'Project context' })).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Close context pane' }));
    expect(screen.queryByRole('dialog', { name: 'Project context' })).not.toBeInTheDocument();
  });

  it('toggles the sidebar with the Windows-first Ctrl+B shortcut', async () => {
    const user = userEvent.setup();
    const { container } = render(<I18nProvider bridge={i18nBridge()}><ShellHarness /></I18nProvider>);

    expect(container.querySelector('.studio-shell')).toHaveAttribute('data-sidebar-collapsed', 'false');
    await user.keyboard('{Control>}b{/Control}');
    expect(container.querySelector('.studio-shell')).toHaveAttribute('data-sidebar-collapsed', 'true');
  });

  it('uses Vietnamese copy for the localized context drawer title', async () => {
    const user = userEvent.setup();
    const localizedSettings = { ...settings, locale: 'vi-VN' as const };
    render(
      <I18nProvider bridge={i18nBridge(localizedSettings)} initialLocale="vi-VN">
        <ShellHarness />
      </I18nProvider>,
    );

    await user.click(screen.getByRole('button', { name: 'Mở khung context' }));
    expect(screen.getByRole('dialog', { name: 'Ngữ cảnh dự án' })).toBeVisible();
    expect(screen.queryByText('Context project')).not.toBeInTheDocument();
  });

  it('rerenders all primary shell labels in Vietnamese through the locale action', async () => {
    const user = userEvent.setup();
    render(<I18nProvider bridge={i18nBridge()}><ShellHarness /></I18nProvider>);

    await user.selectOptions(screen.getByRole('combobox', { name: 'Language' }), 'vi-VN');

    const navigation = await screen.findByRole('navigation', { name: 'Không gian làm việc' });
    const labels = within(navigation).getAllByRole('button').map((button) => button.textContent?.trim());
    expect(labels).toEqual(['Phiên làm việc', 'Vai trò chuyên gia', 'Tác vụ đã lên lịch', 'Cài đặt', 'Backend']);
    expect(screen.getByRole('button', { name: 'Tác vụ mới' })).toBeVisible();
  });

  it('selects a project without exposing its canonical path in the shell', async () => {
    const user = userEvent.setup();
    render(<I18nProvider bridge={i18nBridge()}><ShellHarness initialProjects={projects} /></I18nProvider>);

    await user.selectOptions(screen.getByRole('combobox', { name: 'Select project' }), 'p2');
    expect(screen.getAllByText('Harbor').length).toBeGreaterThanOrEqual(1);
    expect(screen.queryByText('D:\\Games\\Harbor')).not.toBeInTheDocument();
  });
});
