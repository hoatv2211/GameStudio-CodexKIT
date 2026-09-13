import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { I18nProvider } from '../i18n';
import type { RuntimeInfo, WorkspaceBridge, WorkspaceSettings } from '../types';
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

const bridge: Pick<WorkspaceBridge, 'loadWorkspace' | 'updateSettings'> = {
  loadWorkspace: vi.fn().mockResolvedValue({ schemaVersion: 2, settings, providers: [], projects: [], ideas: [] }),
  updateSettings: vi.fn().mockResolvedValue(settings),
};

function renderSettings(overrides: Record<string, unknown> = {}) {
  const props = {
    settings,
    runtimes,
    onSave: vi.fn().mockResolvedValue(settings),
    ...overrides,
  };
  return render(
    <I18nProvider bridge={bridge}>
      <SettingsPanel {...props} />
    </I18nProvider>,
  );
}

describe('Settings section navigation', () => {
  it('exposes five tabs with roving keyboard selection and one labelled panel', async () => {
    const user = userEvent.setup();
    renderSettings();

    const navigation = screen.getByRole('tablist', { name: 'Settings sections' });
    const tabs = screen.getAllByRole('tab');
    expect(navigation).toHaveAttribute('aria-orientation', 'vertical');
    expect(tabs.map((tab) => tab.textContent)).toEqual([
      'General',
      'Runtime / Models',
      'Provider Channels',
      'MCP diagnostics',
      'Shortcuts',
    ]);

    tabs[0].focus();
    await user.keyboard('{ArrowDown}');
    expect(screen.getByRole('tab', { name: 'Runtime / Models' })).toHaveAttribute('aria-selected', 'true');
    expect(screen.getByRole('tabpanel')).toHaveAccessibleName('Runtime / Models');

    await user.keyboard('{End}');
    expect(screen.getByRole('tab', { name: 'Shortcuts' })).toHaveAttribute('aria-selected', 'true');
  });

  it('uses injected copy for the complete section navigation surface', () => {
    renderSettings({
      copy: {
        sections: {
          navigationLabel: 'Cac muc cai dat',
          general: 'Chung',
          runtime: 'Runtime va mo hinh',
          providers: 'Kenh nha cung cap',
          mcp: 'Chan doan MCP',
          shortcuts: 'Phim tat',
        },
      },
    });

    expect(screen.getByRole('tablist', { name: 'Cac muc cai dat' })).toBeVisible();
    expect(screen.getByRole('tab', { name: 'Chung' })).toBeVisible();
    expect(screen.getByRole('tab', { name: 'Runtime va mo hinh' })).toBeVisible();
    expect(screen.getByRole('tab', { name: 'Kenh nha cung cap' })).toBeVisible();
    expect(screen.getByRole('tab', { name: 'Chan doan MCP' })).toBeVisible();
    expect(screen.getByRole('tab', { name: 'Phim tat' })).toBeVisible();
    expect(screen.queryByRole('tab', { name: 'General' })).not.toBeInTheDocument();
  });
});
