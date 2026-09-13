import { render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { I18nProvider } from '../i18n';
import type { WorkspaceBridge, WorkspaceSettings } from '../types';
import { SessionResults } from './SessionResults';

const settings: WorkspaceSettings = { locale: 'en-US', defaultRuntime: 'codex-cli', safetyMode: 'governed_developer' };
const i18nBridge: Pick<WorkspaceBridge, 'loadWorkspace' | 'updateSettings'> = {
  loadWorkspace: vi.fn().mockResolvedValue({ schemaVersion: 2, settings, providers: [], projects: [], ideas: [] }),
  updateSettings: vi.fn().mockImplementation(async (next: WorkspaceSettings) => next),
};

describe('SessionResults', () => {
  it('renders typed safe evidence without turning exit zero into regression PASS or exposing raw errors', () => {
    render(
      <I18nProvider bridge={i18nBridge}>
        <SessionResults results={[
          {
            commandLabel: 'npm test -- --run ProjectContextPane',
            exitCode: 0,
            durationMs: 1534,
            summary: '12 focused tests completed.',
            artifactPath: 'evidence/frontend/results.json',
            rawError: 'D:\\private\\.env SECRET_TOKEN=do-not-render',
          } as never,
        ]} />
      </I18nProvider>,
    );

    expect(screen.getByText('npm test -- --run ProjectContextPane')).toBeVisible();
    expect(screen.getByText('Exit 0')).toBeVisible();
    expect(screen.getByText('1.53 s')).toBeVisible();
    expect(screen.getByText('12 focused tests completed.')).toBeVisible();
    expect(screen.getByText('evidence/frontend/results.json')).toBeVisible();
    expect(screen.queryByText(/regression pass/i)).not.toBeInTheDocument();
    expect(screen.queryByText(/SECRET_TOKEN|do-not-render|private/i)).not.toBeInTheDocument();
  });
});
