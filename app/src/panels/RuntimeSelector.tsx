import { Button, Field, Input, Select } from '@fluentui/react-components';
import { Settings20Regular } from '@fluentui/react-icons';
import { useEffect, useState } from 'react';
import { useI18n, type TranslationKey } from '../i18n';
import type { ProviderPreset, RuntimeId, RuntimeInfo } from '../types';

const labels: Record<RuntimeId, TranslationKey> = {
  'codex-cli': 'runtime.codexCli',
  'openai-compatible': 'runtime.openaiCompatible',
  hermes: 'runtime.hermes',
};

export interface ProviderRuntimeContext {
  providerId: string;
  endpoint: string;
  model: string;
  credential: string;
}

export interface ProviderSessionCredential {
  providerId: string;
  endpoint: string;
  model: string;
  credential: string;
}

export interface RuntimeSelectorProps {
  value: RuntimeId;
  runtimes: RuntimeInfo[];
  providers: ProviderPreset[];
  sessionCredentials?: readonly ProviderSessionCredential[];
  disabled: boolean;
  onChange: (runtime: RuntimeId) => void;
  onProviderContextChange?: (context: ProviderRuntimeContext) => void;
}

export function RuntimeSelector({ value, runtimes, providers, sessionCredentials = [], disabled, onChange, onProviderContextChange }: RuntimeSelectorProps) {
  const { t } = useI18n();
  const initialPreset = providers[0];
  const credentialFor = (preset: ProviderPreset | undefined) => sessionCredentials.find((entry) => (
    Boolean(preset)
      && entry.credential
      && entry.endpoint === preset!.baseUrl
      && entry.model === preset!.model
      && (!entry.providerId || entry.providerId === preset!.id)
  ))?.credential ?? '';
  const [provider, setProvider] = useState<ProviderRuntimeContext>({
    providerId: initialPreset?.id ?? '', endpoint: initialPreset?.baseUrl ?? '', model: initialPreset?.model ?? '', credential: credentialFor(initialPreset),
  });
  const [providerExpanded, setProviderExpanded] = useState(!initialPreset);

  useEffect(() => {
    setProvider((current) => current.credential ? { ...current, credential: '' } : current);
  }, [value]);

  useEffect(() => {
    setProvider((current) => {
      const selected = providers.find((item) => item.id === current.providerId) ?? providers[0];
      if (!selected) {
        return current.providerId || current.endpoint || current.model
          ? { providerId: '', endpoint: '', model: '', credential: '' }
          : current;
      }
      if (current.providerId === selected.id
        && current.endpoint === selected.baseUrl
        && current.model === selected.model) {
        const remembered = credentialFor(selected);
        return !current.credential && remembered ? { ...current, credential: remembered } : current;
      }
      return {
        providerId: selected.id,
        endpoint: selected.baseUrl,
        model: selected.model,
        credential: credentialFor(selected),
      };
    });
  }, [providers, sessionCredentials]);

  useEffect(() => {
    onProviderContextChange?.(provider);
  }, [onProviderContextChange, provider]);

  function updateProvider(patch: Partial<ProviderRuntimeContext>, clearCredential = false) {
    const next = { ...provider, ...patch, ...(clearCredential ? { credential: '' } : {}) };
    setProvider(next);
  }

  const selectedPreset = providers.find((item) => item.id === provider.providerId);

  return (
    <div className="runtime-selector">
      <Field label={t('runtime.label')}>
        <Select aria-label={t('runtime.label')} value={value} disabled={disabled} onChange={(event) => onChange(event.currentTarget.value as RuntimeId)}>
          {runtimes.map((runtime) => (
            <option key={runtime.id} value={runtime.id} disabled={runtime.status === 'unavailable'}>
              {t(labels[runtime.id])}{runtime.status === 'unavailable' ? ` - ${t('runtime.unavailable')}` : ''}
            </option>
          ))}
        </Select>
      </Field>
      {value === 'openai-compatible' && (
        providerExpanded ? <div className="provider-runtime-fields">
          <Button
            className="provider-runtime-toggle"
            appearance="subtle"
            size="small"
            icon={<Settings20Regular aria-hidden="true" />}
            aria-label={t('provider.hideConnection')}
            onClick={() => setProviderExpanded(false)}
          >{t('provider.hideConnection')}</Button>
          <Select
            aria-label={t('provider.preset')}
            value={provider.providerId}
            onChange={(event) => {
              const preset = providers.find((item) => item.id === event.currentTarget.value);
              updateProvider({ providerId: preset?.id ?? '', endpoint: preset?.baseUrl ?? '', model: preset?.model ?? '' }, true);
            }}
          >
            <option value="">{t('runtime.unavailable')}</option>
            {providers.map((preset) => <option key={preset.id} value={preset.id}>{preset.name}</option>)}
          </Select>
          <Input aria-label={t('provider.endpoint')} value={provider.endpoint} readOnly />
          <Input aria-label={t('provider.model')} placeholder={t('provider.model')} value={provider.model} onChange={(_, data) => updateProvider({ model: data.value }, true)} />
          <Input aria-label={t('provider.credential')} placeholder={t('provider.credential')} type="password" value={provider.credential} onChange={(_, data) => updateProvider({ credential: data.value })} />
        </div> : <div className="provider-runtime-summary">
          <span>{t('provider.connectionSummary', { name: selectedPreset?.name ?? t('runtime.unavailable'), model: provider.model || t('runtime.unavailable') })}</span>
          <Button
            appearance="subtle"
            size="small"
            icon={<Settings20Regular aria-hidden="true" />}
            aria-label={t('provider.editConnection')}
            onClick={() => setProviderExpanded(true)}
          />
        </div>
      )}
    </div>
  );
}
