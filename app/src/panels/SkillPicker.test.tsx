import { cleanup, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { bridge } from '../bridge';
import { I18nProvider } from '../i18n';
import type { RuntimeInfo, SkillCatalogEntry, Workspace, WorkspaceBridge, WorkspaceSettings } from '../types';
import { AIDock } from './AIDock';

const i18nBridge: Pick<WorkspaceBridge, 'loadWorkspace' | 'updateSettings'> = {
  loadWorkspace: vi.fn(() => new Promise<Workspace>(() => {})),
  updateSettings: vi.fn().mockImplementation(async (next: WorkspaceSettings) => next),
};
const runtimes: RuntimeInfo[] = [
  { id: 'codex-cli', status: 'unverified', code: 'runtime_not_probed', toolsAvailable: true },
];
const catalog: SkillCatalogEntry[] = Array.from({ length: 9 }, (_, index) => ({
  id: `skill-${index + 1}`,
  name: `skill-${index + 1}`,
  description: `Use when skill ${index + 1} is needed.`,
  risk: index === 0 ? 'high' : 'read-only',
  maturity: index === 0 ? 'experimental' : 'beta',
  localeText: {
    'en-US': { name: `Skill ${index + 1}`, description: `English purpose ${index + 1}` },
    'vi-VN': { name: `Kỹ năng ${index + 1}`, description: `Mục đích ${index + 1}` },
  },
}));

function renderDock(initialLocale: 'en-US' | 'vi-VN' = 'en-US') {
  const onSend = vi.fn().mockResolvedValue(undefined);
  const props: React.ComponentProps<typeof AIDock> = {
    sessionId: 'session-1',
    sessionTitle: 'Combat prototype',
    projectName: 'Arena',
    runtime: 'codex-cli',
    runtimes,
    messages: [],
    taskStatus: 'idle',
    onSend,
    onCancel: vi.fn().mockResolvedValue(undefined),
    onApproval: vi.fn(),
    onUserInput: vi.fn(),
    onRuntimeChange: vi.fn(),
    onSkills: vi.fn(),
    onContext: vi.fn(),
  };
  const view = render(
    <I18nProvider bridge={i18nBridge} initialLocale={initialLocale}>
      <AIDock {...props} />
    </I18nProvider>,
  );
  return { onSend, props, view };
}

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe('SkillPicker integration', () => {
  it('opens from the Skills button, loads the catalog and projects localized metadata', async () => {
    const user = userEvent.setup();
    let resolveCatalog!: (value: typeof catalog) => void;
    vi.spyOn(bridge, 'listSkillCatalog').mockReturnValue(new Promise((resolve) => { resolveCatalog = resolve; }));
    renderDock('vi-VN');

    await user.click(screen.getByRole('button', { name: 'Kỹ năng' }));
    const dialog = await screen.findByRole('dialog', { name: 'Chọn kỹ năng' });
    expect(within(dialog).getByText('Đang tải danh mục kỹ năng…')).toBeVisible();

    resolveCatalog(catalog);
    expect(await within(dialog).findByText('Kỹ năng 1')).toBeVisible();
    expect(within(dialog).getByText('Mục đích 1')).toBeVisible();
    expect(within(dialog).getByText('Rủi ro cao')).toBeVisible();
    expect(within(dialog).getByText('Thử nghiệm')).toBeVisible();
  });

  it('supports retry, empty and search states without exposing skill bodies', async () => {
    const user = userEvent.setup();
    vi.spyOn(bridge, 'listSkillCatalog')
      .mockRejectedValueOnce(new Error('private backend detail'))
      .mockResolvedValueOnce([])
      .mockResolvedValueOnce(catalog);
    renderDock();

    await user.click(screen.getByRole('button', { name: 'Skills' }));
    const dialog = await screen.findByRole('dialog', { name: 'Select skills' });
    expect(await within(dialog).findByRole('alert')).toHaveTextContent('The skill catalog could not be loaded.');
    expect(within(dialog).queryByText('private backend detail')).not.toBeInTheDocument();

    await user.click(within(dialog).getByRole('button', { name: 'Retry' }));
    expect(await within(dialog).findByText('No skills are available in the catalog.')).toBeVisible();
    await user.click(within(dialog).getByRole('button', { name: 'Refresh' }));
    await user.type(within(dialog).getByRole('searchbox', { name: 'Search skills' }), 'purpose 2');
    expect(await within(dialog).findByText('Skill 2')).toBeVisible();
    expect(within(dialog).queryByText('Skill 1')).not.toBeInTheDocument();
  });

  it('recovers from no matches without reloading or losing selection and labels search counts', async () => {
    const user = userEvent.setup();
    const load = vi.spyOn(bridge, 'listSkillCatalog').mockResolvedValue(catalog);
    renderDock();
    await user.click(screen.getByRole('button', { name: 'Skills' }));
    const dialog = await screen.findByRole('dialog', { name: 'Select skills' });
    const search = within(dialog).getByRole('searchbox', { name: 'Search skills' });
    expect(within(dialog).getByText('Search skills', { selector: 'label' })).toBeVisible();
    expect(search).toHaveAccessibleDescription('9 of 9 skills shown. 0 of 8 skills selected');
    await user.click(within(dialog).getByRole('checkbox', { name: 'Skill 1' }));
    await user.type(search, 'not-a-skill');
    expect(within(dialog).getByText('No skills match this view.')).toBeVisible();
    expect(within(dialog).queryByRole('button', { name: 'Refresh' })).not.toBeInTheDocument();
    expect(search).toHaveAccessibleDescription('0 of 9 skills shown. 1 of 8 skills selected');
    await user.click(within(dialog).getByRole('button', { name: 'Clear search' }));
    expect(search).toHaveFocus();
    expect(search).toHaveValue('');
    expect(within(dialog).getByRole('checkbox', { name: 'Skill 1' })).toBeChecked();
    expect(load).toHaveBeenCalledOnce();
  });

  it('filters selected skills, intersects search and recovers after removing the last selection', async () => {
    const user = userEvent.setup();
    vi.spyOn(bridge, 'listSkillCatalog').mockResolvedValue(catalog);
    renderDock();
    await user.click(screen.getByRole('button', { name: 'Skills' }));
    const dialog = await screen.findByRole('dialog', { name: 'Select skills' });
    await user.click(within(dialog).getByRole('checkbox', { name: 'Skill 1' }));
    await user.click(within(dialog).getByRole('checkbox', { name: 'Selected skills' }));
    expect(within(dialog).queryByRole('checkbox', { name: 'Skill 2' })).not.toBeInTheDocument();
    const search = within(dialog).getByRole('searchbox', { name: 'Search skills' });
    await user.type(search, 'purpose 2');
    expect(within(dialog).getByText('No skills match this view.')).toBeVisible();
    await user.click(within(dialog).getByRole('button', { name: 'Clear search' }));
    await user.click(within(dialog).getByRole('checkbox', { name: 'Skill 1' }));
    expect(within(dialog).getByText('No skills match this view.')).toBeVisible();
    await user.click(within(dialog).getByRole('button', { name: 'Clear filters' }));
    expect(within(dialog).getByRole('checkbox', { name: 'Skill 1' })).not.toBeChecked();
    expect(within(dialog).getByRole('checkbox', { name: 'Skill 2' })).toBeEnabled();
    expect(within(dialog).getByText('Skill 2')).toBeVisible();
  });

  it('offers Vietnamese no-match recovery copy', async () => {
    const user = userEvent.setup();
    vi.spyOn(bridge, 'listSkillCatalog').mockResolvedValue(catalog);
    renderDock('vi-VN');
    await user.click(screen.getByRole('button', { name: 'Kỹ năng' }));
    const dialog = await screen.findByRole('dialog', { name: 'Chọn kỹ năng' });
    await user.type(within(dialog).getByRole('searchbox', { name: 'Tìm kỹ năng' }), 'not-a-skill');
    await user.click(within(dialog).getByRole('button', { name: 'Xóa tìm kiếm' }));
    expect(within(dialog).getByText('Kỹ năng 1')).toBeVisible();
  });

  it('caps selection at eight, shows removable chips and sends only selected IDs', async () => {
    const user = userEvent.setup();
    vi.spyOn(bridge, 'listSkillCatalog').mockResolvedValue(catalog);
    const { onSend } = renderDock();
    await user.click(screen.getByRole('button', { name: 'Skills' }));
    const dialog = await screen.findByRole('dialog', { name: 'Select skills' });

    for (let index = 1; index <= 8; index += 1) {
      await user.click(within(dialog).getByRole('checkbox', { name: `Skill ${index}` }));
    }
    expect(within(dialog).getByRole('checkbox', { name: 'Skill 9' })).toBeDisabled();
    expect(within(dialog).getByText('8 of 8 skills selected')).toBeVisible();
    await user.click(within(dialog).getByRole('button', { name: 'Close' }));
    await waitFor(() => expect(document.querySelector('body > div[aria-hidden="true"]')).toBeNull());

    const firstChip = screen.getByRole('button', { name: 'Remove Skill 1' });
    expect(firstChip).toBeVisible();
    expect(firstChip).toHaveTextContent(/^Skill 1$/);
    await user.click(firstChip);
    await user.type(screen.getByRole('textbox', { name: 'Message' }), 'Review combat');
    await user.click(screen.getByRole('button', { name: 'Send' }));

    await waitFor(() => expect(onSend).toHaveBeenCalledOnce());
    const submission = onSend.mock.calls[0][0];
    expect(submission.skillIds).toEqual(['skill-2', 'skill-3', 'skill-4', 'skill-5', 'skill-6', 'skill-7', 'skill-8']);
    expect(Object.keys(submission).sort()).toEqual(['attachments', 'prompt', 'providerContext', 'skillIds']);
    expect(JSON.stringify(submission)).not.toContain('English purpose');
  });

  it('opens the same picker from the /skills command without sending', async () => {
    const user = userEvent.setup();
    vi.spyOn(bridge, 'listSkillCatalog').mockResolvedValue(catalog);
    const { onSend } = renderDock();

    await user.type(screen.getByRole('textbox', { name: 'Message' }), '/skills');

    expect(await screen.findByRole('dialog', { name: 'Select skills' })).toBeVisible();
    expect(onSend).not.toHaveBeenCalled();
  });

  it('does not carry selected skills into another session', async () => {
    const user = userEvent.setup();
    vi.spyOn(bridge, 'listSkillCatalog').mockResolvedValue(catalog);
    const { props, view } = renderDock();
    await user.click(screen.getByRole('button', { name: 'Skills' }));
    const dialog = await screen.findByRole('dialog', { name: 'Select skills' });
    await user.click(within(dialog).getByRole('checkbox', { name: 'Skill 1' }));
    await user.click(within(dialog).getByRole('button', { name: 'Close' }));
    await waitFor(() => expect(document.querySelector('body > div[aria-hidden="true"]')).toBeNull());
    expect(screen.getByRole('button', { name: 'Remove Skill 1' })).toBeVisible();

    view.rerender(
      <I18nProvider bridge={i18nBridge} initialLocale="en-US">
        <AIDock {...props} sessionId="session-2" sessionTitle="Second session" />
      </I18nProvider>,
    );

    expect(screen.queryByRole('button', { name: 'Remove Skill 1' })).not.toBeInTheDocument();
  });
});
