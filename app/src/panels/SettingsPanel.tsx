import { useEffect, useMemo, useRef, useState, type FormEvent, type ReactNode } from 'react';
import {
  Badge,
  Button,
  Field,
  Input,
  MessageBar,
  MessageBarBody,
  Select,
  Spinner,
  makeStyles,
  tokens,
} from '@fluentui/react-components';
import {
  ArrowSync24Regular,
  Bot24Regular,
  Keyboard24Regular,
  Save20Regular,
  Server24Regular,
  Settings24Regular,
  ShieldLock20Regular,
} from '@fluentui/react-icons';
import { useI18n, type TranslationKey } from '../i18n';
import type {
  ConnectionStatus,
  Locale,
  McpProbeRequest,
  ProjectRecord,
  ProviderPreset,
  ProviderProbeRequest,
  RuntimeId,
  RuntimeInfo,
  SafeResult,
  WorkspaceSettings,
} from '../types';
import {
  DEFAULT_PROVIDER_CHANNELS_COPY,
  ProviderChannelsPanel,
  type ProviderChannelsCopy,
} from './ProviderChannelsPanel';
import {
  SettingsSections,
  type SettingsSectionId,
  type SettingsSectionLabels,
} from './SettingsSections';

const runtimeLabels: Record<RuntimeId, TranslationKey> = {
  'codex-cli': 'runtime.codexCli',
  'openai-compatible': 'runtime.openaiCompatible',
  hermes: 'runtime.hermes',
};

export interface ShortcutProjection {
  id: string;
  keys: string;
  label: string;
}

export interface SettingsCopy {
  title: string;
  description: string;
  sections: SettingsSectionLabels;
  general: {
    title: string;
    description: string;
    language: string;
    defaultRuntime: string;
    safetyMode: string;
    governedDeveloper: string;
    save: string;
    saved: string;
    saveError: string;
  };
  runtime: {
    title: string;
    description: string;
    codex: string;
    provider: string;
    hermes: string;
    ready: string;
    unverified: string;
    unavailable: string;
    toolsAvailable: string;
    toolsUnavailable: string;
    modelBoundaryTitle: string;
    modelBoundaryDescription: string;
  };
  provider: ProviderChannelsCopy;
  mcp: {
    title: string;
    description: string;
    endpoint: string;
    endpointHint: string;
    project: string;
    noProject: string;
    readOnlyTitle: string;
    readOnlyDescription: string;
    webUnavailable: string;
    bridgeUnavailable: string;
    probe: string;
    cancelProbe: string;
    probeFailed: string;
    unconfigured: string;
    unverified: string;
    connected: string;
    limited: string;
    failed: string;
    capabilitiesObserved: (count: number) => string;
  };
  shortcuts: {
    title: string;
    description: string;
    verifiedOnly: string;
    keysColumn: string;
    actionColumn: string;
    sendPrompt: string;
    openSkills: string;
  };
}

export interface SettingsCopyOverrides {
  title?: string;
  description?: string;
  sections?: Partial<SettingsCopy['sections']>;
  general?: Partial<SettingsCopy['general']>;
  runtime?: Partial<SettingsCopy['runtime']>;
  provider?: Partial<SettingsCopy['provider']>;
  mcp?: Partial<SettingsCopy['mcp']>;
  shortcuts?: Partial<SettingsCopy['shortcuts']>;
}

