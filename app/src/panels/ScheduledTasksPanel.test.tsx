import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, expectTypeOf, it, vi } from 'vitest';
import {
  ScheduledTasksPanel,
  type ScheduledTask,
  type ScheduledTasksCopy,
  type ScheduledTasksCopyOverrides,
} from './ScheduledTasksPanel';

const vietnameseCopy: ScheduledTasksCopy = {
  title: 'Tác vụ đã lên lịch',
  description: 'Xem và quản lý các quy trình studio lặp lại.',
  createTask: 'Tạo tác vụ đã lên lịch',
  loading: 'Đang tải tác vụ đã lên lịch',
  loadError: 'Không thể tải tác vụ đã lên lịch.',
  retry: 'Thử lại',
  filterLabel: 'Lọc tác vụ theo trạng thái',
  filterAll: 'Tất cả trạng thái',
  statusLabel: 'Trạng thái',
  status: {
    active: 'Đang hoạt động',
    paused: 'Đã tạm dừng',
    completed: 'Đã hoàn tất',
    failed: 'Thất bại',
    cancelled: 'Đã hủy',
  },
  schedule: 'Lịch chạy',
  nextRun: 'Lần chạy tiếp theo',
  noNextRun: 'Chưa lên lịch',
  lastRun: 'Lần chạy gần nhất',
  neverRun: 'Chưa từng chạy',
  scope: 'Phạm vi',
  runtime: 'Runtime',
  edit: 'Sửa',
  cancel: 'Hủy',
  enable: 'Bật',
  pause: 'Tạm dừng',
  enableTask: (name) => `Bật ${name}`,
  pauseTask: (name) => `Tạm dừng ${name}`,
  emptyTitle: 'Chưa có tác vụ đã lên lịch',
  emptyBody: 'Tạo một tác vụ để tự động hóa quy trình studio lặp lại.',
  noMatchesTitle: 'Không có tác vụ phù hợp',
  noMatchesBody: 'Hãy thử một bộ lọc trạng thái khác.',
  clearFilter: 'Hiển thị tất cả tác vụ',
  taskCount: (visible, total) => visible === total ? `${total} tác vụ` : `${visible}/${total} tác vụ`,
};

const tasks: ScheduledTask[] = [
  {
    id: 'daily-build',
    title: 'Daily build check',
    promptSummary: 'Run the validation suite before stand-up.',
    cadence: 'Every weekday at 09:00',
    status: 'active',
    enabled: true,
    nextRunAt: '2026-09-10T02:00:00.000Z',
    lastRunAt: '2026-09-09T02:00:00.000Z',
    projectName: 'Arena',
    runtime: 'Codex CLI',
  },
  {
    id: 'weekly-report',
    title: 'Weekly report',
    promptSummary: 'Summarize the current studio status.',
    cadence: 'Every Friday at 16:00',
    status: 'paused',
    enabled: false,
    nextRunAt: null,
    lastRunAt: null,
    projectName: 'Arena',
  },
  {
    id: 'old-task',
    title: 'Archived migration',
    promptSummary: 'Review the archived migration record.',
    cadence: 'One time',
    status: 'completed',
    enabled: false,
    nextRunAt: null,
    lastRunAt: '2026-09-01T02:00:00.000Z',
  },
];

