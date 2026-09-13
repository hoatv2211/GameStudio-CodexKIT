import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import type { TaskEvent } from './studio/types';
import type { FileEntry, ChangeRecord, ResultRecord } from './studio/contextTypes';
import type {
  CancelScheduledTaskRequest,
  CreateScheduledTaskRequest,
  ExpertRoleProjection,
  IdeaBrief,
  McpProbeRequest,
  ProjectRecord,
  ProviderPreset,
  ProviderProbeRequest,
  SafeResult,
  Workspace,
  WorkspaceSettings,
  WorkspaceBridge,
  StudioBridge, RuntimeInfo, ScheduleCadence, ScheduledTaskView, SkillCatalogEntry, SessionView, StartTaskRequest, TaskStarted, TextPreview, UpdateScheduledTaskRequest,
  BackendHealthSnapshot,
  RespondToolApprovalRequest, WorkPacket, StartWorkPacketRequest, ReadPacketArtifactRequest, VerifyWorkPacketRequest,
  UpdateSessionRequest, ForkSessionRequest, DeleteSessionRequest,
} from './types';

const defaultPreviewSettings: WorkspaceSettings = {
  locale: 'en-US',
  defaultRuntime: 'codex-cli',
  safetyMode: 'governed_developer',
};

const emptyWorkspace: Workspace = {
  schemaVersion: 2,
  settings: defaultPreviewSettings,
  providers: [],
  projects: [],
  ideas: [],
};

function inTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export const runtimeMode: 'native' | 'preview' = inTauri() ? 'native' : 'preview';

const memoryWorkspace: Workspace = structuredClone(emptyWorkspace);
const memoryScheduledTasks: ScheduledTaskView[] = [];
const memoryScheduledTaskPrompts = new Map<string, string>();

const previewExpertRoles: ExpertRoleProjection[] = [
  {
    id: 'unity-csharp-client',
    name: 'Unity C# Client',
    description: 'Plans and implements bounded Unity client work with source-compatible C# changes.',
    kind: 'core',
    sandboxMode: 'workspace-write',
    reasoningEffort: 'high',
    discipline: 'Unity client engineering',
    requiredSkills: ['unity-client-offline-debugging'],
    ownedScopePatterns: ['Assets/**'],
    readScopePatterns: ['ProjectSettings/**'],
    forbiddenActions: ['Provider calls without approval'],
    validationCommands: ['Unity compile or batchmode verification'],
    domainTags: ['client', 'gameplay', 'unity'],
    supportedEngines: ['unity'],
    availability: 'unavailable',
    localeText: {
      'en-US': {
        name: 'Unity C# Client',
        description: 'Plans and implements bounded Unity client work with source-compatible C# changes.',
        discipline: 'Unity client engineering',
      },
      'vi-VN': {
        name: 'Lập trình viên Unity C# Client',
        description: 'Lập kế hoạch và triển khai phần Unity client có giới hạn, giữ tương thích mã nguồn C#.',
        discipline: 'Kỹ thuật Unity client',
      },
    },
  },
  {
    id: 'qa-verifier',
    name: 'QA Verifier',
    description: 'Builds evidence-backed test coverage and verifies release claims against observed results.',
    kind: 'core',
    sandboxMode: 'read-only',
    reasoningEffort: 'high',
    discipline: 'Quality verification',
    requiredSkills: ['qa-test-strategy-and-coverage'],
    ownedScopePatterns: [],
    readScopePatterns: ['**'],
    forbiddenActions: ['Mutating production data'],
    validationCommands: ['Focused tests before full gates'],
    domainTags: ['evidence', 'qa', 'testing'],
    supportedEngines: ['any'],
    availability: 'unavailable',
    localeText: {
      'en-US': {
        name: 'QA Verifier',
        description: 'Builds evidence-backed test coverage and verifies release claims against observed results.',
        discipline: 'Quality verification',
      },
      'vi-VN': {
        name: 'Chuyên gia xác minh QA',
        description: 'Xây dựng độ phủ kiểm thử có bằng chứng và xác minh tuyên bố phát hành bằng kết quả quan sát được.',
        discipline: 'Xác minh chất lượng',
      },
    },
  },
  {
    id: 'backend-service-engineer',
    name: 'Backend Service Engineer',
    description: 'Designs typed service boundaries, persistence and safe runtime contracts for game tooling.',
    kind: 'specialist',
    sandboxMode: 'workspace-write',
    reasoningEffort: 'high',
    discipline: 'Backend systems',
    requiredSkills: ['build-and-runtime-verification'],
    ownedScopePatterns: ['backend/**'],
    readScopePatterns: ['app/src-tauri/**'],
    forbiddenActions: ['Persisting credentials'],
    validationCommands: ['cargo test --workspace --locked'],
    domainTags: ['backend', 'persistence', 'runtime'],
    supportedEngines: ['any'],
    availability: 'unavailable',
    localeText: {
      'en-US': {
        name: 'Backend Service Engineer',
        description: 'Designs typed service boundaries, persistence and safe runtime contracts for game tooling.',
        discipline: 'Backend systems',
      },
      'vi-VN': {
        name: 'Kỹ sư dịch vụ backend',
        description: 'Thiết kế ranh giới dịch vụ có kiểu, lưu trữ và hợp đồng runtime an toàn cho công cụ làm game.',
        discipline: 'Hệ thống backend',
      },
    },
  },
];

