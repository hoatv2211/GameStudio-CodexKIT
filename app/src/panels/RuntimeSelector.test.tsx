import { act, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { I18nProvider } from '../i18n';
import type { ProviderPreset, RuntimeInfo, WorkspaceSettings } from '../types';
import { RuntimeSelector } from './RuntimeSelector';

const settings: WorkspaceSettings = { locale: 'en-US', defaultRuntime: 'openai-compatible', safetyMode: 'governed_developer' };
const runtimes: RuntimeInfo[] = [{ id: 'openai-compatible', status: 'unverified', code: 'provider_not_probed', toolsAvailable: true }];
const providers: ProviderPreset[] = [{
  id: 'provider-1', name: 'Studio Gateway', baseUrl: 'https://gateway.example/v1', model: 'studio-model', protocol: 'openai-compatible', updatedAt: '2026-09-09T00:00:00Z',
}];

async function renderSelector(locale: 'en-US' | 'vi-VN' = 'en-US') {
  const bridge = {
    loadWorkspace: vi.fn().mockResolvedValue({ schemaVersion: 2, settings: { ...settings, locale }, providers, projects: [], ideas: [] }),
    updateSettings: vi.fn().mockImplementation(async (next: WorkspaceSettings) => next),
  };
  await act(async () => {
    render(
      <I18nProvider bridge={bridge} initialLocale={locale}>
        <RuntimeSelector value="openai-compatible" runtimes={runtimes} providers={providers} disabled={false} onChange={vi.fn()} />
      </I18nProvider>,
    );
  });
  return userEvent.setup();
}

describe('RuntimeSelector', () => {
  it('hydrates a provider saved after the dock has mounted', async () => {
    const onProviderContextChange = vi.fn();
    const bridge = {
      loadWorkspace: vi.fn().mockResolvedValue({ schemaVersion: 2, settings, providers: [], projects: [], ideas: [] }),
      updateSettings: vi.fn(),
    };
    const { rerender } = render(
      <I18nProvider bridge={bridge} initialLocale="en-US">
        <RuntimeSelector value="openai-compatible" runtimes={runtimes} providers={[]} disabled={false} onChange={vi.fn()} onProviderContextChange={onProviderContextChange} />
      </I18nProvider>,
    );

    rerender(
      <I18nProvider bridge={bridge} initialLocale="en-US">
        <RuntimeSelector value="openai-compatible" runtimes={runtimes} providers={providers} disabled={false} onChange={vi.fn()} onProviderContextChange={onProviderContextChange} />
      </I18nProvider>,
    );

    expect(await screen.findByRole('combobox', { name: 'Provider preset' })).toHaveValue('provider-1');
    expect(onProviderContextChange).toHaveBeenLastCalledWith({
      providerId: 'provider-1', endpoint: 'https://gateway.example/v1', model: 'studio-model', credential: '',
    });
  });

  it('hydrates a credential validated in Settings for the current app session', async () => {
    const onProviderContextChange = vi.fn();
    render(
      <I18nProvider bridge={{ loadWorkspace: vi.fn().mockResolvedValue({ schemaVersion: 2, settings, providers, projects: [], ideas: [] }), updateSettings: vi.fn() }} initialLocale="en-US">
        <RuntimeSelector
          value="openai-compatible"
          runtimes={runtimes}
          providers={providers}
          sessionCredentials={[{ providerId: 'provider-1', endpoint: providers[0].baseUrl, model: providers[0].model, credential: 'session-secret' }]}
          disabled={false}
          onChange={vi.fn()}
          onProviderContextChange={onProviderContextChange}
        />
      </I18nProvider>,
    );

    await (await screen.findByRole('button', { name: 'Edit provider connection' })).click();
    expect(await screen.findByLabelText('Session credential')).toHaveValue('session-secret');
    expect(onProviderContextChange).toHaveBeenLastCalledWith(expect.objectContaining({ credential: 'session-secret' }));
  });

  it('collapses configured provider fields into a readable connection summary', async () => {
    const user = await renderSelector();

    expect(screen.getByText('Studio Gateway · studio-model')).toBeVisible();
    expect(screen.queryByRole('textbox', { name: 'Provider endpoint' })).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Edit provider connection' }));
    expect(screen.getByRole('textbox', { name: 'Provider endpoint' })).toBeVisible();
    expect(screen.getByRole('button', { name: 'Hide provider connection' })).toBeVisible();
  });

  it('localizes the provider connection control', async () => {
    await renderSelector('vi-VN');
    expect(screen.getByRole('button', { name: 'Sửa kết nối nhà cung cấp' })).toBeVisible();
  });
});
