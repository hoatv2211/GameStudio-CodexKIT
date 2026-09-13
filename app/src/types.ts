export type ConnectionStatus = 'unconfigured' | 'unverified' | 'connected' | 'limited' | 'failed';
export type Locale = 'en-US' | 'vi-VN';

export interface AppError {
  code: string;
  message: string;
}

export interface ProviderPreset {
  id: string;
  name: string;
  baseUrl: string;
  model: string;
  protocol: 'openai-compatible';
  updatedAt: string;
}

export interface ProjectRecord {
  id: string;
  name: string;
  canonicalPath: string;
  unityVersion: string;
  registeredAt: string;
}

export interface IdeaBrief {
  id: string;
  title: string;
  description: string;
  createdAt: string;
}

export interface WorkspaceSettings {
  locale: Locale;
  safetyMode: 'governed_developer';
  defaultRuntime: RuntimeId;
}

export interface Workspace {
  schemaVersion: 1 | 2;
  settings?: WorkspaceSettings;
  providers: ProviderPreset[];
  projects: ProjectRecord[];
  ideas: IdeaBrief[];
}

export interface SafeResult {
  status: ConnectionStatus;
  detail: string;
  capabilities: string[];
  observedProjectPath?: string;
}

export interface ProviderProbeRequest {
  baseUrl: string;
  model: string;
  credential?: string;
  generationProbe?: boolean;
}

export interface McpProbeRequest {
  endpoint: string;
  projectId?: string;
}

export interface WorkspaceBridge {
  loadWorkspace(): Promise<Workspace>;
  updateSettings(request: WorkspaceSettings): Promise<WorkspaceSettings>;
  saveProvider(input: Omit<ProviderPreset, 'id' | 'updatedAt'>): Promise<ProviderPreset>;
  addIdea(input: Pick<IdeaBrief, 'title' | 'description'>): Promise<IdeaBrief>;
  registerProject(path: string): Promise<ProjectRecord>;
  pickProjectFolder(): Promise<string | null>;
  probeProvider(request: ProviderProbeRequest): Promise<SafeResult>;
  probeMcp(request: McpProbeRequest): Promise<SafeResult>;
}

export type RuntimeId = 'codex-cli' | 'openai-compatible' | 'hermes';
export interface RuntimeInfo { id: RuntimeId; status: 'ready' | 'unverified' | 'unavailable'; code: string; toolsAvailable: boolean }
export type BackendHealthSource = 'native' | 'preview';
export type HealthAvailability = 'ready' | 'limited' | 'unavailable';
export type StorageHealthCode =
  | 'storageReady'
  | 'storageMissing'
  | 'storageUnreadable'
  | 'storageCorrupt'
  | 'storageVersion'
  | 'storageLimited'
  | 'previewUnavailable';
export type OwnerLockState = 'held' | 'unavailable';
export type QueueState = 'idle' | 'active' | 'unavailable';
export type PolicyHealthCode = 'policyReady' | 'policyUnavailable' | 'previewUnavailable';
export interface StorageHealth {
  status: HealthAvailability;
  code: StorageHealthCode;
  schemaVersion: number | null;
  ownerLock: OwnerLockState;
}
export interface QueueHealth {
  state: QueueState;
  activeTaskCount: number | null;
  queuedCount: number | null;
  runningCount: number | null;
  waitingInputCount: number | null;
  waitingApprovalCount: number | null;
  interruptedCount: number | null;
}
export interface PolicyHealth {
  status: HealthAvailability;
  code: PolicyHealthCode;
  mode: 'governed_developer' | null;
}
export interface BackendHealthSnapshot {
  source: BackendHealthSource;
  observedAt: string;
  storage: StorageHealth;
  queue: QueueHealth;
  policy: PolicyHealth;
  providerConfigured: boolean | null;
  runtimes: RuntimeInfo[];
}
export type SkillRisk = 'read-only' | 'low' | 'medium' | 'high';
export type SkillMaturity = 'draft' | 'experimental' | 'beta' | 'stable' | 'release';
export interface SkillLocaleText { name: string; description: string }
export interface SkillCatalogEntry {
  id: string;
  name: string;
  description: string;
  risk: SkillRisk;
  maturity: SkillMaturity;
  localeText: Record<Locale, SkillLocaleText>;
}
export interface ExpertRoleLocaleProjection { name: string; description: string; discipline?: string }
export interface ExpertRoleProjection {
  id: string;
  name: string;
  description: string;
  kind: 'core' | 'specialist';
  sandboxMode: 'read-only' | 'workspace-write';
  reasoningEffort: 'low' | 'medium' | 'high' | 'xhigh' | 'max' | 'ultra';
  discipline?: string;
  requiredSkills: string[];
  ownedScopePatterns: string[];
  readScopePatterns: string[];
  forbiddenActions: string[];
  validationCommands: string[];
  domainTags: string[];
  supportedEngines: string[];
  availability: 'available' | 'unavailable';
  localeText: Partial<Record<Locale, ExpertRoleLocaleProjection>>;
}
export type ScheduleCadence =
  | { type: 'once'; runAt: string }
  | { type: 'daily'; hour: number; minute: number; utcOffsetMinutes: number }
  | { type: 'weekly'; weekdays: number[]; hour: number; minute: number; utcOffsetMinutes: number };