function previewError(code: string, message: string): never {
  throw { code, message };
}

function validScheduleCadence(cadence: ScheduleCadence): boolean {
  if (cadence.type === 'once') return Number.isFinite(Date.parse(cadence.runAt)) && Date.parse(cadence.runAt) > Date.now();
  if (cadence.hour < 0 || cadence.hour > 23 || cadence.minute < 0 || cadence.minute > 59
    || cadence.utcOffsetMinutes < -720 || cadence.utcOffsetMinutes > 840) return false;
  return cadence.type !== 'weekly'
    || (cadence.weekdays.length > 0
      && cadence.weekdays.length <= 7
      && new Set(cadence.weekdays).size === cadence.weekdays.length
      && cadence.weekdays.every((day) => Number.isInteger(day) && day >= 1 && day <= 7));
}

function nextPreviewRun(cadence: ScheduleCadence, now = new Date()): string | null {
  if (cadence.type === 'once') return new Date(cadence.runAt).toISOString();
  const shiftedNow = new Date(now.getTime() + cadence.utcOffsetMinutes * 60_000);
  for (let dayOffset = 0; dayOffset <= 7; dayOffset += 1) {
    const candidate = new Date(Date.UTC(
      shiftedNow.getUTCFullYear(),
      shiftedNow.getUTCMonth(),
      shiftedNow.getUTCDate() + dayOffset,
      cadence.hour,
      cadence.minute,
    ));
    if (cadence.type === 'weekly') {
      const weekday = candidate.getUTCDay() === 0 ? 7 : candidate.getUTCDay();
      if (!cadence.weekdays.includes(weekday)) continue;
    }
    const utcCandidate = new Date(candidate.getTime() - cadence.utcOffsetMinutes * 60_000);
    if (utcCandidate.getTime() > now.getTime()) return utcCandidate.toISOString();
  }
  return null;
}

function validateScheduleRequest(request: CreateScheduledTaskRequest): void {
  const title = request.title.trim();
  const promptBytes = new TextEncoder().encode(request.prompt).length;
  let validScope = true;
  if (request.scope.type === 'project') {
    const projectId = request.scope.projectId;
    validScope = memoryWorkspace.projects.some((project) => project.id === projectId);
  } else if (request.scope.type === 'session') {
    validScope = Boolean(request.scope.sessionId.trim());
  }
  if (!title || title.length > 200 || /[\u0000-\u001f]/.test(title)
    || !request.prompt.trim() || promptBytes > 32 * 1024 || request.prompt.includes('\0')
    || !validScheduleCadence(request.cadence) || !validScope
    || !['codex-cli', 'openai-compatible', 'hermes'].includes(request.runtime)) {
    previewError('schedule_invalid', 'Scheduled task is outside safety limits.');
  }
}

function projectSchedule(record: ScheduledTaskView): ScheduledTaskView {
  return structuredClone(record);
}

function summarizeSchedulePrompt(prompt: string): string {
  const normalized = prompt.trim().replace(/\s+/g, ' ');
  return normalized.length <= 200 ? normalized : `${normalized.slice(0, 197)}...`;
}

