import { cleanup, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  ExpertRolesPanel,
  MAX_INDEXED_EXPERT_ROLES,
  MAX_RENDERED_EXPERT_ROLES,
  type ExpertRole,
  type ExpertRolesLabels,
} from './ExpertRolesPanel';

const labels: ExpertRolesLabels = {
  title: 'Expert Roles',
  description: 'Choose a bounded specialist for the next studio task.',
  searchLabel: 'Search expert roles',
  searchPlaceholder: 'Search by role, discipline or skill',
  domainFilterLabel: 'Filter by domain',
  engineFilterLabel: 'Filter by engine',
  allDomains: 'All domains',
  allEngines: 'All engines',
  resultSummary: (matching, total) => `${matching} of ${total} roles`,
  renderLimitSummary: (rendered, matching) => `Showing first ${rendered} of ${matching} matching roles.`,
  catalogLimitSummary: (indexed, total) => `Searching first ${indexed} of ${total} roles.`,
  listLabel: 'Expert role catalog',
  loading: 'Loading expert roles',
  error: 'The expert role catalog could not be loaded.',
  retry: 'Retry',
  emptyTitle: 'No expert roles available',
  emptyDescription: 'The role catalog is empty. Refresh when a catalog is available.',
  noMatchTitle: 'No roles match your filters',
  noMatchDescription: 'Try a different phrase or clear the filters.',
  clearFilters: 'Clear filters',
  detailEmptyTitle: 'Select an expert role',
  detailEmptyDescription: 'Choose a role to review its scope and safety boundaries.',
  compose: 'Use this role',
  openDefinition: 'Open definition',
  selectRole: (name) => `Select ${name}`,
  composeRole: (name) => `Use ${name}`,
  openRole: (name) => `Open ${name} definition`,
  kind: 'Type',
  sandboxMode: 'Sandbox mode',
  reasoningEffort: 'Reasoning effort',
  discipline: 'Discipline',
  availability: 'Availability',
  available: 'Available',
  unavailable: 'Unavailable',
  unavailableReason: 'Unavailable reason',
  domainTags: 'Domains',
  supportedEngines: 'Supported engines',
  requiredSkills: 'Required skills',
  ownedScope: 'Owned scope',
  readScope: 'Read scope',
  forbiddenActions: 'Forbidden actions',
  validationCommands: 'Validation commands',
  noDetails: 'Not specified',
  readOnly: 'Read-only',
  workspaceWrite: 'Workspace write',
  core: 'Core',
  specialist: 'Specialist',
  low: 'Low',
  medium: 'Medium',
  high: 'High',
  xhigh: 'Very high',
  max: 'Maximum',
  ultra: 'Ultra',
};