export type ScheduleScope =
  | { type: 'workspace' }
  | { type: 'project'; projectId: string }
  | { type: 'session'; sessionId: string };
export type ScheduledTaskStatus = 'active' | 'paused' | 'completed' | 'failed' | 'cancelled';
export interface ScheduledTaskView {
  id: string;
  title: string;
  promptSummary: string;
  cadence: ScheduleCadence;
  enabled: boolean;
  scope: ScheduleScope;
  runtime: RuntimeId;
  status: ScheduledTaskStatus;
  revision: number;
  nextRunAt: string | null;
  lastRunAt: string | null;
  createdAt: string;
  updatedAt: string;
}
export interface CreateScheduledTaskRequest {
  title: string;
  prompt: string;
  cadence: ScheduleCadence;
  enabled: boolean;
  scope: ScheduleScope;
  runtime: RuntimeId;
}
export interface UpdateScheduledTaskRequest {
  id: string;
  expectedRevision: number;
  title?: string;
  prompt?: string;
  cadence?: ScheduleCadence;
  enabled?: boolean;
  scope?: ScheduleScope;
  runtime?: RuntimeId;
}
export interface CancelScheduledTaskRequest { id: string; expectedRevision: number }
export interface AttachmentRef { path: string }
export interface ComposerSubmission { prompt: string; attachments: AttachmentRef[]; skillIds: string[] }
export interface SessionView {
  id: string; projectId: string; title: string; runtime: RuntimeId; locale: Locale;
  status: import('./studio/types').TaskStatus; activeTaskId: string | null;
  createdAt: string; updatedAt: string; revision: number; pinnedAt: string | null;
  unread: boolean; archivedAt: string | null; forkedFromSessionId: string | null;
  messages: Array<{ role: string; content: string }>;
}
export interface CreateSessionRequest { projectId: string; title: string; runtime: RuntimeId; locale: Locale }
export type SessionMutation =
  | { type: 'rename'; title: string }
  | { type: 'setPinned'; pinned: boolean }
  | { type: 'setUnread'; unread: boolean }
  | { type: 'setArchived'; archived: boolean };
