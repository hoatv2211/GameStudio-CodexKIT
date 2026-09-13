import { useEffect, useLayoutEffect, useRef, useState, type FormEvent, type KeyboardEvent } from 'react';
import { Button, MessageBar, MessageBarBody, Textarea } from '@fluentui/react-components';
import { BookOpen20Regular, Dismiss12Regular, PanelRight20Regular, Send20Regular, Stop20Regular } from '@fluentui/react-icons';
import { useI18n } from '../i18n';
import type { TaskStatus } from '../studio/types';
import type { ComposerSubmission, SkillCatalogEntry } from '../types';

const MAX_DRAFT_LENGTH = 16_000;

const MAX_DRAFTS = 20;
const draftCache = new Map<string, string>();
const draftListeners = new Map<string, Set<(value: string) => void>>();
const ROLE_ID_PATTERN = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;

function isActive(status: TaskStatus): boolean {
  return ['queued', 'running', 'waitingInput', 'waitingApproval'].includes(status);
}


function rememberDraft(key: string, value: string) {
  draftCache.delete(key);
  draftCache.set(key, value);
  while (draftCache.size > MAX_DRAFTS) draftCache.delete(draftCache.keys().next().value as string);
}

export function seedComposerWorkflowDraft(sessionKey: string, prompt: string): boolean {
  if (!sessionKey || !prompt.trim() || prompt.length > MAX_DRAFT_LENGTH || draftCache.get(sessionKey)?.trim()) return false;
  rememberDraft(sessionKey, prompt);
  draftListeners.get(sessionKey)?.forEach((listener) => listener(prompt));
  return true;
}

export function seedComposerRoleDraft(sessionKey: string, roleId: string): boolean {
  if (!sessionKey || roleId.length > 128 || !ROLE_ID_PATTERN.test(roleId)) return false;
  const existing = draftCache.get(sessionKey) ?? '';
  if (existing.trim()) return true;
  const command = `/role ${roleId}`;
  rememberDraft(sessionKey, command);
  draftListeners.get(sessionKey)?.forEach((listener) => listener(command));
  return true;
}

export interface ComposerProps {
  sessionKey: string;
  status: TaskStatus;
  disabled: boolean;
  disabledReason?: string;
  skillIds?: string[];
  selectedSkills?: SkillCatalogEntry[];
  onRemoveSkill?: (id: string) => void;
  onSend: (submission: ComposerSubmission) => Promise<void>;
  onCancel: () => Promise<void>;
  onSkills: () => void;
  onContext: () => void;
}

