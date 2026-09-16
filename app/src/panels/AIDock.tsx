import { Button, MessageBar, MessageBarBody } from '@fluentui/react-components';
import { Bot24Regular, LockClosed20Regular } from '@fluentui/react-icons';
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { bridge, runtimeMode } from '../bridge';
import { useI18n, type TranslationKey } from '../i18n';
import type { StudioMessage } from '../studio/store';
import type { TaskStatus, TaskView, ToolApprovalState } from '../studio/types';
import type { ComposerSubmission, ProviderPreset, RespondToolApprovalRequest, RuntimeId, RuntimeInfo, SkillCatalogEntry } from '../types';
import { Composer, seedComposerWorkflowDraft } from './Composer';
import { StudioWorkflowLauncher, type WorkflowPacketDraft } from './StudioWorkflowLauncher';
import { MessageTimeline } from './MessageTimeline';
import { RuntimeSelector, type ProviderRuntimeContext, type ProviderSessionCredential } from './RuntimeSelector';
import { SkillPicker } from './SkillPicker';
import { ToolActivityCard } from './ToolActivityCard';

const statusLabels: Record<TaskStatus, TranslationKey> = {
  idle: 'status.idle', queued: 'status.queued', running: 'status.running', waitingInput: 'status.waitingInput',
  waitingApproval: 'status.waitingApproval', completed: 'status.completed', failed: 'status.failed',
  cancelled: 'status.cancelled', interrupted: 'status.interrupted',
};

export interface AIDockSendPayload extends ComposerSubmission {
  providerContext?: ProviderRuntimeContext;
}

const approvalStateKeys: Record<Exclude<ToolApprovalState, 'pending'> | 'previewUnavailable' | 'submitting', TranslationKey> = {
  approved: 'approval.approved',
  denied: 'approval.denied',
  expired: 'approval.expired',
  stale: 'approval.stale',
  failed: 'approval.failed',
  cancelled: 'approval.cancelled',
  unavailable: 'approval.unavailable',
  previewUnavailable: 'approval.previewUnavailable',
  submitting: 'approval.submitting',
};

const approvalToolKeys: Record<string, TranslationKey> = {
  list_project_files: 'approval.tool.listProjectFiles',
  read_project_text: 'approval.tool.readProjectText',
  write_project_text: 'approval.tool.writeProjectText',
  run_project_check: 'approval.tool.runProjectCheck',
};

const approvalRiskKeys: Record<string, TranslationKey> = {
  readOnly: 'approval.risk.readOnly',
  read_only: 'approval.risk.readOnly',
  projectRead: 'approval.risk.projectRead',
  project_read: 'approval.risk.projectRead',
  projectWrite: 'approval.risk.projectWrite',
  project_write: 'approval.risk.projectWrite',
  process: 'approval.risk.process',
};

function isSafeRelativeTarget(path: string): boolean {
  return Boolean(path)
    && !/^(?:[a-z]:[\\/]|[\\/]{1,2})/i.test(path)
    && !path.split(/[\\/]/).includes('..');
}

export interface AIDockProps {
  sessionId: string | null;
  sessionTitle: string;
  projectId?: string;
  projectName: string;
  runtime: RuntimeId;
  runtimes: RuntimeInfo[];
  providers?: ProviderPreset[];
  sessionCredentials?: readonly ProviderSessionCredential[];
  messages: StudioMessage[];
  taskStatus: TaskStatus;
  task?: TaskView;
  disabledReason?: string;
  onSend: (submission: AIDockSendPayload) => Promise<void>;
  onCancel: () => Promise<void>;
  onApproval: (request: RespondToolApprovalRequest) => Promise<void>;
  onUserInput: (value: string) => void;
  onRuntimeChange: (runtime: RuntimeId) => void;
  onSkills: () => void;
  onContext: () => void;
  onPreparePacket?: (draft: WorkflowPacketDraft) => void;
  onProviderContextChange?: (context: ProviderRuntimeContext) => void;
}

