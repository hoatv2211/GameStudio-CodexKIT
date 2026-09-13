import { act, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { describe, expect, it, vi } from 'vitest';
import { I18nProvider } from '../i18n';
import type { AsyncState, ChangeRecord, FileEntry, ResultRecord } from '../studio/contextTypes';
import type { WorkspaceBridge, WorkspaceSettings } from '../types';
import { ProjectContextPane } from './ProjectContextPane';

const settings: WorkspaceSettings = {
  locale: 'en-US',
  defaultRuntime: 'codex-cli',
  safetyMode: 'governed_developer',
};

function i18nBridge(locale: WorkspaceSettings['locale'] = 'en-US'): Pick<WorkspaceBridge, 'loadWorkspace' | 'updateSettings'> {
  return {
    loadWorkspace: vi.fn().mockResolvedValue({ schemaVersion: 2, settings: { ...settings, locale }, providers: [], projects: [], ideas: [] }),
    updateSettings: vi.fn().mockImplementation(async (next: WorkspaceSettings) => next),
  };
}

const emptyChanges: AsyncState<ChangeRecord[]> = { status: 'empty' };
const emptyResults: AsyncState<ResultRecord[]> = { status: 'empty' };

function PaneHarness({
  files,
  readProjectFile,
  locale = 'en-US',
  sessionId = 'session-1',
  onRefreshFiles = vi.fn(),
}: {
  files: AsyncState<FileEntry[]>;
  readProjectFile: React.ComponentProps<typeof ProjectContextPane>['readProjectFile'];
  locale?: WorkspaceSettings['locale'];
  sessionId?: string | null;
  onRefreshFiles?: () => void;
}) {
  const [tab, setTab] = useState<'files' | 'changes' | 'results'>('files');
  return (
    <I18nProvider bridge={i18nBridge(locale)} initialLocale={locale}>
      <ProjectContextPane
        projectId="project-1"
        sessionId={sessionId}
        activeTab={tab}
        files={files}
        changes={emptyChanges}
        results={emptyResults}
        onTabChange={setTab}
        onRefreshFiles={onRefreshFiles}
        onRefreshChanges={vi.fn()}
        onRefreshResults={vi.fn()}
        readProjectFile={readProjectFile}
      />
    </I18nProvider>
  );
}

describe('ProjectContextPane', () => {
  it('shows the explicit files empty state when a successful refresh returns no entries', () => {
    render(<PaneHarness files={{ status: 'ready', data: [] }} readProjectFile={vi.fn()} />);

    expect(screen.getByText('No files to show.')).toBeVisible();
    expect(document.querySelector('.files-context-layout')).not.toBeInTheDocument();
  });

  it('uses nested list disclosure semantics instead of claiming an ARIA tree widget', async () => {
    const user = userEvent.setup();
    render(
      <PaneHarness
        readProjectFile={vi.fn()}
        files={{
          status: 'ready',
          data: [
            { path: 'Assets', size: 0, directory: true, binary: false },
            { path: 'Assets/Hero.ts', size: 20, directory: false, binary: false },
          ],
        }}
      />,
    );

    expect(screen.queryByRole('tree')).not.toBeInTheDocument();
    expect(screen.queryByRole('treeitem')).not.toBeInTheDocument();
    const folder = screen.getByRole('button', { name: 'Assets' });
    expect(folder).toHaveAttribute('aria-expanded', 'false');
    await user.click(folder);
    expect(folder).toHaveAttribute('aria-expanded', 'true');
    expect(screen.getByRole('button', { name: 'Hero.ts' })).toBeVisible();
  });

  it('expands a bounded tree and lazily previews only a backend-returned file path', async () => {
    const user = userEvent.setup();
    const readProjectFile = vi.fn().mockResolvedValue({ text: 'export class Hero {}', binary: false, truncated: false });
    render(
      <PaneHarness
        readProjectFile={readProjectFile}
        files={{
          status: 'ready',
          data: [
            { path: 'Assets', size: 0, directory: true, binary: false },
            { path: 'Assets/Scripts', size: 0, directory: true, binary: false },
            { path: 'Assets/Scripts/Hero.ts', size: 20, directory: false, binary: false },
          ],
        }}
      />,
    );

    expect(screen.queryByRole('button', { name: 'Hero.ts' })).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Assets' }));
    await user.click(screen.getByRole('button', { name: 'Scripts' }));
    await user.click(screen.getByRole('button', { name: 'Hero.ts' }));

    expect(readProjectFile).toHaveBeenCalledWith({ projectId: 'project-1', path: 'Assets/Scripts/Hero.ts' });
    const preview = await screen.findByRole('region', { name: 'File preview' });
    expect(within(preview).getByText('Assets/Scripts/Hero.ts')).toBeVisible();
    expect(within(preview).getByText('export class Hero {}')).toBeVisible();
  });

  it('renders binary and truncated previews without treating binary bytes as text', async () => {
    const user = userEvent.setup();
    const readProjectFile = vi.fn()
      .mockResolvedValueOnce({ text: 'not-safe-binary-text', binary: true, truncated: false })
      .mockResolvedValueOnce({ text: 'first bounded lines', binary: false, truncated: true });
    const files: FileEntry[] = [
      { path: 'icon.png', size: 2048, directory: false, binary: true },
      { path: 'large.log', size: 999999, directory: false, binary: false },
    ];
    render(<PaneHarness readProjectFile={readProjectFile} files={{ status: 'ready', data: files }} />);

    await user.click(screen.getByRole('button', { name: 'icon.png' }));
    expect(await screen.findByText('Binary preview is unavailable.')).toBeVisible();
    expect(screen.queryByText('not-safe-binary-text')).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'large.log' }));
    expect(await screen.findByText('Preview truncated to the safe size limit.')).toBeVisible();
    expect(screen.getByText('first bounded lines')).toBeVisible();
  });

  it('invalidates the selected preview before refreshing the file list', async () => {
    const user = userEvent.setup();
    const onRefreshFiles = vi.fn();
    render(
      <PaneHarness
        files={{ status: 'ready', data: [{ path: 'Hero.ts', size: 20, directory: false, binary: false }] }}
        readProjectFile={vi.fn().mockResolvedValue({ text: 'stale preview', binary: false, truncated: false })}
        onRefreshFiles={onRefreshFiles}
      />,
    );

    await user.click(screen.getByRole('button', { name: 'Hero.ts' }));
    expect(await screen.findByText('stale preview')).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Refresh' }));

    expect(onRefreshFiles).toHaveBeenCalledOnce();
    expect(screen.queryByText('stale preview')).not.toBeInTheDocument();
    expect(screen.getByText('Select a file to preview.')).toBeVisible();
  });

  it('rejects a pending preview after the session context changes', async () => {
    const user = userEvent.setup();
    let resolvePreview!: (value: { text: string; binary: boolean; truncated: boolean }) => void;
    const readProjectFile = vi.fn().mockReturnValue(new Promise((resolve) => { resolvePreview = resolve; }));
    const props = {
      files: { status: 'ready' as const, data: [{ path: 'Hero.ts', size: 20, directory: false, binary: false }] },
      readProjectFile,
    };
    const view = render(<PaneHarness {...props} sessionId="session-1" />);
    await user.click(screen.getByRole('button', { name: 'Hero.ts' }));

    await act(async () => {
      view.rerender(<PaneHarness {...props} sessionId="session-2" />);
      resolvePreview({ text: 'late stale preview', binary: false, truncated: false });
      await Promise.resolve();
    });

    expect(screen.queryByText('late stale preview')).not.toBeInTheDocument();
    expect(screen.getByText('Select a file to preview.')).toBeVisible();
  });

  it('switches tabs, shows typed states, retries explicitly and localizes Vietnamese labels', async () => {
    const user = userEvent.setup();
    const retry = vi.fn();
    function StatefulPane() {
      const [tab, setTab] = useState<'files' | 'changes' | 'results'>('files');
      return (
        <I18nProvider bridge={i18nBridge('vi-VN')} initialLocale="vi-VN">
          <ProjectContextPane
            projectId="project-1"
            sessionId="session-1"
            activeTab={tab}
            files={{ status: 'error', error: 'D:\\private\\token.txt secret-value' }}
            changes={{ status: 'loading' }}
            results={{ status: 'empty' }}
            onTabChange={setTab}
            onRefreshFiles={retry}
            onRefreshChanges={vi.fn()}
            onRefreshResults={vi.fn()}
            readProjectFile={vi.fn()}
          />
        </I18nProvider>
      );
    }
    render(<StatefulPane />);

    expect(await screen.findByRole('tab', { name: 'File' })).toHaveAttribute('aria-selected', 'true');
    expect(screen.getByRole('alert')).toHaveTextContent('Không thể tải context.');
    expect(screen.queryByText(/token\.txt|secret-value/)).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Thử lại' }));
    expect(retry).toHaveBeenCalledOnce();

    await user.click(screen.getByRole('tab', { name: 'Thay đổi' }));
    expect(screen.getByText('Đang tải context…')).toBeVisible();
    await user.click(screen.getByRole('tab', { name: 'Kết quả' }));
    expect(screen.getByText('Chưa có kết quả.')).toBeVisible();
  });

  it('opens only a packet-bound artifact and discards a late preview after project change', async () => {
    const user = userEvent.setup();
    let resolveArtifact!: (value: { text: string; binary: boolean; truncated: boolean }) => void;
    const readPacketArtifact = vi.fn().mockReturnValue(new Promise((resolve) => { resolveArtifact = resolve; }));
    const shared = {
      sessionId: 'session-1',
      activeTab: 'results' as const,
      files: { status: 'empty' as const },
      changes: { status: 'empty' as const },
      results: { status: 'ready' as const, data: [{ commandLabel: 'check', exitCode: 0, durationMs: 1, summary: 'ok', artifactPath: 'evidence/report.txt', artifactSha256: 'a'.repeat(64) }] },
      onTabChange: vi.fn(), onRefreshFiles: vi.fn(), onRefreshChanges: vi.fn(), onRefreshResults: vi.fn(), readProjectFile: vi.fn(), readPacketArtifact,
    };
    const view = render(<I18nProvider bridge={i18nBridge()}><ProjectContextPane {...shared} projectId="project-1" /></I18nProvider>);
    await user.click(screen.getByRole('button', { name: 'evidence/report.txt' }));
    expect(readPacketArtifact).toHaveBeenCalledWith('evidence/report.txt');

    await act(async () => {
      view.rerender(<I18nProvider bridge={i18nBridge()}><ProjectContextPane {...shared} projectId="project-2" /></I18nProvider>);
      resolveArtifact({ text: 'late artifact from project one', binary: false, truncated: false });
      await Promise.resolve();
    });
    expect(screen.queryByText('late artifact from project one')).not.toBeInTheDocument();
    expect(screen.queryByRole('region', { name: 'Recorded artifact preview' })).not.toBeInTheDocument();
  });
});