export const DEFAULT_SETTINGS_COPY: SettingsCopy = {
  title: 'Settings',
  description: 'Configure the workspace through bounded, evidence-backed controls.',
  sections: {
    navigationLabel: 'Settings sections',
    general: 'General',
    runtime: 'Runtime / Models',
    providers: 'Provider Channels',
    mcp: 'MCP diagnostics',
    shortcuts: 'Shortcuts',
  },
  general: {
    title: 'General settings',
    description: 'Choose the interface language and default governed runtime.',
    language: 'Interface language',
    defaultRuntime: 'Default runtime',
    safetyMode: 'Safety mode',
    governedDeveloper: 'Governed developer',
    save: 'Save',
    saved: 'Settings saved.',
    saveError: 'Settings could not be saved.',
  },
  runtime: {
    title: 'Runtime and models',
    description: 'Read-only availability reported by the backend. Model selection remains runtime-owned.',
    codex: 'Codex CLI',
    provider: 'OpenAI-compatible',
    hermes: 'Hermes Agent',
    ready: 'Ready',
    unverified: 'Not probed',
    unavailable: 'Unavailable',
    toolsAvailable: 'Tool-capable adapter',
    toolsUnavailable: 'No governed tools exposed',
    modelBoundaryTitle: 'Runtime-owned model discovery',
    modelBoundaryDescription: 'This foundation does not invent model availability. A typed backend catalog can replace this note later.',
  },
  provider: DEFAULT_PROVIDER_CHANNELS_COPY,
  mcp: {
    title: 'MCP diagnostics',
    description: 'Probe identity and capabilities without installing, starting, or mutating a service.',
    endpoint: 'MCP endpoint',
    endpointHint: 'Read-only Streamable HTTP diagnostics on an explicit endpoint.',
    project: 'Project identity',
    noProject: 'No project selected',
    readOnlyTitle: 'Read-only diagnostic boundary',
    readOnlyDescription: 'The renderer can request one typed probe. It cannot install servers, control services, or mutate Unity.',
    webUnavailable: 'MCP probing is unavailable in the web preview.',
    bridgeUnavailable: 'The MCP probe bridge is not connected.',
    probe: 'Probe MCP',
    cancelProbe: 'Cancel probe',
    probeFailed: 'MCP probe failed.',
    unconfigured: 'Not configured',
    unverified: 'Not probed',
    connected: 'Connected',
    limited: 'Limited',
    failed: 'Failed',
    capabilitiesObserved: (count) => `${count} ${count === 1 ? 'capability' : 'capabilities'} observed`,
  },
  shortcuts: {
    title: 'Keyboard shortcuts',
    description: 'A read-only projection of shortcuts implemented by the current renderer.',
    verifiedOnly: 'Only behavior present in source is listed here.',
    keysColumn: 'Keys',
    actionColumn: 'Action',
    sendPrompt: 'Send the current prompt',
    openSkills: 'Open the canonical skill picker',
  },
};

export interface SettingsPanelProps {
  settings: WorkspaceSettings;
  runtimes: RuntimeInfo[];
  onSave: (settings: WorkspaceSettings) => Promise<WorkspaceSettings | void>;
  providers?: readonly ProviderPreset[];
  projects?: readonly ProjectRecord[];
  native?: boolean;
  onSaveProvider?: (input: Omit<ProviderPreset, 'id' | 'updatedAt'>) => Promise<ProviderPreset | void>;
  onProbeProvider?: (request: ProviderProbeRequest) => Promise<SafeResult>;
  onProbeMcp?: (request: McpProbeRequest) => Promise<SafeResult>;
  onProviderStatusChange?: (status: ConnectionStatus) => void;
  shortcuts?: readonly ShortcutProjection[];
  copy?: SettingsCopyOverrides;
}

