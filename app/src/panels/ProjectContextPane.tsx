import { useCallback, useEffect, useRef, useState } from 'react';
import {
  Button,
  MessageBar,
  MessageBarBody,
  Spinner,
  Tab,
  TabList,
} from '@fluentui/react-components';
import { ArrowClockwise20Regular, DocumentSearch20Regular, FolderOpen24Regular } from '@fluentui/react-icons';
import { bridge } from '../bridge';
import { useI18n } from '../i18n';
import type { AsyncState, ChangeRecord, FileEntry, ResultRecord } from '../studio/contextTypes';
import type { RightPaneTab } from '../studio/store';
import type { TextPreview } from '../types';
import { ProjectFileTree } from './ProjectFileTree';
import { SessionChanges } from './SessionChanges';
import { SessionResults } from './SessionResults';

export interface ProjectContextPaneProps {
  projectId: string | null;
  sessionId: string | null;
  activeTab: RightPaneTab;
  files: AsyncState<FileEntry[]>;
  changes: AsyncState<ChangeRecord[]>;
  results: AsyncState<ResultRecord[]>;
  onTabChange: (tab: RightPaneTab) => void;
  onRefreshFiles: () => void;
  onRefreshChanges: () => void;
  onRefreshResults: () => void;
  readProjectFile?: (request: { projectId: string; path: string }) => Promise<TextPreview>;
  readPacketArtifact?: (path: string) => Promise<TextPreview>;
}

const defaultReadProjectFile = (request: { projectId: string; path: string }) => bridge.readProjectFile(request);

