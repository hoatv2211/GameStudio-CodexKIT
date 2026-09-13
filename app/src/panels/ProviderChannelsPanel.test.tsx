import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { I18nProvider } from '../i18n';
import type {
  ProviderPreset,
  RuntimeInfo,
  SafeResult,
  WorkspaceBridge,
  WorkspaceSettings,
} from '../types';
import { ProviderChannelsPanel } from './ProviderChannelsPanel';
import { SettingsPanel } from './SettingsPanel';

const settings: WorkspaceSettings = {
  locale: 'en-US',
  defaultRuntime: 'codex-cli',
  safetyMode: 'governed_developer',
};

const runtimes: RuntimeInfo[] = [
  { id: 'codex-cli', status: 'unverified', code: 'runtime_not_probed', toolsAvailable: true },
  { id: 'openai-compatible', status: 'unverified', code: 'provider_not_probed', toolsAvailable: false },
  { id: 'hermes', status: 'unavailable', code: 'runtime_unavailable', toolsAvailable: false },
];

const providers: ProviderPreset[] = [
  {
    id: 'provider-1',
    name: 'Studio gateway',
    baseUrl: 'https://gateway.example/v1',
    model: 'studio-model',
    protocol: 'openai-compatible',
    updatedAt: '2026-09-09T00:00:00Z',
  },
  {
    id: 'provider-2',
    name: 'Local gateway',
    baseUrl: 'http://127.0.0.1:11434/v1',
    model: 'local-model',
    protocol: 'openai-compatible',
    updatedAt: '2026-09-09T00:00:01Z',
  },
];

const bridge: Pick<WorkspaceBridge, 'loadWorkspace' | 'updateSettings'> = {
  loadWorkspace: vi.fn().mockResolvedValue({ schemaVersion: 2, settings, providers, projects: [], ideas: [] }),
  updateSettings: vi.fn().mockResolvedValue(settings),
};

function deferred<T>() {
  let resolve!: (value: T | PromiseLike<T>) => void;
  const promise = new Promise<T>((settle) => { resolve = settle; });
  return { promise, resolve };
}

function renderProviderSettings(overrides: Record<string, unknown> = {}) {
  const props = {
    settings,
    runtimes,
    providers,
    projects: [],
    native: true,
    onSave: vi.fn().mockResolvedValue(settings),
    onSaveProvider: vi.fn().mockResolvedValue(providers[0]),
    onProbeProvider: vi.fn().mockResolvedValue({
      status: 'unverified',
      detail: 'Probe not requested.',
      capabilities: [],
    } satisfies SafeResult),
    onProbeMcp: vi.fn().mockResolvedValue({
      status: 'unverified',
      detail: 'Probe not requested.',
      capabilities: [],
    } satisfies SafeResult),
    ...overrides,
  };

  render(
    <I18nProvider bridge={bridge}>
      <SettingsPanel {...props} />
    </I18nProvider>,
  );
}

async function openProviders(user: ReturnType<typeof userEvent.setup>) {
  await user.click(screen.getByRole('tab', { name: 'Provider Channels' }));
}

