import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { I18nProvider } from '../i18n';
import type {
  ProjectRecord,
  ProviderPreset,
  RuntimeInfo,
  SafeResult,
  WorkspaceBridge,
  WorkspaceSettings,
} from '../types';
import { SettingsPanel } from './SettingsPanel';

const settings: WorkspaceSettings = {
  locale: 'en-US',
  defaultRuntime: 'codex-cli',
  safetyMode: 'governed_developer',
};

function i18nBridge(): Pick<WorkspaceBridge, 'loadWorkspace' | 'updateSettings'> {
  return {
    loadWorkspace: vi.fn().mockResolvedValue({ schemaVersion: 2, settings, providers: [], projects: [], ideas: [] }),
    updateSettings: vi.fn().mockImplementation(async (next: WorkspaceSettings) => next),
  };
}

const runtimes: RuntimeInfo[] = [
  { id: 'codex-cli', status: 'unverified', code: 'runtime_not_probed', toolsAvailable: true },
  { id: 'openai-compatible', status: 'unverified', code: 'provider_not_probed', toolsAvailable: false },
  { id: 'hermes', status: 'unavailable', code: 'runtime_unavailable', toolsAvailable: false },
];

const provider: ProviderPreset = {
  id: 'provider-1',
  name: 'Studio gateway',
  baseUrl: 'https://gateway.example/v1',
  model: 'studio-model',
  protocol: 'openai-compatible',
  updatedAt: '2026-09-09T00:00:00Z',
};

const project: ProjectRecord = {
  id: 'project-1',
  name: 'Harbor Project',
  canonicalPath: 'D:/Games/Harbor',
  unityVersion: '6000.3.10f1',
  registeredAt: '2026-09-09T00:00:00Z',
};

function deferred<T>() {
  let resolve!: (value: T | PromiseLike<T>) => void;
  const promise = new Promise<T>((settle) => { resolve = settle; });
  return { promise, resolve };
}

