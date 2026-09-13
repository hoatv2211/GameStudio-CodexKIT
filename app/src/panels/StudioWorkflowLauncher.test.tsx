import { act, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { I18nProvider } from '../i18n';
import type { Locale, WorkspaceSettings } from '../types';
import { StudioWorkflowLauncher, type WorkflowPacketDraft } from './StudioWorkflowLauncher';

async function setup(locale: Locale = 'en-US', disabled = false, onPreparePacket?: (draft: WorkflowPacketDraft) => void) {
  const onChoose = vi.fn();
  const settings: WorkspaceSettings = { locale, defaultRuntime: 'codex-cli', safetyMode: 'governed_developer' };
  const bridge = {
    loadWorkspace: vi.fn().mockResolvedValue({ schemaVersion: 2, settings, providers: [], projects: [], ideas: [] }),
    updateSettings: vi.fn().mockImplementation(async (next: WorkspaceSettings) => next),
  };
  await act(async () => { render(<I18nProvider initialLocale={locale} bridge={bridge}>
    <StudioWorkflowLauncher onChoose={onChoose} {...(onPreparePacket ? { onPreparePacket } : {})} disabled={disabled} />
  </I18nProvider>); });
  return { user: userEvent.setup(), onChoose, onPreparePacket };
}

const phases = [
  ['concept', 'Concept', 'Concept brief; audience and core loop; feasibility risks.'],
  ['prototype', 'Prototype', 'Playable core loop; placeholder assets; playtest questions.'],
  ['vertical-slice', 'Vertical slice', 'Representative polished slice; art/audio targets; performance budget.'],
  ['production', 'Production', 'Owned work packets; content pipeline; milestone and dependency plan.'],
  ['qa-playtest', 'QA/playtest', 'Test matrix; playtest evidence; defect triage and exit criteria.'],
  ['release-liveops', 'Release/liveops', 'Release checklist; rollback plan; telemetry and liveops handoff.'],
];

describe('StudioWorkflowLauncher', () => {
  it.each(phases)('prepares only the selected %s phase with visible deliverables', async (value, label, deliverables) => {
    const { user, onChoose } = await setup();
    const phase = screen.getByRole('combobox', { name: 'Phase' });
    expect(within(phase).getAllByRole('option')).toHaveLength(6);
    await user.selectOptions(phase, value);
    expect(phase).toHaveValue(value);
    expect(screen.getByText(deliverables)).toBeVisible();
    expect(onChoose).not.toHaveBeenCalled();
    expect(screen.getAllByRole('button')).toHaveLength(1);
    await user.click(screen.getByRole('button', { name: 'Prepare task' }));
    expect(onChoose).toHaveBeenCalledOnce();
    const prompt = onChoose.mock.calls[0][0] as string;
    expect(prompt).toContain(`Phase: ${label}`);
    expect(prompt).toContain(deliverables);
    for (const requirement of ['planning only', 'Inspect the existing project', 'actual installed catalog', 'studio roles', 'design', 'art', 'audio', 'engineering', 'QA', 'production', 'product', 'one writer', 'approval', 'acceptance evidence', 'BLOCKED']) {
      expect(prompt).toContain(requirement);
    }
    expect(prompt).toContain('Do not claim roles are loaded or a pipeline is complete');
    expect(screen.queryByRole('progressbar')).not.toBeInTheDocument();
    expect(screen.getByText('Creates an editable draft in the composer. Nothing runs until you send it.')).toBeVisible();
    expect(screen.getByRole('region', { name: 'Studio workflow' })).toHaveClass('studio-workflow-launcher');
  });

  it('changes the planning scope from a bounded prototype to midcore without submitting on selection', async () => {
    const { user, onChoose } = await setup();
    const scope = screen.getByRole('combobox', { name: 'Scope' });
    expect(scope).toHaveValue('prototype');
    await user.click(screen.getByRole('button', { name: 'Prepare task' }));
    expect(onChoose.mock.calls[0][0]).toContain('Scope: Prototype');
    expect(onChoose.mock.calls[0][0]).toContain('one core loop');
    await user.selectOptions(scope, 'midcore');
    expect(onChoose).toHaveBeenCalledTimes(1);
    await user.click(screen.getByRole('button', { name: 'Prepare task' }));
    expect(onChoose.mock.calls[1][0]).toContain('Scope: Midcore');
    expect(onChoose.mock.calls[1][0]).toContain('progression, economy, content cadence');
  });

  it('uses one packet-template action when an execution surface owns the draft', async () => {
    const onPreparePacket = vi.fn();
    const { user, onChoose } = await setup('en-US', false, onPreparePacket);
    expect(screen.queryByRole('button', { name: 'Prepare task' })).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Use in execution packet' }));
    expect(onChoose).not.toHaveBeenCalled();
    expect(onPreparePacket).toHaveBeenCalledOnce();
    expect(onPreparePacket.mock.calls[0][0].prompt).toContain('planning only');
    expect(onPreparePacket.mock.calls[0][0].checkIds).toEqual(['python_unittest']);
  });

  it('disables phase, scope and preparation without invoking the callback', async () => {
    const { user, onChoose } = await setup('en-US', true);
    const phase = screen.getByRole('combobox', { name: 'Phase' });
    const scope = screen.getByRole('combobox', { name: 'Scope' });
    expect(phase).toBeDisabled();
    expect(scope).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Prepare task' })).toBeDisabled();
    await user.selectOptions(phase, 'production');
    await user.selectOptions(scope, 'midcore');
    await user.click(screen.getByRole('button', { name: 'Prepare task' }));
    expect(phase).toHaveValue('concept');
    expect(scope).toHaveValue('prototype');
    expect(onChoose).not.toHaveBeenCalled();
  });

  it('uses Vietnamese labels, deliverables and a Vietnamese planning draft', async () => {
    const { user, onChoose } = await setup('vi-VN');
    await user.selectOptions(screen.getByRole('combobox', { name: 'Giai đoạn' }), 'release-liveops');
    await user.selectOptions(screen.getByRole('combobox', { name: 'Quy mô' }), 'midcore');
    expect(screen.getByText('Danh sách phát hành; kế hoạch khôi phục; bàn giao đo lường và vận hành.')).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Chuẩn bị tác vụ' }));
    const prompt = onChoose.mock.calls[0][0] as string;
    expect(prompt).toContain('Giai đoạn: Phát hành / vận hành');
    expect(prompt).toContain('Quy mô: Midcore');
    expect(prompt).toContain('Chỉ lập kế hoạch');
    expect(prompt).toContain('catalog thực tế đã cài đặt');
    expect(prompt).toContain('phê duyệt');
    expect(prompt).toContain('bằng chứng nghiệm thu');
  });
});
