import { useCallback, useEffect, useReducer, type Dispatch } from 'react';
import type { Locale, RuntimeId, SessionView } from '../types';
import { DEFAULT_LOCALE, useI18n } from '../i18n';
import { initialContextState, reduceContext, type ContextAction } from './contextReducer';
import type { ChangeRecord, FileEntry, ResultRecord, StudioContextState } from './contextTypes';
import { reduceTaskEvent } from './taskEvents';
import type { TaskEvent, TaskStatus, TaskView } from './types';

export type RightPaneTab = 'files' | 'changes' | 'results';

export interface SidebarState {
  collapsed: boolean;
  mobileOpen: boolean;
}

export type MessageRole = 'user' | 'assistant' | 'system' | 'tool';

export interface StudioMessage {
  id: string;
  role: MessageRole;
  content: string;
  taskId?: string;
  timestamp?: string;
}

export interface StudioState extends StudioContextState {
  locale: Locale;
  activeProjectId: string | null;
  activeSessionId: string | null;
  runtime: RuntimeId;
  sessions: SessionView[];
  taskById: Record<string, TaskView>;
  taskOwnerById: Record<string, { sessionId: string; runtime: RuntimeId; generation: number }>;
  eventGeneration: number;
  messagesBySession: Record<string, StudioMessage[]>;
  sidebar: SidebarState;
  rightPaneTab: RightPaneTab;
}

export type StudioAction =
  | { type: 'session_created'; session: SessionView }
  | { type: 'sessionCreated'; session: SessionView }
  | { type: 'session_replaced'; session: SessionView }
  | { type: 'session_removed'; sessionId: string }
  | { type: 'active_session_changed'; sessionId: string | null }
  | { type: 'activeSessionChanged'; sessionId: string | null }
  | { type: 'project_changed'; projectId: string | null }
  | { type: 'projectChanged'; projectId: string | null }
  | { type: 'locale_changed'; locale: Locale }
  | { type: 'localeChanged'; locale: Locale }
  | { type: 'runtime_changed'; runtime: RuntimeId }
  | { type: 'runtimeChanged'; runtime: RuntimeId }
  | { type: 'event_generation_advanced'; generation: number }
  | { type: 'task_registered'; taskId: string; sessionId: string; runtime: RuntimeId; generation: number }
  | { type: 'task_cancelled_local'; taskId: string; generation: number; timestamp: string }
  | { type: 'sessions_refreshed'; sessions: SessionView[] }
  | { type: 'sidebar_toggled' }
  | { type: 'sidebarToggled' }
  | { type: 'sidebar_set'; collapsed: boolean }
  | { type: 'sidebarSet'; collapsed: boolean }
  | { type: 'layout_changed'; layout: Partial<SidebarState> }
  | { type: 'right_pane_tab_changed'; tab: RightPaneTab }
  | { type: 'rightPaneTabChanged'; tab: RightPaneTab }
  | { type: 'message_added'; sessionId: string; message: StudioMessage }
  | { type: 'messageAdded'; sessionId: string; message: StudioMessage }
  | { type: 'task_event'; event: TaskEvent; generation: number }
  | { type: 'taskEvent'; event: TaskEvent; generation: number }
  | { type: 'context'; action: ContextAction }
  | { type: 'files_loading' }
  | { type: 'files_ready'; data: FileEntry[] }
  | { type: 'files_error'; error: string }
  | { type: 'changes_loading' }
  | { type: 'changes_ready'; data: ChangeRecord[] }
  | { type: 'changes_error'; error: string }
  | { type: 'results_loading' }
  | { type: 'results_ready'; data: ResultRecord[] }
  | { type: 'results_error'; error: string }
  | ContextAction;

export const DEFAULT_SIDEBAR: SidebarState = { collapsed: false, mobileOpen: false };

export function createInitialStudioState(overrides: Partial<StudioState> = {}): StudioState {
  return {
    locale: DEFAULT_LOCALE,
    activeProjectId: null,
    activeSessionId: null,
    runtime: 'codex-cli',
    sessions: [],
    taskById: {},
    taskOwnerById: {},
    eventGeneration: 0,
    messagesBySession: {},
    files: { ...initialContextState.files },
    changes: { ...initialContextState.changes },
    results: { ...initialContextState.results },
    sidebar: { ...DEFAULT_SIDEBAR },
    rightPaneTab: 'files',
    ...overrides,
  };
}

