import { useEffect, useState, type FormEvent } from 'react';
import {
  Button,
  Dialog,
  DialogActions,
  DialogBody,
  DialogContent,
  DialogSurface,
  DialogTitle,
  Field,
  Input,
  MessageBar,
  MessageBarBody,
  Select,
} from '@fluentui/react-components';
import { Add20Regular, Folder20Regular } from '@fluentui/react-icons';
import { useI18n } from '../i18n';
import type { ProjectRecord } from '../types';

export interface ProjectSelectorProps {
  projects: ProjectRecord[];
  selectedProjectId: string | null;
  onSelect: (projectId: string | null) => void;
  onRegisterProject?: (path: string) => Promise<ProjectRecord>;
  onPickProjectFolder?: () => Promise<string | null>;
  registerDialogOpen?: boolean;
  onRegisterDialogOpenChange?: (open: boolean) => void;
  /** Hide the duplicate sidebar trigger when a primary CTA is available. */
  showRegisterTrigger?: boolean;
}

export function ProjectSelector({ projects, selectedProjectId, onSelect, onRegisterProject, onPickProjectFolder, registerDialogOpen, onRegisterDialogOpenChange, showRegisterTrigger = true }: ProjectSelectorProps) {
  const { t } = useI18n();
  const [uncontrolledDialogOpen, setUncontrolledDialogOpen] = useState(false);
  const [path, setPath] = useState('');
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState(false);
  const dialogOpen = registerDialogOpen ?? uncontrolledDialogOpen;

  useEffect(() => {
    if (dialogOpen) setError(false);
  }, [dialogOpen]);

  function setDialogOpen(open: boolean) {
    if (registerDialogOpen === undefined) setUncontrolledDialogOpen(open);
    onRegisterDialogOpenChange?.(open);
  }

  async function register(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const nextPath = path.trim();
    if (!nextPath || !onRegisterProject) return;
    setSubmitting(true);
    setError(false);
    try {
      const project = await onRegisterProject(nextPath);
      onSelect(project.id);
      setPath('');
      setDialogOpen(false);
    } catch {
      setError(true);
    } finally {
      setSubmitting(false);
    }
  }

  async function browseForProject() {
    if (!onPickProjectFolder || submitting) return;
    setError(false);
    try {
      const selectedPath = await onPickProjectFolder();
      if (selectedPath) setPath(selectedPath);
    } catch {
      setError(true);
    }
  }

  return (
    <div className="project-selector">
      <Field className="project-selector-field" label={t('action.selectProject')}>
        <Select
          aria-label={t('action.selectProject')}
          value={selectedProjectId ?? ''}
          onChange={(event) => onSelect(event.currentTarget.value || null)}
        >
          <option value="">{t('session.noProject')}</option>
          {projects.map((project) => <option key={project.id} value={project.id}>{project.name}</option>)}
        </Select>
      </Field>

      {onRegisterProject && showRegisterTrigger && (
        <Button
          appearance="subtle"
          className="project-register-trigger"
          icon={<Add20Regular />}
          aria-label={t('action.createProject')}
          title={t('action.createProject')}
          onClick={() => setDialogOpen(true)}
        />
      )}

      <Dialog open={dialogOpen} onOpenChange={(_, data) => setDialogOpen(data.open)}>
        <DialogSurface>
          <form onSubmit={register}>
            <DialogBody>
              <DialogTitle>{t('action.createProject')}</DialogTitle>
              <DialogContent className="dialog-form-content">
                <Field label={t('project.path')} required>
                  <Input
                    value={path}
                    onChange={(_, data) => setPath(data.value)}
                    autoFocus
                    contentAfter={onPickProjectFolder ? (
                      <Button
                        type="button"
                        appearance="subtle"
                        size="small"
                        icon={<Folder20Regular />}
                        aria-label={t('project.browseFolder')}
                        title={t('project.browseFolder')}
                        onClick={browseForProject}
                      />
                    ) : undefined}
                  />
                </Field>
                {error && (
                  <MessageBar intent="error" role="alert">
                    <MessageBarBody>{t('error.generic')}</MessageBarBody>
                  </MessageBar>
                )}
              </DialogContent>
              <DialogActions>
                <Button appearance="secondary" onClick={() => setDialogOpen(false)}>{t('action.cancel')}</Button>
                <Button appearance="primary" type="submit" disabled={!path.trim() || submitting}>{t('action.createProject')}</Button>
              </DialogActions>
            </DialogBody>
          </form>
        </DialogSurface>
      </Dialog>
    </div>
  );
}
