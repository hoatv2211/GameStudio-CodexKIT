import { useEffect, useState, type FormEvent } from 'react';
import {
  Button,
  Checkbox,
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
  Textarea,
} from '@fluentui/react-components';
import type {
  CancelScheduledTaskRequest,
  CreateScheduledTaskRequest,
  ProjectRecord,
  RuntimeId,
  ScheduleCadence,
  ScheduleScope,
  ScheduledTaskView,
  SessionView,
  UpdateScheduledTaskRequest,
} from '../types';

export interface ScheduledTaskDialogCopy {
  createTitle: string;
  editTitle: string;
  cancelTitle: string;
  cancelBody: (title: string) => string;
  title: string;
  prompt: string;
  replacementPrompt: string;
  replacementPromptHint: string;
  cadence: string;
  once: string;
  daily: string;
  weekly: string;
  runAt: string;
  hour: string;
  minute: string;
  utcOffset: string;
  weekdays: string;
  weekdaysHint: string;
  scope: string;
  workspace: string;
  project: string;
  session: string;
  runtime: string;
  enabled: string;
  save: string;
  confirmCancel: string;
  close: string;
  submitError: string;
}

export type ScheduledTaskDialogMode =
  | { type: 'create' }
  | { type: 'edit'; task: ScheduledTaskView }
  | { type: 'cancel'; task: ScheduledTaskView };

export interface ScheduledTaskDialogProps {
  open: boolean;
  mode: ScheduledTaskDialogMode;
  projects: readonly ProjectRecord[];
  sessions: readonly SessionView[];
  defaultRuntime: RuntimeId;
  copy: ScheduledTaskDialogCopy;
  onOpenChange: (open: boolean) => void;
  onCreate: (request: CreateScheduledTaskRequest) => Promise<void>;
  onUpdate: (request: UpdateScheduledTaskRequest) => Promise<void>;
  onCancel: (request: CancelScheduledTaskRequest) => Promise<void>;
}

interface EditorDraft {
  title: string;
  prompt: string;
  cadenceType: ScheduleCadence['type'];
  runAt: string;
  hour: string;
  minute: string;
  utcOffsetMinutes: string;
  weekdays: string;
  scopeType: ScheduleScope['type'];
  projectId: string;
  sessionId: string;
  runtime: RuntimeId;
  enabled: boolean;
}

function futureDateTime() {
  return new Date(Date.now() + 60 * 60 * 1000).toISOString().slice(0, 16);
}

function draftFor(mode: ScheduledTaskDialogMode, defaultRuntime: RuntimeId): EditorDraft {
  if (mode.type === 'create') {
    return { title: '', prompt: '', cadenceType: 'once', runAt: futureDateTime(), hour: '9', minute: '0', utcOffsetMinutes: '0', weekdays: '', scopeType: 'workspace', projectId: '', sessionId: '', runtime: defaultRuntime, enabled: true };
  }
  const task = mode.task;
  const cadence = task.cadence;
  const scope = task.scope;
  return {
    title: task.title,
    prompt: '',
    cadenceType: cadence.type,
    runAt: cadence.type === 'once' ? cadence.runAt.slice(0, 16) : futureDateTime(),
    hour: cadence.type === 'once' ? '9' : String(cadence.hour),
    minute: cadence.type === 'once' ? '0' : String(cadence.minute),
    utcOffsetMinutes: cadence.type === 'once' ? '0' : String(cadence.utcOffsetMinutes),
    weekdays: cadence.type === 'weekly' ? cadence.weekdays.join(',') : '',
    scopeType: scope.type,
    projectId: scope.type === 'project' ? scope.projectId : '',
    sessionId: scope.type === 'session' ? scope.sessionId : '',
    runtime: task.runtime,
    enabled: task.enabled,
  };
}

function numberValue(value: string): number {
  return Number.parseInt(value, 10);
}

