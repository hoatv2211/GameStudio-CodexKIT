export type TaskStatus =
  | 'idle' | 'queued' | 'running' | 'waitingInput' | 'waitingApproval'
  | 'completed' | 'failed' | 'cancelled' | 'interrupted';

export type ProviderToolName =
  | 'list_project_files'
  | 'read_project_text'
  | 'write_project_text'
  | 'run_project_check';

export type ToolActivityStatus =
  | 'started'
  | 'finished'
  | 'failed'
  | 'denied'
  | 'cancelled'
  | 'timedOut';

export interface ToolActivityView {
  callId: string;
  label: string;
  toolName?: ProviderToolName;
  status: ToolActivityStatus;
  argumentsSummary?: string;
  resultSummary?: string;
  diffPreview?: string;
  durationMs?: number;
  truncated?: boolean;
}

export type ToolApprovalState =
  | 'pending'
  | 'approved'
  | 'denied'
  | 'expired'
  | 'stale'
  | 'failed'
  | 'cancelled'
  | 'unavailable';

export interface ToolApprovalView {
  action: string;
  risk: string;
  approvalId?: string;
  callId?: string;
  toolName?: ProviderToolName;
  planDigest?: string;
  revision?: number;
  expiresAt?: string;
  targetPaths: string[];
  preview?: string;
  state: ToolApprovalState;
}

export type TaskEventKind =
  | { type: 'taskStarted' }
  | { type: 'assistantDelta'; text: string }
  | { type: 'assistantMessage'; text: string }
  | { type: 'toolStarted'; label: string; callId?: string; toolName?: ProviderToolName; argumentsSummary?: string; diffPreview?: string; truncated?: boolean }
  | { type: 'toolFinished'; label: string; status: string; callId?: string; toolName?: ProviderToolName; summary?: string; diffPreview?: string; durationMs?: number; truncated?: boolean }
  | { type: 'approvalRequested'; action: string; risk: string; approvalId?: string; callId?: string; toolName?: ProviderToolName; planDigest?: string; revision?: number; expiresAt?: string; targetPaths?: string[]; preview?: string }
  | { type: 'approvalResolved'; approvalId: string; resolution: 'approved' | 'denied' }
  | { type: 'userInputRequested'; prompt: string }
  | { type: 'fileChangeObserved'; path: string; kind: string }
  | { type: 'commandResult'; command: string; exitCode: number; artifactPath?: string | null; artifactSha256?: string | null; durationMs?: number; summary?: string; truncated?: boolean; source?: 'broker' | 'runtime' }
  | { type: 'runtimeWarning'; code: string; message: string }
  | { type: 'taskCompleted' }
  | { type: 'taskFailed'; code: string; message: string }
  | { type: 'taskCancelled' };

export interface TaskEvent {
  schemaVersion: 1;
  taskId: string;
  sessionId: string;
  sequence: number;
  timestamp: string;
  runtime: string;
  kind: TaskEventKind;
}

export interface TaskView {
  taskId: string;
  status: TaskStatus;
  sequence: number;
  text: string;
  tool?: { label: string; status?: string };
  toolActivities: ToolActivityView[];
  approval?: ToolApprovalView;
  inputPrompt?: string;
  fileChanges: Array<{ path: string; kind: string }>;
  commands: Array<{ command: string; exitCode: number; artifactPath?: string | null; durationMs?: number; summary?: string; truncated?: boolean; source?: 'broker' | 'runtime' }>;
  warnings: Array<{ code: string; message: string }>;
  error?: { code: string; message: string };
}

export interface TaskEventState {
  tasks: Record<string, TaskView>;
  activeTaskIds: Set<string>;
}

export function createTaskEventState(activeTaskIds: Iterable<string> = []): TaskEventState {
  return { tasks: {}, activeTaskIds: new Set(activeTaskIds) };
}
