import { cleanup, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { I18nProvider } from '../i18n';
import type { WorkspaceBridge, WorkspaceSettings } from '../types';
import { ProjectSelector } from './ProjectSelector';

const settings: WorkspaceSettings = {
  locale: 'en-US',
  defaultRuntime: 'codex-cli',
  safetyMode: 'governed_developer',
};

const i18nBridge: Pick<WorkspaceBridge, 'loadWorkspace' | 'updateSettings'> = {
  loadWorkspace: vi.fn().mockResolvedValue({ schemaVersion: 2, settings, providers: [], projects: [], ideas: [] }),
  updateSettings: vi.fn().mockImplementation(async (next) => next),
};

function ControlledSelectorHarness({ initialOpen = false, showRegisterTrigger = false }) {
  const [dialogOpen, setDialogOpen] = useState(initialOpen);
  const [generation, setGeneration] = useState(0);
  return (
    <>
      <button type="button" onClick={() => setDialogOpen(true)}>Request registration</button>
      <button type="button" onClick={() => setGeneration((current) => current + 1)}>Remount selector</button>
      <ProjectSelector
        key={generation}
        projects={[]}
        selectedProjectId={null}
        onSelect={vi.fn()}
        onRegisterProject={vi.fn()}
        registerDialogOpen={dialogOpen}
        onRegisterDialogOpenChange={setDialogOpen}
        showRegisterTrigger={showRegisterTrigger}
      />
    </>
  );
}

afterEach(() => {
  cleanup();
});

describe('ProjectSelector', () => {
  it('fills the project path from the folder picker', async () => {
    const user = userEvent.setup();
    const onPickProjectFolder = vi.fn().mockResolvedValue('D:\\Games\\Arena');
    render(
      <I18nProvider bridge={i18nBridge}>
        <ProjectSelector
          projects={[]}
          selectedProjectId={null}
          onSelect={vi.fn()}
          onRegisterProject={vi.fn()}
          onPickProjectFolder={onPickProjectFolder}
          registerDialogOpen
        />
      </I18nProvider>,
    );

    const dialog = await screen.findByRole('dialog', { name: 'Register project' });
    await user.click(within(dialog).getByRole('button', { name: 'Browse for project folder' }));

    expect(onPickProjectFolder).toHaveBeenCalledOnce();
    expect(within(dialog).getByRole('textbox', { name: 'Project path' })).toHaveValue('D:\\Games\\Arena');
  });

  it('keeps a pending controlled registration dialog open across selector remounts', async () => {
    const user = userEvent.setup();
    render(<I18nProvider bridge={i18nBridge}><ControlledSelectorHarness initialOpen /></I18nProvider>);

    expect(await screen.findByRole('dialog', { name: 'Register project' })).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Remount selector' }));
    expect(await screen.findByRole('dialog', { name: 'Register project' })).toBeVisible();
  });

  it('keeps a consumed close across remounts and opens for a later request', async () => {
    const user = userEvent.setup();
    render(<I18nProvider bridge={i18nBridge}><ControlledSelectorHarness initialOpen /></I18nProvider>);

    const dialog = await screen.findByRole('dialog', { name: 'Register project' });
    await user.click(within(dialog).getByRole('button', { name: 'Cancel' }));
    expect(screen.queryByRole('dialog', { name: 'Register project' })).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Remount selector' }));
    expect(screen.queryByRole('dialog', { name: 'Register project' })).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Request registration' }));
    expect(await screen.findByRole('dialog', { name: 'Register project' })).toBeVisible();
  });

  it('keeps the sidebar registration trigger connected to the controlled dialog', async () => {
    const user = userEvent.setup();
    render(
      <I18nProvider bridge={i18nBridge}>
        <ControlledSelectorHarness showRegisterTrigger />
      </I18nProvider>,
    );

    await user.click(screen.getByRole('button', { name: 'Register project' }));
    expect(await screen.findByRole('dialog', { name: 'Register project' })).toBeVisible();
  });
});