function cadenceFromDraft(draft: EditorDraft): ScheduleCadence | null {
  if (draft.cadenceType === 'once') {
    if (!draft.runAt) return null;
    const parsed = new Date(`${draft.runAt}:00.000Z`);
    return Number.isNaN(parsed.getTime()) ? null : { type: 'once', runAt: parsed.toISOString() };
  }
  const hour = numberValue(draft.hour);
  const minute = numberValue(draft.minute);
  const utcOffsetMinutes = numberValue(draft.utcOffsetMinutes);
  if (!Number.isInteger(hour) || hour < 0 || hour > 23 || !Number.isInteger(minute) || minute < 0 || minute > 59
    || !Number.isInteger(utcOffsetMinutes) || utcOffsetMinutes < -720 || utcOffsetMinutes > 840) return null;
  if (draft.cadenceType === 'daily') return { type: 'daily', hour, minute, utcOffsetMinutes };
  const weekdays = [...new Set(draft.weekdays.split(',').map((value) => numberValue(value.trim())).filter((value) => Number.isInteger(value) && value >= 1 && value <= 7))];
  return weekdays.length ? { type: 'weekly', weekdays, hour, minute, utcOffsetMinutes } : null;
}

function scopeFromDraft(draft: EditorDraft): ScheduleScope | null {
  if (draft.scopeType === 'workspace') return { type: 'workspace' };
  if (draft.scopeType === 'project') return draft.projectId ? { type: 'project', projectId: draft.projectId } : null;
  return draft.sessionId ? { type: 'session', sessionId: draft.sessionId } : null;
}

