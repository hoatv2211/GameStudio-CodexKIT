import { useCallback, useEffect, useRef, useState } from 'react';
import { Badge, Button, MessageBar, MessageBarBody, Spinner } from '@fluentui/react-components';
import { ArrowClockwise20Regular, CheckmarkCircle20Regular, Database24Regular, Server24Regular, ShieldLock24Regular, Wrench20Regular } from '@fluentui/react-icons';
import { bridge } from '../bridge';
import { useI18n, type TranslationKey } from '../i18n';
import type { BackendHealthSnapshot, RuntimeId, RuntimeInfo } from '../types';

type LoadState = { status: 'loading' } | { status: 'error' } | { status: 'ready'; snapshot: BackendHealthSnapshot };
const runtimeRows: Array<{ id: RuntimeId; label: TranslationKey }> = [
  { id: 'codex-cli', label: 'backend.codex' }, { id: 'openai-compatible', label: 'backend.provider' }, { id: 'hermes', label: 'backend.hermes' },
];
const storageCopy: Record<string, TranslationKey> = {
  storageReady: 'backend.storageReady', storageMissing: 'backend.storageMissing', storageUnreadable: 'backend.storageUnreadable',
  storageCorrupt: 'backend.storageCorrupt', storageVersion: 'backend.storageVersion', storageLimited: 'backend.storageLimited',
  previewUnavailable: 'backend.storageUnavailable',
};

function loadDefaultHealth() { return bridge.getBackendHealth(); }
function invokeLoader(loadHealth: () => Promise<BackendHealthSnapshot>): Promise<BackendHealthSnapshot> {
  try { return Promise.resolve(loadHealth()); } catch (error) { return Promise.reject(error); }
}
function safeCount(value: number | null | undefined): number | null {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0 ? value : null;
}
function safeRuntime(runtime: RuntimeInfo | undefined): RuntimeInfo | undefined {
  return runtime && ['codex-cli', 'openai-compatible', 'hermes'].includes(runtime.id) ? runtime : undefined;
}
function sourceCopy(source: unknown): { className: string; key: TranslationKey } {
  if (source === 'preview') return { className: 'backend-observation preview', key: 'backend.previewNotice' };
  if (source === 'native') return { className: 'backend-observation', key: 'backend.nativeNotice' };
  return { className: 'backend-observation unavailable', key: 'backend.sourceUnavailable' };
}
function unavailableSnapshot(snapshot: BackendHealthSnapshot): BackendHealthSnapshot {
  return {
    ...snapshot,
    observedAt: '',
    storage: { status: 'unavailable', code: 'previewUnavailable', schemaVersion: null, ownerLock: 'unavailable' },
    queue: { state: 'unavailable', activeTaskCount: null, queuedCount: null, runningCount: null, waitingInputCount: null, waitingApprovalCount: null, interruptedCount: null },
    policy: { status: 'unavailable', code: 'previewUnavailable', mode: null },
    providerConfigured: null,
    runtimes: runtimeRows.map(({ id }) => ({ id, status: 'unavailable', code: 'runtime_unavailable', toolsAvailable: false })),
  };
}
function storageIsConsistent(snapshot: BackendHealthSnapshot): boolean {
  const { status, code } = snapshot.storage;
  return (status === 'ready' && code === 'storageReady')
    || (status === 'limited' && ['storageMissing', 'storageUnreadable', 'storageCorrupt', 'storageVersion', 'storageLimited'].includes(code))
    || (status === 'unavailable' && code === 'previewUnavailable');
}
function normalizeSnapshot(snapshot: BackendHealthSnapshot): BackendHealthSnapshot {
  if (snapshot.source !== 'native' && snapshot.source !== 'preview') return unavailableSnapshot(snapshot);
  return storageIsConsistent(snapshot)
    ? snapshot
    : { ...snapshot, storage: { status: 'unavailable', code: 'previewUnavailable', schemaVersion: null, ownerLock: 'unavailable' } };
}

export interface BackendPanelProps { loadHealth?: () => Promise<BackendHealthSnapshot>; }

