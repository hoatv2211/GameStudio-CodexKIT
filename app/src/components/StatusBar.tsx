import { Select } from '@fluentui/react-components';
import { useI18n, type TranslationKey } from '../i18n';
import type { Locale, RuntimeId, WorkspaceSettings } from '../types';
import type { TaskStatus } from '../studio/types';

const runtimeLabels: Record<RuntimeId, TranslationKey> = {
  'codex-cli': 'runtime.codexCli',
  'openai-compatible': 'runtime.openaiCompatible',
  hermes: 'runtime.hermes',
};

const taskLabels: Record<TaskStatus, TranslationKey> = {
  idle: 'status.idle', queued: 'status.queued', running: 'status.running',
  waitingInput: 'status.waitingInput', waitingApproval: 'status.waitingApproval',
  completed: 'status.completed', failed: 'status.failed', cancelled: 'status.cancelled', interrupted: 'status.interrupted',
};

export interface StatusBarProps {
  runtime: RuntimeId;
  runtimeStatus: 'ready' | 'unverified' | 'unavailable';
  taskStatus: TaskStatus;
  projectName: string | null;
  settings: WorkspaceSettings;
  changedFileEvidence: number | 'pending' | 'unavailable';
  onLocaleChange: (locale: Locale) => Promise<void>;
}

export function StatusBar({ runtime, runtimeStatus, taskStatus, projectName, settings, changedFileEvidence, onLocaleChange }: StatusBarProps) {
  const { locale, t, formatCount } = useI18n();
  const changedFilesLabel = typeof changedFileEvidence === 'number'
    ? formatCount(changedFileEvidence)
    : t(changedFileEvidence === 'pending' ? 'status.changedFilesPending' : 'status.changedFilesUnavailable');
  return (
    <footer className="studio-statusbar" aria-label={t('session.status')}>
      <span className="statusbar-item statusbar-runtime">
        <strong>{t('runtime.active')}</strong>
        <span>{t(runtimeLabels[runtime])}</span>
        <span className={`semantic-status status-${runtimeStatus}`}>{t(runtimeStatus === 'unavailable' ? 'runtime.unavailable' : runtimeStatus === 'ready' ? 'runtime.ready' : 'runtime.unverified')}</span>
      </span>
      <span className="statusbar-item"><strong>{t('session.status')}</strong><span>{t(taskLabels[taskStatus])}</span></span>
      <span className="statusbar-item" data-secondary="true"><strong>{t('status.project')}</strong><span>{projectName ?? t('session.noProject')}</span></span>
      <span className="statusbar-item" data-secondary="true"><strong>{t('status.safetyMode')}</strong><span>{settings.safetyMode === 'governed_developer' ? t('settings.governedDeveloper') : t('runtime.unavailable')}</span></span>
      <span className="statusbar-item" data-secondary="true"><strong>{t('status.changedFiles')}</strong><span>{changedFilesLabel}</span></span>
      <label className="statusbar-locale">
        <span className="statusbar-locale-label">{t('locale.label')}</span>
        <Select
          size="small"
          aria-label={t('locale.label')}
          value={locale}
          onChange={(event) => void onLocaleChange(event.currentTarget.value as Locale)}
        >
          <option value="en-US">{t('locale.english')}</option>
          <option value="vi-VN">{t('locale.vietnamese')}</option>
        </Select>
      </label>
    </footer>
  );
}
