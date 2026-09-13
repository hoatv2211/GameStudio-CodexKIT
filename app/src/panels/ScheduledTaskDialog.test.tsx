import { cleanup, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { ScheduledTaskView } from '../types';
import { ScheduledTaskDialog, type ScheduledTaskDialogCopy } from './ScheduledTaskDialog';

const copy: ScheduledTaskDialogCopy = {
  createTitle: 'Create schedule',
  editTitle: 'Edit schedule',
  cancelTitle: 'Cancel schedule',
  cancelBody: (title) => `Cancel ${title}?`,
  title: 'Title',
  prompt: 'Prompt',
  replacementPrompt: 'Replacement prompt',
  replacementPromptHint: 'Leave empty to preserve the stored prompt.',
  cadence: 'Cadence',
  once: 'Once',
  daily: 'Daily',
  weekly: 'Weekly',
  runAt: 'Run at UTC',
  hour: 'Hour',
  minute: 'Minute',
  utcOffset: 'UTC offset minutes',
  weekdays: 'Weekdays',
  weekdaysHint: '1-7 comma separated',
  scope: 'Scope',
  workspace: 'Workspace',
  project: 'Project',
  session: 'Session',
  runtime: 'Runtime',
  enabled: 'Enabled',
  save: 'Save schedule',
  confirmCancel: 'Confirm cancellation',
  close: 'Close',
  submitError: 'Schedule could not be saved.',
};

const existing: ScheduledTaskView = {
  id: 'schedule-1',
  title: 'Nightly checks',
  promptSummary: 'Private prompt summary only',
  cadence: { type: 'daily', hour: 9, minute: 5, utcOffsetMinutes: 420 },
  enabled: true,
  scope: { type: 'workspace' },
  runtime: 'codex-cli',
  status: 'active',
  revision: 7,
  nextRunAt: '2026-09-10T02:05:00Z',
  lastRunAt: null,
  createdAt: '2026-09-09T00:00:00Z',
  updatedAt: '2026-09-09T00:00:00Z',
};

afterEach(cleanup);

describe('ScheduledTaskDialog', () => {
  it('emits a typed create request for a bounded weekly project schedule', async () => {
    const user = userEvent.setup();
    const onCreate = vi.fn().mockResolvedValue(undefined);
    render(
      <ScheduledTaskDialog
        open
        mode={{ type: 'create' }}
        projects={[{ id: 'project-1', name: 'Arena', canonicalPath: 'D:\\Games\\Arena', unityVersion: '6000.3', registeredAt: '2026-09-09T00:00:00Z' }]}
        sessions={[]}
        defaultRuntime="codex-cli"
        copy={copy}
        onOpenChange={vi.fn()}
        onCreate={onCreate}
        onUpdate={vi.fn()}
        onCancel={vi.fn()}
      />,
    );

    const dialog = screen.getByRole('dialog', { name: 'Create schedule' });
    await user.type(within(dialog).getByRole('textbox', { name: 'Title' }), 'Weekly build');
    await user.type(within(dialog).getByRole('textbox', { name: 'Prompt' }), 'Run the governed build');
    await user.selectOptions(within(dialog).getByRole('combobox', { name: 'Cadence' }), 'weekly');
    await user.clear(within(dialog).getByRole('spinbutton', { name: 'Hour' }));
    await user.type(within(dialog).getByRole('spinbutton', { name: 'Hour' }), '22');
    await user.clear(within(dialog).getByRole('spinbutton', { name: 'Minute' }));
    await user.type(within(dialog).getByRole('spinbutton', { name: 'Minute' }), '15');
    await user.clear(within(dialog).getByRole('spinbutton', { name: 'UTC offset minutes' }));
    await user.type(within(dialog).getByRole('spinbutton', { name: 'UTC offset minutes' }), '420');
    await user.type(within(dialog).getByRole('textbox', { name: 'Weekdays' }), '1,3,5');
    await user.selectOptions(within(dialog).getByRole('combobox', { name: 'Scope' }), 'project');
    await user.selectOptions(within(dialog).getByRole('combobox', { name: 'Project' }), 'project-1');
    await user.click(within(dialog).getByRole('button', { name: 'Save schedule' }));

    expect(onCreate).toHaveBeenCalledWith({
      title: 'Weekly build',
      prompt: 'Run the governed build',
      cadence: { type: 'weekly', weekdays: [1, 3, 5], hour: 22, minute: 15, utcOffsetMinutes: 420 },
      enabled: true,
      scope: { type: 'project', projectId: 'project-1' },
      runtime: 'codex-cli',
    });
  });

  it('uses the current revision for edit and omits an empty replacement prompt', async () => {
    const user = userEvent.setup();
    const onUpdate = vi.fn().mockResolvedValue(undefined);
    render(
      <ScheduledTaskDialog
        open
        mode={{ type: 'edit', task: existing }}
        projects={[]}
        sessions={[]}
        defaultRuntime="codex-cli"
        copy={copy}
        onOpenChange={vi.fn()}
        onCreate={vi.fn()}
        onUpdate={onUpdate}
        onCancel={vi.fn()}
      />,
    );

    await user.clear(screen.getByRole('textbox', { name: 'Title' }));
    await user.type(screen.getByRole('textbox', { name: 'Title' }), 'Morning checks');
    await user.click(screen.getByRole('button', { name: 'Save schedule' }));

    expect(onUpdate).toHaveBeenCalledWith(expect.objectContaining({ id: 'schedule-1', expectedRevision: 7, title: 'Morning checks' }));
    expect(onUpdate.mock.calls[0][0]).not.toHaveProperty('prompt');
  });

  it('requires an explicit in-app confirmation before emitting cancellation', async () => {
    const user = userEvent.setup();
    const onCancel = vi.fn().mockResolvedValue(undefined);
    render(
      <ScheduledTaskDialog
        open
        mode={{ type: 'cancel', task: existing }}
        projects={[]}
        sessions={[]}
        defaultRuntime="codex-cli"
        copy={copy}
        onOpenChange={vi.fn()}
        onCreate={vi.fn()}
        onUpdate={vi.fn()}
        onCancel={onCancel}
      />,
    );

    expect(onCancel).not.toHaveBeenCalled();
    expect(screen.getByText('Cancel Nightly checks?')).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Confirm cancellation' }));
    expect(onCancel).toHaveBeenCalledWith({ id: 'schedule-1', expectedRevision: 7 });
  });
});
