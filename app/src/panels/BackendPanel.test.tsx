import { act, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { I18nProvider } from '../i18n';
import type { BackendHealthSnapshot, WorkspaceBridge, WorkspaceSettings } from '../types';
import { BackendPanel } from './BackendPanel';

const settings: WorkspaceSettings = {
  locale: 'en-US',
  defaultRuntime: 'codex-cli',
  safetyMode: 'governed_developer',
};

const observedAt = '2026-09-09T10:00:00.000Z';

const nativeSnapshot: BackendHealthSnapshot = {
  source: 'native',
  observedAt,
  storage: { status: 'ready', code: 'storageReady', schemaVersion: 2, ownerLock: 'held' },
  queue: {
    state: 'active', activeTaskCount: 4, queuedCount: 1, runningCount: 1,
    waitingInputCount: 1, waitingApprovalCount: 1, interruptedCount: 2,
  },
  policy: { status: 'ready', code: 'policyReady', mode: 'governed_developer' },
  providerConfigured: true,
  runtimes: [
    { id: 'codex-cli', status: 'unverified', code: 'runtime_not_probed', toolsAvailable: true },
    { id: 'openai-compatible', status: 'unverified', code: 'provider_not_probed', toolsAvailable: false },
    { id: 'hermes', status: 'unavailable', code: 'runtime_unavailable', toolsAvailable: false },
  ],
};

function i18nBridge(currentSettings: WorkspaceSettings = settings): Pick<WorkspaceBridge, 'loadWorkspace' | 'updateSettings'> {
  return {
    loadWorkspace: vi.fn().mockResolvedValue({ schemaVersion: 2, settings: currentSettings, providers: [], projects: [], ideas: [] }),
    updateSettings: vi.fn().mockImplementation(async (next: WorkspaceSettings) => next),
  };
}

function renderPanel(loadHealth: () => Promise<BackendHealthSnapshot>, locale: 'en-US' | 'vi-VN' = 'en-US') {
  return render(
    <I18nProvider bridge={i18nBridge({ ...settings, locale })} initialLocale={locale}>
      <BackendPanel loadHealth={loadHealth} />
    </I18nProvider>,
  );
}

async function settle() {
  await act(async () => { await Promise.resolve(); });
}

describe('BackendPanel', () => {
  beforeEach(() => {
    vi.useRealTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('loads one snapshot on mount and refreshes only on user action', async () => {
    const user = userEvent.setup();
    const loadHealth = vi.fn().mockResolvedValue(nativeSnapshot);

    renderPanel(loadHealth);
    await settle();

    expect(screen.getByText('Storage ready')).toBeVisible();
    expect(loadHealth).toHaveBeenCalledOnce();
    await user.click(screen.getByRole('button', { name: 'Refresh' }));
    await settle();
    expect(loadHealth).toHaveBeenCalledTimes(2);
  });

  it('suppresses a stale earlier refresh result', async () => {
    const user = userEvent.setup();
    let resolveFirst!: (snapshot: BackendHealthSnapshot) => void;
    const fresh = { ...nativeSnapshot, storage: { ...nativeSnapshot.storage, code: 'storageLimited' as const, status: 'limited' as const } };
    const loadHealth = vi.fn()
      .mockImplementationOnce(() => new Promise<BackendHealthSnapshot>((resolve) => { resolveFirst = resolve; }))
      .mockResolvedValueOnce(fresh);

    renderPanel(loadHealth);
    await user.click(screen.getByRole('button', { name: 'Refresh' }));
    await settle();
    expect(screen.getByText('Storage is limited.')).toBeVisible();

    await act(async () => { resolveFirst(nativeSnapshot); await Promise.resolve(); });
    expect(screen.getByText('Storage is limited.')).toBeVisible();
    expect(screen.queryByText('Storage ready')).not.toBeInTheDocument();
  });

  it('renders native ready and active queue evidence without raw codes', async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date('2026-09-09T10:00:30.000Z'));
    renderPanel(vi.fn().mockResolvedValue(nativeSnapshot));
    await settle();

    expect(screen.getByText('Native backend evidence')).toBeVisible();
    expect(screen.getByText('Storage ready')).toBeVisible();
    expect(screen.getByText('Queue active')).toBeVisible();
    expect(screen.getByText('4 active tasks')).toBeVisible();
    expect(screen.getByText('Queued: 1')).toBeVisible();
    expect(screen.getByText('Interrupted: 2')).toBeVisible();
    expect(screen.getByText('Owner lock held')).toBeVisible();
    expect(screen.getByText('Governed developer policy ready')).toBeVisible();
    expect(screen.getByText('Provider metadata is configured but unverified.')).toBeVisible();
    expect(screen.getByRole('time')).toHaveAttribute('dateTime', observedAt);
    expect(screen.getByRole('time')).toHaveTextContent('30 seconds ago');
    expect(screen.getByLabelText('Codex CLI adapter: Unverified')).toBeVisible();
    expect(screen.queryByText('runtime_not_probed')).not.toBeInTheDocument();
    expect(screen.queryByText('storageReady')).not.toBeInTheDocument();
  });

  it('renders a directly observed Codex CLI as ready', async () => {
    const loadHealth = vi.fn().mockResolvedValue({
      ...nativeSnapshot,
      runtimes: [{ ...nativeSnapshot.runtimes[0], status: 'ready', code: 'runtime_ready' }, ...nativeSnapshot.runtimes.slice(1)],
    });
    renderPanel(loadHealth);
    await settle();

    expect(screen.getByLabelText('Codex CLI adapter: Ready')).toBeVisible();
    expect(screen.queryByText('runtime_ready')).not.toBeInTheDocument();
  });

  it('renders safe limited-storage copy without rejected or unknown backend text', async () => {
    const hostileError = 'UNSAFE_ERROR_SENTINEL secret-value';
    const hostileCode = 'hostile-storage-code secret-value';
    const loadHealth = vi.fn()
      .mockRejectedValueOnce(new Error(hostileError))
      .mockResolvedValueOnce({
        ...nativeSnapshot,
        storage: { ...nativeSnapshot.storage, status: 'limited', code: 'storageUnreadable' },
        runtimes: [{ ...nativeSnapshot.runtimes[0], code: hostileCode }, ...nativeSnapshot.runtimes.slice(1)],
      });
    const user = userEvent.setup();

    renderPanel(loadHealth);
    await settle();
    expect(screen.getByRole('alert')).toHaveTextContent('Backend status could not be loaded.');
    expect(screen.queryByText(hostileError)).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Retry' }));
    await settle();

    expect(screen.getByText('Storage is unavailable to this diagnostic.')).toBeVisible();
    expect(screen.queryByText(hostileCode)).not.toBeInTheDocument();
    expect(screen.queryByText('secret-value')).not.toBeInTheDocument();
  });

  it('renders an explicit web-preview notice and unavailable counts', async () => {
    const preview: BackendHealthSnapshot = {
      ...nativeSnapshot,
      source: 'preview',
      storage: { status: 'unavailable', code: 'previewUnavailable', schemaVersion: null, ownerLock: 'unavailable' },
      queue: { state: 'unavailable', activeTaskCount: null, queuedCount: null, runningCount: null, waitingInputCount: null, waitingApprovalCount: null, interruptedCount: null },
      policy: { status: 'unavailable', code: 'previewUnavailable', mode: null },
      providerConfigured: null,
    };
    renderPanel(vi.fn().mockResolvedValue(preview));
    await settle();

    expect(screen.getByRole('status')).toHaveTextContent('Web preview cannot verify native backend health.');
    expect(screen.getByText('Queue unavailable')).toBeVisible();
    expect(screen.getAllByText('Unavailable').length).toBeGreaterThanOrEqual(2);
    expect(screen.queryByText('0 active tasks')).not.toBeInTheDocument();
  });

  it('renders Vietnamese copy with no fallback marker', async () => {
    renderPanel(vi.fn().mockResolvedValue(nativeSnapshot), 'vi-VN');
    await settle();

    expect(screen.getByText('Bằng chứng backend native')).toBeVisible();
    expect(screen.getByText('Lưu trữ sẵn sàng')).toBeVisible();
    expect(screen.getByText('Hàng đợi đang hoạt động')).toBeVisible();
    expect(screen.queryByText(/missing|unknown translation/i)).not.toBeInTheDocument();
  });

  it('redacts an unknown snapshot source as unavailable', async () => {
    const hostileObservedAt = '2026-09-09T10:00:00.000Z';
    const malformed = { ...nativeSnapshot, source: 'hostile-source secret-value', observedAt: hostileObservedAt } as unknown as BackendHealthSnapshot;
    renderPanel(vi.fn().mockResolvedValue(malformed));
    await settle();

    expect(screen.getByText('Backend health is unavailable.')).toBeVisible();
    expect(screen.queryByText('Native backend evidence')).not.toBeInTheDocument();
    expect(screen.queryByText('hostile-source secret-value')).not.toBeInTheDocument();
    expect(screen.getByRole('time')).toHaveTextContent('Unavailable');
    expect(screen.getByRole('time')).not.toHaveAttribute('dateTime');
  });

  it('renders every diagnostic unavailable for an unknown snapshot source', async () => {
    const malformed = { ...nativeSnapshot, source: 'hostile-source' } as unknown as BackendHealthSnapshot;
    renderPanel(vi.fn().mockResolvedValue(malformed));
    await settle();

    expect(screen.getByText('Backend health is unavailable.')).toBeVisible();
    expect(screen.queryByText('Native backend evidence')).not.toBeInTheDocument();
    expect(screen.queryByText('Storage ready')).not.toBeInTheDocument();
    expect(screen.queryByText('Queue active')).not.toBeInTheDocument();
    expect(screen.queryByText('Governed developer policy ready')).not.toBeInTheDocument();
    expect(screen.queryByText('Provider metadata is configured but unverified.')).not.toBeInTheDocument();
  });

  it('fails closed when policy status and code disagree', async () => {
    const malformed = { ...nativeSnapshot, policy: { status: 'ready', code: 'policyUnavailable', mode: 'governed_developer' } } as unknown as BackendHealthSnapshot;
    renderPanel(vi.fn().mockResolvedValue(malformed));
    await settle();

    expect(screen.getByText('Policy unavailable')).toBeVisible();
    expect(screen.queryByText('Governed developer policy ready')).not.toBeInTheDocument();
  });

  it('fails closed when storage status and code disagree', async () => {
    const malformed = { ...nativeSnapshot, storage: { ...nativeSnapshot.storage, status: 'unavailable' } } as unknown as BackendHealthSnapshot;
    renderPanel(vi.fn().mockResolvedValue(malformed));
    await settle();

    expect(screen.getByText('Storage is unavailable to this diagnostic.')).toBeVisible();
    expect(screen.queryByText('Storage ready')).not.toBeInTheDocument();
  });

  it('renders malformed fractional counts as unavailable instead of zero', async () => {
    const malformed = {
      ...nativeSnapshot,
      queue: { ...nativeSnapshot.queue, activeTaskCount: 0.5 },
    } as BackendHealthSnapshot;
    renderPanel(vi.fn().mockResolvedValue(malformed));
    await settle();

    expect(screen.getAllByText('Unavailable').length).toBeGreaterThanOrEqual(1);
    expect(screen.queryByText('0 active tasks')).not.toBeInTheDocument();
  });

  it('normalizes a synchronous loader throw into the safe retryable error state', async () => {
    const loadHealth = vi.fn(() => { throw new Error('UNSAFE_SYNC_ERROR_SENTINEL'); });
    renderPanel(loadHealth);
    await settle();

    expect(screen.getByRole('alert')).toHaveTextContent('Backend status could not be loaded.');
    expect(screen.queryByText('UNSAFE_SYNC_ERROR_SENTINEL')).not.toBeInTheDocument();
  });

  it('does not poll after the initial snapshot load', async () => {
    vi.useFakeTimers();
    const loadHealth = vi.fn().mockResolvedValue(nativeSnapshot);
    renderPanel(loadHealth);
    await settle();

    vi.advanceTimersByTime(60_000);
    await settle();
    expect(loadHealth).toHaveBeenCalledOnce();
  });

  it('uses a safe fallback for an invalid observation time', async () => {
    const malformed = { ...nativeSnapshot, observedAt: 'not-a-date secret-value' };
    renderPanel(vi.fn().mockResolvedValue(malformed));
    await settle();

    expect(screen.getByRole('time')).toHaveTextContent('Unavailable');
    expect(screen.getByRole('time')).not.toHaveAttribute('dateTime');
    expect(screen.queryByText('not-a-date secret-value')).not.toBeInTheDocument();
  });

});
