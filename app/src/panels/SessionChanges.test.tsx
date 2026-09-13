import { render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { I18nProvider } from '../i18n';
import type { WorkspaceBridge, WorkspaceSettings } from '../types';
import { SessionChanges } from './SessionChanges';

const settings: WorkspaceSettings = { locale: 'en-US', defaultRuntime: 'codex-cli', safetyMode: 'governed_developer' };
const i18nBridge: Pick<WorkspaceBridge, 'loadWorkspace' | 'updateSettings'> = {
  loadWorkspace: vi.fn().mockResolvedValue({ schemaVersion: 2, settings, providers: [], projects: [], ideas: [] }),
  updateSettings: vi.fn().mockImplementation(async (next: WorkspaceSettings) => next),
};

describe('SessionChanges', () => {
  it('renders ownership-safe badges, rename metadata and bounded unified diffs', () => {
    render(
      <I18nProvider bridge={i18nBridge}>
        <SessionChanges changes={[
          { path: 'Assets/Hero.ts', kind: 'preExisting', diff: { text: '@@ -1 +1 @@\n-old\n+new', binary: false, truncated: false } },
          { path: 'Assets/NewHero.ts', previousPath: 'Assets/OldHero.ts', kind: 'modifiedBySession', diff: { text: 'bounded diff', binary: false, truncated: true } },
          { path: 'Assets/icon.png', kind: 'addedBySession', diff: { text: '', binary: true, truncated: false } },
          { path: 'Assets/Removed.ts', kind: 'deletedBySession' },
          { path: 'Assets/Unknown.ts', kind: 'unknown' },
        ]} />
      </I18nProvider>,
    );

    expect(screen.getByText('Pre-existing')).toBeVisible();
    expect(screen.getByText('Modified by session')).toBeVisible();
    expect(screen.getByText('Added by session')).toBeVisible();
    expect(screen.getByText('Deleted by session')).toBeVisible();
    expect(screen.getByText('Unknown ownership')).toBeVisible();
    expect(screen.getByText('Assets/OldHero.ts')).toBeVisible();
    expect(screen.getByText((_, element) => element?.tagName === 'PRE' && element.textContent === '@@ -1 +1 @@\n-old\n+new')).toBeVisible();
    expect(screen.getByText('Diff truncated to the safe size limit.')).toBeVisible();
    expect(screen.getByText('Binary diff is unavailable.')).toBeVisible();
  });
});