function roleFor(value: string): MessageRole {
  return value === 'user' || value === 'assistant' || value === 'system' || value === 'tool' ? value : 'system';
}

function messagesFromSession(session: SessionView): StudioMessage[] {
  return session.messages.map((message, index) => ({
    id: `${session.id}:message:${index}`,
    role: roleFor(message.role),
    content: message.content,
  }));
}

function withSession(state: StudioState, sessionId: string, update: (session: SessionView) => SessionView): SessionView[] {
  return state.sessions.map((session) => session.id === sessionId ? update(session) : session);
}

function taskStatusToSessionStatus(status: TaskStatus): TaskStatus {
  return status;
}

function appendTaskMessage(
  state: StudioState,
  event: TaskEvent,
  previous: TaskView | undefined,
  next: TaskView,
): Record<string, StudioMessage[]> {
  const existing = state.messagesBySession[event.sessionId] ?? [];
  const messages = existing.map((message) => ({ ...message }));
  if (event.kind.type === 'assistantDelta') {
    const index = [...messages].reverse().findIndex((message) => message.role === 'assistant' && message.taskId === event.taskId);
    if (index >= 0) {
      const actual = messages.length - 1 - index;
      messages[actual] = { ...messages[actual], content: `${messages[actual].content}${event.kind.text}` };
    } else {
      messages.push({ id: `${event.taskId}:assistant:${event.sequence}`, role: 'assistant', content: event.kind.text, taskId: event.taskId, timestamp: event.timestamp });
    }
  } else if (event.kind.type === 'assistantMessage') {
    const index = [...messages].reverse().findIndex((message) => message.role === 'assistant' && message.taskId === event.taskId);
    if (index >= 0) {
      const actual = messages.length - 1 - index;
      messages[actual] = { ...messages[actual], content: event.kind.text };
    } else {
      messages.push({ id: `${event.taskId}:assistant:${event.sequence}`, role: 'assistant', content: event.kind.text, taskId: event.taskId, timestamp: event.timestamp });
    }
  }
  // A task can start without a visible assistant message; keeping the map absent avoids noisy state.
  if (messages.length === existing.length && previous?.text === next.text) return state.messagesBySession;
  return { ...state.messagesBySession, [event.sessionId]: messages };
}

function reduceTask(state: StudioState, event: TaskEvent, generation: number): StudioState {
  const owner = state.taskOwnerById[event.taskId];
  if (!owner
    || owner.generation !== generation
    || owner.sessionId !== event.sessionId
    || owner.runtime !== event.runtime) return state;
  const activeTaskIds = new Set(
    Object.values(state.taskById)
      .filter((task) => !['completed', 'failed', 'cancelled', 'interrupted'].includes(task.status))
      .map((task) => task.taskId),
  );
  // A new task's start event is allowed to establish its active identity while existing tasks remain filtered.
  if (event.kind.type === 'taskStarted') activeTaskIds.add(event.taskId);
  const reduced = reduceTaskEvent({ tasks: state.taskById, activeTaskIds }, event);
  if (reduced.tasks === state.taskById) return state;

  const previous = state.taskById[event.taskId];
  const nextTask = reduced.tasks[event.taskId];
  const nextMessages = appendTaskMessage(state, event, previous, nextTask);
  const nextSessions = withSession(state, event.sessionId, (session) => ({
    ...session,
    status: taskStatusToSessionStatus(nextTask.status),
    activeTaskId: event.taskId,
    updatedAt: event.timestamp,
  }));
  return { ...state, taskById: reduced.tasks, messagesBySession: nextMessages, sessions: nextSessions };
}

function reduceContextAction(state: StudioState, action: ContextAction): StudioState {
  const context = reduceContext({ files: state.files, changes: state.changes, results: state.results }, action);
  return { ...state, ...context };
}

