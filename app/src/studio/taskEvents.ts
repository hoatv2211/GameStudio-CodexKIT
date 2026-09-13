import type { TaskEvent, TaskEventState, TaskStatus, TaskView, ToolActivityStatus, ToolActivityView } from './types';
import { createTaskEventState } from './types';

export const initialTaskState = createTaskEventState();

const terminal: ReadonlySet<TaskStatus> = new Set(['completed', 'failed', 'cancelled', 'interrupted']);

function viewFor(event: TaskEvent): TaskView {
  return {
    taskId: event.taskId,
    status: 'idle',
    sequence: 0,
    text: '',
    toolActivities: [],
    fileChanges: [],
    commands: [],
    warnings: [],
  };
}

function normalizedToolStatus(status: string): ToolActivityStatus {
  switch (status) {
    case 'started': case 'running': return 'started';
    case 'finished': case 'success': case 'ok': case 'completed': return 'finished';
    case 'denied': return 'denied';
    case 'cancelled': return 'cancelled';
    case 'timedOut': case 'timed_out': case 'timeout': return 'timedOut';
    default: return 'failed';
  }
}

function upsertToolActivity(
  activities: ToolActivityView[],
  callId: string,
  update: ToolActivityView,
): ToolActivityView[] {
  const index = activities.findIndex((activity) => activity.callId === callId);
  if (index < 0) return [...activities, update];
  const next = [...activities];
  next[index] = { ...next[index], ...update };
  return next;
}

/** Apply one normalized event. Events from inactive tasks and stale sequences are ignored. */
export function reduceTaskEvent(state: TaskEventState, event: TaskEvent): TaskEventState {
  if (state.activeTaskIds.size > 0 && !state.activeTaskIds.has(event.taskId)) return state;
  const previous = state.tasks[event.taskId];
  if (previous && terminal.has(previous.status)) return state;
  if (previous && event.sequence <= previous.sequence) return state;
  const current = previous ? {
    ...previous,
    toolActivities: [...(previous.toolActivities ?? [])],
    fileChanges: [...previous.fileChanges],
    commands: [...previous.commands],
    warnings: [...previous.warnings],
  } : viewFor(event);
  const next: TaskView = { ...current, sequence: event.sequence };
  switch (event.kind.type) {
    case 'taskStarted': next.status = 'running'; break;
    case 'assistantDelta': next.text += event.kind.text; break;
    case 'assistantMessage': next.text = event.kind.text; break;
    case 'toolStarted': {
      next.tool = { label: event.kind.label, status: 'running' };
      if (event.kind.callId) {
        next.toolActivities = upsertToolActivity(next.toolActivities, event.kind.callId, {
          callId: event.kind.callId,
          label: event.kind.label,
          toolName: event.kind.toolName,
          status: 'started',
          argumentsSummary: event.kind.argumentsSummary,
          diffPreview: event.kind.diffPreview,
          truncated: event.kind.truncated,
        });
      }
      break;
    }
    case 'toolFinished': {
      next.tool = { label: event.kind.label, status: event.kind.status };
      const callId = event.kind.callId;
      if (callId) {
        const previousActivity = next.toolActivities.find((activity) => activity.callId === callId);
        next.toolActivities = upsertToolActivity(next.toolActivities, callId, {
          callId,
          label: event.kind.label,
          toolName: event.kind.toolName ?? previousActivity?.toolName,
          status: normalizedToolStatus(event.kind.status),
          argumentsSummary: previousActivity?.argumentsSummary,
          resultSummary: event.kind.summary,
          diffPreview: event.kind.diffPreview ?? previousActivity?.diffPreview,
          durationMs: event.kind.durationMs,
          truncated: event.kind.truncated ?? previousActivity?.truncated,
        });
      }
      break;
    }
    case 'approvalRequested':
      next.status = 'waitingApproval';
      next.approval = {
        action: event.kind.action,
        risk: event.kind.risk,
        approvalId: event.kind.approvalId,
        callId: event.kind.callId,
        toolName: event.kind.toolName,
        planDigest: event.kind.planDigest,
        revision: event.kind.revision,
        expiresAt: event.kind.expiresAt,
        targetPaths: [...(event.kind.targetPaths ?? [])],
        preview: event.kind.preview,
        state: event.kind.approvalId && event.kind.planDigest && event.kind.revision !== undefined
          ? 'pending'
          : 'unavailable',
      };
      break;
    case 'approvalResolved':
      if (next.approval?.approvalId === event.kind.approvalId) {
        next.approval = { ...next.approval, state: event.kind.resolution };
        next.status = 'running';
      }
      break;
    case 'userInputRequested': next.status = 'waitingInput'; next.inputPrompt = event.kind.prompt; break;
    case 'fileChangeObserved': next.fileChanges.push({ path: event.kind.path, kind: event.kind.kind }); break;
    case 'commandResult': next.commands.push({
      command: event.kind.command,
      exitCode: event.kind.exitCode,
      artifactPath: event.kind.artifactPath,
      durationMs: event.kind.durationMs,
      summary: event.kind.summary,
      truncated: event.kind.truncated,
      source: event.kind.source,
    }); break;
    case 'runtimeWarning': next.warnings.push({ code: event.kind.code, message: event.kind.message }); break;
    case 'taskCompleted': next.status = 'completed'; break;
    case 'taskFailed': {
      next.error = { code: event.kind.code, message: event.kind.message };
      if (event.kind.code === 'task_cancelled') {
        next.status = 'cancelled';
        if (next.approval?.state === 'pending') next.approval = { ...next.approval, state: 'cancelled' };
      } else {
        next.status = 'failed';
        if (next.approval?.state === 'pending') next.approval = { ...next.approval, state: 'failed' };
      }
      break;
    }
    case 'taskCancelled': next.status = 'cancelled'; if (next.approval?.state === 'pending') next.approval = { ...next.approval, state: 'cancelled' }; break;
  }
  // Terminal status is stable: incidental late events cannot reopen it.
  return { ...state, tasks: { ...state.tasks, [event.taskId]: next } };
}
