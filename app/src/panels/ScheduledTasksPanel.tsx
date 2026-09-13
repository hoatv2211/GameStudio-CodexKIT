import {
  Badge,
  Button,
  MessageBar,
  MessageBarBody,
  Spinner,
} from '@fluentui/react-components';
import {
  Add20Regular,
  CalendarAgenda24Regular,
  Clock20Regular,
  Dismiss20Regular,
  Edit20Regular,
  Filter20Regular,
  FolderOpen20Regular,
  Bot20Regular,
} from '@fluentui/react-icons';
import { useId, useMemo, useState, type CSSProperties, type ReactNode } from 'react';

/** The lifecycle states that are meaningful for a scheduled (rather than running) task. */
export type ScheduledTaskStatus = 'active' | 'paused' | 'completed' | 'failed' | 'cancelled';

export type ScheduledTaskFilter = 'all' | ScheduledTaskStatus;
export type ScheduledTasksLoadStatus = 'loading' | 'ready' | 'error';

/**
 * A display-safe task record. The panel intentionally accepts already-normalized
 * values and never reaches into the bridge or a service to fetch more data.
 */
export interface ScheduledTask {
  id: string;
  title: string;
  promptSummary: string;
  cadence: string;
  status: ScheduledTaskStatus;
  enabled: boolean;
  nextRunAt: string | null;
  lastRunAt?: string | null;
  projectId?: string | null;
  projectName?: string | null;
  sessionId?: string | null;
  runtime?: string | null;
}

export interface ScheduledTasksCopy {
  title: string;
  description: string;
  createTask: string;
  loading: string;
  loadError: string;
  retry: string;
  filterLabel: string;
  filterAll: string;
  statusLabel: string;
  status: Record<ScheduledTaskStatus, string>;
  schedule: string;
  nextRun: string;
  noNextRun: string;
  lastRun: string;
  neverRun: string;
  scope: string;
  runtime: string;
  edit: string;
  cancel: string;
  enable: string;
  pause: string;
  enableTask: (name: string) => string;
  pauseTask: (name: string) => string;
  emptyTitle: string;
  emptyBody: string;
  noMatchesTitle: string;
  noMatchesBody: string;
  clearFilter: string;
  taskCount: (visible: number, total: number) => string;
}

/** Deep-partial copy makes it practical for a host to inject only translated strings. */
export type ScheduledTasksCopyOverrides = Omit<Partial<ScheduledTasksCopy>, 'status' | 'taskCount'> & {
  status?: Partial<Record<ScheduledTaskStatus, string>>;
  taskCount?: (visible: number, total: number) => string;
};

export const defaultScheduledTasksCopy: ScheduledTasksCopy = {
  title: 'Scheduled Tasks',
  description: 'Review and manage repeatable studio workflows.',
  createTask: 'Create scheduled task',
  loading: 'Loading scheduled tasks',
  loadError: 'Scheduled tasks could not be loaded.',
  retry: 'Retry',
  filterLabel: 'Filter tasks by status',
  filterAll: 'All statuses',
  statusLabel: 'Status',
  status: {
    active: 'Active',
    paused: 'Paused',
    completed: 'Completed',
    failed: 'Failed',
    cancelled: 'Cancelled',
  },
  schedule: 'Schedule',
  nextRun: 'Next run',
  noNextRun: 'Not scheduled',
  lastRun: 'Last run',
  neverRun: 'Never run',
  scope: 'Scope',
  runtime: 'Runtime',
  edit: 'Edit',
  cancel: 'Cancel',
  enable: 'Enable',
  pause: 'Pause',
  enableTask: (name) => `Enable ${name}`,
  pauseTask: (name) => `Pause ${name}`,
  emptyTitle: 'No scheduled tasks yet',
  emptyBody: 'Create a task to automate a repeatable studio workflow.',
  noMatchesTitle: 'No tasks match this status',
  noMatchesBody: 'Try another status filter to see more tasks.',
  clearFilter: 'Show all tasks',
  taskCount: (visible, total) => {
    const noun = total === 1 ? 'task' : 'tasks';
    return visible === total ? `${total} ${noun}` : `${visible} of ${total} ${noun}`;
  },
};