const useStyles = makeStyles({
  root: {
    width: 'min(1120px, calc(100% - 48px))',
    '@media (max-width: 760px)': {
      width: 'calc(100% - 28px)',
    },
  },
  sectionBody: {
    display: 'grid',
    gap: tokens.spacingVerticalXL,
    padding: tokens.spacingVerticalXXL,
  },
  sectionHeading: {
    display: 'grid',
    gridTemplateColumns: 'auto minmax(0, 1fr)',
    gap: tokens.spacingHorizontalM,
    alignItems: 'center',
  },
  sectionIcon: {
    display: 'grid',
    placeItems: 'center',
    width: '40px',
    height: '40px',
    borderRadius: tokens.borderRadiusMedium,
    border: `1px solid ${tokens.colorBrandStroke2}`,
    backgroundColor: tokens.colorBrandBackground2,
    color: tokens.colorBrandForeground1,
  },
  headingCopy: {
    display: 'grid',
    gap: tokens.spacingVerticalXXS,
  },
  headingTitle: {
    margin: 0,
    fontSize: tokens.fontSizeBase500,
    lineHeight: tokens.lineHeightBase500,
  },
  headingDescription: {
    margin: 0,
    color: tokens.colorNeutralForeground3,
    maxWidth: '72ch',
  },
  generalForm: {
    display: 'grid',
    gap: tokens.spacingVerticalL,
    maxWidth: '620px',
  },
  actions: {
    display: 'flex',
    alignItems: 'center',
    justifyContent: 'flex-end',
    gap: tokens.spacingHorizontalM,
  },
  saved: {
    marginRight: 'auto',
    color: tokens.colorPaletteGreenForeground1,
  },
  runtimeList: {
    display: 'grid',
    gap: tokens.spacingVerticalS,
  },
  runtimeRow: {
    display: 'grid',
    gridTemplateColumns: 'minmax(0, 1fr) auto',
    gap: tokens.spacingHorizontalL,
    alignItems: 'center',
    padding: `${tokens.spacingVerticalL} ${tokens.spacingHorizontalL}`,
    borderRadius: tokens.borderRadiusMedium,
    border: `1px solid ${tokens.colorNeutralStroke2}`,
    backgroundColor: tokens.colorNeutralBackground2,
  },
  runtimeCopy: {
    display: 'grid',
    gap: tokens.spacingVerticalXXS,
  },
  muted: {
    color: tokens.colorNeutralForeground3,
  },
  boundaryNote: {
    display: 'grid',
    gridTemplateColumns: 'auto minmax(0, 1fr)',
    gap: tokens.spacingHorizontalM,
    padding: tokens.spacingVerticalL,
    borderRadius: tokens.borderRadiusLarge,
    backgroundColor: tokens.colorNeutralBackground3,
    border: `1px solid ${tokens.colorNeutralStroke2}`,
  },
  mcpGrid: {
    display: 'grid',
    gridTemplateColumns: 'minmax(0, 1.35fr) minmax(240px, 0.75fr)',
    gap: tokens.spacingHorizontalXXL,
    alignItems: 'start',
    '@media (max-width: 900px)': {
      gridTemplateColumns: 'minmax(0, 1fr)',
    },
  },
  mcpForm: {
    display: 'grid',
    gap: tokens.spacingVerticalL,
  },
  mcpAside: {
    display: 'grid',
    gap: tokens.spacingVerticalL,
  },
  statusCard: {
    display: 'grid',
    gap: tokens.spacingVerticalS,
    padding: tokens.spacingVerticalL,
    borderRadius: tokens.borderRadiusLarge,
    border: `1px solid ${tokens.colorNeutralStroke2}`,
    backgroundColor: tokens.colorNeutralBackground2,
  },
  shortcutTable: {
    display: 'grid',
    borderRadius: tokens.borderRadiusLarge,
    border: `1px solid ${tokens.colorNeutralStroke2}`,
    overflow: 'hidden',
  },
  shortcutHeader: {
    display: 'grid',
    gridTemplateColumns: 'minmax(170px, 0.45fr) minmax(0, 1fr)',
    gap: tokens.spacingHorizontalL,
    padding: `${tokens.spacingVerticalS} ${tokens.spacingHorizontalL}`,
    backgroundColor: tokens.colorNeutralBackground3,
    color: tokens.colorNeutralForeground3,
    fontSize: tokens.fontSizeBase200,
    fontWeight: tokens.fontWeightSemibold,
  },
  shortcutRow: {
    display: 'grid',
    gridTemplateColumns: 'minmax(170px, 0.45fr) minmax(0, 1fr)',
    gap: tokens.spacingHorizontalL,
    alignItems: 'center',
    padding: `${tokens.spacingVerticalL} ${tokens.spacingHorizontalL}`,
    borderTop: `1px solid ${tokens.colorNeutralStroke2}`,
    backgroundColor: tokens.colorNeutralBackground2,
    '@media (max-width: 620px)': {
      gridTemplateColumns: 'minmax(0, 1fr)',
    },
  },
  keys: {
    width: 'fit-content',
    padding: `2px ${tokens.spacingHorizontalS}`,
    borderRadius: tokens.borderRadiusSmall,
    border: `1px solid ${tokens.colorNeutralStroke1}`,
    backgroundColor: tokens.colorNeutralBackground1,
    color: tokens.colorBrandForeground1,
    fontFamily: 'Consolas, "Cascadia Mono", monospace',
    fontSize: tokens.fontSizeBase200,
  },
});

function mergeCopy(base: SettingsCopy, overrides?: SettingsCopyOverrides): SettingsCopy {
  if (!overrides) return base;
  return {
    ...base,
    ...overrides,
    sections: { ...base.sections, ...overrides.sections },
    general: { ...base.general, ...overrides.general },
    runtime: { ...base.runtime, ...overrides.runtime },
    provider: { ...base.provider, ...overrides.provider },
    mcp: { ...base.mcp, ...overrides.mcp },
    shortcuts: { ...base.shortcuts, ...overrides.shortcuts },
  };
}

