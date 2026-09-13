import { Button } from '@fluentui/react-components';
import {
  Add24Regular,
  CalendarAgenda24Regular,
  ChatMultiple24Regular,
  Code24Regular,
  PanelLeftContract24Regular,
  PanelLeftExpand24Regular,
  PeopleTeam24Regular,
  Server24Regular,
  Settings24Regular,
} from '@fluentui/react-icons';
import { useI18n, type TranslationKey } from '../i18n';
import type { ProjectRecord, SessionView } from '../types';
import { ProjectSelector } from './ProjectSelector';
import { SessionList, type SessionListProps } from './SessionList';

export type ShellView = 'sessions' | 'expertRoles' | 'scheduledTasks' | 'settings' | 'backend';

export interface SidebarProps {
  collapsed: boolean;
  activeView: ShellView;
  projects: ProjectRecord[];
  sessions: SessionView[];
  activeProjectId: string | null;
  activeSessionId: string | null;
  onToggle: () => void;
  onNavigate: (view: ShellView) => void;
  onNewTask: () => void;
  onProjectSelect: (projectId: string | null) => void;
  onSessionSelect: (sessionId: string) => void;
  sessionActions: SessionListProps['actions'];
  onRegisterProject?: (path: string) => Promise<ProjectRecord>;
  onPickProjectFolder?: () => Promise<string | null>;
  projectRegisterOpen?: boolean;
  onProjectRegisterOpenChange?: (open: boolean) => void;
  onRequestProjectRegister?: () => void;
}

const navItems: Array<{ id: ShellView; label: TranslationKey; icon: JSX.Element }> = [
  { id: 'sessions', label: 'nav.sessions', icon: <ChatMultiple24Regular /> },
  { id: 'expertRoles', label: 'nav.expertRoles', icon: <PeopleTeam24Regular /> },
  { id: 'scheduledTasks', label: 'nav.scheduledTasks', icon: <CalendarAgenda24Regular /> },
  { id: 'settings', label: 'nav.settings', icon: <Settings24Regular /> },
  { id: 'backend', label: 'nav.backend', icon: <Server24Regular /> },
];

export function Sidebar(props: SidebarProps) {
  const { t } = useI18n();
  return (
    <aside className="studio-sidebar" aria-label={t('app.name')}>
      <div className="sidebar-brand-row">
        <div className="brand-lockup">
          <span className="brand-mark"><Code24Regular aria-hidden="true" /></span>
          <span className="brand-copy"><strong>{t('app.name')}</strong><small>{t('app.tagline')}</small></span>
        </div>
        <Button
          appearance="subtle"
          size="small"
          className="sidebar-toggle"
          icon={props.collapsed ? <PanelLeftExpand24Regular /> : <PanelLeftContract24Regular />}
          aria-label={t(props.collapsed ? 'action.expandSidebar' : 'action.collapseSidebar')}
          aria-expanded={!props.collapsed}
          onClick={props.onToggle}
        />
      </div>

      <ProjectSelector
        projects={props.projects}
        selectedProjectId={props.activeProjectId}
        onSelect={props.onProjectSelect}
        onRegisterProject={props.onRegisterProject}
        onPickProjectFolder={props.onPickProjectFolder}
        registerDialogOpen={props.projectRegisterOpen}
        onRegisterDialogOpenChange={props.onProjectRegisterOpenChange}
        showRegisterTrigger={props.projects.length > 0 || props.activeProjectId !== null || !props.onRequestProjectRegister}
      />

      <Button
        className="new-task-button"
        appearance="primary"
        icon={<Add24Regular />}
        aria-label={t('action.newTask')}
        onClick={props.onNewTask}
      >
        <span className="sidebar-label">{t('action.newTask')}</span>
      </Button>

      <nav className="primary-navigation" aria-label={t('nav.workspace')}>
        {navItems.map((item) => (
          <div className={`navigation-group ${item.id === 'sessions' ? 'session-navigation-group' : ''}`} key={item.id}>
            <Button
              appearance="subtle"
              className={`nav-button ${props.activeView === item.id ? 'is-active' : ''}`}
              icon={item.icon}
              aria-label={t(item.label)}
              aria-current={props.activeView === item.id ? 'page' : undefined}
              onClick={() => props.onNavigate(item.id)}
            >
              <span className="sidebar-label">{t(item.label)}</span>
            </Button>
            {item.id === 'sessions' && (
              <SessionList sessions={props.sessions} activeSessionId={props.activeSessionId} onSelect={props.onSessionSelect} actions={props.sessionActions} />
            )}
          </div>
        ))}
      </nav>
    </aside>
  );
}