export function reduceStudioState(state: StudioState, action: StudioAction): StudioState {
  switch (action.type) {
    case 'session_created':
    case 'sessionCreated': {
      const existing = state.sessions.filter((item) => item.id !== action.session.id);
      return {
        ...state,
        sessions: [action.session, ...existing],
        activeSessionId: action.session.id,
        activeProjectId: action.session.projectId,
        runtime: action.session.runtime,
        messagesBySession: { ...state.messagesBySession, [action.session.id]: messagesFromSession(action.session) },
      };
    }
    case 'session_replaced': {
      if (!state.sessions.some((session) => session.id === action.session.id)) return state;
      return {
        ...state,
        sessions: state.sessions.map((session) => session.id === action.session.id ? action.session : session),
      };
    }
    case 'session_removed': {
      if (!state.sessions.some((session) => session.id === action.sessionId)) return state;
      const removedTaskIds = new Set(
        Object.entries(state.taskOwnerById)
          .filter(([, owner]) => owner.sessionId === action.sessionId)
          .map(([taskId]) => taskId),
      );
      const messagesBySession = Object.fromEntries(
        Object.entries(state.messagesBySession).filter(([sessionId]) => sessionId !== action.sessionId),
      );
      const taskById = Object.fromEntries(
        Object.entries(state.taskById).filter(([taskId]) => !removedTaskIds.has(taskId)),
      );
      const taskOwnerById = Object.fromEntries(
        Object.entries(state.taskOwnerById).filter(([taskId]) => !removedTaskIds.has(taskId)),
      );
      return {
        ...state,
        sessions: state.sessions.filter((session) => session.id !== action.sessionId),
        activeSessionId: state.activeSessionId === action.sessionId ? null : state.activeSessionId,
        messagesBySession,
        taskById,
        taskOwnerById,
      };
    }
    case 'active_session_changed':
    case 'activeSessionChanged': {
      if (action.sessionId === null) return state.activeSessionId === null
        ? state
        : { ...state, activeSessionId: null };
      const session = state.sessions.find((item) => item.id === action.sessionId);
      if (!session) return state;
      return {
        ...state,
        activeSessionId: session.id,
        activeProjectId: session.projectId,
        runtime: session.runtime,
      };
    }
    case 'project_changed':
    case 'projectChanged': {
      const selectedSession = state.activeSessionId
        ? state.sessions.find((session) => session.id === state.activeSessionId)
        : undefined;
      const activeSessionId = selectedSession?.projectId === action.projectId
        ? state.activeSessionId
        : null;
      const changed = state.activeProjectId !== action.projectId || state.activeSessionId !== activeSessionId;
      return changed
        ? { ...state, activeProjectId: action.projectId, activeSessionId }
        : state;
    }
    case 'locale_changed':
    case 'localeChanged':
      return { ...state, locale: action.locale };
    case 'runtime_changed':
    case 'runtimeChanged':
      return state.runtime === action.runtime ? state : { ...state, runtime: action.runtime };
    case 'event_generation_advanced':
      return action.generation > state.eventGeneration ? { ...state, eventGeneration: action.generation } : state;
    case 'task_registered': {
      if (action.generation !== state.eventGeneration) return state;
      const session = state.sessions.find((item) => item.id === action.sessionId);
      if (!session || session.runtime !== action.runtime) return state;
      if (state.taskOwnerById[action.taskId]) return state;
      const queued: TaskView = {
        taskId: action.taskId,
        status: 'queued',
        sequence: 0,
        text: '',
        toolActivities: [],
        fileChanges: [],
        commands: [],
        warnings: [],
      };
      return {
        ...state,
        taskById: { ...state.taskById, [action.taskId]: queued },
        taskOwnerById: {
          ...state.taskOwnerById,
          [action.taskId]: { sessionId: action.sessionId, runtime: action.runtime, generation: action.generation },
        },
        sessions: withSession(state, action.sessionId, (item) => ({ ...item, status: 'queued', activeTaskId: action.taskId })),
      };
    }
    case 'task_cancelled_local': {
      const owner = state.taskOwnerById[action.taskId];
      const task = state.taskById[action.taskId];
      if (!owner || !task || owner.generation !== action.generation) return state;
      const cancelled = { ...task, status: 'cancelled' as const };
      return {
        ...state,
        taskById: { ...state.taskById, [action.taskId]: cancelled },
        sessions: withSession(state, owner.sessionId, (session) => ({ ...session, status: 'cancelled', activeTaskId: action.taskId, updatedAt: action.timestamp })),
      };
    }
    case 'sessions_refreshed': {
      const refreshed = new Map(action.sessions.map((session) => {
        const local = state.sessions.find((item) => item.id === session.id);
        const localTask = local?.activeTaskId ? state.taskById[local.activeTaskId] : undefined;
        return [session.id, localTask && ['completed', 'failed', 'cancelled', 'interrupted'].includes(localTask.status)
          ? { ...session, activeTaskId: local!.activeTaskId }
          : session];
      }));
      const sessions = state.sessions.map((session) => refreshed.get(session.id) ?? session);
      for (const session of action.sessions) {
        if (!sessions.some((item) => item.id === session.id)) sessions.push(session);
      }
      const messagesBySession = { ...state.messagesBySession };
      action.sessions.forEach((session) => { messagesBySession[session.id] = messagesFromSession(session); });
      return { ...state, sessions, messagesBySession };
    }
    case 'sidebar_toggled':
    case 'sidebarToggled':
      return { ...state, sidebar: { ...state.sidebar, collapsed: !state.sidebar.collapsed } };
    case 'sidebar_set':
    case 'sidebarSet':
      return { ...state, sidebar: { ...state.sidebar, collapsed: action.collapsed } };
    case 'layout_changed':
      return { ...state, sidebar: { ...state.sidebar, ...action.layout } };
    case 'right_pane_tab_changed':
    case 'rightPaneTabChanged':
      return { ...state, rightPaneTab: action.tab };
    case 'message_added':
    case 'messageAdded':
      return { ...state, messagesBySession: { ...state.messagesBySession, [action.sessionId]: [...(state.messagesBySession[action.sessionId] ?? []), action.message] } };
    case 'task_event':
    case 'taskEvent':
      return reduceTask(state, action.event, action.generation);
    case 'context':
      return reduceContextAction(state, action.action);
    case 'filesLoading':
    case 'filesReady':
    case 'filesError':
    case 'changesLoading':
    case 'changesReady':
    case 'changesError':
    case 'resultsLoading':
    case 'resultsReady':
    case 'resultsError':
      return reduceContextAction(state, action);
    case 'files_loading':
      return reduceContextAction(state, { type: 'filesLoading' });
    case 'files_ready':
      return reduceContextAction(state, { type: 'filesReady', data: action.data });
    case 'files_error':
      return reduceContextAction(state, { type: 'filesError', error: action.error });
    case 'changes_loading':
      return reduceContextAction(state, { type: 'changesLoading' });
    case 'changes_ready':
      return reduceContextAction(state, { type: 'changesReady', data: action.data });
    case 'changes_error':
      return reduceContextAction(state, { type: 'changesError', error: action.error });
    case 'results_loading':
      return reduceContextAction(state, { type: 'resultsLoading' });
    case 'results_ready':
      return reduceContextAction(state, { type: 'resultsReady', data: action.data });
    case 'results_error':
      return reduceContextAction(state, { type: 'resultsError', error: action.error });
    default:
      return state;
  }
}

export interface StudioStore {
  state: StudioState;
  dispatch: Dispatch<StudioAction>;
}

/** React adapter kept small so components can share the pure reducer in tests. */
export function useStudioStore(initialState: StudioState = createInitialStudioState()): StudioStore {
  const i18n = useI18n();
  const [state, reducerDispatch] = useReducer(reduceStudioState, { ...initialState, locale: i18n.locale });

  useEffect(() => {
    reducerDispatch({ type: 'locale_changed', locale: i18n.locale });
  }, [i18n.locale]);

  const dispatch = useCallback<Dispatch<StudioAction>>((action) => {
    reducerDispatch(action);
    if (action.type === 'locale_changed' || action.type === 'localeChanged') {
      void i18n.setLocale(action.locale).catch(() => undefined);
    }
  }, [i18n.setLocale]);

  return { state, dispatch };
}

export function contextData(state: StudioState): { files: FileEntry[]; changes: ChangeRecord[]; results: ResultRecord[] } {
  return {
    files: state.files.status === 'ready' ? state.files.data : [],
    changes: state.changes.status === 'ready' ? state.changes.data : [],
    results: state.results.status === 'ready' ? state.results.data : [],
  };
}
