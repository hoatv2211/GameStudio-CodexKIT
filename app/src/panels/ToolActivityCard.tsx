import { useEffect, useState } from 'react';
import { useI18n, type TranslationKey } from '../i18n';
import type { TaskView, ToolActivityStatus, ToolActivityView } from '../studio/types';

const toolNameKeys: Record<string, TranslationKey> = {
  list_project_files: 'approval.tool.listProjectFiles',
  read_project_text: 'approval.tool.readProjectText',
  write_project_text: 'approval.tool.writeProjectText',
  run_project_check: 'approval.tool.runProjectCheck',
};

const statusKeys: Record<ToolActivityStatus, TranslationKey> = {
  started: 'tool.status.started',
  finished: 'tool.status.finished',
  failed: 'tool.status.failed',
  denied: 'tool.status.denied',
  cancelled: 'tool.status.cancelled',
  timedOut: 'tool.status.timedOut',
};

function safeDisplay(value: string): string {
  return value
    .replace(/(?:[A-Za-z]:[\\/]|\\\\(?:\?\\)?)[^\r\n"'<>]*/g, '[redacted path]')
    .replace(/(^|[\s"'(=])\/[^\r\n"'<>]*/gm, '$1[redacted path]');
}

function BrokerToolActivity({ activity }: { activity: ToolActivityView }) {
  const { t } = useI18n();
  const needsAttention = ['failed', 'denied', 'cancelled', 'timedOut'].includes(activity.status);
  const [expanded, setExpanded] = useState(needsAttention);
  const toolKey = activity.toolName ? toolNameKeys[activity.toolName] : undefined;
  const label = toolKey ? t(toolKey) : safeDisplay(activity.label);
  const hasDetails = Boolean(activity.argumentsSummary || activity.resultSummary || activity.diffPreview);

  useEffect(() => {
    if (needsAttention) setExpanded(true);
  }, [needsAttention]);

  return (
    <article className="tool-activity-card" data-call-id={activity.callId} data-status={activity.status}>
      <div className="tool-activity-card-header">
        <div className="tool-activity-card-copy"><strong>{label}</strong><span>{t(statusKeys[activity.status])}</span></div>
        {activity.durationMs !== undefined && <span className="tool-activity-duration">{t('tool.duration', { duration: activity.durationMs })}</span>}
        {hasDetails && (
          <button type="button" className="tool-activity-toggle" aria-expanded={expanded} onClick={() => setExpanded((current) => !current)}>
            {t(expanded ? 'tool.hideDetails' : 'tool.showDetails')}
          </button>
        )}
      </div>
      {expanded && hasDetails && (
        <div className="tool-activity-details">
          {activity.argumentsSummary && <section><h3>{t('tool.arguments')}</h3><pre>{safeDisplay(activity.argumentsSummary)}</pre></section>}
          {activity.resultSummary && <section><h3>{t('tool.result')}</h3><pre>{safeDisplay(activity.resultSummary)}</pre></section>}
          {activity.diffPreview && <section><h3>{t('tool.diff')}</h3><pre>{safeDisplay(activity.diffPreview)}</pre></section>}
          {activity.truncated && <p className="bounded-notice">{t('tool.truncated')}</p>}
        </div>
      )}
    </article>
  );
}

export function ToolActivityCard({ task }: { task: TaskView }) {
  const { t } = useI18n();
  const activities = task.toolActivities ?? [];
  const visible = activities.length || task.tool || task.commands.length || task.fileChanges.length || task.warnings.length;
  if (!visible) return null;
  return (
    <section className="tool-activity" aria-label={t('tool.activity')}>
      <h2>{t('tool.activity')}</h2>
      {activities.map((activity) => <BrokerToolActivity key={activity.callId} activity={activity} />)}
      {task.tool && <div className="tool-current"><strong>{safeDisplay(task.tool.label)}</strong><span>{safeDisplay(task.tool.status ?? t('status.running'))}</span></div>}
      {task.commands.map((command, index) => (
        <article key={`${command.command}:${index}`} className="evidence-row">
          <code>{safeDisplay(command.command)}</code><span>{t('tool.exitCode', { code: command.exitCode })}</span>
          {command.artifactPath && <code>{safeDisplay(command.artifactPath)}</code>}
        </article>
      ))}
      {task.fileChanges.map((change, index) => <div className="evidence-row" key={`${change.path}:${index}`}><code>{safeDisplay(change.path)}</code><span>{safeDisplay(change.kind)}</span></div>)}
      {task.warnings.map((warning, index) => <div className="evidence-row warning" key={`${warning.code}:${index}`}><strong>{safeDisplay(warning.code)}</strong><span>{safeDisplay(warning.message)}</span></div>)}
    </section>
  );
}
