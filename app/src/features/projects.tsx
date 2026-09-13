import { useState } from 'react';
import {
  Button,
  Field,
  Input,
  MessageBar,
  MessageBarBody,
} from '@fluentui/react-components';
import { FolderAdd24Regular, FolderOpen24Regular } from '@fluentui/react-icons';
import type { ProjectRecord } from '../types';

interface ProjectsPanelProps {
  projects: ProjectRecord[];
  native: boolean;
  onRegister(path: string): Promise<void>;
}

export function ProjectsPanel({ projects, native, onRegister }: ProjectsPanelProps) {
  const [path, setPath] = useState('');
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState('');

  async function submit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setError('');
    setSubmitting(true);
    try {
      await onRegister(path.trim());
      setPath('');
    } catch {
      setError('Không thể đăng ký project. Kiểm tra đường dẫn và Unity marker rồi thử lại.');
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <section className="workspace-panel" aria-labelledby="projects-title">
      <header className="panel-heading">
        <div>
          <p className="section-kicker">Project Hub</p>
          <h1 id="projects-title">Projects</h1>
          <p>Mỗi project bắt đầu ở chế độ chỉ đọc và có context riêng.</p>
        </div>
      </header>

      <form className="compact-form" onSubmit={submit}>
        <Field
          className="path-field"
          label="Đường dẫn project Unity"
          hint={native ? 'App chỉ đọc ProjectSettings/ProjectVersion.txt để xác minh.' : 'Web preview không kiểm tra file Unity.'}
          required
        >
          <Input
            value={path}
            onChange={(_, data) => setPath(data.value)}
            placeholder="D:\\Projects\\MyGame"
            contentBefore={<FolderOpen24Regular aria-hidden="true" />}
            required
          />
        </Field>
        <Button type="submit" appearance="primary" icon={<FolderAdd24Regular />} disabled={submitting || !path.trim()}>
          {submitting ? 'Đang kiểm tra...' : 'Đăng ký project'}
        </Button>
      </form>

      {error && (
        <MessageBar intent="error">
          <MessageBarBody>{error}</MessageBarBody>
        </MessageBar>
      )}

      {projects.length === 0 ? (
        <div className="empty-state project-empty">
          <FolderOpen24Regular aria-hidden="true" />
          <h2>Chưa đăng ký project</h2>
          <p>Dán đường dẫn checkout Unity local. App không quét ổ đĩa tự động.</p>
        </div>
      ) : (
        <div className="record-list" aria-label="Danh sách project">
          {projects.map((project) => (
            <article className="record-row project-row" key={project.id}>
              <div className="record-icon"><FolderOpen24Regular aria-hidden="true" /></div>
              <div className="record-main">
                <div className="record-title-line">
                  <h2>{project.name}</h2>
                  <span className="mode-label">Chỉ đọc</span>
                </div>
                <p className="mono-path">{project.canonicalPath}</p>
              </div>
              <div className="record-meta">
                <span>Unity</span>
                <strong>{project.unityVersion}</strong>
              </div>
            </article>
          ))}
        </div>
      )}
    </section>
  );
}
