import { useEffect, useRef, useState, type FormEvent } from 'react';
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
  Save20Regular,
  ShieldLock20Regular,
} from '@fluentui/react-icons';
import type {
  ConnectionStatus,
  ProviderPreset,
  ProviderProbeRequest,
  SafeResult,
} from '../types';

const NEW_PRESET_ID = '__new__';

export interface ProviderChannelsCopy {
  title: string;
  description: string;
  savedPreset: string;
  newPreset: string;
  name: string;
  baseUrl: string;
  baseUrlHint: string;
  model: string;
  protocol: string;
  protocolName: string;
  credential: string;
  credentialHint: string;
  transientTitle: string;
  transientDescription: string;
  save: string;
  probe: string;
  cancelProbe: string;
  saved: string;
  saveFailed: string;
  probeFailed: string;
  unconfigured: string;
  unverified: string;
  connected: string;
  limited: string;
  failed: string;
  capabilitiesObserved: (count: number) => string;
}

export const DEFAULT_PROVIDER_CHANNELS_COPY: ProviderChannelsCopy = {
  title: 'Provider channels',
  description: 'Store reusable endpoint metadata while keeping credentials in this view only.',
  savedPreset: 'Saved preset',
  newPreset: 'New channel',
  name: 'Channel name',
  baseUrl: 'Base URL',
  baseUrlHint: 'Use HTTPS, or localhost/explicit loopback HTTP for a local gateway.',
  model: 'Model',
  protocol: 'Protocol',
  protocolName: 'OpenAI-compatible',
  credential: 'Session credential',
  credentialHint: 'Transient password field. It is never included in saved metadata.',
  transientTitle: 'Credential stays transient',
  transientDescription: 'Changing the endpoint, model, or preset clears it immediately.',
  save: 'Save channel',
  probe: 'Probe provider',
  cancelProbe: 'Cancel probe',
  saved: 'Saved. Probe required.',
  saveFailed: 'Channel could not be saved.',
  probeFailed: 'Provider probe failed.',
  unconfigured: 'Not configured',
  unverified: 'Not probed',
  connected: 'Connected',
  limited: 'Limited',
  failed: 'Failed',
  capabilitiesObserved: (count) => `${count} ${count === 1 ? 'capability' : 'capabilities'} observed`,
};

export interface ProviderChannelsPanelProps {
  providers?: readonly ProviderPreset[];
  copy?: Partial<ProviderChannelsCopy>;
  onSave?: (input: Omit<ProviderPreset, 'id' | 'updatedAt'>) => Promise<ProviderPreset | void>;
  onProbe?: (request: ProviderProbeRequest) => Promise<SafeResult>;
  onStatusChange?: (status: ConnectionStatus) => void;
}

const useStyles = makeStyles({
  root: {
    display: 'grid',
    gap: tokens.spacingVerticalXL,
    padding: tokens.spacingVerticalXXL,
  },
  heading: {
    display: 'grid',
    gap: tokens.spacingVerticalXS,
  },
  title: {
    margin: 0,
    fontSize: tokens.fontSizeBase500,
    lineHeight: tokens.lineHeightBase500,
  },
  description: {
    margin: 0,
    color: tokens.colorNeutralForeground3,
    maxWidth: '68ch',
  },
  layout: {
    display: 'grid',
    gridTemplateColumns: 'minmax(0, 1.45fr) minmax(240px, 0.8fr)',
    gap: tokens.spacingHorizontalXXL,
    alignItems: 'start',
    '@media (max-width: 900px)': {
      gridTemplateColumns: 'minmax(0, 1fr)',
    },
  },
  form: {
    display: 'grid',
    gap: tokens.spacingVerticalL,
  },
  fieldPair: {
    display: 'grid',
    gridTemplateColumns: 'minmax(0, 1fr) minmax(160px, 0.45fr)',
    gap: tokens.spacingHorizontalL,
    '@media (max-width: 640px)': {
      gridTemplateColumns: 'minmax(0, 1fr)',
    },
  },
  actions: {
    display: 'flex',
    flexWrap: 'wrap',
    gap: tokens.spacingHorizontalS,
    paddingTop: tokens.spacingVerticalS,
  },
  aside: {
    display: 'grid',
    gap: tokens.spacingVerticalL,
  },
  securityNote: {
    display: 'grid',
    gridTemplateColumns: 'auto minmax(0, 1fr)',
    gap: tokens.spacingHorizontalM,
    padding: tokens.spacingVerticalL,
    borderRadius: tokens.borderRadiusLarge,
    border: `1px solid ${tokens.colorBrandStroke2}`,
    backgroundColor: tokens.colorBrandBackground2,
    color: tokens.colorNeutralForeground1,
  },
  securityCopy: {
    display: 'grid',
    gap: tokens.spacingVerticalXXS,
  },
  muted: {
    color: tokens.colorNeutralForeground3,
  },
  statusCard: {
    display: 'grid',
    gap: tokens.spacingVerticalS,
    padding: tokens.spacingVerticalL,
    borderRadius: tokens.borderRadiusLarge,
    border: `1px solid ${tokens.colorNeutralStroke2}`,
    backgroundColor: tokens.colorNeutralBackground2,
  },
});