const viLabels: ExpertRolesLabels = {
  title: 'Vai trò chuyên gia',
  description: 'Chọn chuyên gia có phạm vi rõ ràng cho tác vụ tiếp theo.',
  searchLabel: 'Tìm vai trò chuyên gia',
  searchPlaceholder: 'Tìm theo vai trò, lĩnh vực hoặc kỹ năng',
  domainFilterLabel: 'Lọc theo lĩnh vực',
  engineFilterLabel: 'Lọc theo engine',
  allDomains: 'Tất cả lĩnh vực',
  allEngines: 'Tất cả engine',
  resultSummary: (matching, total) => `${matching}/${total} vai trò`,
  renderLimitSummary: (rendered, matching) => `Hiển thị ${rendered}/${matching} vai trò phù hợp đầu tiên.`,
  catalogLimitSummary: (indexed, total) => `Tìm trong ${indexed}/${total} vai trò đầu tiên.`,
  listLabel: 'Danh mục vai trò chuyên gia',
  loading: 'Đang tải vai trò chuyên gia',
  error: 'Không thể tải danh mục vai trò chuyên gia.',
  retry: 'Thử lại',
  emptyTitle: 'Chưa có vai trò chuyên gia',
  emptyDescription: 'Danh mục đang trống. Hãy tải lại khi có dữ liệu.',
  noMatchTitle: 'Không có vai trò phù hợp',
  noMatchDescription: 'Thử từ khóa khác hoặc xóa bộ lọc.',
  clearFilters: 'Xóa bộ lọc',
  detailEmptyTitle: 'Chọn một vai trò chuyên gia',
  detailEmptyDescription: 'Chọn vai trò để xem phạm vi và giới hạn an toàn.',
  compose: 'Dùng vai trò này',
  openDefinition: 'Mở định nghĩa',
  selectRole: (name) => `Chọn ${name}`,
  composeRole: (name) => `Dùng ${name}`,
  openRole: (name) => `Mở định nghĩa ${name}`,
  kind: 'Loại',
  sandboxMode: 'Chế độ sandbox',
  reasoningEffort: 'Mức suy luận',
  discipline: 'Chuyên môn',
  availability: 'Khả dụng',
  available: 'Có thể dùng',
  unavailable: 'Không khả dụng',
  unavailableReason: 'Lý do không khả dụng',
  domainTags: 'Lĩnh vực',
  supportedEngines: 'Engine hỗ trợ',
  requiredSkills: 'Kỹ năng bắt buộc',
  ownedScope: 'Phạm vi sở hữu',
  readScope: 'Phạm vi đọc',
  forbiddenActions: 'Hành động bị cấm',
  validationCommands: 'Lệnh kiểm chứng',
  noDetails: 'Chưa chỉ định',
  readOnly: 'Chỉ đọc',
  workspaceWrite: 'Ghi workspace',
  core: 'Cốt lõi',
  specialist: 'Chuyên gia',
  low: 'Thấp',
  medium: 'Trung bình',
  high: 'Cao',
  xhigh: 'Rất cao',
  max: 'Tối đa',
  ultra: 'Ultra',
};

const roles: ExpertRole[] = [
  {
    id: 'investigator',
    name: 'Investigator',
    description: 'Maps ownership, dependencies and evidence without changing source.',
    kind: 'core',
    sandboxMode: 'read-only',
    reasoningEffort: 'high',
    discipline: 'Discovery',
    domainTags: ['architecture', 'production'],
    supportedEngines: ['Any'],
    availability: { status: 'available' },
    requiredSkills: ['code-intelligence-contract'],
    readScopePatterns: ['src/**', 'tests/**'],
    forbiddenActions: ['Edit source'],
    validationCommands: ['rg --files'],
    localeText: {
      'vi-VN': {
        name: 'Điều tra viên',
        description: 'Lập bản đồ ownership và dependency mà không sửa mã nguồn.',
        discipline: 'Khám phá',
      },
    },
  },
  {
    id: 'unity-csharp-client',
    name: 'Unity C# Client',
    description: 'Owns Unity client, scene, prefab, UI and performance work.',
    kind: 'specialist',
    sandboxMode: 'workspace-write',
    reasoningEffort: 'high',
    discipline: 'Unity client engineering',
    domainTags: ['client', 'ui'],
    supportedEngines: ['Unity'],
    availability: { status: 'available' },
    requiredSkills: ['unity-ui-rendering-debugging', 'unity-asset-guid-meta-audit'],
    ownedScopePatterns: ['client/**/Assets/**'],
    readScopePatterns: ['client/**', 'tests/**'],
    forbiddenActions: ['Publish builds'],
    validationCommands: ['Unity EditMode tests'],
  },
  {
    id: 'unreal-world-builder',
    name: 'Unreal World Builder',
    description: 'Builds large streamed environments for Unreal projects.',
    kind: 'specialist',
    sandboxMode: 'workspace-write',
    reasoningEffort: 'high',
    discipline: 'World building',
    domainTags: ['content', 'world'],
    supportedEngines: ['Unreal'],
    availability: { status: 'unavailable', reason: 'Adapter is not installed.' },
    requiredSkills: ['level-and-content-design-review'],
  },
];