export function ScheduledTaskDialog({ open, mode, projects, sessions, defaultRuntime, copy, onOpenChange, onCreate, onUpdate, onCancel }: ScheduledTaskDialogProps) {
  const [draft, setDraft] = useState(() => draftFor(mode, defaultRuntime));
  const [pending, setPending] = useState(false);
  const [failed, setFailed] = useState(false);
  const modeKey = mode.type === 'create' ? 'create' : `${mode.type}:${mode.task.id}:${mode.task.revision}`;

  useEffect(() => {
    if (!open) return;
    setDraft(draftFor(mode, defaultRuntime));
    setPending(false);
    setFailed(false);
  }, [defaultRuntime, modeKey, open]);

  async function confirmCancel() {
    if (mode.type !== 'cancel' || pending) return;
    setPending(true);
    setFailed(false);
    try {
      await onCancel({ id: mode.task.id, expectedRevision: mode.task.revision });
      onOpenChange(false);
    } catch {
      setFailed(true);
    } finally {
      setPending(false);
    }
  }

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (mode.type === 'cancel' || pending) return;
    const cadence = cadenceFromDraft(draft);
    const scope = scopeFromDraft(draft);
    if (!draft.title.trim() || !cadence || !scope || (mode.type === 'create' && !draft.prompt.trim())) {
      setFailed(true);
      return;
    }
    setPending(true);
    setFailed(false);
    try {
      if (mode.type === 'create') {
        await onCreate({ title: draft.title.trim(), prompt: draft.prompt.trim(), cadence, enabled: draft.enabled, scope, runtime: draft.runtime });
      } else {
        const prompt = draft.prompt.trim();
        await onUpdate({
          id: mode.task.id,
          expectedRevision: mode.task.revision,
          title: draft.title.trim(),
          ...(prompt ? { prompt } : {}),
          cadence,
          enabled: draft.enabled,
          scope,
          runtime: draft.runtime,
        });
      }
      onOpenChange(false);
    } catch {
      setFailed(true);
    } finally {
      setPending(false);
    }
  }

  const dialogTitle = mode.type === 'create' ? copy.createTitle : mode.type === 'edit' ? copy.editTitle : copy.cancelTitle;
  return (
    <Dialog modalType="non-modal" open={open}>
      <DialogSurface aria-label={dialogTitle}>
        <DialogBody>
          <DialogTitle>{dialogTitle}</DialogTitle>
          <DialogContent>
            {mode.type === 'cancel' ? <p>{copy.cancelBody(mode.task.title)}</p> : (
              <form id="scheduled-task-editor" onSubmit={submit} style={{ display: 'grid', gap: 12 }}>
                <Field label={copy.title} required><Input value={draft.title} onChange={(_, data) => setDraft((current) => ({ ...current, title: data.value }))} /></Field>
                <Field label={mode.type === 'create' ? copy.prompt : copy.replacementPrompt} hint={mode.type === 'edit' ? copy.replacementPromptHint : undefined} required={mode.type === 'create'}>
                  <Textarea value={draft.prompt} onChange={(_, data) => setDraft((current) => ({ ...current, prompt: data.value }))} />
                </Field>
                <Field label={copy.cadence}>
                  <Select value={draft.cadenceType} onChange={(event) => { const cadenceType = event.currentTarget.value as ScheduleCadence['type']; setDraft((current) => ({ ...current, cadenceType })); }}>
                    <option value="once">{copy.once}</option><option value="daily">{copy.daily}</option><option value="weekly">{copy.weekly}</option>
                  </Select>
                </Field>
                {draft.cadenceType === 'once' ? (
                  <Field label={copy.runAt} required><Input type="datetime-local" value={draft.runAt} onChange={(_, data) => setDraft((current) => ({ ...current, runAt: data.value }))} /></Field>
                ) : (
                  <>
                    <Field label={copy.hour} required><Input type="number" min={0} max={23} value={draft.hour} onChange={(_, data) => setDraft((current) => ({ ...current, hour: data.value }))} /></Field>
                    <Field label={copy.minute} required><Input type="number" min={0} max={59} value={draft.minute} onChange={(_, data) => setDraft((current) => ({ ...current, minute: data.value }))} /></Field>
                    <Field label={copy.utcOffset} required><Input type="number" min={-720} max={840} value={draft.utcOffsetMinutes} onChange={(_, data) => setDraft((current) => ({ ...current, utcOffsetMinutes: data.value }))} /></Field>
                    {draft.cadenceType === 'weekly' && <Field label={copy.weekdays} hint={copy.weekdaysHint} required><Input value={draft.weekdays} onChange={(_, data) => setDraft((current) => ({ ...current, weekdays: data.value }))} /></Field>}
                  </>
                )}
                <Field label={copy.scope}>
                  <Select value={draft.scopeType} onChange={(event) => { const scopeType = event.currentTarget.value as ScheduleScope['type']; setDraft((current) => ({ ...current, scopeType })); }}>
                    <option value="workspace">{copy.workspace}</option><option value="project">{copy.project}</option><option value="session">{copy.session}</option>
                  </Select>
                </Field>
                {draft.scopeType === 'project' && <Field label={copy.project} required><Select value={draft.projectId} onChange={(event) => { const projectId = event.currentTarget.value; setDraft((current) => ({ ...current, projectId })); }}><option value="" />{projects.map((project) => <option key={project.id} value={project.id}>{project.name}</option>)}</Select></Field>}
                {draft.scopeType === 'session' && <Field label={copy.session} required><Select value={draft.sessionId} onChange={(event) => { const sessionId = event.currentTarget.value; setDraft((current) => ({ ...current, sessionId })); }}><option value="" />{sessions.map((session) => <option key={session.id} value={session.id}>{session.title}</option>)}</Select></Field>}
                <Field label={copy.runtime}><Select value={draft.runtime} onChange={(event) => { const runtime = event.currentTarget.value as RuntimeId; setDraft((current) => ({ ...current, runtime })); }}><option value="codex-cli">Codex CLI</option><option value="openai-compatible">OpenAI-compatible</option><option value="hermes">Hermes</option></Select></Field>
                <Checkbox checked={draft.enabled} label={copy.enabled} onChange={(_, data) => setDraft((current) => ({ ...current, enabled: data.checked === true }))} />
              </form>
            )}
            {failed && <MessageBar intent="error" role="alert"><MessageBarBody>{copy.submitError}</MessageBarBody></MessageBar>}
          </DialogContent>
          <DialogActions>
            <Button appearance="secondary" disabled={pending} onClick={() => onOpenChange(false)}>{copy.close}</Button>
            {mode.type === 'cancel'
              ? <Button appearance="primary" disabled={pending} onClick={() => void confirmCancel()}>{copy.confirmCancel}</Button>
              : <Button appearance="primary" type="submit" form="scheduled-task-editor" disabled={pending}>{copy.save}</Button>}
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}