export interface UpdateSessionRequest { sessionId: string; expectedRevision: number; mutation: SessionMutation }
export interface ForkSessionRequest { sourceSessionId: string; expectedRevision: number }
export interface DeleteSessionRequest { sessionId: string; expectedRevision: number }
export interface StartTaskRequest { sessionId: string; prompt: string; model?: string; providerId?: string; credential?: string; skillIds?: string[] }
export interface TaskStarted { taskId: string; sessionId: string }
export type WorkPacketStatus = 'draft' | 'ready' | 'running' | 'waitingInput' | 'waitingApproval' | 'interrupted' | 'failed' | 'blocked' | 'cancelled' | 'completed' | 'verified';
export interface CheckEvidence { packetId: string; attemptId: string; checkId: string; projectDigest: string; exitCode: number; inputDigest: string }
export interface WorkPacket {
  schemaVersion: number; id: string; projectId: string; revision: number; title: string; prompt: string;
  allowedPaths: string[]; checkIds: string[]; runtime: RuntimeId; status: WorkPacketStatus;
  scopeEnforcement?: 'perFileBroker' | 'projectRootSandbox'; scopeViolations?: string[]; reasonCode: string;
  attemptId: string | null; attempts: number; lastSequence: number; evidence: CheckEvidence[];
}
export interface CreateWorkPacketRequest { projectId: string; title: string; prompt: string; allowedPaths: string[]; checkIds: string[]; runtime: RuntimeId }
export interface StartWorkPacketRequest { projectId: string; packetId: string; expectedRevision: number; sessionId: string; model?: string; providerId?: string; credential?: string; skillIds?: string[] }
export interface VerifyWorkPacketRequest { projectId: string; packetId: string; expectedRevision: number; sessionId: string }
export interface ReadPacketArtifactRequest { projectId: string; packetId: string; sessionId: string; artifactPath: string }
export interface RespondToolApprovalRequest {
  approvalId: string;
  taskId: string;
  sessionId: string;
  projectId: string;
  planDigest: string;
  revision: number;
  choice: 'approve' | 'deny';
}
export interface TextPreview { text: string; binary: boolean; truncated: boolean }
export interface StudioBridge extends WorkspaceBridge {
  getBackendHealth(): Promise<BackendHealthSnapshot>;
  listRuntimes(): Promise<RuntimeInfo[]>;
  listSkillCatalog(): Promise<SkillCatalogEntry[]>;
  listExpertRoles(): Promise<ExpertRoleProjection[]>;
  listScheduledTasks(): Promise<ScheduledTaskView[]>;
  createScheduledTask(request: CreateScheduledTaskRequest): Promise<ScheduledTaskView>;
  updateScheduledTask(request: UpdateScheduledTaskRequest): Promise<ScheduledTaskView>;
  cancelScheduledTask(request: CancelScheduledTaskRequest): Promise<ScheduledTaskView>;
  createSession(request: CreateSessionRequest): Promise<SessionView>;
  updateSession(request: UpdateSessionRequest): Promise<SessionView>;
  forkSession(request: ForkSessionRequest): Promise<SessionView>;
  deleteSession(request: DeleteSessionRequest): Promise<void>;
  createWorkPacket(request: CreateWorkPacketRequest): Promise<WorkPacket>;
  getWorkPacket(request: { projectId: string; packetId: string }): Promise<WorkPacket>;
  listWorkPackets(request: { projectId: string }): Promise<WorkPacket[]>;
  startWorkPacket(request: StartWorkPacketRequest): Promise<TaskStarted>;
  retryWorkPacket(request: StartWorkPacketRequest): Promise<TaskStarted>;
  verifyWorkPacket(request: VerifyWorkPacketRequest): Promise<WorkPacket>;
  readPacketArtifact(request: ReadPacketArtifactRequest): Promise<TextPreview>;
  listSessions(): Promise<SessionView[]>;
  startTask(request: StartTaskRequest): Promise<TaskStarted>;
  cancelTask(request: { taskId: string }): Promise<void>;
  respondToolApproval(request: RespondToolApprovalRequest): Promise<void>;
  sendSessionTurn(request: StartTaskRequest): Promise<TaskStarted>;
  listProjectFiles(request: { projectId: string }): Promise<import('./studio/contextTypes').FileEntry[]>;
  readProjectFile(request: { projectId: string; path: string }): Promise<TextPreview>;
  getSessionChanges(request: { sessionId: string }): Promise<import('./studio/contextTypes').ChangeRecord[]>;
  getSessionResults(request: { sessionId: string }): Promise<import('./studio/contextTypes').ResultRecord[]>;
  subscribeTaskEvents(listener: (event: import('./studio/types').TaskEvent) => void): Promise<import('@tauri-apps/api/event').UnlistenFn>;
}
