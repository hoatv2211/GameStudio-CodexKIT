import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Button,
  FluentProvider,
  MessageBar,
  MessageBarBody,
  Spinner,
  webDarkTheme,
} from '@fluentui/react-components';
import { ChatMultiple24Regular, FolderOpen24Regular, History24Regular } from '@fluentui/react-icons';
import { bridge, createStartTaskRequest, replaceProviderPreset, runtimeMode } from './bridge';
import { AppShell, type ShellView } from './components/AppShell';
import { useI18n } from './i18n';
import { BackendPanel } from './panels/BackendPanel';
import { AIDock, type AIDockSendPayload } from './panels/AIDock';
import { ExpertRolesPanel, type ExpertRolesLabels } from './panels/ExpertRolesPanel';
import { ProjectContextPane } from './panels/ProjectContextPane';
import { ScheduledTaskDialog, type ScheduledTaskDialogCopy, type ScheduledTaskDialogMode } from './panels/ScheduledTaskDialog';
import { ScheduledTasksPanel, type ScheduledTasksCopy } from './panels/ScheduledTasksPanel';
import { SettingsPanel, type SettingsCopy } from './panels/SettingsPanel';
import { seedComposerRoleDraft } from './panels/Composer';
import type { ProviderRuntimeContext, ProviderSessionCredential } from './panels/RuntimeSelector';
import { createLatestRequestGate, projectExpertRoles, projectScheduledTasks, type ScheduleProjectionCopy } from './rendererProjections';
import { useStudioStore } from './studio/store';
import { MilestonesPanel } from './features/milestones/MilestonesPanel';
import { WorkPacketPanel, type WorkPacketDraftSeed } from './features/work-packets/WorkPacketPanel';
import type { TaskEvent } from './studio/types';
import type { ExpertRoleProjection, ProjectRecord, ProviderPreset, RespondToolApprovalRequest, RuntimeId, RuntimeInfo, ScheduledTaskView, SessionMutation, SessionView, WorkPacket, Workspace, WorkspaceSettings } from './types';

const initialSettings: WorkspaceSettings = {
  locale: 'en-US',
  defaultRuntime: 'codex-cli',
  safetyMode: 'governed_developer',
};

const emptyWorkspace: Workspace = {
  schemaVersion: 2,
  settings: initialSettings,
  providers: [],
  projects: [],
  ideas: [],
};

const studioTheme = {
  ...webDarkTheme,
  colorBrandForeground1: '#79d7c6',
  colorBrandForeground2: '#a2e5d8',
  colorBrandBackground: '#276b62',
  colorBrandBackgroundHover: '#317b70',
  colorBrandBackgroundPressed: '#1f5d55',
  colorCompoundBrandForeground1: '#79d7c6',
  colorCompoundBrandBackground: '#183b37',
  colorNeutralBackground1: '#0e1213',
  colorNeutralBackground2: '#121718',
};

type CatalogStatus = 'loading' | 'ready' | 'error';

function replaceScheduledTask(tasks: ScheduledTaskView[], replacement: ScheduledTaskView): ScheduledTaskView[] {
  const index = tasks.findIndex((task) => task.id === replacement.id);
  if (index < 0) return [replacement, ...tasks];
  return tasks.map((task) => task.id === replacement.id ? replacement : task);
}

function runtimeUsable(runtime: RuntimeId, runtimes: RuntimeInfo[], providers: ProviderPreset[]): boolean {
  const info = runtimes.find((item) => item.id === runtime);
  if (!info || info.status === 'unavailable' || runtime === 'hermes') return false;
  return runtime !== 'openai-compatible' || providers.length > 0;
}

function preferredNewTaskRuntime(defaultRuntime: RuntimeId, runtimes: RuntimeInfo[], providers: ProviderPreset[]): RuntimeId {
  if (runtimeUsable(defaultRuntime, runtimes, providers)) return defaultRuntime;
  const codex = runtimes.find((item) => item.id === 'codex-cli');
  return codex?.status === 'ready' ? 'codex-cli' : defaultRuntime;
}