export interface ScheduledTasksPanelProps {
  tasks: readonly ScheduledTask[];
  status?: ScheduledTasksLoadStatus;
  /** Optional controlled filter. Omit to let the panel manage its own filter state. */
  filter?: ScheduledTaskFilter;
  defaultFilter?: ScheduledTaskFilter;
  onFilterChange?: (filter: ScheduledTaskFilter) => void;
  onRetry?: () => void;
  onCreate?: () => void;
  onEdit?: (task: ScheduledTask) => void;
  /** Requests cancellation; the host owns confirmation and persistence. */
  onCancel?: (task: ScheduledTask) => void;
  onToggle?: (task: ScheduledTask, nextEnabled: boolean) => void;
  /** BCP-47 locale used only for safe display formatting (defaults to English). */
  locale?: string;
  /** Injectable clock keeps relative dates deterministic in tests and previews. */
  now?: Date | string | number;
  copy?: ScheduledTasksCopyOverrides;
}

const filterOrder: ScheduledTaskFilter[] = ['all', 'active', 'paused', 'completed', 'failed', 'cancelled'];
const terminalStatuses: ReadonlySet<ScheduledTaskStatus> = new Set(['completed', 'failed', 'cancelled']);

const panelStyle: CSSProperties = {
  width: 'min(900px, calc(100% - 48px))',
  margin: '0 auto',
  padding: '30px 0 56px',
  color: '#e8eeee',
};

const headingStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'flex-start',
  justifyContent: 'space-between',
  gap: 18,
  marginBottom: 22,
};

const headingCopyStyle: CSSProperties = { display: 'flex', alignItems: 'flex-start', gap: 11, minWidth: 0 };

const iconStyle: CSSProperties = {
  display: 'grid',
  flex: '0 0 auto',
  placeItems: 'center',
  width: 36,
  height: 36,
  border: '1px solid #35504c',
  borderRadius: 8,
  color: '#73cfbe',
  background: '#152321',
};

const titleStyle: CSSProperties = { margin: 0, color: '#e8eeee', fontSize: 21, lineHeight: 1.2, letterSpacing: '-.02em' };
const descriptionStyle: CSSProperties = { margin: '4px 0 0', color: '#93a1a0', fontSize: 11, lineHeight: 1.4 };

const toolbarStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  flexWrap: 'wrap',
  gap: 10,
  marginBottom: 14,
  padding: '10px 12px',
  border: '1px solid #283133',
  borderRadius: 8,
  background: '#121819',
};

const filterLabelStyle: CSSProperties = { display: 'inline-flex', alignItems: 'center', gap: 6, color: '#93a1a0', fontSize: 10, fontWeight: 600 };
const selectStyle: CSSProperties = {
  minWidth: 154,
  padding: '6px 26px 6px 8px',
  border: '1px solid #354143',
  borderRadius: 5,
  color: '#dce4e3',
  background: '#101516',
  font: '11px "Segoe UI Variable", "Segoe UI", sans-serif',
};
const countStyle: CSSProperties = { marginLeft: 'auto', color: '#71807e', font: '10px "Cascadia Code", Consolas, monospace' };

const listStyle: CSSProperties = { display: 'grid', gap: 10, margin: 0, padding: 0, listStyle: 'none' };
const cardStyle: CSSProperties = {
  minWidth: 0,
  overflow: 'hidden',
  border: '1px solid #283133',
  borderRadius: 8,
  background: '#121819',
};
const cardHeaderStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'flex-start',
  justifyContent: 'space-between',
  gap: 12,
  padding: '14px 15px 10px',
};
const taskTitleStyle: CSSProperties = { margin: 0, color: '#dce4e3', fontSize: 13, lineHeight: 1.35 };
const promptSummaryStyle: CSSProperties = { margin: '0 15px 10px', color: '#aebcba', fontSize: 10, lineHeight: 1.5, overflowWrap: 'anywhere' };
const detailGridStyle: CSSProperties = {
  display: 'grid',
  gridTemplateColumns: 'repeat(auto-fit, minmax(170px, 1fr))',
  gap: 8,
  margin: '0 15px',
  padding: '10px 0',
  borderTop: '1px solid #283133',
};
const detailStyle: CSSProperties = { display: 'grid', gap: 3, minWidth: 0 };
const detailLabelStyle: CSSProperties = { color: '#71807e', fontSize: 9, textTransform: 'uppercase', letterSpacing: '.045em' };
const detailValueStyle: CSSProperties = { display: 'inline-flex', alignItems: 'center', gap: 5, minWidth: 0, color: '#c5d0ce', fontSize: 10, lineHeight: 1.4 };
const scheduleValueStyle: CSSProperties = { ...detailValueStyle, overflowWrap: 'anywhere' };
const actionRowStyle: CSSProperties = {
  display: 'flex',
  justifyContent: 'flex-end',
  gap: 5,
  padding: '9px 12px',
  borderTop: '1px solid #283133',
  background: '#101617',
};