function SectionHeading({ id, icon, title, description }: { id: string; icon: ReactNode; title: string; description: string }) {
  const classes = useStyles();
  return (
    <header className={classes.sectionHeading}>
      <span className={classes.sectionIcon}>{icon}</span>
      <div className={classes.headingCopy}>
        <h2 className={classes.headingTitle} id={id}>{title}</h2>
        <p className={classes.headingDescription}>{description}</p>
      </div>
    </header>
  );
}

interface McpDiagnosticsProps {
  copy: SettingsCopy['mcp'];
  projects: readonly ProjectRecord[];
  native: boolean;
  onProbe?: (request: McpProbeRequest) => Promise<SafeResult>;
}

function McpDiagnostics({ copy, projects, native, onProbe }: McpDiagnosticsProps) {
  const classes = useStyles();
  const [endpoint, setEndpoint] = useState('');
  const [projectId, setProjectId] = useState('');
  const [status, setStatus] = useState<ConnectionStatus>('unconfigured');
  const [capabilityCount, setCapabilityCount] = useState(0);
  const [pending, setPending] = useState(false);
  const [failed, setFailed] = useState(false);
  const generation = useRef(0);

  useEffect(() => () => { generation.current += 1; }, []);

  function invalidate(configured: boolean) {
    generation.current += 1;
    setPending(false);
    setFailed(false);
    setCapabilityCount(0);
    setStatus(configured ? 'unverified' : 'unconfigured');
  }

  async function probe() {
    if (!onProbe || !native) return;
    const currentGeneration = ++generation.current;
    setPending(true);
    setFailed(false);
    try {
      const result = await onProbe({ endpoint: endpoint.trim(), projectId: projectId || undefined });
      if (generation.current !== currentGeneration) return;
      setStatus(result.status);
      setCapabilityCount(Math.min(result.capabilities.length, 64));
    } catch {
      if (generation.current !== currentGeneration) return;
      setStatus('failed');
      setCapabilityCount(0);
      setFailed(true);
    } finally {
      if (generation.current === currentGeneration) setPending(false);
    }
  }

  function cancelProbe() {
    generation.current += 1;
    setPending(false);
    setFailed(false);
    setCapabilityCount(0);
    setStatus(endpoint.trim() ? 'unverified' : 'unconfigured');
  }

  const statusLabel: Record<ConnectionStatus, string> = {
    unconfigured: copy.unconfigured,
    unverified: copy.unverified,
    connected: copy.connected,
    limited: copy.limited,
    failed: copy.failed,
  };
  const statusColor: 'success' | 'danger' | 'warning' | 'informative' = status === 'connected' ? 'success'
    : status === 'failed' ? 'danger'
      : status === 'limited' ? 'warning'
        : 'informative';

  return (
    <section className={classes.sectionBody} aria-labelledby="mcp-settings-title">
      <SectionHeading id="mcp-settings-title" icon={<Server24Regular aria-hidden="true" />} title={copy.title} description={copy.description} />
      <div className={classes.mcpGrid}>
        <div className={classes.mcpForm}>
          <Field label={copy.endpoint} hint={copy.endpointHint} required>
            <Input
              value={endpoint}
              required
              onChange={(_, data) => {
                setEndpoint(data.value);
                invalidate(Boolean(data.value.trim()));
              }}
            />
          </Field>
          <Field label={copy.project}>
            <Select
              value={projectId}
              onChange={(_, data) => {
                setProjectId(data.value);
                invalidate(Boolean(endpoint.trim()));
              }}
            >
              <option value="">{copy.noProject}</option>
              {projects.map((project) => <option key={project.id} value={project.id}>{project.name}</option>)}
            </Select>
          </Field>
          <Button
            appearance="primary"
            icon={pending ? <Spinner size="tiny" /> : <ArrowSync24Regular />}
            disabled={!onProbe || !native || !endpoint.trim()}
            onClick={pending ? cancelProbe : probe}
          >
            {pending ? copy.cancelProbe : copy.probe}
          </Button>
          {!native && <MessageBar intent="warning"><MessageBarBody>{copy.webUnavailable}</MessageBarBody></MessageBar>}
          {native && !onProbe && <MessageBar intent="warning"><MessageBarBody>{copy.bridgeUnavailable}</MessageBarBody></MessageBar>}
          {failed && <MessageBar intent="error" role="alert"><MessageBarBody>{copy.probeFailed}</MessageBarBody></MessageBar>}
        </div>
        <aside className={classes.mcpAside} aria-label={copy.readOnlyTitle}>
          <div className={classes.boundaryNote}>
            <ShieldLock20Regular aria-hidden="true" />
            <span className={classes.runtimeCopy}>
              <strong>{copy.readOnlyTitle}</strong>
              <span className={classes.muted}>{copy.readOnlyDescription}</span>
            </span>
          </div>
          <div className={classes.statusCard} aria-live="polite">
            <Badge appearance="outline" color={statusColor}>{statusLabel[status]}</Badge>
            {capabilityCount > 0 && <span className={classes.muted}>{copy.capabilitiesObserved(capabilityCount)}</span>}
          </div>
        </aside>
      </div>
    </section>
  );
}

