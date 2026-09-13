import { Badge } from '@fluentui/react-components';
import { ArrowRight16Regular, DocumentEdit20Regular } from '@fluentui/react-icons';
import { useI18n, type TranslationKey } from '../i18n';
import type { ChangeRecord } from '../studio/contextTypes';

const kindLabels: Record<ChangeRecord['kind'], TranslationKey> = {
  preExisting: 'change.preExisting',
  addedBySession: 'change.addedBySession',
  modifiedBySession: 'change.modifiedBySession',
  deletedBySession: 'change.deletedBySession',
  unknown: 'change.unknown',
};

export function SessionChanges({ changes }: { changes: ChangeRecord[] }) {
  const { t } = useI18n();
  return (
    <div className="session-changes">
      {changes.map((change) => (
        <article className="change-card" key={`${change.previousPath ?? ''}:${change.path}`}>
          <header className="change-card-header">
            <DocumentEdit20Regular aria-hidden="true" />
            <div className="change-paths">
              {change.previousPath && (
                <small><span>{change.previousPath}</span><ArrowRight16Regular aria-hidden="true" /></small>
              )}
              <strong>{change.path}</strong>
            </div>
            <Badge appearance="outline" color={change.kind === 'unknown' ? 'warning' : change.kind === 'preExisting' ? 'informative' : 'success'}>
              {t(kindLabels[change.kind])}
            </Badge>
          </header>
          {change.diff && (
            <div className="change-diff">
              {change.diff.binary
                ? <p className="bounded-notice">{t('change.binaryDiff')}</p>
                : <pre>{change.diff.text}</pre>}
              {change.diff.truncated && <p className="bounded-notice">{t('change.truncatedDiff')}</p>}
            </div>
          )}
        </article>
      ))}
    </div>
  );
}
