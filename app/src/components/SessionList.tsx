import { useEffect, useMemo, useRef, useState, type FormEvent, type MouseEvent as ReactMouseEvent } from 'react';
import {
  Badge,
  Button,
  Dialog,
  DialogActions,
  DialogBody,
  DialogContent,
  DialogSurface,
  DialogTitle,
  Field,
  Input,
  Menu,
  MenuItem,
  MenuList,
  MenuPopover,
  MenuTrigger,
  SearchBox,
} from '@fluentui/react-components';
import {
  Archive20Regular,
  BranchFork20Regular,
  Chat20Regular,
  Delete20Regular,
  Edit20Regular,
  Eye20Regular,
  MoreHorizontal20Regular,
  Pin20Regular,
} from '@fluentui/react-icons';
import { useI18n, type TranslationKey } from '../i18n';
import type { SessionView } from '../types';

const sessionStatusLabels: Record<SessionView['status'], TranslationKey> = {
  idle: 'status.idle',
  queued: 'status.queued',
  running: 'status.running',
  waitingInput: 'status.waitingInput',
  waitingApproval: 'status.waitingApproval',
  completed: 'status.completed',
  failed: 'status.failed',
  cancelled: 'status.cancelled',
  interrupted: 'status.interrupted',
};

function statusColor(status: SessionView['status']): 'informative' | 'success' | 'warning' | 'danger' {
  if (status === 'completed') return 'success';
  if (status === 'failed' || status === 'cancelled' || status === 'interrupted') return 'danger';
  if (status === 'running' || status === 'queued' || status === 'waitingInput' || status === 'waitingApproval') return 'warning';
  return 'informative';
}

export interface SessionListProps {
  sessions: SessionView[];
  activeSessionId: string | null;
  onSelect: (sessionId: string) => void;
  actions: {
    onRename: (session: SessionView, title: string) => Promise<void> | void;
    onTogglePinned: (session: SessionView) => Promise<void> | void;
    onToggleUnread: (session: SessionView) => Promise<void> | void;
    onToggleArchived: (session: SessionView) => Promise<void> | void;
    onFork: (session: SessionView) => Promise<void> | void;
    onDelete: (session: SessionView) => Promise<void> | void;
  };
}

function newest(field: (session: SessionView) => string | null) {
  return (left: SessionView, right: SessionView) => (field(right) ?? '').localeCompare(field(left) ?? '')
    || right.updatedAt.localeCompare(left.updatedAt)
    || left.id.localeCompare(right.id);
}

function isActive(session: SessionView): boolean {
  return ['queued', 'running', 'waitingInput', 'waitingApproval'].includes(session.status);
}