export function SettingsPanel({
  settings,
  runtimes,
  onSave,
  providers = [],
  projects = [],
  native = false,
  onSaveProvider,
  onProbeProvider,
  onProbeMcp,
  onProviderStatusChange,
  shortcuts,
  copy,
}: SettingsPanelProps) {
  const { t } = useI18n();
  const classes = useStyles();
  const [activeSection, setActiveSection] = useState<SettingsSectionId>('general');
  const [draft, setDraft] = useState(settings);
  const [status, setStatus] = useState<'idle' | 'saving' | 'saved' | 'error'>('idle');

  const localizedBase = useMemo<SettingsCopy>(() => ({
    ...DEFAULT_SETTINGS_COPY,
    title: t('settings.title'),
    description: t('app.tagline'),
    general: {
      ...DEFAULT_SETTINGS_COPY.general,
      language: t('settings.language'),
      defaultRuntime: t('settings.defaultRuntime'),
      safetyMode: t('settings.safetyMode'),
      governedDeveloper: t('settings.governedDeveloper'),
      save: t('action.save'),
      saved: t('settings.saved'),
      saveError: t('settings.saveError'),
    },
  }), [t]);
  const text = useMemo(() => mergeCopy(localizedBase, copy), [localizedBase, copy]);
  const visibleShortcuts = shortcuts ?? [
    { id: 'send-prompt', keys: 'Ctrl / Cmd + Enter', label: text.shortcuts.sendPrompt },
    { id: 'open-skills', keys: '/skills', label: text.shortcuts.openSkills },
  ];

  useEffect(() => {
    setDraft(settings);
    setStatus('idle');
  }, [settings]);

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setStatus('saving');
    try {
      await onSave(draft);
      setStatus('saved');
    } catch {
      setDraft(settings);
      setStatus('error');
    }
  }

  const content = (() => {
    if (activeSection === 'general') {
      return (
        <section className={classes.sectionBody} aria-labelledby="general-settings-title">
          <SectionHeading id="general-settings-title" icon={<Settings24Regular aria-hidden="true" />} title={text.general.title} description={text.general.description} />
          <form className={classes.generalForm} onSubmit={submit}>
            <Field label={text.general.language}>
              <Select
                value={draft.locale}
                disabled={status === 'saving'}
                onChange={(event) => {
                  const nextLocale = event.currentTarget.value as Locale;
                  setDraft((current) => ({ ...current, locale: nextLocale }));
                  setStatus('idle');
                }}
              >
                <option value="en-US">{t('locale.english')}</option>
                <option value="vi-VN">{t('locale.vietnamese')}</option>
              </Select>
            </Field>

            <Field label={text.general.defaultRuntime}>
              <Select
                value={draft.defaultRuntime}
                disabled={status === 'saving'}
                onChange={(event) => {
                  const nextRuntime = event.currentTarget.value as RuntimeId;
                  setDraft((current) => ({ ...current, defaultRuntime: nextRuntime }));
                  setStatus('idle');
                }}
              >
                {(Object.keys(runtimeLabels) as RuntimeId[]).map((runtimeId) => {
                  const unavailable = runtimes.find((runtime) => runtime.id === runtimeId)?.status === 'unavailable';
                  return <option key={runtimeId} value={runtimeId} disabled={unavailable && draft.defaultRuntime !== runtimeId}>{t(runtimeLabels[runtimeId])}</option>;
                })}
              </Select>
            </Field>

            <Field label={text.general.safetyMode}>
              <Select value={draft.safetyMode} disabled>
                <option value="governed_developer">{text.general.governedDeveloper}</option>
              </Select>
            </Field>

            <div className={classes.actions}>
              {status === 'saved' && <span className={classes.saved} role="status">{text.general.saved}</span>}
              <Button appearance="primary" type="submit" icon={status === 'saving' ? <Spinner size="tiny" /> : <Save20Regular />} disabled={status === 'saving'}>
                {text.general.save}
              </Button>
            </div>

            {status === 'error' && (
              <MessageBar intent="error" role="alert">
                <MessageBarBody>{text.general.saveError}</MessageBarBody>
              </MessageBar>
            )}
          </form>
        </section>
      );
    }

    if (activeSection === 'runtime') {
      const names: Record<RuntimeId, string> = {
        'codex-cli': text.runtime.codex,
        'openai-compatible': text.runtime.provider,
        hermes: text.runtime.hermes,
      };
      return (
        <section className={classes.sectionBody} aria-labelledby="runtime-settings-title">
          <SectionHeading id="runtime-settings-title" icon={<Bot24Regular aria-hidden="true" />} title={text.runtime.title} description={text.runtime.description} />
          <div className={classes.runtimeList}>
            {runtimes.map((runtime) => {
              const unavailable = runtime.status === 'unavailable';
              return (
                <article className={classes.runtimeRow} key={runtime.id}>
                  <span className={classes.runtimeCopy}>
                    <strong>{names[runtime.id]}</strong>
                    <span className={classes.muted}>{runtime.toolsAvailable ? text.runtime.toolsAvailable : text.runtime.toolsUnavailable}</span>
                  </span>
                  <Badge appearance="outline" color={unavailable ? 'danger' : 'informative'}>
                    {unavailable ? text.runtime.unavailable : runtime.status === 'ready' ? text.runtime.ready : text.runtime.unverified}
                  </Badge>
                </article>
              );
            })}
          </div>
          <div className={classes.boundaryNote}>
            <ShieldLock20Regular aria-hidden="true" />
            <span className={classes.runtimeCopy}>
              <strong>{text.runtime.modelBoundaryTitle}</strong>
              <span className={classes.muted}>{text.runtime.modelBoundaryDescription}</span>
            </span>
          </div>
        </section>
      );
    }

    if (activeSection === 'providers') {
      return (
        <ProviderChannelsPanel
          providers={providers}
          copy={text.provider}
          onSave={onSaveProvider}
          onProbe={onProbeProvider}
          onStatusChange={onProviderStatusChange}
        />
      );
    }

    if (activeSection === 'mcp') {
      return <McpDiagnostics copy={text.mcp} projects={projects} native={native} onProbe={onProbeMcp} />;
    }

    return (
      <section className={classes.sectionBody} aria-labelledby="shortcut-settings-title">
        <SectionHeading id="shortcut-settings-title" icon={<Keyboard24Regular aria-hidden="true" />} title={text.shortcuts.title} description={text.shortcuts.description} />
        <div className={classes.boundaryNote}>
          <ShieldLock20Regular aria-hidden="true" />
          <span>{text.shortcuts.verifiedOnly}</span>
        </div>
        <div className={classes.shortcutTable} role="table" aria-label={text.shortcuts.title}>
          <div className={classes.shortcutHeader} role="row">
            <span role="columnheader">{text.shortcuts.keysColumn}</span>
            <span role="columnheader">{text.shortcuts.actionColumn}</span>
          </div>
          {visibleShortcuts.map((shortcut) => (
            <div className={classes.shortcutRow} role="row" key={shortcut.id}>
              <span role="cell"><kbd className={classes.keys}>{shortcut.keys}</kbd></span>
              <span role="cell">{shortcut.label}</span>
            </div>
          ))}
        </div>
      </section>
    );
  })();

  return (
    <section className={`workspace-surface settings-panel ${classes.root}`} aria-labelledby="settings-title">
      <header className="surface-heading">
        <span className="surface-icon"><Settings24Regular aria-hidden="true" /></span>
        <div><h1 id="settings-title">{text.title}</h1><p>{text.description}</p></div>
      </header>

      <SettingsSections activeSection={activeSection} labels={text.sections} onSectionChange={setActiveSection}>
        {content}
      </SettingsSections>
    </section>
  );
}