function createPreviewSchedule(request: CreateScheduledTaskRequest): ScheduledTaskView {
  validateScheduleRequest(request);
  if (memoryScheduledTasks.length >= 200) previewError('schedule_bounds', 'Scheduled task limit reached.');
  const now = new Date().toISOString();
  const task: ScheduledTaskView = {
    id: crypto.randomUUID(),
    title: request.title.trim(),
    promptSummary: summarizeSchedulePrompt(request.prompt),
    cadence: structuredClone(request.cadence),
    enabled: request.enabled,
    scope: structuredClone(request.scope),
    runtime: request.runtime,
    status: request.enabled ? 'active' : 'paused',
    revision: 1,
    nextRunAt: request.enabled ? nextPreviewRun(request.cadence) : null,
    lastRunAt: null,
    createdAt: now,
    updatedAt: now,
  };
  memoryScheduledTasks.push(task);
  memoryScheduledTaskPrompts.set(task.id, request.prompt);
  return projectSchedule(task);
}

function updatePreviewSchedule(request: UpdateScheduledTaskRequest): ScheduledTaskView {
  const index = memoryScheduledTasks.findIndex((task) => task.id === request.id);
  if (index < 0) previewError('schedule_not_found', 'Scheduled task was not found.');
  const current = memoryScheduledTasks[index];
  if (current.revision !== request.expectedRevision) previewError('schedule_conflict', 'Scheduled task changed before this update.');
  if (['completed', 'failed', 'cancelled'].includes(current.status)) previewError('schedule_terminal', 'Terminal scheduled tasks cannot be updated.');
  const patchFields = ['title', 'prompt', 'cadence', 'enabled', 'scope', 'runtime'] as const;
  if (!patchFields.some((field) => request[field] !== undefined)) previewError('schedule_invalid', 'Scheduled task update is empty.');
  const currentPrompt = memoryScheduledTaskPrompts.get(current.id);
  if (currentPrompt === undefined) previewError('schedule_invalid', 'Scheduled task private state is unavailable.');
  const createShape: CreateScheduledTaskRequest = {
    title: request.title ?? current.title,
    prompt: request.prompt ?? currentPrompt,
    cadence: request.cadence ?? current.cadence,
    enabled: request.enabled ?? current.enabled,
    scope: request.scope ?? current.scope,
    runtime: request.runtime ?? current.runtime,
  };
  validateScheduleRequest(createShape);
  const updated: ScheduledTaskView = {
    ...current,
    title: createShape.title.trim(),
    promptSummary: request.prompt === undefined
      ? current.promptSummary
      : summarizeSchedulePrompt(createShape.prompt),
    cadence: structuredClone(createShape.cadence),
    enabled: createShape.enabled,
    scope: structuredClone(createShape.scope),
    runtime: createShape.runtime,
    status: createShape.enabled ? 'active' : 'paused',
    revision: current.revision + 1,
    nextRunAt: createShape.enabled ? nextPreviewRun(createShape.cadence) : null,
    updatedAt: new Date().toISOString(),
  };
  memoryScheduledTasks[index] = updated;
  memoryScheduledTaskPrompts.set(updated.id, createShape.prompt);
  return projectSchedule(updated);
}

function cancelPreviewSchedule(request: CancelScheduledTaskRequest): ScheduledTaskView {
  const index = memoryScheduledTasks.findIndex((task) => task.id === request.id);
  if (index < 0) previewError('schedule_not_found', 'Scheduled task was not found.');
  const current = memoryScheduledTasks[index];
  if (current.revision !== request.expectedRevision) previewError('schedule_conflict', 'Scheduled task changed before cancellation.');
  if (['completed', 'failed', 'cancelled'].includes(current.status)) previewError('schedule_terminal', 'Terminal scheduled tasks cannot be cancelled.');
  const cancelled: ScheduledTaskView = {
    ...current,
    enabled: false,
    status: 'cancelled',
    revision: current.revision + 1,
    nextRunAt: null,
    updatedAt: new Date().toISOString(),
  };
  memoryScheduledTasks[index] = cancelled;
  return projectSchedule(cancelled);
}

export const previewScheduleTestSeam = import.meta.env.MODE === 'test'
  ? Object.freeze({
      promptEquals: (id: string, expected: string) => memoryScheduledTaskPrompts.get(id) === expected,
    })
  : undefined;

export function replaceProviderPreset(
  providers: ProviderPreset[],
  provider: ProviderPreset,
): ProviderPreset[] {
  const identity = provider.name.toLocaleLowerCase();
  return [
    provider,
    ...providers.filter(
      (item) => item.id !== provider.id && item.name.toLocaleLowerCase() !== identity,
    ),
  ];
}