describe('ScheduledTasksPanel', () => {
  it('keeps nextRunAt required in the renderer DTO while allowing a null value', () => {
    expectTypeOf(tasks[0].nextRunAt).toEqualTypeOf<string | null>();
  });

  it('renders task cards with status, schedule, next run, and optional metadata', () => {
    render(<ScheduledTasksPanel tasks={tasks} locale="en-US" now="2026-09-09T12:00:00.000Z" />);

    expect(screen.getByRole('heading', { name: 'Scheduled Tasks' })).toBeVisible();
    expect(screen.getByText('Daily build check')).toBeVisible();
    expect(screen.getByText('Every weekday at 09:00')).toBeVisible();
    expect(within(screen.getByRole('article', { name: 'Daily build check' })).getByText('Active')).toBeVisible();
    expect(within(screen.getByRole('article', { name: 'Weekly report' })).getByText('Paused')).toBeVisible();
    expect(within(screen.getByRole('article', { name: 'Archived migration' })).getByText('Completed')).toBeVisible();
    const card = screen.getByRole('article', { name: 'Daily build check' });
    expect(within(card).getByText('Arena')).toBeVisible();
    expect(within(card).getByText('Codex CLI')).toBeVisible();
    expect(within(card).getByText('Next run')).toBeVisible();
    expect(within(card).getByText(/Sep 10, 2026/)).toBeVisible();
    expect(within(card).getByText(/in 14 hours/i)).toBeVisible();
    expect(within(card).getByText('Last run')).toBeVisible();
  });

  it('shows prompt summary and both project and session scope without rendering hidden runtime output', () => {
    const scopedTask: ScheduledTask = {
      ...tasks[0],
      promptSummary: 'Validate the current release candidate.',
      sessionId: 'session-release-prep',
    };
    render(<ScheduledTasksPanel tasks={[scopedTask]} />);

    const card = screen.getByRole('article', { name: 'Daily build check' });
    expect(within(card).getByText('Validate the current release candidate.')).toBeVisible();
    expect(within(card).getByText('Arena / session-release-prep')).toBeVisible();
    expect(within(card).queryByText(/raw output|credential|secret/i)).not.toBeInTheDocument();
  });

  it('filters by status and reports the selected filter without changing the input list', async () => {
    const user = userEvent.setup();
    const onFilterChange = vi.fn();
    render(<ScheduledTasksPanel tasks={tasks} onFilterChange={onFilterChange} />);

    const filter = screen.getByRole('combobox', { name: 'Filter tasks by status' });
    await user.selectOptions(filter, 'paused');

    expect(onFilterChange).toHaveBeenCalledWith('paused');
    expect(screen.getByRole('article', { name: 'Weekly report' })).toBeVisible();
    expect(screen.queryByRole('article', { name: 'Daily build check' })).not.toBeInTheDocument();
    expect(screen.queryByRole('article', { name: 'Archived migration' })).not.toBeInTheDocument();
    expect(screen.getByText('1 of 3 tasks')).toBeVisible();
  });

  it('exposes create, edit, cancel-request, and enabled-state seams only through explicit callbacks', async () => {
    const user = userEvent.setup();
    const onCreate = vi.fn();
    const onEdit = vi.fn();
    const onCancel = vi.fn();
    const onToggle = vi.fn();
    render(<ScheduledTasksPanel tasks={tasks} onCreate={onCreate} onEdit={onEdit} onCancel={onCancel} onToggle={onToggle} />);

    await user.click(screen.getByRole('button', { name: 'Create scheduled task' }));
    await user.click(screen.getByRole('button', { name: 'Edit Daily build check' }));
    await user.click(screen.getByRole('button', { name: 'Cancel Daily build check' }));
    await user.click(screen.getByRole('switch', { name: 'Pause Daily build check' }));

    expect(onCreate).toHaveBeenCalledOnce();
    expect(onEdit).toHaveBeenCalledWith(tasks[0]);
    expect(onCancel).toHaveBeenCalledWith(tasks[0]);
    expect(onToggle).toHaveBeenCalledWith(tasks[0], false);
    expect(screen.getByRole('button', { name: 'Cancel Archived migration' })).toBeDisabled();
    expect(screen.getByRole('switch', { name: 'Enable Archived migration' })).toBeDisabled();
  });

  it('keeps loading and retryable error states bounded without echoing backend details', async () => {
    const user = userEvent.setup();
    const onRetry = vi.fn();
    const onCreate = vi.fn();
    const { rerender } = render(<ScheduledTasksPanel tasks={tasks} status="loading" onCreate={onCreate} />);

    expect(screen.getByRole('status', { name: 'Loading scheduled tasks' })).toBeVisible();
    expect(screen.queryByText('Daily build check')).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Create scheduled task' })).toBeDisabled();

    rerender(<ScheduledTasksPanel tasks={tasks} status="error" onRetry={onRetry} />);
    expect(screen.getByRole('alert')).toHaveTextContent('Scheduled tasks could not be loaded.');
    expect(screen.queryByText(/private backend detail|credential|secret/i)).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Retry' }));
    expect(onRetry).toHaveBeenCalledOnce();
  });

  it('renders a safe empty state and keeps unavailable actions inert', async () => {
    const user = userEvent.setup();
    const onCreate = vi.fn();
    render(<ScheduledTasksPanel tasks={[]} onCreate={onCreate} />);

    expect(screen.getByRole('heading', { name: 'No scheduled tasks yet' })).toBeVisible();
    expect(screen.getByText('Create a task to automate a repeatable studio workflow.')).toBeVisible();
    expect(screen.queryByRole('article')).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Create scheduled task' }));
    expect(onCreate).toHaveBeenCalledOnce();
  });

  it('deep-merges partial injected copy and uses a locale-aware next-run date', () => {
    const copy: ScheduledTasksCopyOverrides = {
      title: 'Tác vụ đã lên lịch',
      description: 'Tự động hóa các quy trình lặp lại.',
      createTask: 'Tạo tác vụ đã lên lịch',
      filterLabel: 'Lọc tác vụ theo trạng thái',
      status: { active: 'Đang hoạt động' },
      nextRun: 'Lần chạy tiếp theo',
      emptyTitle: 'Chưa có tác vụ đã lên lịch',
    };

    render(<ScheduledTasksPanel tasks={[tasks[0]]} locale="vi-VN" copy={copy} />);

    expect(screen.getByRole('heading', { name: 'Tác vụ đã lên lịch' })).toBeVisible();
    expect(screen.getByRole('button', { name: 'Tạo tác vụ đã lên lịch' })).toBeVisible();
    expect(screen.getByRole('combobox', { name: 'Lọc tác vụ theo trạng thái' })).toBeVisible();
    expect(within(screen.getByRole('article', { name: 'Daily build check' })).getByText('Đang hoạt động')).toBeVisible();
    expect(within(screen.getByRole('article', { name: 'Daily build check' })).getByText(/10.*09.*2026/)).toBeVisible();
    expect(screen.queryByText(/missing|unknown translation|undefined/i)).not.toBeInTheDocument();
  });

  it('renders complete Vietnamese copy and a deterministic Vietnamese relative date', () => {
    render(
      <ScheduledTasksPanel
        tasks={[tasks[0]]}
        locale="vi-VN"
        now="2026-09-09T12:00:00.000Z"
        copy={vietnameseCopy}
        onCreate={vi.fn()}
        onEdit={vi.fn()}
        onCancel={vi.fn()}
        onToggle={vi.fn()}
      />,
    );

    const card = screen.getByRole('article', { name: 'Daily build check' });
    expect(screen.getByRole('heading', { name: 'Tác vụ đã lên lịch' })).toBeVisible();
    expect(screen.getByRole('option', { name: 'Tất cả trạng thái' })).toBeVisible();
    expect(screen.getByText('1 tác vụ')).toBeVisible();
    expect(within(card).getByLabelText('Trạng thái: Đang hoạt động')).toBeVisible();
    expect(within(card).getByText('Lịch chạy')).toBeVisible();
    expect(within(card).getByText('Lần chạy tiếp theo')).toBeVisible();
    expect(within(card).getByText(/sau 14 giờ nữa/i)).toBeVisible();
    expect(within(card).getByText('Lần chạy gần nhất')).toBeVisible();
    expect(within(card).getByText('Phạm vi')).toBeVisible();
    expect(within(card).getByRole('button', { name: 'Sửa Daily build check' })).toBeVisible();
    expect(within(card).getByRole('button', { name: 'Hủy Daily build check' })).toBeVisible();
    expect(within(card).getByRole('switch', { name: 'Tạm dừng Daily build check' })).toBeVisible();
  });

  it('does not expose invalid dates or unhandled raw errors', () => {
    const unsafeTask: ScheduledTask = {
      ...tasks[0],
      id: 'unsafe-date',
      title: '<script>alert(1)</script>',
      nextRunAt: 'not-a-date',
    };
    render(<ScheduledTasksPanel tasks={[unsafeTask]} />);

    const card = screen.getByRole('article', { name: '<script>alert(1)</script>' });
    expect(within(card).getByText('Not scheduled')).toBeVisible();
    expect(screen.queryByRole('img')).not.toBeInTheDocument();
    expect(screen.getByText('<script>alert(1)</script>')).toBeVisible();
  });
});