export function AIDock(props: AIDockProps) {
  const { locale, t, formatRelativeTime } = useI18n();
  const [workflowDraftConflict, setWorkflowDraftConflict] = useState(false);
  const [providerContext, setProviderContext] = useState<ProviderRuntimeContext>({ providerId: '', endpoint: '', model: '', credential: '' });
  const [skillPickerOpen, setSkillPickerOpen] = useState(false);
  const [skillCatalog, setSkillCatalog] = useState<SkillCatalogEntry[]>([]);
  const [selectedSkillIds, setSelectedSkillIds] = useState<string[]>([]);
  const [approvalSubmission, setApprovalSubmission] = useState<'submitting' | 'approved' | 'denied' | 'failed' | null>(null);
  const approvalEpochRef = useRef(0);
  const approvalCardRef = useRef<HTMLElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  const scrollScopeRef = useRef('');
  const stickToBottomRef = useRef(true);
  const projectScope = props.projectId ?? props.projectName;
  const selectionScope = `${projectScope}:${props.sessionId ?? 'new'}`;
  const active = ['queued', 'running', 'waitingInput', 'waitingApproval'].includes(props.taskStatus);
  const currentRuntime = props.runtimes.find((item) => item.id === props.runtime);
  const unavailable = !currentRuntime || currentRuntime.status === 'unavailable';
  const runtimeLocked = active || props.sessionId !== null;
  const approval = props.task?.approval;
  const approvalToolKey = approval?.toolName ? approvalToolKeys[approval.toolName] : undefined;
  const approvalRiskKey = approval ? approvalRiskKeys[approval.risk] : undefined;
  const approvalHasIdentity = Boolean(
    approval?.approvalId && approval?.callId && approval?.planDigest && approval?.revision !== undefined
    && approvalToolKey && approvalRiskKey && props.task?.taskId && props.sessionId && props.projectId,
  );
  const approvalIdentity = [props.sessionId, props.projectId, props.runtime, props.task?.taskId, approval?.approvalId, approval?.planDigest, approval?.revision].join(':');
  const approvalState = !approvalHasIdentity
    ? 'unavailable'
    : runtimeMode === 'preview'
      ? 'previewUnavailable'
      : approval?.state === 'pending' || !approval?.state
        ? null
        : approval.state;
  const approvalSummary = [
    approvalToolKey && t(approvalToolKey),
    approvalRiskKey && t(approvalRiskKey),
  ].filter((value): value is string => Boolean(value)).join(' · ');
  const approvalTargets = approval?.targetPaths?.filter(isSafeRelativeTarget) ?? [];
  const updateProviderContext = useCallback((context: ProviderRuntimeContext) => {
    setProviderContext(context);
    props.onProviderContextChange?.(context);
  }, [props.onProviderContextChange]);

  useLayoutEffect(() => {
    const stream = scrollRef.current;
    if (!stream) return;
    if (scrollScopeRef.current !== selectionScope) {
      scrollScopeRef.current = selectionScope;
      stickToBottomRef.current = true;
    }
    if (stickToBottomRef.current) stream.scrollTop = stream.scrollHeight;
  }, [props.messages, props.task?.sequence, props.taskStatus, selectionScope]);

  useEffect(() => {
    setSelectedSkillIds([]);
    setSkillPickerOpen(false);
    setWorkflowDraftConflict(false);
  }, [selectionScope]);

  useEffect(() => {
    const epoch = ++approvalEpochRef.current;
    setApprovalSubmission(null);
    if (props.taskStatus === 'waitingApproval') approvalCardRef.current?.focus();
    return () => {
      if (approvalEpochRef.current === epoch) approvalEpochRef.current += 1;
    };
  }, [approvalIdentity, props.taskStatus]);

  async function submitApproval(choice: RespondToolApprovalRequest['choice']) {
    if (!approval || !approvalHasIdentity || approvalState || approvalSubmission || !props.sessionId || !props.projectId) return;
    const epoch = approvalEpochRef.current;
    setApprovalSubmission('submitting');
    try {
      await props.onApproval({
        approvalId: approval.approvalId!, taskId: props.task!.taskId, sessionId: props.sessionId, projectId: props.projectId,
        planDigest: approval.planDigest!, revision: approval.revision!, choice,
      });
      if (approvalEpochRef.current === epoch) setApprovalSubmission(choice === 'approve' ? 'approved' : 'denied');
    } catch {
      if (approvalEpochRef.current === epoch) setApprovalSubmission('failed');
    }
  }

  return (
    <section className="ai-dock" aria-labelledby="ai-dock-title">
      <header className="ai-dock-header">
        <span className="surface-icon"><Bot24Regular aria-hidden="true" /></span>
        <div><h1 id="ai-dock-title">{props.sessionTitle}</h1><p>{props.projectName} · {t(statusLabels[props.taskStatus])}</p></div>
        <RuntimeSelector value={props.runtime} runtimes={props.runtimes} providers={props.providers ?? []} sessionCredentials={props.sessionCredentials} disabled={runtimeLocked} onChange={props.onRuntimeChange} onProviderContextChange={updateProviderContext} />
      </header>
      <div
        ref={scrollRef}
        className="ai-dock-scroll"
        onScroll={(event) => {
          const stream = event.currentTarget;
          stickToBottomRef.current = stream.scrollHeight - stream.scrollTop - stream.clientHeight <= 32;
        }}
      >
        {props.sessionId === null && props.messages.length === 0 && (
          <>
            <StudioWorkflowLauncher disabled={active} onPreparePacket={props.onPreparePacket} onChoose={(prompt) => {
              setWorkflowDraftConflict(!seedComposerWorkflowDraft(`new:${projectScope}:${props.runtime}`, prompt));
            }} />
            {workflowDraftConflict && <p role="status">{locale === 'vi-VN'
              ? 'Bản nháp hiện tại được giữ nguyên. Hãy gửi hoặc xóa bản nháp trước khi chuẩn bị tác vụ khác.'
              : 'Your current draft is preserved. Send or clear it before preparing another task.'}</p>}
          </>
        )}
        <MessageTimeline messages={props.messages} />
        {props.task?.error && props.taskStatus === 'failed' && (
          <MessageBar intent="error" role="alert"><MessageBarBody>{props.task.error.message}</MessageBarBody></MessageBar>
        )}
        {props.task && <ToolActivityCard task={props.task} />}
        {props.taskStatus === 'waitingApproval' && (
          <section ref={approvalCardRef} className="approval-card" aria-label={t('approval.title')} aria-live="polite" tabIndex={-1}>
            <LockClosed20Regular aria-hidden="true" />
            <div className="approval-card-copy">
              <strong>{t('approval.title')}</strong>
              {approvalToolKey && <span className="approval-tool-name">{t(approvalToolKey)}</span>}
              {approvalRiskKey && <span className="approval-risk">{t(approvalRiskKey)}</span>}
              {approvalSummary && <p>{t('approval.summary', { summary: approvalSummary })}</p>}
              {approvalTargets.length > 0 && <p>{t('approval.targets', { targets: approvalTargets.join(', ') })}</p>}
              {approval?.expiresAt && <p>{t('approval.expiresAt', { time: formatRelativeTime(approval.expiresAt) })}</p>}
              {approval?.preview && <section className="approval-preview"><h2>{t('approval.diff')}</h2><pre>{approval.preview}</pre></section>}
              {(approvalSubmission || approvalState) && <p>{t(approvalStateKeys[approvalSubmission ?? approvalState!])}</p>}
            </div>
            <div className="approval-card-actions">
              <Button appearance="primary" disabled={Boolean(approvalState || approvalSubmission)} onClick={() => { void submitApproval('approve'); }}>{t('approval.approveOnce')}</Button>
              <Button disabled={Boolean(approvalState || approvalSubmission)} onClick={() => { void submitApproval('deny'); }}>{t('approval.deny')}</Button>
            </div>
          </section>
        )}
        {props.taskStatus === 'waitingInput' && (
          <section className="runtime-wait-card" aria-live="polite">
            <LockClosed20Regular aria-hidden="true" /><div><strong>{t('message.waitingInput')}</strong><p>{props.task?.inputPrompt}</p></div>
            <Button disabled aria-label={t('input.unavailable')}>{t('runtime.unavailable')}</Button>
          </section>
        )}
      </div>
      <Composer
        sessionKey={props.sessionId ?? `new:${projectScope}:${props.runtime}`}
        status={props.taskStatus}
        disabled={unavailable}
        disabledReason={props.disabledReason ?? (unavailable ? t('composer.runtimeUnavailable') : undefined)}
        skillIds={selectedSkillIds}
        selectedSkills={skillCatalog.filter((entry) => selectedSkillIds.includes(entry.id))}
        onRemoveSkill={(id) => setSelectedSkillIds((current) => current.filter((selectedId) => selectedId !== id))}
        onSend={(submission) => props.onSend({ ...submission, providerContext: props.runtime === 'openai-compatible' ? providerContext : undefined })}
        onCancel={props.onCancel}
        onSkills={() => { props.onSkills(); setSkillPickerOpen(true); }}
        onContext={props.onContext}
      />
      <SkillPicker
        open={skillPickerOpen}
        selectedIds={selectedSkillIds}
        loadSkills={bridge.listSkillCatalog}
        onOpenChange={setSkillPickerOpen}
        onSelectedIdsChange={setSelectedSkillIds}
        onCatalogChange={setSkillCatalog}
      />
    </section>
  );
}