function initialProvider(providers: readonly ProviderPreset[]) {
  return providers[0];
}

interface ProviderBaseline {
  selectedPresetId: string;
  name: string;
  baseUrl: string;
  model: string;
}

function baselineFromProvider(provider?: ProviderPreset): ProviderBaseline {
  return provider
    ? {
        selectedPresetId: provider.id,
        name: provider.name,
        baseUrl: provider.baseUrl,
        model: provider.model,
      }
    : {
        selectedPresetId: NEW_PRESET_ID,
        name: '',
        baseUrl: '',
        model: '',
      };
}

function baselinesMatch(left: ProviderBaseline, right: ProviderBaseline) {
  return left.selectedPresetId === right.selectedPresetId
    && left.name === right.name
    && left.baseUrl === right.baseUrl
    && left.model === right.model;
}

export function ProviderChannelsPanel({
  providers = [],
  copy,
  onSave,
  onProbe,
  onStatusChange,
}: ProviderChannelsPanelProps) {
  const classes = useStyles();
  const text = { ...DEFAULT_PROVIDER_CHANNELS_COPY, ...copy };
  const initial = initialProvider(providers);
  const [selectedPresetId, setSelectedPresetId] = useState(initial?.id ?? NEW_PRESET_ID);
  const [name, setName] = useState(initial?.name ?? '');
  const [baseUrl, setBaseUrl] = useState(initial?.baseUrl ?? '');
  const [model, setModel] = useState(initial?.model ?? '');
  const [credential, setCredential] = useState('');
  const [status, setStatus] = useState<ConnectionStatus>(initial ? 'unverified' : 'unconfigured');
  const [capabilityCount, setCapabilityCount] = useState(0);
  const [pending, setPending] = useState<'save' | 'probe' | null>(null);
  const [feedback, setFeedback] = useState<{ intent: 'success' | 'error'; message: string } | null>(null);
  const probeGeneration = useRef(0);
  const baselineRef = useRef<ProviderBaseline>(baselineFromProvider(initial));

  useEffect(() => () => { probeGeneration.current += 1; }, []);

  useEffect(() => {
    const baseline = baselineRef.current;
    if (selectedPresetId === NEW_PRESET_ID) {
      const matchingProvider = providers.find((provider) => (
        baseline.selectedPresetId === NEW_PRESET_ID
        && baseline.name === provider.name
        && baseline.baseUrl === provider.baseUrl
        && baseline.model === provider.model
      ));
      if (matchingProvider) {
        applyPersistedBaseline(baselineFromProvider(matchingProvider), false);
        return;
      }

      const untouched = baselinesMatch(baseline, {
        selectedPresetId,
        name,
        baseUrl,
        model,
      }) && credential === '';
      if (untouched && providers[0]) applyPersistedBaseline(baselineFromProvider(providers[0]), true);
      return;
    }

    const persisted = providers.find((provider) => provider.id === selectedPresetId);
    if (!persisted) {
      applyPersistedBaseline(baselineFromProvider(providers[0]), true);
      return;
    }

    const nextBaseline = baselineFromProvider(persisted);
    if (baselinesMatch(baseline, nextBaseline)) return;
    const configurationChanged = baseline.selectedPresetId !== nextBaseline.selectedPresetId
      || baseline.baseUrl !== nextBaseline.baseUrl
      || baseline.model !== nextBaseline.model;
    applyPersistedBaseline(nextBaseline, configurationChanged);
  }, [providers]);

  function publishStatus(nextStatus: ConnectionStatus) {
    setStatus(nextStatus);
    onStatusChange?.(nextStatus);
  }

  function invalidateProbe(configured: boolean) {
    probeGeneration.current += 1;
    setPending((current) => current === 'probe' ? null : current);
    setCapabilityCount(0);
    setFeedback(null);
    publishStatus(configured ? 'unverified' : 'unconfigured');
  }

  function applyPersistedBaseline(next: ProviderBaseline, clearCredential: boolean) {
    baselineRef.current = next;
    setSelectedPresetId(next.selectedPresetId);
    setName(next.name);
    setBaseUrl(next.baseUrl);
    setModel(next.model);
    if (clearCredential) setCredential('');
    invalidateProbe(Boolean(next.baseUrl.trim() && next.model.trim()));
  }

  function changeEndpoint(value: string) {
    setBaseUrl(value);
    setCredential('');
    invalidateProbe(Boolean(value.trim() && model.trim()));
  }

  function changeModel(value: string) {
    setModel(value);
    setCredential('');
    invalidateProbe(Boolean(baseUrl.trim() && value.trim()));
  }

  function changePreset(presetId: string) {
    const preset = providers.find((candidate) => candidate.id === presetId);
    applyPersistedBaseline(baselineFromProvider(preset), true);
  }

  async function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!onSave) return;
    setPending('save');
    setFeedback(null);
    const submitted = {
      name: name.trim(),
      baseUrl: baseUrl.trim(),
      model: model.trim(),
      protocol: 'openai-compatible' as const,
    };
    try {
      const saved = await onSave(submitted);
      const nextBaseline = saved
        ? baselineFromProvider(saved)
        : {
            selectedPresetId,
            name: submitted.name,
            baseUrl: submitted.baseUrl,
            model: submitted.model,
          };
      const configurationChanged = baseUrl.trim() !== nextBaseline.baseUrl
        || model.trim() !== nextBaseline.model;
      baselineRef.current = nextBaseline;
      setSelectedPresetId(nextBaseline.selectedPresetId);
      setName(nextBaseline.name);
      setBaseUrl(nextBaseline.baseUrl);
      setModel(nextBaseline.model);
      if (configurationChanged) setCredential('');
      probeGeneration.current += 1;
      publishStatus('unverified');
      setCapabilityCount(0);
      setFeedback({ intent: 'success', message: text.saved });
    } catch {
      const baseline = baselineRef.current;
      const configurationChanged = selectedPresetId !== baseline.selectedPresetId
        || baseUrl.trim() !== baseline.baseUrl
        || model.trim() !== baseline.model;
      applyPersistedBaseline(baseline, configurationChanged);
      setFeedback({ intent: 'error', message: text.saveFailed });
    } finally {
      setPending(null);
    }
  }

  async function probe() {
    if (!onProbe) return;
    const generation = ++probeGeneration.current;
    setPending('probe');
    setFeedback(null);
    try {
      const result = await onProbe({
        baseUrl: baseUrl.trim(),
        model: model.trim(),
        credential: credential || undefined,
      });
      if (probeGeneration.current !== generation) return;
      publishStatus(result.status);
      setCapabilityCount(Math.min(result.capabilities.length, 64));
    } catch {
      if (probeGeneration.current !== generation) return;
      publishStatus('failed');
      setCapabilityCount(0);
      setFeedback({ intent: 'error', message: text.probeFailed });
    } finally {
      if (probeGeneration.current === generation) setPending(null);
    }
  }

  function cancelProbe() {
    probeGeneration.current += 1;
    setPending(null);
    setCapabilityCount(0);
    publishStatus(baseUrl.trim() && model.trim() ? 'unverified' : 'unconfigured');
  }

  const statusLabel: Record<ConnectionStatus, string> = {
    unconfigured: text.unconfigured,
    unverified: text.unverified,
    connected: text.connected,
    limited: text.limited,
    failed: text.failed,
  };
  const statusColor = status === 'connected' ? 'success'
    : status === 'failed' ? 'danger'
      : status === 'limited' ? 'warning'
        : 'informative';
  const configured = Boolean(baseUrl.trim() && model.trim());
  const formReady = Boolean(name.trim() && configured);
  const savePending = pending === 'save';

  return (
    <section className={classes.root} aria-labelledby="provider-channels-title">
      <header className={classes.heading}>
        <h2 className={classes.title} id="provider-channels-title">{text.title}</h2>
        <p className={classes.description}>{text.description}</p>
      </header>

      <div className={classes.layout}>
        <form className={classes.form} onSubmit={save}>
          <Field label={text.savedPreset}>
            <Select value={selectedPresetId} disabled={savePending} onChange={(_, data) => changePreset(data.value)}>
              <option value={NEW_PRESET_ID}>{text.newPreset}</option>
              {selectedPresetId !== NEW_PRESET_ID && !providers.some((provider) => provider.id === selectedPresetId) && (
                <option value={selectedPresetId}>{baselineRef.current.name}</option>
              )}
              {providers.map((provider) => (
                <option key={provider.id} value={provider.id}>{provider.name}</option>
              ))}
            </Select>
          </Field>

          <Field label={text.name} required>
            <Input value={name} disabled={savePending} onChange={(_, data) => { setName(data.value); setFeedback(null); }} required />
          </Field>

          <Field label={text.baseUrl} hint={text.baseUrlHint} required>
            <Input value={baseUrl} disabled={savePending} onChange={(_, data) => changeEndpoint(data.value)} required />
          </Field>

          <div className={classes.fieldPair}>
            <Field label={text.model} required>
              <Input value={model} disabled={savePending} onChange={(_, data) => changeModel(data.value)} required />
            </Field>
            <Field label={text.protocol}>
              <Select value="openai-compatible" disabled>
                <option value="openai-compatible">{text.protocolName}</option>
              </Select>
            </Field>
          </div>

          <Field label={text.credential} hint={text.credentialHint}>
            <Input
              type="password"
              value={credential}
              disabled={savePending}
              autoComplete="off"
              onChange={(_, data) => {
                setCredential(data.value);
                invalidateProbe(configured);
              }}
            />
          </Field>

          <div className={classes.actions}>
            <Button
              type="submit"
              icon={pending === 'save' ? <Spinner size="tiny" /> : <Save20Regular />}
              disabled={!onSave || pending !== null || !formReady}
            >
              {text.save}
            </Button>
            <Button
              type="button"
              appearance="primary"
              icon={pending === 'probe' ? <Spinner size="tiny" /> : <ArrowSync24Regular />}
              disabled={!onProbe || (pending !== null && pending !== 'probe') || !configured}
              onClick={pending === 'probe' ? cancelProbe : probe}
            >
              {pending === 'probe' ? text.cancelProbe : text.probe}
            </Button>
          </div>

          {feedback && (
            <MessageBar intent={feedback.intent} role={feedback.intent === 'error' ? 'alert' : 'status'}>
              <MessageBarBody>{feedback.message}</MessageBarBody>
            </MessageBar>
          )}
        </form>

        <aside className={classes.aside} aria-label={text.transientTitle}>
          <div className={classes.securityNote}>
            <ShieldLock20Regular aria-hidden="true" />
            <span className={classes.securityCopy}>
              <strong>{text.transientTitle}</strong>
              <span className={classes.muted}>{text.transientDescription}</span>
            </span>
          </div>
          <div className={classes.statusCard} aria-live="polite">
            <Badge appearance="outline" color={statusColor}>{statusLabel[status]}</Badge>
            {capabilityCount > 0 && <span className={classes.muted}>{text.capabilitiesObserved(capabilityCount)}</span>}
          </div>
        </aside>
      </div>
    </section>
  );
}
