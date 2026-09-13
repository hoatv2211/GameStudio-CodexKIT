import { useI18n, type TranslationKey } from '../i18n';
import type { StudioMessage } from '../studio/store';

const roleLabels: Record<StudioMessage['role'], TranslationKey> = {
  user: 'message.user', assistant: 'message.assistant', system: 'message.system', tool: 'message.tool',
};

export function MessageTimeline({ messages }: { messages: StudioMessage[] }) {
  const { t, formatRelativeTime } = useI18n();
  if (messages.length === 0) return <div className="message-empty">{t('message.empty')}</div>;
  return (
    <ol className="message-timeline" aria-label={t('message.timeline')}>
      {messages.map((message) => (
        <li key={message.id} className={`message-item message-${message.role}`}>
          <header><strong>{t(roleLabels[message.role])}</strong>{message.timestamp && <time dateTime={message.timestamp}>{formatRelativeTime(message.timestamp)}</time>}</header>
          <p className="message-content">{message.content}</p>
        </li>
      ))}
    </ol>
  );
}
