import { describe, expect, it } from 'vitest';
import type { ExpertRoleProjection, ScheduledTaskView, SessionView, Workspace } from './types';
import {
  createLatestRequestGate,
  projectExpertRoles,
  projectScheduledTasks,
  type ScheduleProjectionCopy,
} from './rendererProjections';

const workspace: Workspace = {
  schemaVersion: 2,
  providers: [],
  projects: [{
    id: 'project-1',
    name: 'Arena',
    canonicalPath: 'D:\\Games\\Arena',
    unityVersion: '6000.3',
    registeredAt: '2026-09-09T00:00:00Z',
  }],
  ideas: [],
};

const sessions: SessionView[] = [{
  id: 'session-1',
  projectId: 'project-1',
  title: 'Combat pass',
  runtime: 'codex-cli',
  locale: 'en-US',
  status: 'idle',
  activeTaskId: null,
  createdAt: '2026-09-09T00:00:00Z',
  updatedAt: '2026-09-09T00:00:00Z',
  revision: 1,
  pinnedAt: null,
  unread: false,
  archivedAt: null,
  forkedFromSessionId: null,
  messages: [],
}];

const copy: ScheduleProjectionCopy = {
  locale: 'en-US',
  once: (date) => `Once at ${date}`,
  daily: (time, offset) => `Daily at ${time} ${offset}`,
  weekly: (days, time, offset) => `Weekly on ${days} at ${time} ${offset}`,
  weekdays: ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'],
  workspaceScope: 'Entire workspace',
};

function task(overrides: Partial<ScheduledTaskView>): ScheduledTaskView {
  return {
    id: 'schedule-1',
    title: 'Nightly checks',
    promptSummary: 'Run bounded checks',
    cadence: { type: 'daily', hour: 9, minute: 5, utcOffsetMinutes: 420 },
    enabled: true,
    scope: { type: 'workspace' },
    runtime: 'codex-cli',
    status: 'active',
    revision: 7,
    nextRunAt: '2026-09-10T02:05:00Z',
    lastRunAt: null,
    createdAt: '2026-09-09T00:00:00Z',
    updatedAt: '2026-09-09T00:00:00Z',
    ...overrides,
  };
}

describe('renderer projections', () => {
  it('maps backend role availability without leaking backend-only content', () => {
    const backendRole: ExpertRoleProjection = {
      id: 'qa-verifier',
      name: 'QA Verifier',
      description: 'Safe public description',
      kind: 'core',
      sandboxMode: 'read-only',
      reasoningEffort: 'high',
      requiredSkills: [],
      ownedScopePatterns: [],
      readScopePatterns: ['**'],
      forbiddenActions: [],
      validationCommands: ['npm test'],
      domainTags: ['qa'],
      supportedEngines: ['any'],
      availability: 'unavailable',
      localeText: {},
    };

    const [role] = projectExpertRoles([backendRole]);

    expect(role.availability).toEqual({ status: 'unavailable' });
    expect(role.id).toBe('qa-verifier');
    expect(JSON.stringify(role)).not.toContain('promptBody');
    expect(JSON.stringify(role)).not.toContain('credential');
    expect(projectExpertRoles([{ ...backendRole, id: '../unsafe-role' }])).toEqual([]);
  });

  it('formats once, daily, and weekly cadence and resolves workspace, project, and session scope labels', () => {
    const projected = projectScheduledTasks([
      task({ id: 'once', cadence: { type: 'once', runAt: '2026-09-10T09:30:00Z' }, scope: { type: 'workspace' } }),
      task({ id: 'daily', cadence: { type: 'daily', hour: 9, minute: 5, utcOffsetMinutes: 420 }, scope: { type: 'project', projectId: 'project-1' } }),
      task({ id: 'weekly', cadence: { type: 'weekly', weekdays: [1, 3, 5], hour: 22, minute: 15, utcOffsetMinutes: -300 }, scope: { type: 'session', sessionId: 'session-1' } }),
    ], workspace, sessions, copy);

    expect(projected[0]).toMatchObject({ id: 'once', cadence: expect.stringContaining('Once at'), projectName: 'Entire workspace' });
    expect(projected[1]).toMatchObject({ id: 'daily', cadence: 'Daily at 09:05 UTC+07:00', projectId: 'project-1', projectName: 'Arena' });
    expect(projected[2]).toMatchObject({ id: 'weekly', cadence: 'Weekly on Mon, Wed, Fri at 22:15 UTC-05:00', projectId: 'project-1', projectName: 'Arena', sessionId: 'session-1' });
    expect(projected.every((item) => !('revision' in item))).toBe(true);
    expect(JSON.stringify(projected)).not.toContain('D:\\\\Games');
  });

  it('rejects late retry and post-unmount catalog commits', () => {
    const gate = createLatestRequestGate();
    const first = gate.begin();
    const retry = gate.begin();

    expect(gate.isCurrent(first)).toBe(false);
    expect(gate.isCurrent(retry)).toBe(true);

    gate.dispose();
    expect(gate.isCurrent(retry)).toBe(false);
  });
});
