import { createElement } from 'react';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { createInitialStudioState, reduceStudioState, useStudioStore } from './store';
import { I18nProvider, useI18n } from '../i18n';
import type { SessionView, WorkspaceSettings } from '../types';
import type { TaskEvent } from './types';

const session: SessionView = {
  id: 'session-1',
  projectId: 'project-1',
  title: 'Combat prototype',
  runtime: 'codex-cli',
  locale: 'en-US',
  status: 'idle',
  activeTaskId: null,
  createdAt: '2026-09-09T00:00:00.000Z',
  updatedAt: '2026-09-09T00:00:00.000Z',
  revision: 1,
  pinnedAt: null,
  unread: false,
  archivedAt: null,
  forkedFromSessionId: null,
  messages: [],
};

const providerSession: SessionView = {
  ...session,
  id: 'session-2',
  projectId: 'project-2',
  title: 'Provider prototype',
  runtime: 'openai-compatible',
};

const event = (sequence: number, kind: TaskEvent['kind']): TaskEvent => ({
  schemaVersion: 1,
  taskId: 'task-1',
  sessionId: session.id,
  sequence,
  timestamp: '2026-09-09T00:00:00.000Z',
  runtime: 'codex-cli',
  kind,
});

function StoreLocaleHarness() {
  const store = useStudioStore();
  const i18n = useI18n();
  return createElement(
    'div',
    null,
    createElement('output', { 'aria-label': 'store-locale' }, store.state.locale),
    createElement('output', { 'aria-label': 'store-settings-label' }, i18n.t('nav.settings')),
    createElement('button', {
      type: 'button',
      onClick: () => store.dispatch({ type: 'locale_changed', locale: 'vi-VN' }),
    }, 'store-select-vi'),
  );
}