export function BackendPanel({ loadHealth = loadDefaultHealth }: BackendPanelProps) {
  const { t, formatCount, formatDate, formatRelativeTime } = useI18n();
  const [state, setState] = useState<LoadState>({ status: 'loading' });
  const generation = useRef(0);
  const refresh = useCallback(() => {
    const currentGeneration = ++generation.current;
    setState({ status: 'loading' });
    invokeLoader(loadHealth).then((snapshot) => {
      if (generation.current === currentGeneration) setState({ status: 'ready', snapshot: normalizeSnapshot(snapshot) });
    }).catch(() => {
      if (generation.current === currentGeneration) setState({ status: 'error' });
    });
  }, [loadHealth]);
  useEffect(() => {
    refresh();
    return () => { generation.current += 1; };
  }, [refresh]);

  return (
    <section className="workspace-surface backend-panel" aria-labelledby="backend-title" aria-busy={state.status === 'loading'}>
      <header className="surface-heading backend-heading">
        <span className="surface-icon"><Server24Regular aria-hidden="true" /></span>
        <div><h1 id="backend-title">{t('backend.title')}</h1><p>{t('backend.description')}</p></div>
        <Button appearance="subtle" icon={<ArrowClockwise20Regular />} aria-label={t('action.refresh')} onClick={refresh} />
      </header>
      {state.status === 'loading' && <div className="panel-loading" role="status" aria-live="polite"><Spinner size="small" label={t('backend.loading')} /></div>}
      {state.status === 'error' && <MessageBar intent="error" role="alert"><MessageBarBody>{t('backend.loadError')} <Button appearance="transparent" size="small" onClick={refresh}>{t('action.retry')}</Button></MessageBarBody></MessageBar>}
      {state.status === 'ready' && (
        <div className="backend-content" role="region" aria-label={t('backend.description')}>
          <div className={sourceCopy(state.snapshot.source).className} role="status" aria-live="polite">
            <strong>{t(sourceCopy(state.snapshot.source).key)}</strong>
            <span>{t('backend.observedAt', { time: formatRelativeTime(state.snapshot.observedAt) })}</span>
          </div>
          <ul className="runtime-health-list" aria-label={t('backend.runtimeList')}>
            {runtimeRows.map((row) => {
              const runtime = safeRuntime(state.snapshot.runtimes.find((candidate) => candidate.id === row.id));
              const unavailable = !runtime || runtime.status === 'unavailable';
              const notConfigured = row.id === 'openai-compatible' && state.snapshot.providerConfigured === false;
              const statusLabel = t(notConfigured ? 'backend.notConfigured' : unavailable ? 'backend.unavailable' : runtime?.status === 'ready' ? 'runtime.ready' : 'runtime.unverified');
              return <li className="runtime-health-row" key={row.id}><span className="runtime-row-icon"><Server24Regular aria-hidden="true" /></span><span className="runtime-row-copy"><strong>{t(row.label)}</strong><small>{runtime?.toolsAvailable === true ? t('backend.toolsAvailable') : t('backend.toolsUnavailable')}</small></span><Badge appearance="outline" color={unavailable ? 'danger' : runtime?.status === 'ready' ? 'success' : 'informative'} aria-label={`${t(row.label)}: ${statusLabel}`}>{statusLabel}</Badge></li>;
            })}
          </ul>
          <dl className="diagnostic-grid">
            <div className="diagnostic-item"><Database24Regular aria-hidden="true" /><dt>{t('backend.storageHealth')}</dt><dd>{t(storageCopy[state.snapshot.storage.code] ?? 'backend.storageUnavailable')}</dd></div>
            <div className="diagnostic-item"><Wrench20Regular aria-hidden="true" /><dt>{t('backend.queueState')}</dt><dd>{t(state.snapshot.queue.state === 'active' ? 'backend.queueActive' : state.snapshot.queue.state === 'idle' ? 'backend.queueIdle' : 'backend.queueUnavailable')}</dd></div>
            <div className="diagnostic-item"><CheckmarkCircle20Regular aria-hidden="true" /><dt>{t('backend.activeTaskCount')}</dt><dd>{safeCount(state.snapshot.queue.activeTaskCount) === null ? t('backend.unavailable') : t('status.activeTasksCount', { count: formatCount(safeCount(state.snapshot.queue.activeTaskCount) ?? 0) })}</dd></div>
            <div className="diagnostic-item"><ShieldLock24Regular aria-hidden="true" /><dt>{t('backend.ownerLock')}</dt><dd>{state.snapshot.storage.ownerLock === 'held' ? t('backend.ownerHeld') : t('backend.unavailable')}</dd></div>
            <div className="diagnostic-item"><ShieldLock24Regular aria-hidden="true" /><dt>{t('backend.policyMode')}</dt><dd>{state.snapshot.policy.status === 'ready' && state.snapshot.policy.code === 'policyReady' && state.snapshot.policy.mode === 'governed_developer' ? t('backend.policyReady') : t('backend.policyUnavailable')}</dd></div>
            <div className="diagnostic-item"><Server24Regular aria-hidden="true" /><dt>{t('backend.providerMetadata')}</dt><dd>{state.snapshot.providerConfigured === true ? t('backend.providerConfigured') : state.snapshot.providerConfigured === false ? t('backend.notConfigured') : t('backend.unavailable')}</dd></div>
            <div className="diagnostic-item queue-breakdown"><Wrench20Regular aria-hidden="true" /><dt>{t('backend.queueBreakdown')}</dt><dd><span>{t('backend.queued')}: {safeCount(state.snapshot.queue.queuedCount) === null ? t('backend.unavailable') : formatCount(safeCount(state.snapshot.queue.queuedCount) ?? 0)}</span><span>{t('backend.running')}: {safeCount(state.snapshot.queue.runningCount) === null ? t('backend.unavailable') : formatCount(safeCount(state.snapshot.queue.runningCount) ?? 0)}</span><span>{t('backend.waitingInput')}: {safeCount(state.snapshot.queue.waitingInputCount) === null ? t('backend.unavailable') : formatCount(safeCount(state.snapshot.queue.waitingInputCount) ?? 0)}</span><span>{t('backend.waitingApproval')}: {safeCount(state.snapshot.queue.waitingApprovalCount) === null ? t('backend.unavailable') : formatCount(safeCount(state.snapshot.queue.waitingApprovalCount) ?? 0)}</span><span>{t('backend.interrupted')}: {safeCount(state.snapshot.queue.interruptedCount) === null ? t('backend.unavailable') : formatCount(safeCount(state.snapshot.queue.interruptedCount) ?? 0)}</span></dd></div>
            <div className="diagnostic-item"><CheckmarkCircle20Regular aria-hidden="true" /><dt>{t('backend.observedTime')}</dt><dd><time dateTime={Number.isNaN(new Date(state.snapshot.observedAt).getTime()) ? undefined : state.snapshot.observedAt}>{Number.isNaN(new Date(state.snapshot.observedAt).getTime()) ? t('common.unavailable') : `${formatDate(state.snapshot.observedAt)} (${formatRelativeTime(state.snapshot.observedAt)})`}</time></dd></div>
          </dl>
          <div className="backend-security-note"><ShieldLock24Regular aria-hidden="true" /><span>{t('backend.noSecrets')}</span></div>
        </div>
      )}
    </section>
  );
}