export function SessionList({ sessions, activeSessionId, onSelect, actions }: SessionListProps) {
  const { t, formatRelativeTime } = useI18n();
  const [query, setQuery] = useState('');
  const [menuSessionId, setMenuSessionId] = useState<string | null>(null);
  const [renameSession, setRenameSession] = useState<SessionView | null>(null);
  const [renameTitle, setRenameTitle] = useState('');
  const [renaming, setRenaming] = useState(false);
  const [renameError, setRenameError] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<SessionView | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [deleteError, setDeleteError] = useState(false);
  const dialogOpenTimerRef = useRef<number | null>(null);
  const filtered = useMemo(() => {
    const normalized = query.trim().toLocaleLowerCase();
    return normalized ? sessions.filter((session) => session.title.toLocaleLowerCase().includes(normalized)) : sessions;
  }, [query, sessions]);
  const groups = useMemo(() => [
    {
      id: 'pinned',
      label: t('session.groupPinned'),
      sessions: filtered.filter((session) => session.archivedAt === null && session.pinnedAt !== null).sort(newest((session) => session.pinnedAt)),
    },
    {
      id: 'recent',
      label: t('session.groupRecent'),
      sessions: filtered.filter((session) => session.archivedAt === null && session.pinnedAt === null).sort(newest((session) => session.updatedAt)),
    },
    {
      id: 'archived',
      label: t('session.groupArchived'),
      sessions: filtered.filter((session) => session.archivedAt !== null).sort(newest((session) => session.archivedAt)),
    },
  ].filter((group) => group.sessions.length > 0), [filtered, t]);

  useEffect(() => () => {
    if (dialogOpenTimerRef.current !== null) window.clearTimeout(dialogOpenTimerRef.current);
  }, []);

  useEffect(() => {
    if (!deleteTarget) return;
    const refreshed = sessions.find((session) => session.id === deleteTarget.id);
    if (!refreshed || refreshed.archivedAt === null) {
      setDeleteTarget(null);
      setDeleteError(false);
    } else if (refreshed !== deleteTarget) {
      setDeleteTarget(refreshed);
    }
  }, [deleteTarget, sessions]);

  function run(action: () => Promise<void> | void) {
    setMenuSessionId(null);
    void Promise.resolve(action()).catch(() => undefined);
  }

  async function submitRename(event: FormEvent) {
    event.preventDefault();
    if (!renameSession || !renameTitle.trim() || renameTitle.trim().length > 200) return;
    setRenaming(true);
    setRenameError(false);
    try {
      await actions.onRename(renameSession, renameTitle.trim());
      setRenameSession(null);
    } catch {
      setRenameError(true);
    } finally {
      setRenaming(false);
    }
  }

  async function confirmDelete() {
    const target = deleteTarget
      ? sessions.find((session) => session.id === deleteTarget.id)
      : null;
    if (!target?.archivedAt) return;
    setDeleting(true);
    setDeleteError(false);
    try {
      await actions.onDelete(target);
      setDeleteTarget(null);
    } catch {
      setDeleteError(true);
    } finally {
      setDeleting(false);
    }
  }

  function openAfterMenuUnmounts(event: ReactMouseEvent<HTMLElement>, open: () => void) {
    const menu = event.currentTarget.closest('[role="menu"]');
    setMenuSessionId(null);
    let attempts = 0;
    const waitForMenu = () => {
      if (!menu?.isConnected || attempts >= 20) {
        dialogOpenTimerRef.current = null;
        open();
        return;
      }
      attempts += 1;
      dialogOpenTimerRef.current = window.setTimeout(waitForMenu, 16);
    };
    waitForMenu();
  }

  function openRename(session: SessionView, event: ReactMouseEvent<HTMLElement>) {
    openAfterMenuUnmounts(event, () => {
      setRenameSession(session);
      setRenameTitle(session.title);
      setRenameError(false);
    });
  }

  function openDelete(session: SessionView, event: ReactMouseEvent<HTMLElement>) {
    openAfterMenuUnmounts(event, () => {
      setDeleteTarget(session);
      setDeleteError(false);
    });
  }

  function renderSession(session: SessionView) {
    const menuOpen = menuSessionId === session.id;
    return (
      <div
        className={`session-row ${session.unread ? 'is-unread' : ''} ${session.archivedAt ? 'is-archived' : ''}`}
        key={session.id}
        onContextMenu={(event) => {
          event.preventDefault();
          setMenuSessionId(session.id);
        }}
      >
        <Button
          appearance="subtle"
          className={`session-button ${session.id === activeSessionId ? 'is-active' : ''}`}
          icon={<Chat20Regular />}
          aria-label={session.title}
          aria-current={session.id === activeSessionId ? 'true' : undefined}
          onClick={() => onSelect(session.id)}
        >
          <span className="session-detail">
            <span className="session-title-line">
              <strong data-testid="session-title">{session.title}</strong>
              {session.pinnedAt && <Pin20Regular className="session-pin-mark" aria-hidden="true" />}
              {session.unread && <span className="session-unread-dot" aria-hidden="true" />}
            </span>
            <small>{formatRelativeTime(session.updatedAt)}</small>
          </span>
          <span className="session-meta" aria-hidden="true">
            <Badge appearance="tint" color={statusColor(session.status)}>{t(sessionStatusLabels[session.status])}</Badge>
            <small>{t('session.messageCount', { count: session.messages.length })}</small>
          </span>
        </Button>
        <Menu
          open={menuOpen}
          onOpenChange={(_, data) => setMenuSessionId(data.open ? session.id : null)}
          positioning={{ position: 'after', align: 'top' }}
        >
          <MenuTrigger disableButtonEnhancement>
            <Button
              appearance="subtle"
              size="small"
              className="session-actions-trigger"
              icon={<MoreHorizontal20Regular />}
              aria-label={t('session.actions', { title: session.title })}
            />
          </MenuTrigger>
          <MenuPopover className="session-actions-menu">
            <MenuList aria-label={t('session.actions', { title: session.title })}>
              <MenuItem icon={<Edit20Regular />} onClick={(event) => openRename(session, event)}>{t('session.rename')}</MenuItem>
              <MenuItem icon={<Pin20Regular />} onClick={() => run(() => actions.onTogglePinned(session))}>{t(session.pinnedAt ? 'session.unpin' : 'session.pin')}</MenuItem>
              <MenuItem icon={<Eye20Regular />} onClick={() => run(() => actions.onToggleUnread(session))}>{t(session.unread ? 'session.markRead' : 'session.markUnread')}</MenuItem>
              <MenuItem icon={<Archive20Regular />} disabled={!session.archivedAt && isActive(session)} onClick={() => run(() => actions.onToggleArchived(session))}>{t(session.archivedAt ? 'session.unarchive' : 'session.archive')}</MenuItem>
              <MenuItem icon={<BranchFork20Regular />} onClick={() => run(() => actions.onFork(session))}>{t('session.fork')}</MenuItem>
              <MenuItem icon={<Delete20Regular />} disabled={session.archivedAt === null} onClick={(event) => openDelete(session, event)}>{t('session.delete')}</MenuItem>
            </MenuList>
          </MenuPopover>
        </Menu>
      </div>
    );
  }

  return (
    <section className="session-list" aria-label={t('session.title')}>
      {sessions.length > 0 && (
        <SearchBox
          className="session-search"
          aria-label={t('session.search')}
          placeholder={t('session.search')}
          value={query}
          onChange={(_, data) => setQuery(data.value)}
        />
      )}

      {filtered.length === 0 ? (
        <div className="session-empty" role="status">
          <strong>{t('session.emptyTitle')}</strong>
          <span>{t('session.emptyBody')}</span>
        </div>
      ) : (
        <div className="session-groups">
          {groups.map((group) => (
            <section className="session-group" role="group" aria-labelledby={`session-group-${group.id}`} key={group.id}>
              <h3 id={`session-group-${group.id}`}>{group.label}</h3>
              <div className="session-items">{group.sessions.map(renderSession)}</div>
            </section>
          ))}
        </div>
      )}

      {renameSession && (
        <Dialog open onOpenChange={(_, data) => { if (!data.open && !renaming) setRenameSession(null); }}>
          <DialogSurface>
            <form onSubmit={submitRename}>
              <DialogBody>
                <DialogTitle>{t('session.renameTitle')}</DialogTitle>
                <DialogContent>
                  <Field
                    label={t('session.renameField')}
                    required
                    validationMessage={renameError ? t('session.renameError') : undefined}
                    validationState={renameError ? 'error' : 'none'}
                  >
                    <Input
                      value={renameTitle}
                      maxLength={200}
                      autoFocus
                      onChange={(_, data) => {
                        setRenameTitle(data.value);
                        setRenameError(false);
                      }}
                    />
                  </Field>
                </DialogContent>
                <DialogActions>
                  <Button appearance="secondary" disabled={renaming} onClick={() => setRenameSession(null)}>{t('action.cancel')}</Button>
                  <Button appearance="primary" type="submit" disabled={renaming || !renameTitle.trim()}>{t('action.save')}</Button>
                </DialogActions>
              </DialogBody>
            </form>
          </DialogSurface>
        </Dialog>
      )}

      {deleteTarget && (
        <Dialog open onOpenChange={(_, data) => { if (!data.open && !deleting) setDeleteTarget(null); }}>
          <DialogSurface>
            <DialogBody>
              <DialogTitle>{t('session.deleteTitle')}</DialogTitle>
              <DialogContent>
                <p>{t('session.deleteBody', { title: deleteTarget.title })}</p>
                {deleteError && <p className="session-delete-error">{t('session.deleteError')}</p>}
              </DialogContent>
              <DialogActions>
                <Button appearance="secondary" disabled={deleting} onClick={() => setDeleteTarget(null)}>{t('action.cancel')}</Button>
                <Button appearance="primary" disabled={deleting} onClick={() => { void confirmDelete(); }}>{t('session.deleteConfirm')}</Button>
              </DialogActions>
            </DialogBody>
          </DialogSurface>
        </Dialog>
      )}
    </section>
  );
}
