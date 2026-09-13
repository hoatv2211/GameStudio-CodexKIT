import { useEffect, useState } from 'react';
import {
  Button,
  Field,
  Input,
  MessageBar,
  MessageBarBody,
  Textarea,
} from '@fluentui/react-components';
import { Add24Regular, Lightbulb24Regular } from '@fluentui/react-icons';
import type { IdeaBrief } from '../types';

interface IdeasPanelProps {
  ideas: IdeaBrief[];
  openRequest: number;
  onAdd(input: Pick<IdeaBrief, 'title' | 'description'>): Promise<void>;
}

export function IdeasPanel({ ideas, openRequest, onAdd }: IdeasPanelProps) {
  const [editing, setEditing] = useState(false);
  const [title, setTitle] = useState('');
  const [description, setDescription] = useState('');
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState('');

  useEffect(() => {
    if (openRequest > 0) setEditing(true);
  }, [openRequest]);

  async function submit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setError('');
    setSubmitting(true);
    try {
      await onAdd({ title: title.trim(), description: description.trim() });
      setTitle('');
      setDescription('');
      setEditing(false);
    } catch {
      setError('Không thể lưu ý tưởng. Dữ liệu cũ vẫn được giữ nguyên.');
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <section className="workspace-panel" aria-labelledby="ideas-title">
      <header className="panel-heading">
        <div>
          <p className="section-kicker">Từ brief đến prototype</p>
          <h1 id="ideas-title">Ý tưởng</h1>
          <p>Lưu mục tiêu và vòng chơi trước khi tạo hoặc thay đổi project.</p>
        </div>
        <Button appearance="primary" icon={<Add24Regular />} onClick={() => setEditing(true)}>
          Ý tưởng mới
        </Button>
      </header>

      {editing && (
        <form className="editor-surface" onSubmit={submit}>
          <div className="editor-copy">
            <Lightbulb24Regular aria-hidden="true" />
            <div>
              <h2>Ghi lại hướng game</h2>
              <p>Bản foundation chỉ lưu brief, chưa tạo project Unity.</p>
            </div>
          </div>
          <Field label="Tiêu đề" required>
            <Input
              value={title}
              onChange={(_, data) => setTitle(data.value)}
              placeholder="Ví dụ: Arena điều khiển một nút"
              required
            />
          </Field>
          <Field label="Mô tả" required hint="Nêu vòng chơi, đầu vào và điều kiện hoàn thành.">
            <Textarea
              value={description}
              onChange={(_, data) => setDescription(data.value)}
              resize="vertical"
              required
            />
          </Field>
          {error && (
            <MessageBar intent="error">
              <MessageBarBody>{error}</MessageBarBody>
            </MessageBar>
          )}
          <div className="form-actions">
            <Button type="button" appearance="subtle" onClick={() => setEditing(false)} disabled={submitting}>
              Hủy
            </Button>
            <Button type="submit" appearance="primary" disabled={submitting || !title.trim() || !description.trim()}>
              {submitting ? 'Đang lưu...' : 'Lưu ý tưởng'}
            </Button>
          </div>
        </form>
      )}

      {ideas.length === 0 ? (
        <div className="empty-state">
          <Lightbulb24Regular aria-hidden="true" />
          <h2>Chưa có brief</h2>
          <p>Tạo một ý tưởng để team thống nhất phạm vi trước khi bắt đầu.</p>
        </div>
      ) : (
        <div className="record-list" aria-label="Danh sách ý tưởng">
          {ideas.map((idea) => (
            <article className="record-row" key={idea.id}>
              <div className="record-icon idea-icon"><Lightbulb24Regular aria-hidden="true" /></div>
              <div className="record-main">
                <h2>{idea.title}</h2>
                <p>{idea.description}</p>
              </div>
              <time dateTime={idea.createdAt}>{new Date(idea.createdAt).toLocaleDateString('vi-VN')}</time>
            </article>
          ))}
        </div>
      )}
    </section>
  );
}