afterEach(() => cleanup());

describe('ExpertRolesPanel', () => {
  it('keeps loading state bounded and does not render partial role data', () => {
    render(<ExpertRolesPanel roles={roles} status="loading" labels={labels} />);
    expect(screen.getByRole('status', { name: 'Loading expert roles' })).toBeVisible();
    expect(screen.queryByText('Investigator')).not.toBeInTheDocument();
    expect(screen.queryByText('Unity C# Client')).not.toBeInTheDocument();
  });

  it('intersects search, domain and engine filters and reconciles hidden selection', async () => {
    const user = userEvent.setup();
    const onComposeRole = vi.fn();
    render(<ExpertRolesPanel roles={roles} labels={labels} onComposeRole={onComposeRole} />);
    expect(screen.getByRole('region', { name: 'Investigator' })).toBeVisible();
    await user.selectOptions(screen.getByRole('combobox', { name: 'Filter by domain' }), 'client');
    await user.selectOptions(screen.getByRole('combobox', { name: 'Filter by engine' }), 'Unity');
    await user.type(screen.getByRole('searchbox', { name: 'Search expert roles' }), 'rendering');
    expect(screen.getByText('1 of 3 roles')).toBeVisible();
    expect(screen.queryByRole('button', { name: 'Select Investigator' })).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Select Unity C# Client' })).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByRole('region', { name: 'Unity C# Client' })).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Use Unity C# Client' }));
    expect(onComposeRole).toHaveBeenCalledWith('unity-csharp-client');
  });

  it('uses keyboard controls and sends only the stable ID across every callback seam', async () => {
    const user = userEvent.setup();
    const sentinel = {
      ...roles[1],
      id: 'safe-role-id',
      name: 'Safe Role',
      prompt: 'RAW PROMPT MUST NEVER CROSS THE SEAM',
      body: 'UNTRUSTED ROLE BODY',
    } as ExpertRole & { prompt: string; body: string };
    const onSelectRole = vi.fn();
    const onComposeRole = vi.fn();
    const onOpenRole = vi.fn();
    render(<ExpertRolesPanel roles={[sentinel]} labels={labels} onSelectRole={onSelectRole} onComposeRole={onComposeRole} onOpenRole={onOpenRole} />);

    const card = screen.getByRole('button', { name: 'Select Safe Role' });
    card.focus();
    await user.keyboard('{Enter}');
    expect(onSelectRole).toHaveBeenCalledWith('safe-role-id');

    const compose = screen.getByRole('button', { name: 'Use Safe Role' });
    compose.focus();
    await user.keyboard(' ');
    expect(onComposeRole).toHaveBeenCalledWith('safe-role-id');
    expect(onComposeRole.mock.calls.flat()).toEqual(['safe-role-id']);

    const open = screen.getByRole('button', { name: 'Open Safe Role definition' });
    open.focus();
    await user.keyboard('{Enter}');
    expect(onOpenRole).toHaveBeenCalledWith('safe-role-id');
    expect(JSON.stringify([...onSelectRole.mock.calls, ...onComposeRole.mock.calls, ...onOpenRole.mock.calls])).not.toContain('RAW PROMPT');
    expect(screen.queryByText('RAW PROMPT MUST NEVER CROSS THE SEAM')).not.toBeInTheDocument();
  });

  it('shows unavailable roles but blocks composition with a localized reason', async () => {
    const user = userEvent.setup();
    const onComposeRole = vi.fn();
    render(<ExpertRolesPanel roles={[roles[2]]} labels={labels} onComposeRole={onComposeRole} />);
    expect(screen.getAllByText('Unavailable').length).toBeGreaterThanOrEqual(1);
    expect(screen.getByText('Adapter is not installed.')).toBeVisible();
    const compose = screen.getByRole('button', { name: 'Use Unreal World Builder' });
    expect(compose).toBeDisabled();
    await user.click(compose);
    expect(onComposeRole).not.toHaveBeenCalled();
  });

  it('localizes loading, error, empty, no-match and ready actions through injectable labels', async () => {
    const user = userEvent.setup();
    const onRetry = vi.fn();
    const onComposeRole = vi.fn();
    const { rerender } = render(<ExpertRolesPanel roles={roles} status="loading" labels={viLabels} locale="vi-VN" />);
    expect(screen.getByRole('status', { name: 'Đang tải vai trò chuyên gia' })).toBeVisible();

    rerender(<ExpertRolesPanel roles={[]} status="error" labels={viLabels} locale="vi-VN" onRetry={onRetry} />);
    expect(screen.getByRole('alert')).toHaveTextContent('Không thể tải danh mục vai trò chuyên gia.');
    await user.click(screen.getByRole('button', { name: 'Thử lại' }));
    expect(onRetry).toHaveBeenCalledOnce();

    rerender(<ExpertRolesPanel roles={[]} labels={viLabels} locale="vi-VN" />);
    expect(screen.getByRole('heading', { name: 'Chưa có vai trò chuyên gia' })).toBeVisible();

    rerender(<ExpertRolesPanel roles={roles} labels={viLabels} locale="vi-VN" onComposeRole={onComposeRole} />);
    expect(screen.getAllByText('Điều tra viên').length).toBeGreaterThanOrEqual(1);
    expect(screen.getByRole('combobox', { name: 'Lọc theo lĩnh vực' })).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Dùng Điều tra viên' }));
    expect(onComposeRole).toHaveBeenCalledWith('investigator');
    await user.type(screen.getByRole('searchbox', { name: 'Tìm vai trò chuyên gia' }), 'không-tồn-tại');
    expect(screen.getByRole('heading', { name: 'Không có vai trò phù hợp' })).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Xóa bộ lọc' }));
    expect(screen.getByRole('searchbox', { name: 'Tìm vai trò chuyên gia' })).toHaveValue('');
    expect(screen.queryByText(/No roles|Clear filters|Retry|Loading expert/i)).not.toBeInTheDocument();
  });

  it('caps catalog indexing and rendered matches with explicit overflow evidence', () => {
    const oversizedRoles = Array.from({ length: MAX_INDEXED_EXPERT_ROLES + 7 }, (_, index): ExpertRole => ({
      id: `bounded-${index}`,
      name: `Bounded role ${index}`,
      description: 'Bounded renderer fixture.',
      domainTags: ['bounded'],
      supportedEngines: ['Any'],
      availability: { status: 'available' },
    }));
    render(<ExpertRolesPanel roles={oversizedRoles} labels={labels} />);
    expect(screen.getAllByRole('button', { name: /^Select Bounded role/ })).toHaveLength(MAX_RENDERED_EXPERT_ROLES);
    expect(screen.getByText(`Showing first ${MAX_RENDERED_EXPERT_ROLES} of ${MAX_INDEXED_EXPERT_ROLES} matching roles.`)).toBeVisible();
    expect(screen.getByText(`Searching first ${MAX_INDEXED_EXPERT_ROLES} of ${oversizedRoles.length} roles.`)).toBeVisible();
    expect(screen.queryByText(`Bounded role ${MAX_INDEXED_EXPERT_ROLES}`)).not.toBeInTheDocument();
  });

  it('deduplicates repeated detail values before assigning React keys', () => {
    const duplicateRole: ExpertRole = { ...roles[0], requiredSkills: ['code-intelligence-contract', 'code-intelligence-contract'] };
    render(<ExpertRolesPanel roles={[duplicateRole]} labels={labels} />);
    const requiredSkills = screen.getByRole('region', { name: 'Required skills' });
    expect(within(requiredSkills).getAllByText('code-intelligence-contract')).toHaveLength(1);
  });
});