export function createStartTaskRequest(input: StartTaskRequest): StartTaskRequest {
  return {
    sessionId: input.sessionId,
    prompt: input.prompt,
    ...(input.model ? { model: input.model } : {}),
    ...(input.providerId ? { providerId: input.providerId } : {}),
    ...(input.credential ? { credential: input.credential } : {}),
    ...(input.skillIds?.length ? { skillIds: [...input.skillIds] } : {}),
  };
}

const browserBridge: WorkspaceBridge = {
  async loadWorkspace() {
    return structuredClone(memoryWorkspace);
  },
  async updateSettings(request) {
    if (!['en-US', 'vi-VN'].includes(request.locale)
      || request.safetyMode !== 'governed_developer'
      || !['codex-cli', 'openai-compatible', 'hermes'].includes(request.defaultRuntime)) {
      throw { code: 'settings_invalid', message: 'Workspace settings are invalid.' };
    }
    memoryWorkspace.schemaVersion = 2;
    memoryWorkspace.settings = structuredClone(request);
    return structuredClone(request);
  },
  async saveProvider(input) {
    const provider: ProviderPreset = {
      ...input,
      id: crypto.randomUUID(),
      updatedAt: new Date().toISOString(),
    };
    memoryWorkspace.providers = replaceProviderPreset(memoryWorkspace.providers, provider);
    return provider;
  },
  async addIdea(input) {
    const idea: IdeaBrief = { ...input, id: crypto.randomUUID(), createdAt: new Date().toISOString() };
    memoryWorkspace.ideas = [idea, ...memoryWorkspace.ideas];
    return idea;
  },
  async registerProject(path) {
    const project: ProjectRecord = {
      id: crypto.randomUUID(),
      name: path.split(/[\\/]/).filter(Boolean).at(-1) ?? 'Unity project',
      canonicalPath: path,
      unityVersion: 'Chưa kiểm tra trong web preview',
      registeredAt: new Date().toISOString(),
    };
    memoryWorkspace.projects = [project, ...memoryWorkspace.projects.filter((item) => item.canonicalPath !== path)];
    return project;
  },
  async pickProjectFolder() {
    return null;
  },
  async probeProvider() {
    return { status: 'unverified', detail: 'Web preview không gọi provider. Mở bản Windows để kiểm tra.', capabilities: [] };
  },
  async probeMcp() {
    return { status: 'unverified', detail: 'Web preview không gọi MCP. Native bridge cần thiết.', capabilities: [] };
  },
};

async function unavailable(): Promise<never> {
  throw { code: 'preview_unavailable', message: 'Native backend unavailable in web preview.' };
}

function previewBackendHealth(): BackendHealthSnapshot {
  const runtimes: RuntimeInfo[] = (['codex-cli', 'openai-compatible', 'hermes'] as const).map(id => ({
    id,
    status: 'unavailable',
    code: 'previewUnavailable',
    toolsAvailable: false,
  }));
  return {
    source: 'preview',
    observedAt: new Date().toISOString(),
    storage: {
      status: 'unavailable',
      code: 'previewUnavailable',
      schemaVersion: null,
      ownerLock: 'unavailable',
    },
    queue: {
      state: 'unavailable',
      activeTaskCount: null,
      queuedCount: null,
      runningCount: null,
      waitingInputCount: null,
      waitingApprovalCount: null,
      interruptedCount: null,
    },
    policy: { status: 'unavailable', code: 'previewUnavailable', mode: null },
    providerConfigured: memoryWorkspace.providers.length > 0,
    runtimes,
  };
}

export async function subscribeTaskEvents(listener: (event: TaskEvent) => void): Promise<UnlistenFn> {
  if (runtimeMode === 'preview') return () => {};
  let active = true;
  const unlisten = await listen<TaskEvent>('game-studio://task-event', event => {
    if (active) listener(event.payload);
  });
  return () => { if (active) { active = false; unlisten(); } };
}

