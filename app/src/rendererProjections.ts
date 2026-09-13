import type { ExpertRole } from './panels/ExpertRolesPanel';
import type { ScheduledTask } from './panels/ScheduledTasksPanel';
import type { ExpertRoleProjection, ScheduleCadence, ScheduledTaskView, SessionView, Workspace } from './types';

const ROLE_ID_PATTERN = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;

export interface ScheduleProjectionCopy {
  locale: string;
  once: (date: string) => string;
  daily: (time: string, offset: string) => string;
  weekly: (days: string, time: string, offset: string) => string;
  weekdays: readonly [string, string, string, string, string, string, string];
  workspaceScope: string;
}

export interface LatestRequestGate {
  begin(): number;
  isCurrent(generation: number): boolean;
  dispose(): void;
}

export function createLatestRequestGate(): LatestRequestGate {
  let generation = 0;
  let active = true;
  return {
    begin: () => ++generation,
    isCurrent: (candidate) => active && candidate === generation,
    dispose: () => { active = false; generation += 1; },
  };
}

export function isValidExpertRoleId(value: string): boolean {
  return value.length <= 128 && ROLE_ID_PATTERN.test(value);
}

export function projectExpertRoles(roles: readonly ExpertRoleProjection[]): ExpertRole[] {
  return roles.flatMap((role) => {
    if (!isValidExpertRoleId(role.id)) return [];
    return [{
      id: role.id,
      name: role.name,
      description: role.description,
      kind: role.kind,
      sandboxMode: role.sandboxMode,
      reasoningEffort: role.reasoningEffort,
      discipline: role.discipline,
      requiredSkills: [...role.requiredSkills],
      ownedScopePatterns: [...role.ownedScopePatterns],
      readScopePatterns: [...role.readScopePatterns],
      forbiddenActions: [...role.forbiddenActions],
      validationCommands: [...role.validationCommands],
      domainTags: [...role.domainTags],
      supportedEngines: [...role.supportedEngines],
      availability: role.availability === 'available' ? { status: 'available' } : { status: 'unavailable' },
      localeText: role.localeText,
    } satisfies ExpertRole];
  });
}

function formatTime(hour: number, minute: number): string {
  return `${String(hour).padStart(2, '0')}:${String(minute).padStart(2, '0')}`;
}

function formatOffset(offsetMinutes: number): string {
  const sign = offsetMinutes < 0 ? '-' : '+';
  const absolute = Math.abs(offsetMinutes);
  return `UTC${sign}${String(Math.floor(absolute / 60)).padStart(2, '0')}:${String(absolute % 60).padStart(2, '0')}`;
}

function formatCadence(cadence: ScheduleCadence, copy: ScheduleProjectionCopy): string {
  if (cadence.type === 'once') {
    const date = new Date(cadence.runAt);
    const display = Number.isNaN(date.getTime())
      ? cadence.runAt.slice(0, 64)
      : new Intl.DateTimeFormat(copy.locale, { dateStyle: 'medium', timeStyle: 'short', timeZone: 'UTC' }).format(date);
    return copy.once(display);
  }
  const time = formatTime(cadence.hour, cadence.minute);
  const offset = formatOffset(cadence.utcOffsetMinutes);
  if (cadence.type === 'daily') return copy.daily(time, offset);
  const days = cadence.weekdays
    .filter((day) => Number.isInteger(day) && day >= 1 && day <= 7)
    .map((day) => copy.weekdays[day - 1])
    .join(', ');
  return copy.weekly(days, time, offset);
}

export function projectScheduledTasks(
  tasks: readonly ScheduledTaskView[],
  workspace: Workspace,
  sessions: readonly SessionView[],
  copy: ScheduleProjectionCopy,
): ScheduledTask[] {
  const projects = new Map(workspace.projects.map((project) => [project.id, project]));
  const sessionsById = new Map(sessions.map((session) => [session.id, session]));
  return tasks.map((task) => {
    const scope: Partial<Pick<ScheduledTask, 'projectId' | 'projectName' | 'sessionId'>> = {};
    if (task.scope.type === 'workspace') {
      scope.projectName = copy.workspaceScope;
    } else if (task.scope.type === 'project') {
      scope.projectId = task.scope.projectId;
      scope.projectName = projects.get(task.scope.projectId)?.name ?? task.scope.projectId;
    } else {
      const session = sessionsById.get(task.scope.sessionId);
      const project = session ? projects.get(session.projectId) : undefined;
      scope.sessionId = task.scope.sessionId;
      scope.projectId = session?.projectId;
      scope.projectName = project?.name;
    }
    return {
      id: task.id,
      title: task.title,
      promptSummary: task.promptSummary,
      cadence: formatCadence(task.cadence, copy),
      status: task.status,
      enabled: task.enabled,
      nextRunAt: task.nextRunAt,
      lastRunAt: task.lastRunAt,
      runtime: task.runtime,
      ...scope,
    };
  });
}
