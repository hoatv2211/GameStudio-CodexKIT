import { useEffect, useMemo, useRef, useState } from 'react';
import { Badge, Button, Field, MessageBar, MessageBarBody, Select, Textarea, Input } from '@fluentui/react-components';
import { Add24Regular, ArrowClockwise24Regular, Play24Regular, ShieldTask24Regular } from '@fluentui/react-icons';
import { createTranslator, type TranslationKey } from '../../i18n';
import type { RuntimeId, SessionView, WorkPacket } from '../../types';
import type { WorkPacketBridge } from './bridge';
import type { CreateWorkPacketRequest, WorkPacketDraftSeed } from './types';

export type { WorkPacketDraftSeed } from './types';

interface WorkPacketPanelProps {
  projectId: string;
  runtime: RuntimeId;
  locale: string;
  api: WorkPacketBridge;
  session?: SessionView | null;
  taskBusy?: boolean;
  refreshToken?: number;
  onStart?: (packet: WorkPacket) => Promise<void>;
  onPacketChange?: (packet: WorkPacket | null) => void;
  initialDraft?: WorkPacketDraftSeed | null;
  runtimeReady?: boolean;
  onConfigureRuntime?: () => void;
}

const ACTIVE_PACKET_STATES = new Set(['running', 'waitingInput', 'waitingApproval']);
const STARTABLE_PACKET_STATES = new Set<WorkPacket['status']>(['draft', 'ready', 'failed', 'interrupted', 'blocked', 'completed']);

const PACKET_STAGES: Array<{ key: TranslationKey; label: TranslationKey }> = [
  { key: 'packet.stage.brief', label: 'packet.stage.brief' },
  { key: 'packet.stage.approval', label: 'packet.stage.approval' },
  { key: 'packet.stage.changes', label: 'packet.stage.changes' },
  { key: 'packet.stage.checks', label: 'packet.stage.checks' },
];

const PACKET_STATUS_LABELS: Record<WorkPacket['status'], TranslationKey> = {
  draft: 'packet.status.draft',
  ready: 'status.ready',
  running: 'status.running',
  waitingInput: 'status.waitingInput',
  waitingApproval: 'status.waitingApproval',
  interrupted: 'status.interrupted',
  failed: 'status.failed',
  blocked: 'packet.status.blocked',
  cancelled: 'status.cancelled',
  completed: 'status.completed',
  verified: 'packet.status.verified',
};

const PACKET_STATE_COPY: Partial<Record<WorkPacket['status'], TranslationKey>> = {
  verified: 'packet.state.verified',
  completed: 'packet.state.completed',
  failed: 'packet.state.failed',
  interrupted: 'packet.state.interrupted',
  blocked: 'packet.state.blocked',
  cancelled: 'packet.state.cancelled',
};

const CHECK_LABELS: Record<string, TranslationKey> = {
  python_unittest: 'packet.check.python',
  cargo_test_workspace: 'packet.check.cargo',
  git_status: 'packet.check.git',
};

const RUNTIME_LABELS: Record<RuntimeId, TranslationKey> = {
  'openai-compatible': 'packet.runtime.provider',
  'codex-cli': 'runtime.codexCli',
  hermes: 'runtime.hermes',
};

function activeStageIndex(status: WorkPacket['status'] | null): number {
  if (!status || status === 'draft' || status === 'ready') return 0;
  if (status === 'waitingApproval' || status === 'waitingInput') return 1;
  if (status === 'running') return 2;
  if (status === 'verified') return PACKET_STAGES.length;
  return 3;
}

function statusTone(status: WorkPacket['status']): 'success' | 'danger' | 'warning' | 'informative' | 'subtle' {
  if (status === 'verified' || status === 'completed') return 'success';
  if (status === 'failed' || status === 'blocked') return 'danger';
  if (status === 'running' || status === 'waitingInput' || status === 'waitingApproval') return 'informative';
  if (status === 'interrupted') return 'warning';
  return 'subtle';
}