const loadingStyle: CSSProperties = { display: 'grid', placeItems: 'center', minHeight: 220, color: '#93a1a0' };
const errorStyle: CSSProperties = { display: 'grid', gap: 12, justifyItems: 'start' };

const stateStyle: CSSProperties = {
  display: 'grid',
  justifyItems: 'center',
  gap: 8,
  padding: '56px 24px',
  border: '1px dashed #354143',
  borderRadius: 8,
  color: '#93a1a0',
  background: '#121819',
  textAlign: 'center',
};
const stateIconStyle: CSSProperties = { width: 30, height: 30, color: '#56716d' };
const stateTitleStyle: CSSProperties = { margin: 0, color: '#d6dfde', fontSize: 14 };
const stateBodyStyle: CSSProperties = { maxWidth: 420, margin: 0, fontSize: 11, lineHeight: 1.5 };

const statusColors: Record<ScheduledTaskStatus, 'success' | 'warning' | 'informative' | 'danger' | 'subtle'> = {
  active: 'success',
  paused: 'warning',
  completed: 'informative',
  failed: 'danger',
  cancelled: 'subtle',
};

function mergeCopy(overrides: ScheduledTasksCopyOverrides | undefined): ScheduledTasksCopy {
  if (!overrides) return defaultScheduledTasksCopy;
  return {
    ...defaultScheduledTasksCopy,
    ...overrides,
    status: { ...defaultScheduledTasksCopy.status, ...overrides.status },
    taskCount: overrides.taskCount ?? defaultScheduledTasksCopy.taskCount,
  };
}

function isValidDate(value: string | null | undefined): value is string {
  return Boolean(value && Number.isFinite(new Date(value).getTime()));
}

