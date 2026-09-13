import { describe, expect, it } from 'vitest';
import { createTaskEventState } from './types';
import { reduceTaskEvent } from './taskEvents';
import type { TaskEvent } from './types';

const event = (sequence: number, kind: TaskEvent['kind']): TaskEvent => ({ schemaVersion: 1, taskId: 'task-1', sessionId: 'session-1', sequence, timestamp: '2026-09-09T00:00:00Z', runtime: 'codex-cli', kind });

describe('task event reducer', () => {
  it('covers all event kinds and produces a stable terminal task', () => {
    let state = createTaskEventState(['task-1']);
    const kinds: TaskEvent['kind'][] = [
      { type: 'taskStarted' }, { type: 'assistantDelta', text: 'a' }, { type: 'assistantMessage', text: 'answer' },
      { type: 'toolStarted', label: 'read' }, { type: 'toolFinished', label: 'read', status: 'ok' },
      { type: 'approvalRequested', action: 'write', risk: 'medium' }, { type: 'userInputRequested', prompt: 'continue?' },
      { type: 'fileChangeObserved', path: 'src/lib.rs', kind: 'modified' },
      { type: 'commandResult', command: 'cargo test', exitCode: 0, artifactPath: 'target' },
      { type: 'runtimeWarning', code: 'slow', message: 'slow runtime' }, { type: 'taskCompleted' },
    ];
    kinds.forEach((kind, index) => { state = reduceTaskEvent(state, event(index + 1, kind)); });
    expect(state.tasks['task-1'].status).toBe('completed');
    expect(state.tasks['task-1'].text).toBe('answer');
    expect(state.tasks['task-1'].fileChanges).toHaveLength(1);
    expect(state.tasks['task-1'].commands[0].exitCode).toBe(0);
    expect(state.tasks['task-1'].warnings).toHaveLength(1);
  });

  it('ignores stale and inactive events', () => {
    const state = createTaskEventState(['task-1']);
    const active = reduceTaskEvent(state, event(2, { type: 'taskStarted' }));
    expect(reduceTaskEvent(active, event(1, { type: 'taskCancelled' }))).toBe(active);
    expect(reduceTaskEvent(active, { ...event(3, { type: 'taskCompleted' }), taskId: 'other' })).toBe(active);
  });

  it('ignores every higher-sequence event after terminal status', () => {
    const state = createTaskEventState(['task-1']);
    const completed = reduceTaskEvent(state, event(1, { type: 'taskCompleted' }));
    expect(reduceTaskEvent(completed, event(2, { type: 'assistantDelta', text: 'late' }))).toBe(completed);
  });

  it('keeps multiple tool calls keyed by call id and enriches only the matching call', () => {
    let state = createTaskEventState(['task-1']);
    state = reduceTaskEvent(state, event(1, {
      type: 'toolStarted', label: 'Read project text', callId: 'call-read',
      toolName: 'read_project_text', argumentsSummary: 'src/main.ts', truncated: false,
    }));
    state = reduceTaskEvent(state, event(2, {
      type: 'toolStarted', label: 'Run project check', callId: 'call-check',
      toolName: 'run_project_check', argumentsSummary: 'cargo_test_workspace',
    }));
    state = reduceTaskEvent(state, event(3, {
      type: 'toolFinished', label: 'Read project text', callId: 'call-read',
      toolName: 'read_project_text', status: 'finished', summary: '256 bytes',
      diffPreview: '@@ safe preview @@', durationMs: 27, truncated: true,
    }));

    expect(state.tasks['task-1'].toolActivities).toEqual([
      {
        callId: 'call-read', label: 'Read project text', toolName: 'read_project_text',
        status: 'finished', argumentsSummary: 'src/main.ts', resultSummary: '256 bytes',
        diffPreview: '@@ safe preview @@', durationMs: 27, truncated: true,
      },
      {
        callId: 'call-check', label: 'Run project check', toolName: 'run_project_check',
        status: 'started', argumentsSummary: 'cargo_test_workspace',
      },
    ]);
  });

  it('maps the backend success wire status to a finished tool activity', () => {
    let state = createTaskEventState(['task-1']);
    state = reduceTaskEvent(state, event(1, {
      type: 'toolStarted', label: 'list_project_files', callId: 'call-list',
      toolName: 'list_project_files', argumentsSummary: 'project-1', truncated: false,
    }));
    state = reduceTaskEvent(state, event(2, {
      type: 'toolFinished', label: 'list_project_files', status: 'success',
      callId: 'call-list', toolName: 'list_project_files',
      summary: 'Tool completed successfully.', durationMs: 12, truncated: false,
    }));

    expect(state.tasks['task-1'].toolActivities).toEqual([
      {
        callId: 'call-list', label: 'list_project_files', toolName: 'list_project_files',
        status: 'finished', argumentsSummary: 'project-1',
        resultSummary: 'Tool completed successfully.', diffPreview: undefined,
        durationMs: 12, truncated: false,
      },
    ]);
  });

  it('binds approval identity and ignores a late resolution for a replaced approval', () => {
    let state = createTaskEventState(['task-1']);
    state = reduceTaskEvent(state, event(1, {
      type: 'approvalRequested', action: 'Read src/main.ts', risk: 'projectRead',
      approvalId: 'approval-1', callId: 'call-1', toolName: 'read_project_text',
      planDigest: 'digest-1', revision: 1, expiresAt: '2026-09-09T00:05:00Z',
      targetPaths: ['src/main.ts'], preview: 'src/main.ts · 256 bytes',
    }));
    expect(state.tasks['task-1']).toMatchObject({
      status: 'waitingApproval',
      approval: {
        approvalId: 'approval-1', callId: 'call-1', toolName: 'read_project_text',
        planDigest: 'digest-1', revision: 1, risk: 'projectRead', state: 'pending',
        targetPaths: ['src/main.ts'], preview: 'src/main.ts · 256 bytes',
      },
    });

    state = reduceTaskEvent(state, event(2, {
      type: 'approvalResolved', approvalId: 'approval-1', resolution: 'approved',
    }));
    expect(state.tasks['task-1']).toMatchObject({ status: 'running', approval: { state: 'approved' } });

    state = reduceTaskEvent(state, event(3, {
      type: 'approvalRequested', action: 'Run tests', risk: 'process',
      approvalId: 'approval-2', callId: 'call-2', toolName: 'run_project_check',
      planDigest: 'digest-2', revision: 2, expiresAt: '2026-09-09T00:06:00Z',
      targetPaths: [],
    }));
    const current = state.tasks['task-1'];
    state = reduceTaskEvent(state, event(4, {
      type: 'approvalResolved', approvalId: 'approval-1', resolution: 'denied',
    }));
    expect(state.tasks['task-1']).toEqual({ ...current, sequence: 4 });
  });

  it('keeps bounded broker command evidence separate from runtime-reported results', () => {
    const state = reduceTaskEvent(createTaskEventState(['task-1']), event(1, {
      type: 'commandResult', command: 'cargo test --workspace', exitCode: 0,
      durationMs: 1234, summary: '42 tests passed', truncated: true, source: 'broker',
    }));
    expect(state.tasks['task-1'].commands[0]).toEqual({
      command: 'cargo test --workspace', exitCode: 0, artifactPath: undefined,
      durationMs: 1234, summary: '42 tests passed', truncated: true, source: 'broker',
    });
  });

  it('projects task_failed task_cancelled as cancelled instead of failed', () => {
    const state = reduceTaskEvent(createTaskEventState(['task-1']), event(1, {
      type: 'taskFailed', code: 'task_cancelled', message: 'The task was cancelled.',
    }));

    expect(state.tasks['task-1']).toMatchObject({
      status: 'cancelled',
      error: { code: 'task_cancelled', message: 'The task was cancelled.' },
    });
  });
});