export function ProjectContextPane(props: ProjectContextPaneProps) {
  const { t } = useI18n();
  const [selectedPath, setSelectedPath] = useState<string | null>(null);
  const [preview, setPreview] = useState<AsyncState<TextPreview>>({ status: 'empty' });
  const [selectedArtifact, setSelectedArtifact] = useState<string | null>(null);
  const [artifactPreview, setArtifactPreview] = useState<AsyncState<TextPreview>>({ status: 'empty' });
  const previewGeneration = useRef(0);
  const readProjectFile = props.readProjectFile ?? defaultReadProjectFile;

  const clearPreview = useCallback(() => {
    previewGeneration.current += 1;
    setSelectedPath(null);
    setPreview({ status: 'empty' });
    setSelectedArtifact(null);
    setArtifactPreview({ status: 'empty' });
  }, []);

  useEffect(() => {
    clearPreview();
    return () => { previewGeneration.current += 1; };
  }, [clearPreview, props.projectId, props.sessionId]);

  const selectFile = useCallback((file: FileEntry) => {
    if (!props.projectId || file.directory) return;
    const generation = ++previewGeneration.current;
    setSelectedPath(file.path);
    setPreview({ status: 'loading' });
    void readProjectFile({ projectId: props.projectId, path: file.path })
      .then((data) => {
        if (previewGeneration.current === generation) setPreview({ status: 'ready', data });
      })
      .catch(() => {
        if (previewGeneration.current === generation) setPreview({ status: 'error', error: 'preview_unavailable' });
      });
  }, [props.projectId, readProjectFile]);

  const openArtifact = useCallback((path: string) => {
    if (!props.projectId) return;
    const generation = ++previewGeneration.current;
    setSelectedArtifact(path);
    setArtifactPreview({ status: 'loading' });
    if (!props.readPacketArtifact) return;
    void props.readPacketArtifact(path)
      .then((data) => {
        if (previewGeneration.current === generation) setArtifactPreview({ status: 'ready', data });
      })
      .catch(() => {
        if (previewGeneration.current === generation) setArtifactPreview({ status: 'error', error: 'artifact_unavailable' });
      });
  }, [props.projectId, props.readPacketArtifact]);

  const refresh = props.activeTab === 'files'
    ? props.onRefreshFiles
    : props.activeTab === 'changes' ? props.onRefreshChanges : props.onRefreshResults;
  const activeState = props.activeTab === 'files' ? props.files : props.activeTab === 'changes' ? props.changes : props.results;

  function handleRefresh() {
    if (props.activeTab === 'files') clearPreview();
    refresh();
  }

  function renderState() {
    if (activeState.status === 'loading') {
      return <div className="context-state" aria-live="polite"><Spinner size="tiny" label={t('pane.loading')} /></div>;
    }
    if (activeState.status === 'error') {
      return (
        <MessageBar intent="error" role="alert">
          <MessageBarBody>{t('pane.error')} <Button appearance="transparent" size="small" onClick={handleRefresh}>{t('action.retry')}</Button></MessageBarBody>
        </MessageBar>
      );
    }
    if (activeState.status === 'empty') {
      const key = props.activeTab === 'files' ? 'pane.noFiles' : props.activeTab === 'changes' ? 'pane.noChanges' : 'pane.noResults';
      return <div className="context-state"><FolderOpen24Regular aria-hidden="true" /><p>{t(key)}</p></div>;
    }
    if (activeState.data.length === 0) {
      const key = props.activeTab === 'files' ? 'pane.noFiles' : props.activeTab === 'changes' ? 'pane.noChanges' : 'pane.noResults';
      return <div className="context-state"><FolderOpen24Regular aria-hidden="true" /><p>{t(key)}</p></div>;
    }
    if (props.activeTab === 'changes') return <SessionChanges changes={(activeState as { status: 'ready'; data: ChangeRecord[] }).data} />;
    if (props.activeTab === 'results') {
      const results = (activeState as { status: 'ready'; data: ResultRecord[] }).data;
      return (
        <div className="results-context-layout">
          <SessionResults results={results} onOpenArtifact={props.readPacketArtifact ? openArtifact : undefined} />
          {selectedArtifact && (
            <section className="artifact-preview" aria-label={t('preview.artifactTitle')}>
              <header className="file-preview-header"><strong>{selectedArtifact}</strong></header>
              {artifactPreview.status === 'loading' && <div className="preview-state" aria-live="polite"><Spinner size="tiny" label={t('preview.loading')} /></div>}
              {artifactPreview.status === 'error' && <div className="preview-state" role="alert"><p>{t('preview.artifactError')}</p><Button size="small" onClick={() => openArtifact(selectedArtifact)}>{t('action.retry')}</Button></div>}
              {artifactPreview.status === 'ready' && (artifactPreview.data.binary ? <div className="preview-state"><p>{t('preview.binary')}</p></div> : <pre>{artifactPreview.data.text}</pre>)}
              {artifactPreview.status === 'ready' && artifactPreview.data.truncated && <p className="bounded-notice preview-limit">{t('preview.truncated')}</p>}
            </section>
          )}
        </div>
      );
    }
    const fileData = (activeState as { status: 'ready'; data: FileEntry[] }).data;
    return (
      <div className="files-context-layout">
        <ProjectFileTree files={fileData} selectedPath={selectedPath} onSelect={selectFile} />
        <section className="file-preview" aria-label={t('preview.title')}>
          {preview.status === 'empty' && <div className="preview-state"><DocumentSearch20Regular aria-hidden="true" /><p>{t('preview.select')}</p></div>}
          {preview.status === 'loading' && <div className="preview-state" aria-live="polite"><Spinner size="tiny" label={t('preview.loading')} /></div>}
          {preview.status === 'error' && (
            <div className="preview-state" role="alert"><p>{t('preview.error')}</p><Button size="small" onClick={() => {
              const file = fileData.find((entry) => entry.path === selectedPath);
              if (file) selectFile(file);
            }}>{t('action.retry')}</Button></div>
          )}
          {preview.status === 'ready' && (
            <>
              <header className="file-preview-header"><strong>{selectedPath}</strong></header>
              {preview.data.binary
                ? <div className="preview-state"><p>{t('preview.binary')}</p></div>
                : <pre>{preview.data.text}</pre>}
              {preview.data.truncated && <p className="bounded-notice preview-limit">{t('preview.truncated')}</p>}
            </>
          )}
        </section>
      </div>
    );
  }

  return (
    <section className="project-context-panel">
      <header className="context-pane-header">
        <TabList selectedValue={props.activeTab} onTabSelect={(_, data) => props.onTabChange(data.value as RightPaneTab)}>
          <Tab value="files">{t('pane.files')}</Tab>
          <Tab value="changes" disabled={!props.sessionId}>{t('pane.changes')}</Tab>
          <Tab value="results" disabled={!props.sessionId}>{t('pane.results')}</Tab>
        </TabList>
        <Button appearance="subtle" size="small" icon={<ArrowClockwise20Regular />} aria-label={t('action.refresh')} onClick={handleRefresh} disabled={props.activeTab !== 'files' && !props.sessionId} />
      </header>
      <div className="context-pane-body">{renderState()}</div>
    </section>
  );
}