/** Formats a timestamp without ever returning an invalid/raw date to the UI. */
export function formatScheduledTaskDate(value: string | null | undefined, locale: string, fallback: string): string {
  if (!isValidDate(value)) return fallback;
  try {
    const date = new Date(value);
    // Numeric day/month is the conventional compact format in Vietnamese; the
    // medium English format keeps the date easy to scan in the default shell.
    const options: Intl.DateTimeFormatOptions = locale.toLowerCase().startsWith('vi')
      ? { year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit' }
      : { dateStyle: 'medium', timeStyle: 'short' };
    return new Intl.DateTimeFormat(locale, options).format(date);
  } catch {
    return fallback;
  }
}

/** Returns a localized relative time for a valid timestamp, or null for unavailable evidence. */
export function formatScheduledTaskRelativeDate(
  value: string | null | undefined,
  locale: string,
  now: Date | string | number = Date.now(),
): string | null {
  if (!isValidDate(value)) return null;
  const nowTimestamp = now instanceof Date ? now.getTime() : typeof now === 'number' ? now : new Date(now).getTime();
  if (!Number.isFinite(nowTimestamp)) return null;
  const seconds = Math.round((new Date(value).getTime() - nowTimestamp) / 1000);
  const absoluteSeconds = Math.abs(seconds);
  const unit: Intl.RelativeTimeFormatUnit = absoluteSeconds < 60
    ? 'second'
    : absoluteSeconds < 3_600
      ? 'minute'
      : absoluteSeconds < 86_400
        ? 'hour'
        : 'day';
  const divisor = unit === 'second' ? 1 : unit === 'minute' ? 60 : unit === 'hour' ? 3_600 : 86_400;
  try {
    return new Intl.RelativeTimeFormat(locale, { numeric: 'auto' }).format(Math.round(seconds / divisor), unit);
  } catch {
    return null;
  }
}

function filterLabel(filter: ScheduledTaskFilter, copy: ScheduledTasksCopy): string {
  return filter === 'all' ? copy.filterAll : copy.status[filter];
}

function TaskDetail({ label, value, icon, valueStyle = detailValueStyle }: { label: string; value: string; icon?: ReactNode; valueStyle?: CSSProperties }) {
  return (
    <div style={detailStyle}>
      <span style={detailLabelStyle}>{label}</span>
      <span style={valueStyle}>{icon}{value}</span>
    </div>
  );
}

export function ScheduledTasksPanel({
  tasks,
  status = 'ready',
  filter,
  defaultFilter = 'all',
  onFilterChange,
  onRetry,
  onCreate,
  onEdit,
  onCancel,
  onToggle,
  locale = 'en-US',
  now = Date.now(),
  copy: copyOverrides,
}: ScheduledTasksPanelProps) {
  const panelId = useId();
  const titleId = `${panelId}-title`;
  const filterId = `${panelId}-filter`;
  const copy = useMemo(() => mergeCopy(copyOverrides), [copyOverrides]);
  const [uncontrolledFilter, setUncontrolledFilter] = useState<ScheduledTaskFilter>(defaultFilter);
  const selectedFilter = filter ?? uncontrolledFilter;
  const visibleTasks = useMemo(
    () => selectedFilter === 'all' ? [...tasks] : tasks.filter((task) => task.status === selectedFilter),
    [selectedFilter, tasks],
  );

  function handleFilterChange(nextFilter: ScheduledTaskFilter) {
    if (filter === undefined) setUncontrolledFilter(nextFilter);
    onFilterChange?.(nextFilter);
  }

  return (
    <section className="workspace-surface scheduled-tasks-panel" aria-labelledby={titleId} style={panelStyle}>
      <header style={headingStyle}>
        <div style={headingCopyStyle}>
          <span className="surface-icon" style={iconStyle}><CalendarAgenda24Regular aria-hidden="true" /></span>
          <div>
            <h1 id={titleId} style={titleStyle}>{copy.title}</h1>
            <p style={descriptionStyle}>{copy.description}</p>
          </div>
        </div>
        <Button
          appearance="primary"
          icon={<Add20Regular />}
          aria-label={copy.createTask}
          disabled={status !== 'ready' || !onCreate}
          onClick={() => onCreate?.()}
        >
          {copy.createTask}
        </Button>
      </header>

      {status === 'loading' && (
        <div role="status" aria-label={copy.loading} style={loadingStyle}>
          <Spinner size="small" label={copy.loading} />
        </div>
      )}

      {status === 'error' && (
        <div style={errorStyle}>
          <MessageBar intent="error" role="alert"><MessageBarBody>{copy.loadError}</MessageBarBody></MessageBar>
          {onRetry && <Button appearance="primary" onClick={onRetry}>{copy.retry}</Button>}
        </div>
      )}

      {status === 'ready' && <div role="toolbar" aria-label={copy.filterLabel} style={toolbarStyle}>
        <label htmlFor={filterId} style={filterLabelStyle}>
          <Filter20Regular aria-hidden="true" />
          {copy.filterLabel}
        </label>
        <select
          id={filterId}
          aria-label={copy.filterLabel}
          value={selectedFilter}
          onChange={(event) => handleFilterChange(event.currentTarget.value as ScheduledTaskFilter)}
          style={selectStyle}
        >
          {filterOrder.map((option) => (
            <option key={option} value={option}>{filterLabel(option, copy)}</option>
          ))}
        </select>
        <span role="status" aria-live="polite" style={countStyle}>{copy.taskCount(visibleTasks.length, tasks.length)}</span>
      </div>}

      {status === 'ready' && (tasks.length === 0 ? (
        <div style={stateStyle} role="status">
          <CalendarAgenda24Regular aria-hidden="true" style={stateIconStyle} />
          <h2 style={stateTitleStyle}>{copy.emptyTitle}</h2>
          <p style={stateBodyStyle}>{copy.emptyBody}</p>
        </div>
      ) : visibleTasks.length === 0 ? (
        <div style={stateStyle} role="status">
          <Filter20Regular aria-hidden="true" style={stateIconStyle} />
          <h2 style={stateTitleStyle}>{copy.noMatchesTitle}</h2>
          <p style={stateBodyStyle}>{copy.noMatchesBody}</p>
          <Button appearance="secondary" onClick={() => handleFilterChange('all')}>{copy.clearFilter}</Button>
        </div>
      ) : (
        <ol style={listStyle} aria-label={copy.title}>
          {visibleTasks.map((task, index) => {
            const terminal = terminalStatuses.has(task.status);
            const nextRunAbsolute = formatScheduledTaskDate(task.nextRunAt, locale, copy.noNextRun);
            const nextRunRelative = formatScheduledTaskRelativeDate(task.nextRunAt, locale, now);
            const nextRun = nextRunRelative ? `${nextRunAbsolute} · ${nextRunRelative}` : nextRunAbsolute;
            const lastRunAbsolute = formatScheduledTaskDate(task.lastRunAt, locale, copy.neverRun);
            const lastRunRelative = formatScheduledTaskRelativeDate(task.lastRunAt, locale, now);
            const lastRun = lastRunRelative ? `${lastRunAbsolute} · ${lastRunRelative}` : lastRunAbsolute;
            const taskTitleId = `${panelId}-task-${index}`;
            const scope = [task.projectName || task.projectId, task.sessionId].filter(Boolean).join(' / ');
            return (
              <li key={task.id}>
                <article aria-labelledby={taskTitleId} style={cardStyle}>
                  <div style={cardHeaderStyle}>
                    <div style={{ minWidth: 0 }}><h2 id={taskTitleId} style={taskTitleStyle}>{task.title}</h2></div>
                    <Badge
                      appearance="outline"
                      color={statusColors[task.status]}
                      aria-label={`${copy.statusLabel}: ${copy.status[task.status]}`}
                    >
                      {copy.status[task.status]}
                    </Badge>
                  </div>

                  {task.promptSummary && <p style={promptSummaryStyle}>{task.promptSummary}</p>}

                  <div style={detailGridStyle}>
                    <TaskDetail label={copy.schedule} value={task.cadence} icon={<CalendarAgenda24Regular aria-hidden="true" />} valueStyle={scheduleValueStyle} />
                    <TaskDetail label={copy.nextRun} value={nextRun} icon={<Clock20Regular aria-hidden="true" />} />
                    <TaskDetail label={copy.lastRun} value={lastRun} icon={<Clock20Regular aria-hidden="true" />} />
                    {scope && <TaskDetail label={copy.scope} value={scope} icon={<FolderOpen20Regular aria-hidden="true" />} />}
                    {task.runtime && <TaskDetail label={copy.runtime} value={task.runtime} icon={<Bot20Regular aria-hidden="true" />} />}
                  </div>

                  <div style={actionRowStyle}>
                    <Button
                      appearance="subtle"
                      size="small"
                      role="switch"
                      aria-checked={task.enabled}
                      aria-label={task.enabled ? copy.pauseTask(task.title) : copy.enableTask(task.title)}
                      disabled={terminal || !onToggle}
                      onClick={() => onToggle?.(task, !task.enabled)}
                    >
                      {task.enabled ? copy.pause : copy.enable}
                    </Button>
                    <Button
                      appearance="subtle"
                      size="small"
                      icon={<Edit20Regular />}
                      aria-label={`${copy.edit} ${task.title}`}
                      disabled={!onEdit}
                      onClick={() => onEdit?.(task)}
                    >
                      {copy.edit}
                    </Button>
                    <Button
                      appearance="subtle"
                      size="small"
                      icon={<Dismiss20Regular />}
                      aria-label={`${copy.cancel} ${task.title}`}
                      disabled={terminal || !onCancel}
                      onClick={() => onCancel?.(task)}
                    >
                      {copy.cancel}
                    </Button>
                  </div>
                </article>
              </li>
            );
          })}
        </ol>
      ))}
    </section>
  );
}