describe('Provider Channels settings', () => {
  it('persists only non-secret provider metadata', async () => {
    const user = userEvent.setup();
    const onSaveProvider = vi.fn().mockResolvedValue(providers[0]);
    renderProviderSettings({ onSaveProvider });
    await openProviders(user);

    const credential = screen.getByLabelText('Session credential');
    expect(credential).toHaveAttribute('type', 'password');
    expect(credential).toHaveAttribute('autocomplete', 'off');
    await user.type(credential, 'provider-secret');
    await user.click(screen.getByRole('button', { name: 'Save channel' }));

    expect(onSaveProvider).toHaveBeenCalledWith({
      name: 'Studio gateway',
      baseUrl: 'https://gateway.example/v1',
      model: 'studio-model',
      protocol: 'openai-compatible',
    });
    expect(JSON.stringify(onSaveProvider.mock.calls)).not.toContain('provider-secret');
    expect(await screen.findByText('Saved. Probe required.')).toBeVisible();
    expect(screen.queryByText('Connected')).not.toBeInTheDocument();
  });

  it('locks provider metadata and credentials while a save is pending', async () => {
    const user = userEvent.setup();
    const pendingSave = deferred<ProviderPreset>();
    renderProviderSettings({ onSaveProvider: vi.fn().mockReturnValue(pendingSave.promise) });
    await openProviders(user);

    const preset = screen.getByRole('combobox', { name: 'Saved preset' });
    const name = screen.getByRole('textbox', { name: 'Channel name' });
    const baseUrl = screen.getByRole('textbox', { name: 'Base URL' });
    const model = screen.getByRole('textbox', { name: 'Model' });
    const credential = screen.getByLabelText('Session credential');
    const save = screen.getByRole('button', { name: 'Save channel' });
    const probe = screen.getByRole('button', { name: 'Probe provider' });
    await user.type(credential, 'pending-secret');
    await user.click(save);

    expect(preset).toBeDisabled();
    expect(name).toBeDisabled();
    expect(baseUrl).toBeDisabled();
    expect(model).toBeDisabled();
    expect(credential).toBeDisabled();
    expect(save).toBeDisabled();
    expect(probe).toBeDisabled();
    await user.type(name, ' newer edit');
    await user.type(credential, '-newer');
    expect(name).toHaveValue('Studio gateway');
    expect(credential).toHaveValue('pending-secret');

    pendingSave.resolve(providers[0]);
    expect(await screen.findByText('Saved. Probe required.')).toBeVisible();
    expect(name).toBeEnabled();
    expect(credential).toBeEnabled();
    expect(credential).toHaveValue('pending-secret');
  });

  it('clears the transient credential when endpoint, model, or preset changes', async () => {
    const user = userEvent.setup();
    renderProviderSettings();
    await openProviders(user);

    const credential = screen.getByLabelText('Session credential') as HTMLInputElement;
    await user.type(credential, 'endpoint-secret');
    await user.clear(screen.getByRole('textbox', { name: 'Base URL' }));
    expect(credential).toHaveValue('');

    await user.type(credential, 'model-secret');
    await user.clear(screen.getByRole('textbox', { name: 'Model' }));
    expect(credential).toHaveValue('');

    await user.type(credential, 'preset-secret');
    await user.selectOptions(screen.getByRole('combobox', { name: 'Saved preset' }), 'provider-2');
    expect(credential).toHaveValue('');
    expect(screen.getByRole('textbox', { name: 'Base URL' })).toHaveValue('http://127.0.0.1:11434/v1');
    expect(screen.queryByText('preset-secret')).not.toBeInTheDocument();
  });

  it('shows connected only after a connected probe and resets it after configuration changes', async () => {
    const user = userEvent.setup();
    const onProbeProvider = vi.fn().mockResolvedValue({
      status: 'connected',
      detail: 'Connected using provider-response-secret.',
      capabilities: ['chat'],
    } satisfies SafeResult);
    renderProviderSettings({ onProbeProvider });
    await openProviders(user);

    expect(screen.queryByText('Connected')).not.toBeInTheDocument();
    await user.type(screen.getByLabelText('Session credential'), 'request-secret');
    await user.click(screen.getByRole('button', { name: 'Probe provider' }));

    expect(onProbeProvider).toHaveBeenCalledWith({
      baseUrl: 'https://gateway.example/v1',
      model: 'studio-model',
      credential: 'request-secret',
    });
    expect(await screen.findByText('Connected')).toBeVisible();
    expect(screen.queryByText(/provider-response-secret|request-secret/i)).not.toBeInTheDocument();

    await user.type(screen.getByRole('textbox', { name: 'Model' }), '-next');
    expect(screen.queryByText('Connected')).not.toBeInTheDocument();
    expect(screen.getByText('Not probed')).toBeVisible();
    expect(screen.getByLabelText('Session credential')).toHaveValue('');
  });

  it('redacts rejected probe errors', async () => {
    const user = userEvent.setup();
    renderProviderSettings({
      onProbeProvider: vi.fn().mockRejectedValue(new Error('credential-secret-from-error')),
    });
    await openProviders(user);

    await user.click(screen.getByRole('button', { name: 'Probe provider' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Provider probe failed.');
    expect(screen.queryByText(/credential-secret-from-error/i)).not.toBeInTheDocument();
  });

  it('rolls rejected metadata edits back to the selected persisted preset', async () => {
    const user = userEvent.setup();
    renderProviderSettings({
      onSaveProvider: vi.fn().mockRejectedValue(new Error('provider-save-secret')),
    });
    await openProviders(user);

    const preset = screen.getByRole('combobox', { name: 'Saved preset' });
    const name = screen.getByRole('textbox', { name: 'Channel name' });
    const baseUrl = screen.getByRole('textbox', { name: 'Base URL' });
    const model = screen.getByRole('textbox', { name: 'Model' });
    const credential = screen.getByLabelText('Session credential');

    await user.selectOptions(preset, 'provider-2');
    await user.clear(name);
    await user.type(name, 'Rejected channel');
    await user.clear(baseUrl);
    await user.type(baseUrl, 'https://rejected.example/v1');
    await user.clear(model);
    await user.type(model, 'rejected-model');
    await user.type(credential, 'draft-only-secret');
    await user.click(screen.getByRole('button', { name: 'Save channel' }));

    expect(await screen.findByRole('alert')).toHaveTextContent('Channel could not be saved.');
    expect(preset).toHaveValue('provider-2');
    expect(name).toHaveValue('Local gateway');
    expect(baseUrl).toHaveValue('http://127.0.0.1:11434/v1');
    expect(model).toHaveValue('local-model');
    expect(credential).toHaveValue('');
    expect(screen.getByText('Not probed')).toBeVisible();
    expect(screen.queryByText(/provider-save-secret|draft-only-secret/i)).not.toBeInTheDocument();
  });

  it('reconciles provider hydration and removal without resetting an unchanged selection draft', async () => {
    const user = userEvent.setup();
    const view = render(<ProviderChannelsPanel providers={[]} />);

    const preset = screen.getByRole('combobox', { name: 'Saved preset' });
    expect(preset).toHaveValue('__new__');

    view.rerender(<ProviderChannelsPanel providers={[providers[0]]} />);
    expect(preset).toHaveValue('provider-1');
    expect(screen.getByRole('textbox', { name: 'Channel name' })).toHaveValue('Studio gateway');

    const name = screen.getByRole('textbox', { name: 'Channel name' });
    const credential = screen.getByLabelText('Session credential');
    await user.type(name, ' draft');
    await user.type(credential, 'still-valid-secret');
    view.rerender(<ProviderChannelsPanel providers={[{ ...providers[0], updatedAt: '2026-09-09T00:00:02Z' }]} />);
    expect(name).toHaveValue('Studio gateway draft');
    expect(credential).toHaveValue('still-valid-secret');

    view.rerender(<ProviderChannelsPanel providers={[providers[1]]} />);
    expect(preset).toHaveValue('provider-2');
    expect(name).toHaveValue('Local gateway');
    expect(screen.getByRole('textbox', { name: 'Base URL' })).toHaveValue('http://127.0.0.1:11434/v1');
    expect(screen.getByRole('textbox', { name: 'Model' })).toHaveValue('local-model');
    expect(credential).toHaveValue('');
  });

  it('adopts a successful save result as the active rollback baseline', async () => {
    const user = userEvent.setup();
    const saved: ProviderPreset = {
      id: 'provider-new',
      name: 'New studio channel',
      baseUrl: 'https://new.example/v1',
      model: 'new-model',
      protocol: 'openai-compatible',
      updatedAt: '2026-09-09T00:00:03Z',
    };
    const onSave = vi.fn()
      .mockResolvedValueOnce(saved)
      .mockRejectedValueOnce(new Error('second-save-secret'));
    render(<ProviderChannelsPanel providers={[]} onSave={onSave} />);

    const preset = screen.getByRole('combobox', { name: 'Saved preset' });
    const name = screen.getByRole('textbox', { name: 'Channel name' });
    const credential = screen.getByLabelText('Session credential');
    await user.type(name, saved.name);
    await user.type(screen.getByRole('textbox', { name: 'Base URL' }), saved.baseUrl);
    await user.type(screen.getByRole('textbox', { name: 'Model' }), saved.model);
    await user.type(credential, 'valid-session-secret');
    await user.click(screen.getByRole('button', { name: 'Save channel' }));

    expect(await screen.findByText('Saved. Probe required.')).toBeVisible();
    expect(preset).toHaveValue(saved.id);
    expect(credential).toHaveValue('valid-session-secret');

    await user.clear(name);
    await user.type(name, 'Rejected rename');
    await user.click(screen.getByRole('button', { name: 'Save channel' }));

    expect(await screen.findByRole('alert')).toHaveTextContent('Channel could not be saved.');
    expect(preset).toHaveValue(saved.id);
    expect(name).toHaveValue(saved.name);
    expect(credential).toHaveValue('valid-session-secret');
    expect(screen.queryByText(/second-save-secret|valid-session-secret/i)).not.toBeInTheDocument();
  });
});
