import { Badge, Button } from '@fluentui/react-components';
import { Clock20Regular, DocumentLink20Regular, ShieldCheckmark20Regular, WindowConsole20Regular } from '@fluentui/react-icons';
import { useI18n } from '../i18n';
import type { ResultRecord } from '../studio/contextTypes';

function formatDuration(durationMs: number): string {
  if (durationMs < 1000) return `${durationMs} ms`;
  return `${(durationMs / 1000).toFixed(2)} s`;
}

export function SessionResults({ results, onOpenArtifact }: { results: ResultRecord[]; onOpenArtifact?: (path: string) => void }) {
  const { t } = useI18n();
  return (
    <div className="session-results">
      <p className="result-evidence-note"><ShieldCheckmark20Regular aria-hidden="true" />{t('result.evidenceNote')}</p>
      {results.map((result, index) => (
        <article className="result-card" key={`${result.commandLabel}:${index}`}>
          <header className="result-card-header">
            <WindowConsole20Regular aria-hidden="true" />
            <strong>{result.commandLabel}</strong>
            <Badge appearance="outline" color={result.exitCode === 0 ? 'success' : 'danger'}>
              {t('tool.exitCode', { code: result.exitCode })}
            </Badge>
          </header>
          <p className="result-summary">{result.summary}</p>
          <footer className="result-metadata">
            <span><Clock20Regular aria-hidden="true" />{formatDuration(result.durationMs)}</span>
            {result.artifactPath && (
              <span className="result-artifact">
                <DocumentLink20Regular aria-hidden="true" />
                {onOpenArtifact
                  ? <Button appearance="transparent" size="small" onClick={() => onOpenArtifact(result.artifactPath!)}>{result.artifactPath}</Button>
                  : result.artifactPath}
              </span>
            )}
          </footer>
        </article>
      ))}
    </div>
  );
}