function renderExtendedSettings(overrides: Record<string, unknown> = {}) {
  const props = {
    settings,
    runtimes,
    onSave: vi.fn().mockResolvedValue(settings),
    providers: [provider],
    projects: [project],
    native: true,
    onSaveProvider: vi.fn().mockResolvedValue(provider),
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

  return render(
    <I18nProvider bridge={i18nBridge()}>
      <SettingsPanel {...props} />
    </I18nProvider>,
  );
}

describe('SettingsPanel', () => {
  it('submits locale, default runtime and governed safety through one typed settings value', async () => {
    const user = userEvent.setup();
    const onSave = vi.fn().mockImplementation(async (next: WorkspaceSettings) => next);
    render(
      <I18nProvider bridge={i18nBridge()}>
        <SettingsPanel settings={settings} runtimes={runtimes} onSave={onSave} />
      </I18nProvider>,
    );

    await user.selectOptions(screen.getByRole('combobox', { name: 'Interface language' }), 'vi-VN');
    await user.selectOptions(screen.getByRole('combobox', { name: 'Default runtime' }), 'openai-compatible');
    await user.click(screen.getByRole('button', { name: 'Save' }));

    expect(onSave).toHaveBeenCalledWith({
      locale: 'vi-VN',
      defaultRuntime: 'openai-compatible',
      safetyMode: 'governed_developer',
    });
    expect(await screen.findByText('Settings saved.')).toBeVisible();
  });

  it('surfaces a safe localized save failure', async () => {
    const user = userEvent.setup();
    render(
      <I18nProvider bridge={i18nBridge()}>
        <SettingsPanel settings={settings} runtimes={runtimes} onSave={vi.fn().mockRejectedValue(new Error('secret-value'))} />
      </I18nProvider>,
    );

    await user.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Settings could not be saved.');
    expect(screen.queryByText('secret-value')).not.toBeInTheDocument();
  });

  it('rolls an unsaved general draft back after a save failure', async () => {
    const user = userEvent.setup();
    render(
      <I18nProvider bridge={i18nBridge()}>
        <SettingsPanel settings={settings} runtimes={runtimes} onSave={vi.fn().mockRejectedValue(new Error('save failed'))} />
      </I18nProvider>,
    );

    const language = screen.getByRole('combobox', { name: 'Interface language' });
    await user.selectOptions(language, 'vi-VN');
    await user.click(screen.getByRole('button', { name: 'Save' }));

    expect(await screen.findByRole('alert')).toBeVisible();
    expect(language).toHaveValue('en-US');
  });

  it('locks general controls while a save is pending so a newer draft cannot be overwritten', async () => {
    const user = userEvent.setup();
    const pendingSave = deferred<WorkspaceSettings>();
    const onSave = vi.fn().mockReturnValue(pendingSave.promise);
    render(
      <I18nProvider bridge={i18nBridge()}>
        <SettingsPanel settings={settings} runtimes={runtimes} onSave={onSave} />
      </I18nProvider>,
    );

    const language = screen.getByRole('combobox', { name: 'Interface language' });
    const runtime = screen.getByRole('combobox', { name: 'Default runtime' });
    const save = screen.getByRole('button', { name: 'Save' });
    await user.selectOptions(language, 'vi-VN');
    await user.click(save);

    expect(language).toBeDisabled();
    expect(runtime).toBeDisabled();
    expect(save).toBeDisabled();
    await user.selectOptions(language, 'en-US');
    await user.selectOptions(runtime, 'openai-compatible');
    expect(language).toHaveValue('vi-VN');
    expect(runtime).toHaveValue('codex-cli');

    pendingSave.resolve({ ...settings, locale: 'vi-VN' });
    expect(await screen.findByText('Settings saved.')).toBeVisible();
    expect(language).toBeEnabled();
    expect(runtime).toBeEnabled();
  });

  it('shows honest read-only runtime and shortcut projections', async () => {
    const user = userEvent.setup();
    renderExtendedSettings();

    await user.click(screen.getByRole('tab', { name: 'Runtime / Models' }));
    expect(screen.getByRole('heading', { name: 'Runtime and models' })).toBeVisible();
    expect(screen.getByText('Codex CLI')).toBeVisible();
    expect(screen.getAllByText('Not probed')).toHaveLength(2);
    expect(screen.getByText('Hermes Agent')).toBeVisible();
    expect(screen.getByText('Unavailable')).toBeVisible();
    expect(screen.queryByRole('combobox')).not.toBeInTheDocument();

    await user.click(screen.getByRole('tab', { name: 'Shortcuts' }));
    expect(screen.getByRole('heading', { name: 'Keyboard shortcuts' })).toBeVisible();
    expect(screen.getByText('Ctrl / Cmd + Enter')).toBeVisible();
    expect(screen.getByText('/skills')).toBeVisible();
    expect(screen.queryByText('Ctrl + ,')).not.toBeInTheDocument();
  });

  it('keeps MCP diagnostics read-only and reports only normalized probe state', async () => {
    const user = userEvent.setup();
    const onProbeMcp = vi.fn().mockResolvedValue({
      status: 'connected',
      detail: 'Connected with response-body-secret.',
      capabilities: ['tools', 'resources'],
    } satisfies SafeResult);
    renderExtendedSettings({ onProbeMcp });

    await user.click(screen.getByRole('tab', { name: 'MCP diagnostics' }));
    const endpoint = screen.getByRole('textbox', { name: 'MCP endpoint' });
    expect(endpoint).toBeRequired();
    expect((endpoint as HTMLInputElement).validity.valueMissing).toBe(true);
    await user.type(endpoint, 'http://127.0.0.1:8080/mcp');
    await user.selectOptions(screen.getByRole('combobox', { name: 'Project identity' }), project.id);
    await user.click(screen.getByRole('button', { name: 'Probe MCP' }));

    expect(onProbeMcp).toHaveBeenCalledWith({
      endpoint: 'http://127.0.0.1:8080/mcp',
      projectId: project.id,
    });
    expect(await screen.findByText('Connected')).toBeVisible();
    expect(screen.getByText('2 capabilities observed')).toBeVisible();
    expect(screen.queryByText(/response-body-secret/i)).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /install|start|restart/i })).not.toBeInTheDocument();
  });
});