export function WorkPacketPanel({ projectId, runtime, locale, api, session = null, taskBusy = false, refreshToken = 0, onStart, onPacketChange, initialDraft = null, runtimeReady = true, onConfigureRuntime }: WorkPacketPanelProps) {
  const packetLocale = locale === 'vi-VN' ? 'vi-VN' : 'en-US';
  const t = createTranslator(packetLocale);
  const [title, setTitle] = useState('');
  const [prompt, setPrompt] = useState('');
  const [paths, setPaths] = useState('');
  const [draftRuntime, setDraftRuntime] = useState<RuntimeId>(runtime === 'codex-cli' ? 'codex-cli' : 'openai-compatible');
  const [checkId, setCheckId] = useState('python_unittest');
  const [packet, setPacket] = useState<WorkPacket | null>(null);
  const [recentPackets, setRecentPackets] = useState<WorkPacket[]>([]);
  const [busy, setBusy] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const titleInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!initialDraft) return;
    setPacket(null);
    setTitle(initialDraft.title ?? '');
    setPrompt(initialDraft.prompt ?? '');
    setPaths((initialDraft.allowedPaths ?? []).join('\n'));
    setCheckId(initialDraft.checkIds?.[0] ?? 'python_unittest');
    setDraftRuntime(initialDraft.runtime ?? 'openai-compatible');
    setError(null);
    titleInputRef.current?.focus();
  }, [initialDraft]);

  useEffect(() => { onPacketChange?.(packet); }, [onPacketChange, packet]);
  useEffect(() => {
    if (!packet && !initialDraft) {
      setDraftRuntime(runtime === 'codex-cli' ? 'codex-cli' : 'openai-compatible');
    }
  }, [initialDraft, packet, projectId, runtime]);
  useEffect(() => {
    let active = true;
    setPacket(null);
    setError(null);
    if (!api.listWorkPackets) return () => { active = false; };
    void api.listWorkPackets({ projectId })
      .then((packets) => {
        if (!active) return;
        setRecentPackets(packets);
        setPacket(initialDraft ? null : packets[0] ?? null);
      })
      .catch(() => { if (active) setError(t('packet.error.load')); });
    return () => { active = false; };
  }, [api, projectId, packetLocale, initialDraft]);

  const visibleCheckIds = packet?.checkIds ?? [checkId];
  const checkLabel = visibleCheckIds.map((id) => t(CHECK_LABELS[id] ?? 'packet.check.custom')).join(', ');
  const canCreate = Boolean(title.trim() && prompt.trim() && paths.trim());
  const packetRuntime = packet?.runtime ?? runtime;
  const sessionConflict = Boolean(session && session.runtime !== packetRuntime);
  const codexProjectSandbox = packet?.scopeEnforcement === 'projectRootSandbox' || packetRuntime === 'codex-cli';
  const canStart = Boolean(packet && onStart && runtimeReady && !taskBusy && !sessionConflict && STARTABLE_PACKET_STATES.has(packet.status) && !ACTIVE_PACKET_STATES.has(packet.status));
  const startLabel = packet && ['failed', 'interrupted', 'blocked', 'completed'].includes(packet.status)
    ? t('packet.action.retry')
    : t('packet.action.run');

  const packetStateCopy = useMemo(() => {
    if (!packet) return null;
    return t(PACKET_STATE_COPY[packet.status] ?? 'packet.state.pending');
  }, [packet, packetLocale]);
  const stageIndex = activeStageIndex(packet?.status ?? null);

  async function create() {
    if (!canCreate) return;
    setBusy(true); setError(null);
    const request: CreateWorkPacketRequest = {
      projectId,
      runtime: draftRuntime,
      title: title.trim(),
      prompt: prompt.trim(),
      allowedPaths: paths.split(/[,\n]/).map((value) => value.trim()).filter(Boolean),
      checkIds: [checkId],
    };
    try {
      const created = await api.createWorkPacket(request);
      setPacket(created);
      setRecentPackets((current) => [created, ...current.filter((item) => item.id !== created.id)]);
    }
    catch { setError(t('packet.error.create')); }
    finally { setBusy(false); }
  }

  function beginNewPacket() {
    setPacket(null);
    setTitle('');
    setPrompt('');
    setPaths('');
    setDraftRuntime(runtime === 'codex-cli' ? 'codex-cli' : 'openai-compatible');
    setCheckId('python_unittest');
    setError(null);
  }

  async function refresh() {
    if (!packet) return;
    setRefreshing(true); setError(null);
    try {
      const refreshed = await api.getWorkPacket({ projectId, packetId: packet.id });
      setPacket(refreshed);
      setRecentPackets((current) => current.map((item) => item.id === refreshed.id ? refreshed : item));
    }
    catch { setError(t('packet.error.refresh')); }
    finally { setRefreshing(false); }
  }

  useEffect(() => { if (packet && refreshToken > 0) void refresh(); }, [refreshToken]);

  async function start() {
    if (!packet || !onStart || !canStart) return;
    setBusy(true); setError(null);
    try { await onStart(packet); }
    catch (cause) {
      const code = cause instanceof Error ? cause.message : '';
      setError(code === 'runtime_unavailable'
        ? t('packet.error.runtime')
        : code === 'packet_binding'
          ? t('packet.error.binding')
          : t('packet.error.start'));
    } finally { setBusy(false); }
  }

  return (
    <section className="work-packet-panel" aria-label={t('packet.title')}>
      <header className="work-packet-header">
        <div className="work-packet-title-row">
          <span className="work-packet-icon"><ShieldTask24Regular aria-hidden="true" /></span>
          <div>
            <h2>{t('packet.title')}</h2>
            <p>{t('packet.description')}</p>
          </div>
        </div>
        {packet && <Badge appearance="tint" color={statusTone(packet.status)}>{t(PACKET_STATUS_LABELS[packet.status])}</Badge>}
      </header>

      <ol className="work-packet-flow" aria-label={t('packet.stages')}>
        {PACKET_STAGES.map((stage, index) => {
          const state = index < stageIndex ? 'complete' : index === stageIndex ? 'active' : 'pending';
          const label = t(stage.label);
          const stateLabel = t(`packet.stage.${state}` as TranslationKey);
          return (
            <li
              key={stage.key}
              className="work-packet-flow-step"
              data-state={state}
              aria-current={state === 'active' ? 'step' : undefined}
              aria-label={`${label} ${stateLabel}`}
            >
              <span className="work-packet-flow-index">{index + 1}</span>
              <span className="work-packet-flow-copy"><strong>{label}</strong><small>{stateLabel}</small></span>
            </li>
          );
        })}
      </ol>

      {!packet && <p className="work-packet-intro">{t('packet.intro')}</p>}
      {recentPackets.length > 0 && (
        <Field label={t('packet.saved')}>
          <Select value={packet?.id ?? ''} onChange={(_, data) => setPacket(recentPackets.find((item) => item.id === data.value) ?? null)}>
            <option value="">{t('packet.new')}</option>
            {recentPackets.map((item) => <option key={item.id} value={item.id}>{item.title} · {t(PACKET_STATUS_LABELS[item.status])} · {item.attempts}</option>)}
          </Select>
        </Field>
      )}
      {!packet && <div className="work-packet-form">
        <Field label={t('packet.field.title')} required>
          <Input ref={titleInputRef} value={title} maxLength={200} onChange={(_, data) => setTitle(data.value)} placeholder={t('packet.placeholder.title')} />
        </Field>
        <Field label={t('packet.field.goal')} required>
          <Textarea value={prompt} maxLength={65536} onChange={(_, data) => setPrompt(data.value)} placeholder={t('packet.placeholder.goal')} />
        </Field>
        <Field label={t('packet.field.allowedFiles')} hint={t('packet.hint.allowedFiles')} required>
          <Textarea value={paths} onChange={(_, data) => setPaths(data.value)} placeholder="backend/tests/fixtures/practical_loop/reward.py" />
        </Field>
        <div className="work-packet-contract-fields">
          <Field label={t('packet.field.runtime')} hint={t('packet.hint.runtime')}>
            <Select value={draftRuntime} onChange={(_, data) => setDraftRuntime(data.value as RuntimeId)}>
              <option value="openai-compatible">{t('packet.runtime.provider')}</option>
              <option value="codex-cli">{t('runtime.codexCli')}</option>
            </Select>
          </Field>
          <Field label={t('packet.field.check')}>
            <Select value={checkId} onChange={(_, data) => setCheckId(data.value)}>
              <option value="python_unittest">{t('packet.check.python')}</option>
              <option value="cargo_test_workspace">{t('packet.check.cargo')}</option>
              <option value="git_status">{t('packet.check.git')}</option>
            </Select>
          </Field>
        </div>
      </div>}
      <div className="work-packet-check-row"><span>{t('packet.requiredCheck')}</span><strong>{checkLabel}</strong><span className="work-packet-runtime">{t(RUNTIME_LABELS[packetRuntime])}</span></div>
      {sessionConflict && <MessageBar intent="warning"><MessageBarBody>{t('packet.warning.sessionRuntime')}</MessageBarBody></MessageBar>}
      {packet && codexProjectSandbox && <MessageBar intent="warning"><MessageBarBody>{t('packet.warning.codexProjectSandbox')}</MessageBarBody></MessageBar>}
      {(packet?.scopeViolations?.length ?? 0) > 0 && <MessageBar intent="error"><MessageBarBody>{t('packet.warning.scopeViolated')} {packet?.scopeViolations?.join(', ')}</MessageBarBody></MessageBar>}
      {packet && packetRuntime === 'openai-compatible' && !runtimeReady && <MessageBar intent="warning"><MessageBarBody>{t('packet.warning.providerMissing')} {onConfigureRuntime && <Button appearance="transparent" size="small" onClick={onConfigureRuntime}>{t('packet.action.configureProvider')}</Button>}</MessageBarBody></MessageBar>}
      {packetStateCopy && <p className="work-packet-state" data-status={packet?.status}>{packetStateCopy}</p>}
      {error && <MessageBar intent="error" role="status"><MessageBarBody>{error}</MessageBarBody></MessageBar>}
      <div className="work-packet-actions">
        <Button appearance="secondary" icon={<ArrowClockwise24Regular />} disabled={!packet || busy || refreshing} onClick={() => void refresh()}>{t('packet.action.refresh')}</Button>
        {packet && <Button appearance="secondary" icon={<Add24Regular />} disabled={busy} onClick={beginNewPacket}>{t('packet.new')}</Button>}
        {!packet && <Button appearance="primary" icon={<ShieldTask24Regular />} disabled={busy || !canCreate} onClick={() => void create()}>{busy ? t('packet.action.creating') : t('packet.action.create')}</Button>}
        {packet && onStart && <Button appearance="primary" icon={<Play24Regular />} disabled={busy || !canStart} onClick={() => void start()}>{busy ? t('packet.action.starting') : startLabel}</Button>}
      </div>
      {packet && <details className="work-packet-technical-details">
        <summary>{t('packet.technicalDetails')}</summary>
        <dl className="work-packet-meta">
          <div><dt>{t('packet.meta.packetId')}</dt><dd>{packet.id}</dd></div>
          <div><dt>{t('packet.meta.revision')}</dt><dd>rev {packet.revision}</dd></div>
          <div><dt>{t('packet.meta.attempts')}</dt><dd>{packet.attempts} attempts</dd></div>
          <div><dt>{t('packet.meta.evidence')}</dt><dd>{packet.evidence.length} evidence</dd></div>
          <div><dt>{t('packet.meta.attemptId')}</dt><dd>{packet.attemptId ?? t('common.unavailable')}</dd></div>
          <div><dt>{t('packet.meta.reason')}</dt><dd><code>{packet.reasonCode}</code></dd></div>
        </dl>
      </details>}
      {packet?.status === 'completed' && <span className="work-packet-not-verified">{t('packet.notVerified')}</span>}
    </section>
  );
}