export function App() {
  const { locale, settings, t, updateSettings } = useI18n();
  const store = useStudioStore();
  const [workspace, setWorkspace] = useState<Workspace>(emptyWorkspace);
  const [runtimes, setRuntimes] = useState<RuntimeInfo[]>([]);
  const [activeView, setActiveView] = useState<ShellView>('sessions');
  const [planningProjectId, setPlanningProjectId] = useState<string | null>(null);
  const [projectRegisterOpen, setProjectRegisterOpen] = useState(false);
  const requestProjectRegister = useCallback(() => setProjectRegisterOpen(true), []);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState(false);
  const [reloadGeneration, setReloadGeneration] = useState(0);
  const [packetRefreshToken, setPacketRefreshToken] = useState(0);
  const [activePacket, setActivePacket] = useState<WorkPacket | null>(null);
  const [workflowPacketDraft, setWorkflowPacketDraft] = useState<WorkPacketDraftSeed | null>(null);
  const [providerRuntimeContext, setProviderRuntimeContext] = useState<ProviderRuntimeContext>({ providerId: '', endpoint: '', model: '', credential: '' });
  // Credentials are deliberately held only in renderer memory. They bridge
  // Settings and the task surface without ever entering workspace/session JSON.
  const [providerSessionCredentials, setProviderSessionCredentials] = useState<ProviderSessionCredential[]>([]);
  const [expertRoles, setExpertRoles] = useState<ExpertRoleProjection[]>([]);
  const [expertRolesStatus, setExpertRolesStatus] = useState<CatalogStatus>('loading');
  const [scheduledTasks, setScheduledTasks] = useState<ScheduledTaskView[]>([]);
  const [scheduledTasksStatus, setScheduledTasksStatus] = useState<CatalogStatus>('loading');
  const [scheduledTaskDialog, setScheduledTaskDialog] = useState<ScheduledTaskDialogMode | null>(null);
  const [scheduledTaskMutationError, setScheduledTaskMutationError] = useState(false);
  const [sessionManagementError, setSessionManagementError] = useState<'reloaded' | 'reloadFailed' | null>(null);
  const mountedRef = useRef(true);
  const expertRolesGateRef = useRef<ReturnType<typeof createLatestRequestGate> | null>(null);
  const scheduledTasksGateRef = useRef<ReturnType<typeof createLatestRequestGate> | null>(null);
  const eventGenerationRef = useRef(store.state.eventGeneration);
  const sendLockedRef = useRef(false);
  const subscriptionRef = useRef<Promise<() => void> | null>(null);
  const activeOwnerRef = useRef<{ generation: number; sessionId: string; runtime: RuntimeId; taskId: string | null } | null>(null);
  const retiredTaskIdsRef = useRef(new Set<string>());
  const contextSelectionGenerationRef = useRef(0);
  const filesRequestGenerationRef = useRef(0);
  const changesRequestGenerationRef = useRef(0);
  const resultsRequestGenerationRef = useRef(0);
  const contextIdentityRef = useRef({
    projectId: store.state.activeProjectId,
    sessionId: store.state.activeSessionId,
  });
  contextIdentityRef.current = {
    projectId: store.state.activeProjectId,
    sessionId: store.state.activeSessionId,
  };

  const loadProjectFiles = useCallback((projectId: string, selectionGeneration: number) => {
    const requestGeneration = ++filesRequestGenerationRef.current;
    store.dispatch({ type: 'files_loading' });
    void bridge.listProjectFiles({ projectId })
      .then((data) => {
        if (!mountedRef.current
          || contextSelectionGenerationRef.current !== selectionGeneration
          || filesRequestGenerationRef.current !== requestGeneration
          || contextIdentityRef.current.projectId !== projectId) return;
        store.dispatch({ type: 'files_ready', data });
      })
      .catch(() => {
        if (!mountedRef.current
          || contextSelectionGenerationRef.current !== selectionGeneration
          || filesRequestGenerationRef.current !== requestGeneration
          || contextIdentityRef.current.projectId !== projectId) return;
        store.dispatch({ type: 'files_error', error: 'project_files_unavailable' });
      });
  }, [store.dispatch]);

  const loadSessionChanges = useCallback((sessionId: string, selectionGeneration: number) => {
    const requestGeneration = ++changesRequestGenerationRef.current;
    store.dispatch({ type: 'changes_loading' });
    void bridge.getSessionChanges({ sessionId })
      .then((data) => {
        if (!mountedRef.current
          || contextSelectionGenerationRef.current !== selectionGeneration
          || changesRequestGenerationRef.current !== requestGeneration
          || contextIdentityRef.current.sessionId !== sessionId) return;
        store.dispatch({ type: 'changes_ready', data });
      })
      .catch(() => {
        if (!mountedRef.current
          || contextSelectionGenerationRef.current !== selectionGeneration
          || changesRequestGenerationRef.current !== requestGeneration
          || contextIdentityRef.current.sessionId !== sessionId) return;
        store.dispatch({ type: 'changes_error', error: 'session_changes_unavailable' });
      });
  }, [store.dispatch]);

  const loadSessionResults = useCallback((sessionId: string, selectionGeneration: number) => {
    const requestGeneration = ++resultsRequestGenerationRef.current;
    store.dispatch({ type: 'results_loading' });
    void bridge.getSessionResults({ sessionId })
      .then((data) => {
        if (!mountedRef.current
          || contextSelectionGenerationRef.current !== selectionGeneration
          || resultsRequestGenerationRef.current !== requestGeneration
          || contextIdentityRef.current.sessionId !== sessionId) return;
        store.dispatch({ type: 'results_ready', data });
      })
      .catch(() => {
        if (!mountedRef.current
          || contextSelectionGenerationRef.current !== selectionGeneration
          || resultsRequestGenerationRef.current !== requestGeneration
          || contextIdentityRef.current.sessionId !== sessionId) return;
        store.dispatch({ type: 'results_error', error: 'session_results_unavailable' });
      });
  }, [store.dispatch]);

  const refreshProjectFiles = useCallback(() => {
    const projectId = contextIdentityRef.current.projectId;
    if (projectId) loadProjectFiles(projectId, contextSelectionGenerationRef.current);
  }, [loadProjectFiles]);

  const refreshSessionChanges = useCallback(() => {
    const sessionId = contextIdentityRef.current.sessionId;
    if (sessionId) loadSessionChanges(sessionId, contextSelectionGenerationRef.current);
  }, [loadSessionChanges]);

  const refreshSessionResults = useCallback(() => {
    const sessionId = contextIdentityRef.current.sessionId;
    if (sessionId) loadSessionResults(sessionId, contextSelectionGenerationRef.current);
  }, [loadSessionResults]);

  useEffect(() => {
    eventGenerationRef.current = store.state.eventGeneration;
  }, [store.state.eventGeneration]);

  const refreshTerminalSession = useCallback((sessionId: string, generation: number) => {
    const selectionGeneration = contextSelectionGenerationRef.current;
    loadSessionChanges(sessionId, selectionGeneration);
    loadSessionResults(sessionId, selectionGeneration);
    void bridge.listSessions()
      .then((sessions) => {
        if (!mountedRef.current || eventGenerationRef.current !== generation) return;
        if (sessions.length > 0) store.dispatch({ type: 'sessions_refreshed', sessions });
      })
      .catch(() => undefined);
  }, [loadSessionChanges, loadSessionResults, store.dispatch]);

  const handleTaskEvent = useCallback((event: TaskEvent) => {
    const owner = activeOwnerRef.current;
    if (!mountedRef.current || !owner || owner.generation !== eventGenerationRef.current) return;
    if (event.sessionId !== owner.sessionId || event.runtime !== owner.runtime) return;
    if (owner.taskId !== null && event.taskId !== owner.taskId) return;
    if (owner.taskId === null) {
      if (event.kind.type !== 'taskStarted' || retiredTaskIdsRef.current.has(event.taskId)) return;
      owner.taskId = event.taskId;
      store.dispatch({ type: 'task_registered', taskId: event.taskId, sessionId: owner.sessionId, runtime: owner.runtime, generation: owner.generation });
    }
    store.dispatch({ type: 'task_event', event, generation: owner.generation });
    if (['approvalRequested', 'approvalResolved', 'userInputRequested', 'commandResult'].includes(event.kind.type)) {
      setPacketRefreshToken((current) => current + 1);
    }
    if (['taskCompleted', 'taskFailed', 'taskCancelled'].includes(event.kind.type)) {
      setPacketRefreshToken((current) => current + 1);
      if (event.kind.type === 'taskCompleted' && owner.runtime === 'codex-cli' && activePacket?.runtime === 'codex-cli' && bridge.verifyWorkPacket) {
        void bridge.verifyWorkPacket({
          projectId: activePacket.projectId,
          packetId: activePacket.id,
          expectedRevision: activePacket.revision,
          sessionId: event.sessionId,
        }).then(() => setPacketRefreshToken((current) => current + 1)).catch(() => undefined);
      }
      retiredTaskIdsRef.current.add(event.taskId);
      sendLockedRef.current = false;
      activeOwnerRef.current = null;
      void refreshTerminalSession(event.sessionId, owner.generation);
    }
  }, [activePacket, refreshTerminalSession, store.dispatch]);

  const ensureTaskSubscription = useCallback(() => {
    if (!subscriptionRef.current) subscriptionRef.current = bridge.subscribeTaskEvents(handleTaskEvent);
    return subscriptionRef.current;
  }, [handleTaskEvent]);

  useEffect(() => {
    mountedRef.current = true;
    const subscription = ensureTaskSubscription();
    return () => {
      mountedRef.current = false;
      eventGenerationRef.current += 1;
      activeOwnerRef.current = null;
      sendLockedRef.current = false;
      void subscription.then((unsubscribe) => unsubscribe());
      subscriptionRef.current = null;
    };
  }, [ensureTaskSubscription]);

  useEffect(() => {
    store.dispatch({ type: 'locale_changed', locale });
  }, [locale, store.dispatch]);

  useEffect(() => {
    if (store.state.activeSessionId === null) {
      store.dispatch({ type: 'runtime_changed', runtime: preferredNewTaskRuntime(settings.defaultRuntime, runtimes, workspace.providers) });
    }
    setWorkspace((current) => ({ ...current, schemaVersion: 2, settings }));
  }, [runtimes, settings, store.dispatch, store.state.activeSessionId, workspace.providers]);

  useEffect(() => {
    const selectionGeneration = ++contextSelectionGenerationRef.current;
    filesRequestGenerationRef.current += 1;
    changesRequestGenerationRef.current += 1;
    resultsRequestGenerationRef.current += 1;
    store.dispatch({ type: 'context', action: { type: 'contextReset' } });
    if (store.state.activeProjectId) loadProjectFiles(store.state.activeProjectId, selectionGeneration);
    if (store.state.activeSessionId) {
      loadSessionChanges(store.state.activeSessionId, selectionGeneration);
      loadSessionResults(store.state.activeSessionId, selectionGeneration);
    } else if (store.state.rightPaneTab !== 'files') {
      store.dispatch({ type: 'right_pane_tab_changed', tab: 'files' });
    }
  }, [loadProjectFiles, loadSessionChanges, loadSessionResults, store.dispatch, store.state.activeProjectId, store.state.activeSessionId]);

  useEffect(() => {
    let active = true;
    setLoading(true);
    setLoadError(false);
    void bridge.loadWorkspace()
      .then(async (loaded) => {
        const [sessions, runtimeSnapshot] = await Promise.all([
          bridge.listSessions(),
          bridge.listRuntimes(),
        ]);
        if (!active) return;
        setWorkspace(loaded);
        setRuntimes(runtimeSnapshot);
        const recoveredSessions = sessions.map((session) => ['queued', 'running', 'waitingInput', 'waitingApproval'].includes(session.status)
          ? { ...session, status: 'interrupted' as const, activeTaskId: null }
          : session);
        [...recoveredSessions].reverse().forEach((session) => store.dispatch({ type: 'session_created', session }));
        const fallbackRuntime = preferredNewTaskRuntime(loaded.settings?.defaultRuntime ?? initialSettings.defaultRuntime, runtimeSnapshot, loaded.providers);
        const recovered = recoveredSessions.find((session) => session.archivedAt === null);
        const restoreRecovered = recovered
          && (runtimeUsable(recovered.runtime, runtimeSnapshot, loaded.providers) || !runtimeUsable(fallbackRuntime, runtimeSnapshot, loaded.providers));
        if (restoreRecovered) {
          store.dispatch({ type: 'active_session_changed', sessionId: recovered.id });
        } else if (loaded.projects[0]) {
          store.dispatch({ type: 'active_session_changed', sessionId: null });
          store.dispatch({ type: 'project_changed', projectId: loaded.projects[0].id });
          store.dispatch({ type: 'runtime_changed', runtime: fallbackRuntime });
        }
      })
      .catch(() => {
        if (active) setLoadError(true);
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => { active = false; };
  }, [reloadGeneration, store.dispatch]);

  const loadExpertRoles = useCallback(() => {
    const gate = expertRolesGateRef.current;
    if (!gate) return;
    const generation = gate.begin();
    setExpertRolesStatus('loading');
    void bridge.listExpertRoles()
      .then((roles) => {
        if (!gate.isCurrent(generation)) return;
        setExpertRoles(roles);
        setExpertRolesStatus('ready');
      })
      .catch(() => {
        if (gate.isCurrent(generation)) setExpertRolesStatus('error');
      });
  }, []);

  const loadScheduledTasks = useCallback(() => {
    const gate = scheduledTasksGateRef.current;
    if (!gate) return;
    const generation = gate.begin();
    setScheduledTasksStatus('loading');
    void bridge.listScheduledTasks()
      .then((tasks) => {
        if (!gate.isCurrent(generation)) return;
        setScheduledTasks(tasks);
        setScheduledTasksStatus('ready');
      })
      .catch(() => {
        if (gate.isCurrent(generation)) setScheduledTasksStatus('error');
      });
  }, []);

  useEffect(() => {
    const expertRolesGate = createLatestRequestGate();
    const scheduledTasksGate = createLatestRequestGate();
    expertRolesGateRef.current = expertRolesGate;
    scheduledTasksGateRef.current = scheduledTasksGate;
    loadExpertRoles();
    loadScheduledTasks();
    return () => {
      expertRolesGate.dispose();
      scheduledTasksGate.dispose();
      if (expertRolesGateRef.current === expertRolesGate) expertRolesGateRef.current = null;
      if (scheduledTasksGateRef.current === scheduledTasksGate) scheduledTasksGateRef.current = null;
    };
  }, [loadExpertRoles, loadScheduledTasks]);

  const activeSession = store.state.sessions.find((session) => session.id === store.state.activeSessionId) ?? null;
  const activeProject = workspace.projects.find((project) => project.id === store.state.activeProjectId) ?? null;
  const activeTaskCount = useMemo(
    () => Object.values(store.state.taskById).filter((task) => !['completed', 'failed', 'cancelled', 'interrupted'].includes(task.status)).length,
    [store.state.taskById],
  );
  const activeTask = activeSession?.activeTaskId ? store.state.taskById[activeSession.activeTaskId] : undefined;
  const taskStatus = activeTask?.status ?? activeSession?.status ?? 'idle';

  useEffect(() => {
    setWorkflowPacketDraft(null);
  }, [store.state.activeProjectId]);

  async function registerProject(path: string): Promise<ProjectRecord> {
    const project = await bridge.registerProject(path);
    setWorkspace((current) => ({
      ...current,
      projects: [project, ...current.projects.filter((item) => item.id !== project.id && item.canonicalPath !== project.canonicalPath)],
    }));
    return project;
  }

  async function saveSettings(next: WorkspaceSettings) {
    await updateSettings(next);
    setWorkspace((current) => ({ ...current, schemaVersion: 2, settings: next }));
    store.dispatch({ type: 'locale_changed', locale: next.locale });
    if (!activeSession) store.dispatch({ type: 'runtime_changed', runtime: next.defaultRuntime });
    return next;
  }

  async function saveProvider(input: Parameters<typeof bridge.saveProvider>[0]) {
    const saved = await bridge.saveProvider(input);
    setWorkspace((current) => ({ ...current, providers: replaceProviderPreset(current.providers, saved) }));
    return saved;
  }

  function rememberProviderCredential(context: ProviderSessionCredential) {
    if (!context.credential) {
      setProviderSessionCredentials((current) => current.filter((entry) => (
        context.providerId
          ? entry.providerId !== context.providerId
          : entry.endpoint !== context.endpoint || entry.model !== context.model
      )));
      return;
    }
    setProviderSessionCredentials((current) => [
      context,
      ...current.filter((entry) => context.providerId
        ? entry.providerId !== context.providerId
        : entry.endpoint !== context.endpoint || entry.model !== context.model),
    ]);
  }

  const handleProviderContextChange = useCallback((context: ProviderRuntimeContext) => {
    setProviderRuntimeContext(context);
    rememberProviderCredential(context);
  }, []);

  const probeProvider = useCallback(async (request: Parameters<typeof bridge.probeProvider>[0]) => {
    const result = await bridge.probeProvider(request);
    const provider = workspace.providers.find((entry) => entry.baseUrl === request.baseUrl && entry.model === request.model);
    if (request.credential && result.status !== 'failed') {
      rememberProviderCredential({
        providerId: provider?.id ?? '',
        endpoint: request.baseUrl,
        model: request.model,
        credential: request.credential,
      });
    }
    return result;
  }, [workspace.providers]);

  function providerRequestContext(context?: ProviderRuntimeContext): ProviderSessionCredential | undefined {
    const selected = context?.providerId
      ? workspace.providers.find((entry) => entry.id === context.providerId)
      : workspace.providers[0];
    if (!selected) return undefined;
    const matchesContext = context?.providerId === selected.id
      && context.endpoint === selected.baseUrl;
    const model = matchesContext && context?.model ? context.model : selected.model;
    const remembered = providerSessionCredentials.find((entry) => (
      entry.endpoint === selected.baseUrl
      && entry.model === model
      && (!entry.providerId || entry.providerId === selected.id)
      && entry.credential
    ));
    return {
      providerId: selected.id,
      endpoint: selected.baseUrl,
      model,
      credential: matchesContext && context?.credential ? context.credential : (remembered?.credential ?? ''),
    };
  }

  async function createScheduledTask(request: Parameters<typeof bridge.createScheduledTask>[0]) {
    try {
      const created = await bridge.createScheduledTask(request);
      setScheduledTasks((current) => replaceScheduledTask(current, created));
      setScheduledTaskMutationError(false);
    } catch (error) {
      setScheduledTaskMutationError(true);
      throw error;
    }
  }

  async function updateScheduledTask(request: Parameters<typeof bridge.updateScheduledTask>[0]) {
    try {
      const updated = await bridge.updateScheduledTask(request);
      setScheduledTasks((current) => replaceScheduledTask(current, updated));
      setScheduledTaskMutationError(false);
    } catch (error) {
      setScheduledTaskMutationError(true);
      throw error;
    }
  }

  async function cancelScheduledTask(request: Parameters<typeof bridge.cancelScheduledTask>[0]) {
    try {
      const cancelled = await bridge.cancelScheduledTask(request);
      setScheduledTasks((current) => replaceScheduledTask(current, cancelled));
      setScheduledTaskMutationError(false);
    } catch (error) {
      setScheduledTaskMutationError(true);
      throw error;
    }
  }

  async function reloadDurableSessions() {
    const sessions = await bridge.listSessions();
    store.dispatch({ type: 'sessions_refreshed', sessions });
    return sessions;
  }

  async function updateManagedSession(session: SessionView, mutation: SessionMutation) {
    try {
      const updated = await bridge.updateSession({ sessionId: session.id, expectedRevision: session.revision, mutation });
      store.dispatch({ type: 'session_replaced', session: updated });
      setSessionManagementError(null);
      return updated;
    } catch (error) {
      let reloadFailed = false;
      try {
        await reloadDurableSessions();
      } catch {
        reloadFailed = true;
      }
      setSessionManagementError(reloadFailed ? 'reloadFailed' : 'reloaded');
      throw error;
    }
  }

  function selectManagedSession(session: SessionView) {
    if (session.unread) void updateManagedSession(session, { type: 'setUnread', unread: false }).catch(() => undefined);
  }

  const sessionActions = {
    onRename: (session: SessionView, title: string) => updateManagedSession(session, { type: 'rename', title }).then(() => undefined),
    onTogglePinned: (session: SessionView) => updateManagedSession(session, { type: 'setPinned', pinned: session.pinnedAt === null }).then(() => undefined),
    onToggleUnread: (session: SessionView) => updateManagedSession(session, { type: 'setUnread', unread: !session.unread }).then(() => undefined),
    onToggleArchived: (session: SessionView) => updateManagedSession(session, { type: 'setArchived', archived: session.archivedAt === null }).then(() => undefined),
    onFork: async (session: SessionView) => {
      try {
        const fork = await bridge.forkSession({ sourceSessionId: session.id, expectedRevision: session.revision });
        store.dispatch({ type: 'session_created', session: fork });
        setActiveView('sessions');
        setSessionManagementError(null);
      } catch (error) {
        let reloadFailed = false;
        try {
          await reloadDurableSessions();
        } catch {
          reloadFailed = true;
        }
        setSessionManagementError(reloadFailed ? 'reloadFailed' : 'reloaded');
        throw error;
      }
    },
    onDelete: async (session: SessionView) => {
      try {
        await bridge.deleteSession({ sessionId: session.id, expectedRevision: session.revision });
        store.dispatch({ type: 'session_removed', sessionId: session.id });
        setSessionManagementError(null);
      } catch (error) {
        let reloadFailed = false;
        try {
          await reloadDurableSessions();
        } catch {
          reloadFailed = true;
        }
        setSessionManagementError(reloadFailed ? 'reloadFailed' : 'reloaded');
        throw error;
      }
    },
  };

  function startNewTask() {
    setWorkflowPacketDraft(null);
    setActiveView('sessions');
    store.dispatch({ type: 'active_session_changed', sessionId: null });
    store.dispatch({ type: 'runtime_changed', runtime: preferredNewTaskRuntime(settings.defaultRuntime, runtimes, workspace.providers) });
  }

  function composeWithRole(roleId: string) {
    if (!activeProject) return;
    const composerKey = activeSession?.id ?? `new:${activeProject.id}:${store.state.runtime}`;
    if (!seedComposerRoleDraft(composerKey, roleId)) return;
    setActiveView('sessions');
  }

  const expertRolesCopy = useMemo<ExpertRolesLabels>(() => ({
    title: t('nav.expertRoles'), description: t('expertRoles.description'), searchLabel: t('expertRoles.searchLabel'), searchPlaceholder: t('expertRoles.searchPlaceholder'),
    domainFilterLabel: t('expertRoles.domainFilter'), engineFilterLabel: t('expertRoles.engineFilter'), allDomains: t('expertRoles.allDomains'), allEngines: t('expertRoles.allEngines'),
    resultSummary: (visible, total) => t('expertRoles.resultSummary', { visible, total }), renderLimitSummary: (rendered, matching) => t('expertRoles.renderLimitSummary', { rendered, matching }),
    catalogLimitSummary: (indexed, total) => t('expertRoles.catalogLimitSummary', { indexed, total }), listLabel: t('expertRoles.listLabel'), loading: t('expertRoles.loading'),
    error: t('expertRoles.loadError'), retry: t('action.retry'), emptyTitle: t('expertRoles.emptyTitle'), emptyDescription: t('expertRoles.emptyDescription'), noMatchTitle: t('expertRoles.noMatchTitle'),
    noMatchDescription: t('expertRoles.noMatchDescription'), clearFilters: t('expertRoles.clearFilters'), detailEmptyTitle: t('expertRoles.detailEmptyTitle'), detailEmptyDescription: t('expertRoles.detailEmptyDescription'),
    compose: t('expertRoles.compose'), openDefinition: t('expertRoles.openDefinition'), selectRole: (name) => t('expertRoles.selectRole', { name }), composeRole: (name) => t('expertRoles.composeRole', { name }),
    openRole: (name) => t('expertRoles.openRole', { name }), kind: t('expertRoles.kind'), sandboxMode: t('expertRoles.sandboxMode'), reasoningEffort: t('expertRoles.reasoningEffort'),
    discipline: t('expertRoles.discipline'), availability: t('expertRoles.availability'), available: t('expertRoles.available'), unavailable: t('expertRoles.unavailable'), unavailableReason: t('expertRoles.unavailableReason'),
    domainTags: t('expertRoles.domainTags'), supportedEngines: t('expertRoles.supportedEngines'), requiredSkills: t('expertRoles.requiredSkills'), ownedScope: t('expertRoles.ownedScope'), readScope: t('expertRoles.readScope'),
    forbiddenActions: t('expertRoles.forbiddenActions'), validationCommands: t('expertRoles.validationCommands'), noDetails: t('expertRoles.noDetails'), readOnly: t('expertRoles.readOnly'), workspaceWrite: t('expertRoles.workspaceWrite'),
    core: t('expertRoles.core'), specialist: t('expertRoles.specialist'), low: t('expertRoles.low'), medium: t('expertRoles.medium'), high: t('expertRoles.high'), xhigh: t('expertRoles.xhigh'), max: t('expertRoles.max'), ultra: t('expertRoles.ultra'),
  }), [t]);

  const scheduledTasksCopy = useMemo<ScheduledTasksCopy>(() => ({
    title: t('nav.scheduledTasks'), description: t('scheduled.description'), createTask: t('scheduled.create'), loading: t('scheduled.loading'), loadError: t('scheduled.loadError'), retry: t('action.retry'),
    filterLabel: t('scheduled.filterLabel'), filterAll: t('scheduled.filterAll'), statusLabel: t('scheduled.statusLabel'), status: { active: t('scheduled.statusActive'), paused: t('scheduled.statusPaused'), completed: t('status.completed'), failed: t('status.failed'), cancelled: t('status.cancelled') },
    schedule: t('scheduled.schedule'), nextRun: t('scheduled.nextRun'), noNextRun: t('scheduled.noNextRun'), lastRun: t('scheduled.lastRun'), neverRun: t('scheduled.neverRun'), scope: t('scheduled.scope'), runtime: t('scheduled.runtime'),
    edit: t('scheduled.edit'), cancel: t('action.cancel'), enable: t('scheduled.enable'), pause: t('scheduled.pause'), enableTask: (name) => t('scheduled.enableTask', { name }), pauseTask: (name) => t('scheduled.pauseTask', { name }),
    emptyTitle: t('scheduled.emptyTitle'), emptyBody: t('scheduled.emptyBody'), noMatchesTitle: t('scheduled.noMatchesTitle'), noMatchesBody: t('scheduled.noMatchesBody'), clearFilter: t('scheduled.clearFilter'), taskCount: (visible, total) => t('scheduled.taskCount', { visible, total }),
  }), [t]);

  const scheduleProjectionCopy = useMemo<ScheduleProjectionCopy>(() => ({
    locale, once: (date) => t('scheduled.onceAt', { date }), daily: (time, offset) => t('scheduled.dailyAt', { time, offset }), weekly: (days, time, offset) => t('scheduled.weeklyAt', { days, time, offset }),
    weekdays: [t('scheduled.weekdayMon'), t('scheduled.weekdayTue'), t('scheduled.weekdayWed'), t('scheduled.weekdayThu'), t('scheduled.weekdayFri'), t('scheduled.weekdaySat'), t('scheduled.weekdaySun')],
    workspaceScope: t('scheduled.workspaceScope'),
  }), [locale, t]);

  const scheduledTaskDialogCopy = useMemo<ScheduledTaskDialogCopy>(() => ({
    createTitle: t('scheduleDialog.createTitle'), editTitle: t('scheduleDialog.editTitle'), cancelTitle: t('scheduleDialog.cancelTitle'), cancelBody: (title) => t('scheduleDialog.cancelBody', { title }),
    title: t('scheduleDialog.title'), prompt: t('scheduleDialog.prompt'), replacementPrompt: t('scheduleDialog.replacementPrompt'), replacementPromptHint: t('scheduleDialog.replacementPromptHint'), cadence: t('scheduleDialog.cadence'),
    once: t('scheduleDialog.once'), daily: t('scheduleDialog.daily'), weekly: t('scheduleDialog.weekly'), runAt: t('scheduleDialog.runAt'), hour: t('scheduleDialog.hour'), minute: t('scheduleDialog.minute'), utcOffset: t('scheduleDialog.utcOffset'),
    weekdays: t('scheduleDialog.weekdays'), weekdaysHint: t('scheduleDialog.weekdaysHint'), scope: t('scheduleDialog.scope'), workspace: t('scheduleDialog.workspace'), project: t('scheduleDialog.project'), session: t('scheduleDialog.session'),
    runtime: t('scheduleDialog.runtime'), enabled: t('scheduleDialog.enabled'), save: t('scheduleDialog.save'), confirmCancel: t('scheduleDialog.confirmCancel'), close: t('action.close'), submitError: t('scheduleDialog.submitError'),
  }), [t]);

  const settingsCopy = useMemo<SettingsCopy>(() => ({
    title: t('settings.title'), description: t('settings.description'),
    sections: { navigationLabel: t('settings.sectionsNavigation'), general: t('settings.sectionGeneral'), runtime: t('settings.sectionRuntime'), providers: t('settings.sectionProviders'), mcp: t('settings.sectionMcp'), shortcuts: t('settings.sectionShortcuts') },
    general: { title: t('settings.generalTitle'), description: t('settings.generalDescription'), language: t('settings.language'), defaultRuntime: t('settings.defaultRuntime'), safetyMode: t('settings.safetyMode'), governedDeveloper: t('settings.governedDeveloper'), save: t('action.save'), saved: t('settings.saved'), saveError: t('settings.saveError') },
    runtime: { title: t('settings.runtimeTitle'), description: t('settings.runtimeDescription'), codex: t('runtime.codexCli'), provider: t('runtime.openaiCompatible'), hermes: t('settings.hermesAgent'), ready: t('runtime.ready'), unverified: t('settings.notProbed'), unavailable: t('runtime.unavailable'), toolsAvailable: t('settings.toolsAvailable'), toolsUnavailable: t('settings.toolsUnavailable'), modelBoundaryTitle: t('settings.modelBoundaryTitle'), modelBoundaryDescription: t('settings.modelBoundaryDescription') },
    provider: { title: t('settings.providerTitle'), description: t('settings.providerDescription'), savedPreset: t('settings.savedPreset'), newPreset: t('settings.newChannel'), name: t('settings.channelName'), baseUrl: t('settings.baseUrl'), baseUrlHint: t('settings.baseUrlHint'), model: t('provider.model'), protocol: t('settings.protocol'), protocolName: t('settings.protocolName'), credential: t('provider.credential'), credentialHint: t('settings.credentialHint'), transientTitle: t('settings.transientTitle'), transientDescription: t('settings.transientDescription'), save: t('settings.saveChannel'), probe: t('settings.probeProvider'), cancelProbe: t('settings.cancelProbe'), saved: t('settings.savedProbeRequired'), saveFailed: t('settings.channelSaveFailed'), probeFailed: t('settings.providerProbeFailed'), unconfigured: t('status.unconfigured'), unverified: t('status.unverified'), connected: t('status.connected'), limited: t('status.limited'), failed: t('status.failed'), capabilitiesObserved: (count) => t('settings.capabilitiesObserved', { count }) },
    mcp: { title: t('settings.mcpTitle'), description: t('settings.mcpDescription'), endpoint: t('settings.mcpEndpoint'), endpointHint: t('settings.mcpEndpointHint'), project: t('settings.projectIdentity'), noProject: t('settings.noProject'), readOnlyTitle: t('settings.readOnlyBoundary'), readOnlyDescription: t('settings.readOnlyBoundaryDescription'), webUnavailable: t('settings.mcpWebUnavailable'), bridgeUnavailable: t('settings.mcpBridgeUnavailable'), probe: t('settings.probeMcp'), cancelProbe: t('settings.cancelProbe'), probeFailed: t('settings.mcpProbeFailed'), unconfigured: t('status.unconfigured'), unverified: t('status.unverified'), connected: t('status.connected'), limited: t('status.limited'), failed: t('status.failed'), capabilitiesObserved: (count) => t('settings.capabilitiesObserved', { count }) },
    shortcuts: { title: t('settings.shortcutsTitle'), description: t('settings.shortcutsDescription'), verifiedOnly: t('settings.shortcutsVerifiedOnly'), keysColumn: t('settings.keysColumn'), actionColumn: t('settings.actionColumn'), sendPrompt: t('settings.sendPromptShortcut'), openSkills: t('settings.openSkillsShortcut') },
  }), [t]);

  async function sendTask(submission: AIDockSendPayload) {
    if (!activeProject || sendLockedRef.current) return;
    if (submission.attachments.length > 0) throw new Error('attachments_unavailable');
    const runtime = store.state.runtime;
    const runtimeInfo = runtimes.find((item) => item.id === runtime);
    if (!runtimeInfo || runtimeInfo.status === 'unavailable' || runtime === 'hermes') throw new Error('runtime_unavailable');
    const provider = runtime === 'openai-compatible' ? providerRequestContext(submission.providerContext) : undefined;
    if (runtime === 'openai-compatible' && !provider) throw new Error('provider_not_configured');
    sendLockedRef.current = true;
    const requestGeneration = eventGenerationRef.current + 1;
    eventGenerationRef.current = requestGeneration;
    store.dispatch({ type: 'event_generation_advanced', generation: requestGeneration });
    try {
      await ensureTaskSubscription();
      let session = activeSession;
      let continuation = true;
      if (!session) {
        continuation = false;
        session = await bridge.createSession({
          projectId: activeProject.id,
          title: submission.prompt.split(/\r?\n/, 1)[0].slice(0, 200),
          runtime,
          locale,
        });
        if (!mountedRef.current || eventGenerationRef.current !== requestGeneration) return;
        store.dispatch({ type: 'session_created', session });
      }
      const generation = requestGeneration;
      activeOwnerRef.current = { generation, sessionId: session.id, runtime, taskId: null };
      store.dispatch({
        type: 'message_added',
        sessionId: session.id,
        message: { id: `user:${generation}:${Date.now()}`, role: 'user', content: submission.prompt, timestamp: new Date().toISOString() },
      });
      const request = createStartTaskRequest({
        sessionId: session.id,
        prompt: submission.prompt,
        ...(provider?.providerId ? { providerId: provider.providerId } : {}),
        ...(provider?.model ? { model: provider.model } : {}),
        ...(provider?.credential ? { credential: provider.credential } : {}),
        ...(submission.skillIds.length > 0 ? { skillIds: submission.skillIds } : {}),
      });
      const started = await (continuation ? bridge.sendSessionTurn(request) : bridge.startTask(request));
      const owner = activeOwnerRef.current;
      if (!mountedRef.current || !owner || owner.generation !== generation || eventGenerationRef.current !== generation) return;
      if (started.sessionId !== session.id || (owner.taskId !== null && owner.taskId !== started.taskId)) return;
      if (owner.taskId === null) {
        owner.taskId = started.taskId;
        store.dispatch({ type: 'task_registered', taskId: started.taskId, sessionId: session.id, runtime, generation });
      }
    } catch (error) {
      activeOwnerRef.current = null;
      throw error;
    } finally {
      if (!activeOwnerRef.current) sendLockedRef.current = false;
    }
  }

  async function startWorkPacket(packet: WorkPacket) {
    if (sendLockedRef.current) return;
    const runtime = packet.runtime;
    const retryAttempt = ['failed', 'interrupted', 'blocked', 'completed'].includes(packet.status);
    const runtimeInfo = runtimes.find((item) => item.id === runtime);
    if (!runtimeInfo || runtimeInfo.status === 'unavailable' || runtime === 'hermes') throw new Error('runtime_unavailable');
    const requiresNewSession = !activeSession || retryAttempt || activeSession.activeTaskId !== null;
    if (!requiresNewSession && activeSession.runtime !== runtime) throw new Error('packet_binding');
    if (activeTask && !['completed', 'failed', 'cancelled', 'interrupted'].includes(activeTask.status)) throw new Error('session_has_task');
    sendLockedRef.current = true;
    const generation = eventGenerationRef.current + 1;
    eventGenerationRef.current = generation;
    store.dispatch({ type: 'event_generation_advanced', generation });
    try {
      await ensureTaskSubscription();
      let session = requiresNewSession ? null : activeSession;
      if (!session) {
        if (!activeProject) throw new Error('project_missing');
        session = await bridge.createSession({ projectId: activeProject.id, title: packet.title, runtime, locale });
        if (!mountedRef.current || eventGenerationRef.current !== generation) return;
        store.dispatch({ type: 'session_created', session });
      }
      activeOwnerRef.current = { generation, sessionId: session.id, runtime, taskId: null };
      store.dispatch({
        type: 'message_added',
        sessionId: session.id,
        message: { id: `packet:${packet.id}:${generation}`, role: 'user', content: packet.prompt, timestamp: new Date().toISOString() },
      });
      const configuredProvider = runtime === 'openai-compatible'
        ? workspace.providers.find((item) => item.id === providerRuntimeContext.providerId) ?? workspace.providers[0]
        : undefined;
      const provider = configuredProvider && {
        providerId: configuredProvider.id,
        model: providerRuntimeContext.providerId === configuredProvider.id && providerRuntimeContext.model
          ? providerRuntimeContext.model
          : configuredProvider.model,
        credential: providerRuntimeContext.providerId === configuredProvider.id && providerRuntimeContext.credential
          ? providerRuntimeContext.credential
          : undefined,
      };
      const request = {
        projectId: packet.projectId,
        packetId: packet.id,
        expectedRevision: packet.revision,
        sessionId: session.id,
        ...(provider ? { providerId: provider.providerId, model: provider.model, ...(provider.credential ? { credential: provider.credential } : {}) } : {}),
      };
      const started = retryAttempt
        ? await bridge.retryWorkPacket(request)
        : await bridge.startWorkPacket(request);
      const owner = activeOwnerRef.current;
      if (!mountedRef.current || !owner || owner.generation !== generation || eventGenerationRef.current !== generation) return;
      if (started.sessionId !== session.id || (owner.taskId !== null && owner.taskId !== started.taskId)) return;
      if (owner.taskId === null) {
        owner.taskId = started.taskId;
        store.dispatch({ type: 'task_registered', taskId: started.taskId, sessionId: session.id, runtime, generation });
      }
    } catch (error) {
      activeOwnerRef.current = null;
      throw error;
    } finally {
      if (!activeOwnerRef.current) sendLockedRef.current = false;
    }
  }

  async function cancelTask() {
    const owner = activeOwnerRef.current;
    if (!owner?.taskId) return;
    await bridge.cancelTask({ taskId: owner.taskId });
    if (activeOwnerRef.current !== owner) return;
    retiredTaskIdsRef.current.add(owner.taskId);
    activeOwnerRef.current = null;
    sendLockedRef.current = false;
    store.dispatch({ type: 'task_cancelled_local', taskId: owner.taskId, generation: owner.generation, timestamp: new Date().toISOString() });
  }

  async function respondToolApproval(request: RespondToolApprovalRequest) {
    const owner = activeOwnerRef.current;
    if (!owner || owner.taskId !== request.taskId || owner.sessionId !== request.sessionId || owner.runtime !== store.state.runtime) {
      throw new Error('approval_stale');
    }
    await bridge.respondToolApproval(request);
  }

  function changeRuntime(runtime: RuntimeId) {
    if (runtime === store.state.runtime) return;
    store.dispatch({ type: 'runtime_changed', runtime });
  }

  function renderCenter() {
    if (loading) {
      return <div className="center-state" aria-live="polite"><Spinner label={t('error.loadWorkspace')} /></div>;
    }
    if (loadError) {
      return (
        <div className="center-state">
          <MessageBar intent="error" role="alert"><MessageBarBody>{t('error.loadWorkspace')} {t('error.retryHint')}</MessageBarBody></MessageBar>
          <Button onClick={() => setReloadGeneration((current) => current + 1)}>{t('action.retry')}</Button>
        </div>
      );
    }
    if (activeView === 'settings') {
      return <SettingsPanel settings={settings} runtimes={runtimes} providers={workspace.providers} projects={workspace.projects} native={runtimeMode === 'native'} onSave={saveSettings} onSaveProvider={saveProvider} onProbeProvider={probeProvider} onProbeMcp={bridge.probeMcp} copy={settingsCopy} />;
    }
    if (activeView === 'backend') {
      return <BackendPanel />;
    }
    if (activeView === 'expertRoles') {
      return (
        <ExpertRolesPanel roles={projectExpertRoles(expertRoles)} status={expertRolesStatus} locale={locale} labels={expertRolesCopy} onRetry={loadExpertRoles} onComposeRole={activeProject ? composeWithRole : undefined} />
      );
    }
    if (activeView === 'scheduledTasks') {
      return (
        <>
          {scheduledTaskMutationError && <MessageBar intent="error" role="alert"><MessageBarBody>{t('scheduled.mutationError')}</MessageBarBody></MessageBar>}
          <ScheduledTasksPanel
            tasks={projectScheduledTasks(scheduledTasks, workspace, store.state.sessions, scheduleProjectionCopy)}
            status={scheduledTasksStatus}
            locale={locale}
            copy={scheduledTasksCopy}
            onRetry={loadScheduledTasks}
            onCreate={() => { setScheduledTaskMutationError(false); setScheduledTaskDialog({ type: 'create' }); }}
            onEdit={(task) => { const raw = scheduledTasks.find((item) => item.id === task.id); if (raw) { setScheduledTaskMutationError(false); setScheduledTaskDialog({ type: 'edit', task: raw }); } }}
            onToggle={(task, enabled) => { const raw = scheduledTasks.find((item) => item.id === task.id); if (raw) void updateScheduledTask({ id: raw.id, expectedRevision: raw.revision, enabled }).catch(() => undefined); }}
            onCancel={(task) => { const raw = scheduledTasks.find((item) => item.id === task.id); if (raw) { setScheduledTaskMutationError(false); setScheduledTaskDialog({ type: 'cancel', task: raw }); } }}
          />
          {scheduledTaskDialog && (
            <ScheduledTaskDialog open mode={scheduledTaskDialog} projects={workspace.projects} sessions={store.state.sessions} defaultRuntime={settings.defaultRuntime} copy={scheduledTaskDialogCopy} onOpenChange={(open) => { if (!open) setScheduledTaskDialog(null); }} onCreate={createScheduledTask} onUpdate={updateScheduledTask} onCancel={cancelScheduledTask} />
          )}
        </>
      );
    }
    if (!activeProject) {
      return (
        <section className="center-state empty-work-surface">
          <ChatMultiple24Regular aria-hidden="true" />
          <h1>{t('empty.sessionTitle')}</h1>
          <p>{t('empty.projectBody')}</p>
          <ol className="empty-project-guide" aria-label={t('empty.gettingStarted')}>
            <li><span>1</span><div><strong>{t('empty.step.registerTitle')}</strong><small>{t('empty.step.registerBody')}</small></div></li>
            <li><span>2</span><div><strong>{t('empty.step.packetTitle')}</strong><small>{t('empty.step.packetBody')}</small></div></li>
            <li><span>3</span><div><strong>{t('empty.step.reviewTitle')}</strong><small>{t('empty.step.reviewBody')}</small></div></li>
          </ol>
          <div className="empty-work-actions">
            <Button
              appearance="primary"
              icon={<FolderOpen24Regular aria-hidden="true" />}
              onClick={requestProjectRegister}
            >
              {t('action.createProject')}
            </Button>
            <Button appearance="secondary" disabled>{t('action.newSession')}</Button>
          </div>
        </section>
      );
    }
    const planningOpen = planningProjectId === activeProject.id;
    return (
      <section className="project-execution-workspace" aria-label={t('project.executionWorkspace')}>
        <header className="project-execution-header">
          <div>
            <h1>{t('project.executionTitle')}</h1>
            <p>{t('project.executionDescription')}</p>
          </div>
          <Button
            appearance="subtle"
            icon={<History24Regular aria-hidden="true" />}
            aria-expanded={planningOpen}
            onClick={() => setPlanningProjectId(planningOpen ? null : activeProject.id)}
          >
            {t(planningOpen ? 'project.hidePlanningHistory' : 'project.planningHistory')}
          </Button>
        </header>
        {planningOpen && <section className="project-planning-history"><MilestonesPanel projectId={activeProject.id} locale={locale} /></section>}
        <div className="project-execution-grid">
          <WorkPacketPanel
        projectId={activeProject.id}
        runtime={store.state.runtime}
        locale={locale}
        api={bridge}
        session={activeSession}
        taskBusy={Boolean(activeTask && !['completed', 'failed', 'cancelled', 'interrupted'].includes(activeTask.status))}
        refreshToken={packetRefreshToken}
        onStart={startWorkPacket}
        onPacketChange={setActivePacket}
        initialDraft={workflowPacketDraft}
        runtimeReady={runtimes.some((item) => item.id === (activePacket?.runtime ?? store.state.runtime) && item.status !== 'unavailable')
          && ((activePacket?.runtime ?? store.state.runtime) !== 'openai-compatible' || workspace.providers.length > 0)}
        onConfigureRuntime={() => setActiveView('settings')}
          />
          <div className="project-assistant-surface">
            <AIDock
        sessionId={activeSession?.id ?? null}
        sessionTitle={activeSession?.title ?? t('empty.sessionTitle')}
        projectId={activeProject.id}
        projectName={activeProject.name}
        runtime={store.state.runtime}
        runtimes={runtimes}
        providers={workspace.providers}
        sessionCredentials={providerSessionCredentials}
        messages={activeSession ? (store.state.messagesBySession[activeSession.id] ?? []) : []}
        taskStatus={taskStatus}
        task={activeTask}
        onSend={sendTask}
        onCancel={cancelTask}
        onApproval={respondToolApproval}
        onUserInput={() => undefined}
        onRuntimeChange={changeRuntime}
        onSkills={() => undefined}
        onContext={() => store.dispatch({ type: 'right_pane_tab_changed', tab: 'files' })}
        onPreparePacket={setWorkflowPacketDraft}
        onProviderContextChange={handleProviderContextChange}
            />
          </div>
        </div>
      </section>
    );
  }

  const rightPane = (
    <ProjectContextPane
      projectId={store.state.activeProjectId}
      sessionId={store.state.activeSessionId}
      activeTab={store.state.rightPaneTab}
      files={store.state.files}
      changes={store.state.changes}
      results={store.state.results}
      onTabChange={(tab) => store.dispatch({ type: 'right_pane_tab_changed', tab })}
      onRefreshFiles={refreshProjectFiles}
      onRefreshChanges={refreshSessionChanges}
      onRefreshResults={refreshSessionResults}
      readPacketArtifact={activePacket && activeSession && activePacket.attemptId === activeSession.activeTaskId
        ? (artifactPath) => bridge.readPacketArtifact({ projectId: activePacket.projectId, packetId: activePacket.id, sessionId: activeSession.id, artifactPath })
        : undefined}
    />
  );

  return (
    <FluentProvider theme={studioTheme} className="app-provider">
      <AppShell
        store={store}
        projects={workspace.projects}
        activeView={activeView}
        onNavigate={setActiveView}
        onNewTask={startNewTask}
        onSessionSelect={selectManagedSession}
        sessionActions={sessionActions}
        onRegisterProject={registerProject}
        onPickProjectFolder={bridge.pickProjectFolder}
        projectRegisterOpen={projectRegisterOpen}
        onProjectRegisterOpenChange={setProjectRegisterOpen}
        onRequestProjectRegister={requestProjectRegister}
        center={(
          <>
            {sessionManagementError && (
              <MessageBar className="session-management-error" intent="error" role="alert">
                <MessageBarBody>{t(sessionManagementError === 'reloadFailed' ? 'session.mutationReloadFailed' : 'session.mutationError')}</MessageBarBody>
              </MessageBar>
            )}
            {renderCenter()}
          </>
        )}
        rightPane={rightPane}
        settings={settings}
        runtimes={runtimes}
      />
    </FluentProvider>
  );
}