export function Composer({ sessionKey, status, disabled, disabledReason, skillIds = [], selectedSkills = [], onRemoveSkill, onSend, onCancel, onSkills, onContext }: ComposerProps) {
  const { locale, t } = useI18n();
  const [draft, setDraft] = useState(() => draftCache.get(sessionKey) ?? '');
  const [errorKey, setErrorKey] = useState<'send' | null>(null);
  const sendingRef = useRef(false);
  const sessionEpochRef = useRef(0);
  const composerRef = useRef<HTMLTextAreaElement>(null);
  const [sending, setSending] = useState(false);
  const [lastSubmission, setLastSubmission] = useState<ComposerSubmission | null>(null);

  useLayoutEffect(() => {
    const composer = composerRef.current;
    if (!composer) return;
    composer.style.height = 'auto';
    composer.style.height = `${Math.min(Math.max(composer.scrollHeight, 74), 210)}px`;
    composer.style.overflowY = composer.scrollHeight > 210 ? 'auto' : 'hidden';
  }, [draft]);

  useEffect(() => {
    sessionEpochRef.current += 1;
    sendingRef.current = false;
    setSending(false);
    setDraft(draftCache.get(sessionKey) ?? '');
    setErrorKey(null);
    setLastSubmission(null);
  }, [sessionKey]);

  useEffect(() => {
    const listeners = draftListeners.get(sessionKey) ?? new Set<(value: string) => void>();
    const listener = (value: string) => setDraft(value);
    listeners.add(listener);
    draftListeners.set(sessionKey, listeners);
    return () => {
      listeners.delete(listener);
      if (listeners.size === 0) draftListeners.delete(sessionKey);
    };
  }, [sessionKey]);

  function changeDraft(value: string) {
    const bounded = value.slice(0, MAX_DRAFT_LENGTH);
    setDraft(bounded);
    rememberDraft(sessionKey, bounded);
    if (bounded.trim() === '/skills') onSkills();
  }


  async function submit(event?: FormEvent) {
    event?.preventDefault();
    const retrySubmission = status === 'failed' ? lastSubmission : null;
    const currentPrompt = draft.trim();
    const skillIdsChanged = Boolean(retrySubmission) && (
      skillIds.length !== retrySubmission!.skillIds.length
      || skillIds.some((id, index) => id !== retrySubmission!.skillIds[index])
    );
    const hasCurrentEdits = Boolean(currentPrompt) || skillIdsChanged;
    const submission = retrySubmission && !hasCurrentEdits
      ? retrySubmission
      : { prompt: currentPrompt || retrySubmission?.prompt || '', attachments: [], skillIds: [...skillIds] };
    if (!submission.prompt || disabled || isActive(status) || sendingRef.current || submission.prompt === '/skills') return;
    sendingRef.current = true;
    const submissionEpoch = sessionEpochRef.current;
    setSending(true);
    setErrorKey(null);
    try {
      setLastSubmission(submission);
      await onSend(submission);
      draftCache.delete(sessionKey);
      if (sessionEpochRef.current !== submissionEpoch) return;
      setDraft('');
    } catch {
      if (sessionEpochRef.current === submissionEpoch) setErrorKey('send');
    } finally {
      if (sessionEpochRef.current === submissionEpoch) {
        sendingRef.current = false;
        setSending(false);
      }
    }
  }

  function keyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      void submit();
    }
  }

  const active = isActive(status);
  const canRetry = status === 'failed' && Boolean(lastSubmission);
  const canSubmitDraft = Boolean(draft.trim()) && draft.trim() !== '/skills';
  return (
    <form className="ai-composer" onSubmit={submit}>
      {disabledReason && <p className="composer-disabled-reason">{disabledReason}</p>}
      {errorKey && (
        <MessageBar intent="error" role="alert"><MessageBarBody>{t('composer.sendError')}</MessageBarBody></MessageBar>
      )}
      {selectedSkills.length > 0 && (
        <div className="selected-skill-list" aria-label={t('skill.selected')}>
          {selectedSkills.map((entry) => {
            const localized = entry.localeText[locale] ?? { name: entry.name, description: entry.description };
            return (
              <Button
                key={entry.id}
                type="button"
                size="small"
                appearance="outline"
                aria-label={t('skill.remove', { name: localized.name })}
                onClick={() => onRemoveSkill?.(entry.id)}
                disabled={disabled || active}
              >
                {localized.name}<Dismiss12Regular aria-hidden="true" />
              </Button>
            );
          })}
        </div>
      )}

      <Textarea
        ref={composerRef}
        aria-label={t('composer.message')}
        placeholder={t('composer.placeholder')}
        resize="none"
        value={draft}
        disabled={disabled || active}
        onChange={(_, data) => changeDraft(data.value)}
        onKeyDown={keyDown}
      />
      <div className="composer-actions">
        <Button type="button" appearance="subtle" icon={<BookOpen20Regular />} onClick={onSkills} disabled={disabled || active}>{t('composer.skills')}</Button>
        <Button type="button" appearance="subtle" icon={<PanelRight20Regular />} onClick={onContext}>{t('composer.context')}</Button>
        {active ? (
          <Button type="button" appearance="primary" icon={<Stop20Regular />} onClick={() => void onCancel()}>{t('action.stop')}</Button>
        ) : (
          <Button type="submit" appearance="primary" icon={<Send20Regular />} disabled={disabled || sending || (!canRetry && !canSubmitDraft)}>
            {status === 'failed' ? t('action.retry') : t('action.send')}
          </Button>
        )}
      </div>
    </form>
  );
}