export const bridge: StudioBridge = runtimeMode === 'native'
  ? {
      loadWorkspace: () => invoke<Workspace>('load_workspace'),
      updateSettings: (request: WorkspaceSettings) => invoke<WorkspaceSettings>('update_settings', { request }),
      saveProvider: (input) => invoke<ProviderPreset>('save_provider', { input }),
      addIdea: (input) => invoke<IdeaBrief>('add_idea', { input }),
      registerProject: (path) => invoke<ProjectRecord>('register_project', { request: { path } }),
      pickProjectFolder: async () => {
        const selected = await open({ directory: true, multiple: false });
        return typeof selected === 'string' ? selected : null;
      },
      probeProvider: (request: ProviderProbeRequest) => invoke<SafeResult>('probe_provider', { request }),
      probeMcp: (request: McpProbeRequest) => invoke<SafeResult>('probe_mcp', { request }),
      getBackendHealth: () => invoke<BackendHealthSnapshot>('get_backend_health'),
      listRuntimes: () => invoke<RuntimeInfo[]>('list_runtimes'),
      listSkillCatalog: () => invoke<SkillCatalogEntry[]>('list_skill_catalog'),
      listExpertRoles: () => invoke<ExpertRoleProjection[]>('list_expert_roles'),
      listScheduledTasks: () => invoke<ScheduledTaskView[]>('list_scheduled_tasks'),
      createScheduledTask: (request) => invoke<ScheduledTaskView>('create_scheduled_task', { request }),
      updateScheduledTask: (request) => invoke<ScheduledTaskView>('update_scheduled_task', { request }),
      cancelScheduledTask: (request) => invoke<ScheduledTaskView>('cancel_scheduled_task', { request }),
      createSession: (request) => invoke<SessionView>('create_session', { request }),
      updateSession: (request: UpdateSessionRequest) => invoke<SessionView>('update_session', { request }),
      forkSession: (request: ForkSessionRequest) => invoke<SessionView>('fork_session', { request }),
      deleteSession: (request: DeleteSessionRequest) => invoke<void>('delete_session', { request }),
      createWorkPacket: (request) => invoke<WorkPacket>('create_work_packet', { request }),
      getWorkPacket: (request) => invoke<WorkPacket>('get_work_packet', { request }),
      listWorkPackets: (request) => invoke<WorkPacket[]>('list_work_packets', { request }),
      startWorkPacket: (request: StartWorkPacketRequest) => invoke<TaskStarted>('start_work_packet', { request }),
      retryWorkPacket: (request: StartWorkPacketRequest) => invoke<TaskStarted>('retry_work_packet', { request }),
      verifyWorkPacket: (request: VerifyWorkPacketRequest) => invoke<WorkPacket>('verify_work_packet', { request }),
      readPacketArtifact: (request: ReadPacketArtifactRequest) => invoke<TextPreview>('read_packet_artifact', { request }),
      listSessions: () => invoke<SessionView[]>('list_sessions'),
      startTask: (request) => invoke<TaskStarted>('start_task', { request }),
      cancelTask: (request) => invoke<void>('cancel_task', { request }),
      respondToolApproval: (request: RespondToolApprovalRequest) => invoke<void>('respond_tool_approval', { request }),
      sendSessionTurn: (request) => invoke<TaskStarted>('send_session_turn', { request }),
      listProjectFiles: (request) => invoke<FileEntry[]>('list_project_files', { request }),
      readProjectFile: (request) => invoke<TextPreview>('read_project_file', { request }),
      getSessionChanges: (request) => invoke<ChangeRecord[]>('get_session_changes', { request }),
      getSessionResults: (request) => invoke<ResultRecord[]>('get_session_results', { request }),
      subscribeTaskEvents,
    }
  : {
      ...browserBridge,
      getBackendHealth: async () => previewBackendHealth(),
      listRuntimes: async () => (['codex-cli', 'openai-compatible', 'hermes'] as const).map(id => ({ id, status: 'unavailable', code: 'preview_unavailable', toolsAvailable: false })),
      listSkillCatalog: async () => { throw { code: 'skill_catalog_unavailable', message: 'Canonical skill catalog unavailable in preview.' }; },
      listExpertRoles: async () => structuredClone(previewExpertRoles),
      listScheduledTasks: async () => memoryScheduledTasks.map(projectSchedule),
      createScheduledTask: async (request) => createPreviewSchedule(request),
      updateScheduledTask: async (request) => updatePreviewSchedule(request),
      cancelScheduledTask: async (request) => cancelPreviewSchedule(request),
      createSession: unavailable, updateSession: unavailable, forkSession: unavailable, deleteSession: unavailable, createWorkPacket: unavailable, getWorkPacket: unavailable, listWorkPackets: unavailable, startWorkPacket: unavailable, retryWorkPacket: unavailable, verifyWorkPacket: unavailable, readPacketArtifact: unavailable, listSessions: async () => [], startTask: unavailable,
      cancelTask: unavailable, respondToolApproval: unavailable, sendSessionTurn: unavailable, listProjectFiles: unavailable,
      readProjectFile: unavailable, getSessionChanges: unavailable, getSessionResults: unavailable,
      subscribeTaskEvents,
    };
