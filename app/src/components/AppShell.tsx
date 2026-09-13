import { useEffect, useState, type ReactNode } from 'react';
import {
  Button,
  DrawerBody,
  DrawerHeader,
  DrawerHeaderTitle,
  OverlayDrawer,
} from '@fluentui/react-components';
import { Dismiss24Regular, PanelRight24Regular } from '@fluentui/react-icons';
import { useI18n, type TranslationKey } from '../i18n';
import type { StudioStore } from '../studio/store';
import type { ProjectRecord, RuntimeInfo, SessionView, WorkspaceSettings } from '../types';
import { Sidebar, type ShellView } from './Sidebar';
import type { SessionListProps } from './SessionList';
import { StatusBar } from './StatusBar';

export type { ShellView } from './Sidebar';

const viewLabels: Record<ShellView, TranslationKey> = {
  sessions: 'nav.sessions',
  expertRoles: 'nav.expertRoles',
  scheduledTasks: 'nav.scheduledTasks',
  settings: 'nav.settings',
  backend: 'nav.backend',
};

export interface AppShellProps {
  store: StudioStore;
  projects: ProjectRecord[];
  activeView: ShellView;
  onNavigate: (view: ShellView) => void;
  onNewTask: () => void;
  onSessionSelect?: (session: SessionView) => void;
  sessionActions: SessionListProps['actions'];
  onRegisterProject?: (path: string) => Promise<ProjectRecord>;
  onPickProjectFolder?: () => Promise<string | null>;
  projectRegisterOpen?: boolean;
  onProjectRegisterOpenChange?: (open: boolean) => void;
  onRequestProjectRegister?: () => void;
  center: ReactNode;
  rightPane: ReactNode;
  settings: WorkspaceSettings;
  runtimes: RuntimeInfo[];
}

export function AppShell({ store, projects, activeView, onNavigate, onNewTask, onSessionSelect, sessionActions, onRegisterProject, onPickProjectFolder, projectRegisterOpen, onProjectRegisterOpenChange, onRequestProjectRegister, center, rightPane, settings, runtimes }: AppShellProps) {
  const { locale, setLocale, t } = useI18n();
  const [contextOpen, setContextOpen] = useState(false);
  const { state, dispatch } = store;
  const activeProject = projects.find((project) => project.id === state.activeProjectId) ?? null;
  const activeSession = state.sessions.find((session) => session.id === state.activeSessionId) ?? null;
  const activeTask = activeSession?.activeTaskId ? state.taskById[activeSession.activeTaskId] : undefined;
  const runtimeInfo = runtimes.find((runtime) => runtime.id === state.runtime);
  const changedFileEvidence = state.changes.status === 'ready'
    ? state.changes.data.length
    : state.changes.status === 'loading' ? 'pending' : state.changes.status === 'error' ? 'unavailable' : 0;

  useEffect(() => {
    const handleShortcut = (event: KeyboardEvent) => {
      const target = event.target;
      const editable = target instanceof HTMLElement
        && (target.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName));
      if (event.defaultPrevented || event.repeat || editable || !event.ctrlKey || event.altKey || event.shiftKey || event.key.toLowerCase() !== 'b') return;
      event.preventDefault();
      dispatch({ type: 'sidebar_toggled' });
    };
    window.addEventListener('keydown', handleShortcut);
    return () => window.removeEventListener('keydown', handleShortcut);
  }, [dispatch]);

  async function changeLocale(nextLocale: typeof locale) {
    await setLocale(nextLocale);
    dispatch({ type: 'locale_changed', locale: nextLocale });
  }

  return (
    <div className="studio-shell" data-sidebar-collapsed={state.sidebar.collapsed ? 'true' : 'false'}>
      <Sidebar
        collapsed={state.sidebar.collapsed}
        activeView={activeView}
        projects={projects}
        sessions={state.sessions}
        activeProjectId={state.activeProjectId}
        activeSessionId={state.activeSessionId}
        onToggle={() => dispatch({ type: 'sidebar_toggled' })}
        onNavigate={onNavigate}
        onNewTask={onNewTask}
        onProjectSelect={(projectId) => dispatch({ type: 'project_changed', projectId })}
        onSessionSelect={(sessionId) => {
          dispatch({ type: 'active_session_changed', sessionId });
          onNavigate('sessions');
          const selected = state.sessions.find((session) => session.id === sessionId);
          if (selected) onSessionSelect?.(selected);
        }}
        sessionActions={sessionActions}
        onRegisterProject={onRegisterProject}
        onPickProjectFolder={onPickProjectFolder}
        projectRegisterOpen={projectRegisterOpen}
        onProjectRegisterOpenChange={onProjectRegisterOpenChange}
        onRequestProjectRegister={onRequestProjectRegister}
      />

      <main className="studio-main" aria-label={t(viewLabels[activeView])}>
        <header className="studio-topbar">
          <div className="studio-breadcrumb">
            <span>{t('app.name')}</span>
            <strong>{activeSession?.title ?? t(viewLabels[activeView])}</strong>
          </div>
          <Button
            appearance="subtle"
            className="context-drawer-trigger"
            icon={<PanelRight24Regular />}
            aria-label={t('action.openContext')}
            onClick={() => setContextOpen(true)}
          />
        </header>
        <div className="studio-center">{center}</div>
      </main>

      <aside className="studio-context-pane" aria-label={t('pane.context')}>{rightPane}</aside>

      <StatusBar
        runtime={state.runtime}
        runtimeStatus={runtimeInfo?.status ?? 'unavailable'}
        taskStatus={activeTask?.status ?? activeSession?.status ?? 'idle'}
        projectName={activeProject?.name ?? null}
        settings={settings}
        changedFileEvidence={changedFileEvidence}
        onLocaleChange={changeLocale}
      />

      <OverlayDrawer
        position="end"
        size="medium"
        open={contextOpen}
        onOpenChange={(_, data) => setContextOpen(data.open)}
        aria-label={t('pane.context')}
      >
        <DrawerHeader>
          <DrawerHeaderTitle
            action={(
              <Button
                appearance="subtle"
                icon={<Dismiss24Regular />}
                aria-label={t('action.closeContext')}
                onClick={() => setContextOpen(false)}
              />
            )}
          >
            {t('pane.context')}
          </DrawerHeaderTitle>
        </DrawerHeader>
        <DrawerBody>{contextOpen ? rightPane : null}</DrawerBody>
      </OverlayDrawer>
    </div>
  );
}