describe('studio state reducer', () => {
  it('starts in an English, empty, safe state', () => {
    const state = createInitialStudioState();
    expect(state.locale).toBe('en-US');
    expect(state.runtime).toBe('codex-cli');
    expect(state.activeProjectId).toBeNull();
    expect(state.activeSessionId).toBeNull();
    expect(state.rightPaneTab).toBe('files');
    expect(state.sidebar.collapsed).toBe(false);
  });

  it('creates and selects a session immutably while preserving messages', () => {
    const before = createInitialStudioState();
    const created = reduceStudioState(before, { type: 'session_created', session });
    expect(created).not.toBe(before);
    expect(created.activeSessionId).toBe(session.id);
    expect(created.activeProjectId).toBe(session.projectId);
    expect(created.messagesBySession[session.id]).toEqual([]);
    expect(before.activeSessionId).toBeNull();

    const switched = reduceStudioState(created, { type: 'active_session_changed', sessionId: null });
    expect(switched.activeSessionId).toBeNull();
    expect(switched.messagesBySession[session.id]).toEqual([]);
  });

  it('synchronizes the runtime when switching between sessions', () => {
    const state = createInitialStudioState({
      activeProjectId: session.projectId,
      activeSessionId: session.id,
      runtime: session.runtime,
      sessions: [session, providerSession],
      messagesBySession: { [session.id]: [], [providerSession.id]: [] },
    });

    const selected = reduceStudioState(state, { type: 'active_session_changed', sessionId: providerSession.id });

    expect(selected.activeSessionId).toBe(providerSession.id);
    expect(selected.activeProjectId).toBe(providerSession.projectId);
    expect(selected.runtime).toBe('openai-compatible');
  });

  it('replaces durable session metadata without losing local task ownership or messages', () => {
    const state = createInitialStudioState({
      activeSessionId: session.id,
      sessions: [session],
      messagesBySession: {
        [session.id]: [{ id: 'local-message', role: 'assistant', content: 'Keep me' }],
      },
      taskOwnerById: {
        'task-1': { sessionId: session.id, runtime: session.runtime, generation: 1 },
      },
    });
    const replacement = {
      ...session,
      title: 'Renamed session',
      revision: 2,
      pinnedAt: '2026-09-09T01:00:00.000Z',
    };

    const updated = reduceStudioState(state, { type: 'session_replaced', session: replacement });

    expect(updated.sessions).toEqual([replacement]);
    expect(updated.messagesBySession[session.id]).toEqual(state.messagesBySession[session.id]);
    expect(updated.taskOwnerById).toBe(state.taskOwnerById);
    expect(updated.activeSessionId).toBe(session.id);
  });

  it('removes a session and all locally owned task state without touching other sessions', () => {
    const task = {
      taskId: 'task-1', status: 'completed' as const, sequence: 2, text: 'done', toolActivities: [],
      fileChanges: [], commands: [], warnings: [],
    };
    const otherTask = { ...task, taskId: 'task-2', text: 'keep' };
    const state = createInitialStudioState({
      activeProjectId: session.projectId,
      activeSessionId: session.id,
      sessions: [session, providerSession],
      messagesBySession: { [session.id]: [{ id: 'remove', role: 'assistant', content: 'remove' }], [providerSession.id]: [] },
      taskById: { 'task-1': task, 'task-2': otherTask },
      taskOwnerById: {
        'task-1': { sessionId: session.id, runtime: session.runtime, generation: 1 },
        'task-2': { sessionId: providerSession.id, runtime: providerSession.runtime, generation: 1 },
      },
    });

    const removed = reduceStudioState(state, { type: 'session_removed', sessionId: session.id });

    expect(removed.sessions).toEqual([providerSession]);
    expect(removed.activeSessionId).toBeNull();
    expect(removed.messagesBySession).not.toHaveProperty(session.id);
    expect(removed.messagesBySession).toHaveProperty(providerSession.id);
    expect(removed.taskById).not.toHaveProperty('task-1');
    expect(removed.taskById['task-2']).toBe(otherTask);
    expect(removed.taskOwnerById).not.toHaveProperty('task-1');
    expect(removed.taskOwnerById['task-2'].sessionId).toBe(providerSession.id);
  });

  it('clears a selected session when changing to another project', () => {
    const state = createInitialStudioState({
      activeProjectId: session.projectId,
      activeSessionId: session.id,
      sessions: [session, providerSession],
    });

    const selected = reduceStudioState(state, { type: 'project_changed', projectId: providerSession.projectId });

    expect(selected.activeProjectId).toBe(providerSession.projectId);
    expect(selected.activeSessionId).toBeNull();
  });

  it('changes locale, runtime, layout and context tab through typed actions', () => {
    let state = createInitialStudioState();
    state = reduceStudioState(state, { type: 'locale_changed', locale: 'vi-VN' });
    state = reduceStudioState(state, { type: 'runtime_changed', runtime: 'openai-compatible' });
    state = reduceStudioState(state, { type: 'sidebar_toggled' });
    state = reduceStudioState(state, { type: 'right_pane_tab_changed', tab: 'results' });
    expect(state.locale).toBe('vi-VN');
    expect(state.runtime).toBe('openai-compatible');
    expect(state.sidebar.collapsed).toBe(true);
    expect(state.rightPaneTab).toBe('results');
  });

  it('delegates task events and ignores duplicate sequences', () => {
    let state = createInitialStudioState();
    state = reduceStudioState(state, { type: 'session_created', session });
    state = reduceStudioState(state, { type: 'task_registered', taskId: 'task-1', sessionId: session.id, runtime: 'codex-cli', generation: state.eventGeneration });
    state = reduceStudioState(state, { type: 'task_event', event: event(1, { type: 'taskStarted' }), generation: state.eventGeneration });
    const afterDelta = reduceStudioState(state, { type: 'task_event', event: event(2, { type: 'assistantDelta', text: 'Hello' }), generation: state.eventGeneration });
    const duplicate = reduceStudioState(afterDelta, { type: 'task_event', event: event(2, { type: 'assistantDelta', text: 'bad duplicate' }), generation: state.eventGeneration });
    expect(afterDelta.taskById['task-1'].status).toBe('running');
    expect(afterDelta.taskById['task-1'].text).toBe('Hello');
    expect(duplicate).toBe(afterDelta);
    expect(duplicate.messagesBySession[session.id]).toEqual(expect.arrayContaining([
      expect.objectContaining({ role: 'assistant', content: 'Hello' }),
    ]));
  });

  it('rejects events with an ownership runtime, session or generation mismatch', () => {
    let state = createInitialStudioState();
    state = reduceStudioState(state, { type: 'session_created', session });
    const generation = state.eventGeneration;
    state = reduceStudioState(state, { type: 'task_registered', taskId: 'task-1', sessionId: session.id, runtime: 'codex-cli', generation });
    const wrongRuntime = reduceStudioState(state, { type: 'task_event', event: { ...event(1, { type: 'taskStarted' }), runtime: 'openai-compatible' }, generation });
    expect(wrongRuntime).toBe(state);

    const stale = reduceStudioState(state, { type: 'task_event', event: event(1, { type: 'taskStarted' }), generation: generation + 1 });
    expect(stale).toBe(state);

    const wrongSession = reduceStudioState(state, { type: 'task_event', event: { ...event(1, { type: 'taskStarted' }), sessionId: 'other-session' }, generation });
    expect(wrongSession).toBe(state);
  });

  it('keeps task registration idempotent when start response races the started event', () => {
    let state = createInitialStudioState();
    state = reduceStudioState(state, { type: 'session_created', session });
    const generation = state.eventGeneration;
    state = reduceStudioState(state, { type: 'task_registered', taskId: 'task-1', sessionId: session.id, runtime: 'codex-cli', generation });
    state = reduceStudioState(state, { type: 'task_event', event: event(1, { type: 'taskStarted' }), generation });
    state = reduceStudioState(state, { type: 'task_event', event: event(2, { type: 'assistantDelta', text: 'kept' }), generation });

    const duplicate = reduceStudioState(state, { type: 'task_registered', taskId: 'task-1', sessionId: session.id, runtime: 'codex-cli', generation });

    expect(duplicate).toBe(state);
    expect(duplicate.taskById['task-1'].text).toBe('kept');
    expect(duplicate.taskById['task-1'].sequence).toBe(2);
  });

  it('keeps running ownership and terminal task evidence when navigating away', () => {
    let state = createInitialStudioState({ sessions: [session, providerSession] });
    state = reduceStudioState(state, { type: 'active_session_changed', sessionId: session.id });
    const generation = state.eventGeneration;
    state = reduceStudioState(state, { type: 'task_registered', taskId: 'task-1', sessionId: session.id, runtime: session.runtime, generation });
    state = reduceStudioState(state, { type: 'task_event', event: event(1, { type: 'taskStarted' }), generation });

    const away = reduceStudioState(state, { type: 'active_session_changed', sessionId: providerSession.id });
    const progressed = reduceStudioState(away, { type: 'task_event', event: event(2, { type: 'assistantDelta', text: 'still owned' }), generation });
    const completed = reduceStudioState(progressed, { type: 'task_event', event: event(3, { type: 'taskCompleted' }), generation });

    expect(progressed.taskById['task-1'].text).toBe('still owned');
    expect(completed.sessions.find((item) => item.id === session.id)?.activeTaskId).toBe('task-1');
    expect(completed.taskById['task-1'].status).toBe('completed');
  });

  it('keeps terminal task evidence linked when refreshed history clears the backend active task', () => {
    let state = createInitialStudioState({ sessions: [session] });
    const generation = state.eventGeneration;
    state = reduceStudioState(state, { type: 'task_registered', taskId: 'task-1', sessionId: session.id, runtime: session.runtime, generation });
    state = reduceStudioState(state, { type: 'task_event', event: event(1, { type: 'taskStarted' }), generation });
    state = reduceStudioState(state, { type: 'task_event', event: event(2, { type: 'taskFailed', code: 'check_failed', message: 'Check failed' }), generation });

    const refreshed = reduceStudioState(state, { type: 'sessions_refreshed', sessions: [{ ...session, status: 'failed', activeTaskId: null }] });

    expect(refreshed.sessions[0].activeTaskId).toBe('task-1');
    expect(refreshed.taskById['task-1'].status).toBe('failed');
  });

  it('keeps context collections typed and immutable', () => {
    const before = createInitialStudioState();
    const files = [{ path: 'Assets', size: 0, directory: true, binary: false }];
    const after = reduceStudioState(before, { type: 'files_ready', data: files });
    expect(after.files).toEqual({ status: 'ready', data: files });
    expect(after.files).not.toBe(before.files);
    expect(before.files.status).toBe('empty');
  });

  it('routes a store locale action through the guarded bridge-backed locale flow', async () => {
    let persisted: WorkspaceSettings | undefined;
    const bridge = {
      loadWorkspace: async () => ({
        schemaVersion: 2 as const,
        settings: { locale: 'en-US' as const, safetyMode: 'governed_developer' as const, defaultRuntime: 'codex-cli' as const },
        providers: [],
        projects: [],
        ideas: [],
      }),
      updateSettings: async (settings: WorkspaceSettings) => {
        persisted = settings;
        return settings;
      },
    };
    render(createElement(I18nProvider, { bridge }, createElement(StoreLocaleHarness)));

    await userEvent.click(screen.getByRole('button', { name: 'store-select-vi' }));

    await waitFor(() => expect(screen.getByLabelText('store-locale')).toHaveTextContent('vi-VN'));
    expect(screen.getByLabelText('store-settings-label')).toHaveTextContent('Cài đặt');
    await waitFor(() => expect(persisted?.locale).toBe('vi-VN'));
  });
});
