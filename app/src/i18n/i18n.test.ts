import { createElement } from 'react';
import { act, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import {
  DEFAULT_LOCALE,
  LOCALES,
  catalogKeys,
  createTranslator,
  formatCount,
  formatDate,
  t,
  I18nProvider,
  useI18n,
} from './index';
import { enUS } from './en-US';
import { viVN } from './vi-VN';
import type { Locale, Workspace, WorkspaceBridge, WorkspaceSettings } from '../types';

function workspace(locale: Locale = 'en-US', defaultRuntime: WorkspaceSettings['defaultRuntime'] = 'codex-cli'): Workspace {
  return {
    schemaVersion: 2,
    settings: { locale, safetyMode: 'governed_developer', defaultRuntime },
    providers: [],
    projects: [],
    ideas: [],
  };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((resolvePromise, rejectPromise) => {
    resolve = resolvePromise;
    reject = rejectPromise;
  });
  return { promise, resolve, reject };
}

function placeholders(value: string): string[] {
  return [...value.matchAll(/\{([a-zA-Z0-9_.-]+)\}/g)]
    .map((match) => match[1])
    .sort();
}

function LocaleHarness() {
  const i18n = useI18n();
  const settingsFlow = i18n as typeof i18n & {
    settings?: WorkspaceSettings;
    updateSettings?: (settings: WorkspaceSettings) => Promise<void>;
  };
  return createElement(
    'div',
    null,
    createElement('output', { 'aria-label': 'locale' }, i18n.locale),
    createElement('output', { 'aria-label': 'settings-label' }, i18n.t('nav.settings')),
    createElement('output', { 'aria-label': 'default-runtime' }, settingsFlow.settings?.defaultRuntime ?? 'settings-unavailable'),
    createElement('button', { type: 'button', onClick: () => { void i18n.setLocale('vi-VN').catch(() => undefined); } }, 'select-vi'),
    createElement('button', { type: 'button', onClick: () => { void i18n.setLocale('en-US').catch(() => undefined); } }, 'select-en'),
    createElement('button', {
      type: 'button',
      onClick: () => {
        if (settingsFlow.settings && settingsFlow.updateSettings) {
          void settingsFlow.updateSettings({ ...settingsFlow.settings, defaultRuntime: 'openai-compatible' }).catch(() => undefined);
        }
      },
    }, 'select-provider-runtime'),
  );
}

function renderLocale(bridge: Pick<WorkspaceBridge, 'loadWorkspace' | 'updateSettings'>) {
  return render(createElement(I18nProvider, { bridge }, createElement(LocaleHarness)));
}

describe('English-first locale catalogs', () => {
  it('uses English as the default and resolves a translated label', () => {
    expect(DEFAULT_LOCALE).toBe('en-US');
    expect(LOCALES).toEqual(['en-US', 'vi-VN']);
    expect(t('app.name')).toBe(enUS['app.name']);
    expect(createTranslator('vi-VN')('app.name')).toBe(viVN['app.name']);
  });

  it('keeps the Vietnamese catalog exactly in parity with English', () => {
    expect(new Set(Object.keys(viVN))).toEqual(new Set(Object.keys(enUS)));
    expect(catalogKeys('en-US')).toEqual(catalogKeys('vi-VN'));
    for (const key of catalogKeys('en-US')) {
      expect(viVN[key].trim(), key).not.toBe('');
      expect(placeholders(viVN[key]), key).toEqual(placeholders(enUS[key]));
    }
  });

  it('interpolates values without exposing fallback markers', () => {
    const translate = createTranslator('vi-VN');
    const rendered = translate('session.taskCount', { count: 3 });
    expect(rendered).toContain('3');
    expect(rendered).not.toMatch(/\{\w+\}|missing|undefined/i);
  });

  it('formats counts and dates using the selected locale', () => {
    const instant = new Date('2026-09-09T00:00:00.000Z');
    expect(formatCount(1200, 'en-US')).toBe('1,200');
    expect(formatCount(1200, 'vi-VN')).toBe('1.200');
    expect(formatDate(instant, 'en-US')).toContain('2026');
    expect(formatDate(instant, 'vi-VN')).toContain('2026');
    expect(formatDate(instant, 'en-US')).not.toBe(formatDate(instant, 'vi-VN'));
    expect(formatDate('not-a-date', 'en-US')).toBe('Unavailable');
    expect(formatDate('not-a-date', 'vi-VN')).toBe('Không khả dụng');
  });

  it('rejects an unknown key rather than rendering a visible placeholder', () => {
    expect(() => t('not.a.real.key' as never)).toThrow(/translation key/i);
  });

  it('accepts an explicit locale for typed callers', () => {
    const locale: Locale = 'vi-VN';
    expect(t('nav.settings', undefined, locale)).toBe(viVN['nav.settings']);
  });

  it('localizes general UI nouns instead of leaking English defaults', () => {
    const translate = createTranslator('vi-VN');

    expect(translate('session.project')).toBe('Dự án');
    expect(translate('status.project')).toBe('Dự án');
    expect(translate('composer.context')).toBe('Ngữ cảnh');
  });
});

describe('locale settings flow', () => {
  it('hydrates the persisted locale through the typed workspace bridge', async () => {
    const bridge = {
      loadWorkspace: async () => workspace('vi-VN'),
      updateSettings: async (settings: WorkspaceSettings) => settings,
    };

    renderLocale(bridge);

    expect(await screen.findByLabelText('locale')).toHaveTextContent('vi-VN');
    expect(screen.getByLabelText('settings-label')).toHaveTextContent('Cài đặt');
  });

  it('optimistically selects and persists locale without changing other safe settings', async () => {
    let persisted: WorkspaceSettings | undefined;
    const bridge = {
      loadWorkspace: async () => workspace('en-US', 'openai-compatible'),
      updateSettings: async (settings: WorkspaceSettings) => {
        persisted = settings;
        return settings;
      },
    };
    renderLocale(bridge);
    await waitFor(() => expect(screen.getByLabelText('locale')).toHaveTextContent('en-US'));

    await userEvent.click(screen.getByRole('button', { name: 'select-vi' }));

    expect(screen.getByLabelText('locale')).toHaveTextContent('vi-VN');
    await waitFor(() => expect(persisted).toEqual({
      locale: 'vi-VN',
      safetyMode: 'governed_developer',
      defaultRuntime: 'openai-compatible',
    }));
  });

  it('rolls back the optimistic locale when native persistence fails', async () => {
    const write = deferred<WorkspaceSettings>();
    const bridge = {
      loadWorkspace: async () => workspace('en-US'),
      updateSettings: () => write.promise,
    };
    renderLocale(bridge);
    await waitFor(() => expect(screen.getByLabelText('locale')).toHaveTextContent('en-US'));

    await userEvent.click(screen.getByRole('button', { name: 'select-vi' }));
    expect(screen.getByLabelText('locale')).toHaveTextContent('vi-VN');
    await act(async () => { write.reject(new Error('write failed')); });

    await waitFor(() => expect(screen.getByLabelText('locale')).toHaveTextContent('en-US'));
    expect(screen.getByLabelText('settings-label')).toHaveTextContent('Settings');
  });

  it('does not let stale hydration override a newer user locale selection', async () => {
    const hydration = deferred<Workspace>();
    let persisted: WorkspaceSettings | undefined;
    const bridge = {
      loadWorkspace: () => hydration.promise,
      updateSettings: async (settings: WorkspaceSettings) => {
        persisted = settings;
        return settings;
      },
    };
    renderLocale(bridge);

    await userEvent.click(screen.getByRole('button', { name: 'select-vi' }));
    expect(screen.getByLabelText('locale')).toHaveTextContent('vi-VN');
    await act(async () => { hydration.resolve(workspace('en-US', 'openai-compatible')); });

    await waitFor(() => expect(persisted?.locale).toBe('vi-VN'));
    expect(screen.getByLabelText('locale')).toHaveTextContent('vi-VN');
    expect(screen.getByLabelText('settings-label')).toHaveTextContent('Cài đặt');
  });

  it('keeps a saved runtime when locale is persisted afterward', async () => {
    const writes: WorkspaceSettings[] = [];
    const bridge = {
      loadWorkspace: async () => workspace('en-US'),
      updateSettings: async (settings: WorkspaceSettings) => {
        writes.push(settings);
        return settings;
      },
    };
    renderLocale(bridge);

    await userEvent.click(screen.getByRole('button', { name: 'select-provider-runtime' }));
    await waitFor(() => expect(screen.getByLabelText('default-runtime')).toHaveTextContent('openai-compatible'));
    await userEvent.click(screen.getByRole('button', { name: 'select-vi' }));

    await waitFor(() => expect(writes).toHaveLength(2));
    expect(writes[1]).toEqual({
      locale: 'vi-VN',
      safetyMode: 'governed_developer',
      defaultRuntime: 'openai-compatible',
    });
    expect(screen.getByLabelText('default-runtime')).toHaveTextContent('openai-compatible');
  });
});
