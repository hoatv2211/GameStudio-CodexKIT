import { createContext, createElement, useCallback, useContext, useEffect, useMemo, useRef, useState, type PropsWithChildren } from 'react';
import { bridge as defaultBridge } from '../bridge';
import type { Locale, WorkspaceBridge, WorkspaceSettings } from '../types';
import { enUS, type TranslationCatalog, type TranslationKey } from './en-US';
import { viVN } from './vi-VN';

export { enUS } from './en-US';
export { viVN } from './vi-VN';
export type { EnglishCatalog, TranslationCatalog, TranslationKey } from './en-US';
export type { Locale } from '../types';

export const DEFAULT_LOCALE: Locale = 'en-US';
export const LOCALES: readonly Locale[] = ['en-US', 'vi-VN'];

const catalogs: Record<Locale, TranslationCatalog> = { 'en-US': enUS, 'vi-VN': viVN };

export function isLocale(value: unknown): value is Locale {
  return value === 'en-US' || value === 'vi-VN';
}

export function catalogKeys(locale: Locale = DEFAULT_LOCALE): TranslationKey[] {
  return Object.keys(catalogs[locale]) as TranslationKey[];
}

/** Throws early if a locale drifts from the canonical English key set. */
export function assertCatalogParity(): void {
  const english = new Set(Object.keys(enUS));
  const vietnamese = new Set(Object.keys(viVN));
  const missing = [...english].filter((key) => !vietnamese.has(key));
  const extra = [...vietnamese].filter((key) => !english.has(key));
  if (missing.length || extra.length) {
    throw new Error(`Locale catalog parity failed (missing: ${missing.join(', ') || 'none'}; extra: ${extra.join(', ') || 'none'})`);
  }
}

assertCatalogParity();

export type TranslationVars = Record<string, string | number | Date | null | undefined>;

function interpolate(template: string, vars: TranslationVars = {}): string {
  return template.replace(/\{([a-zA-Z0-9_.-]+)\}/g, (marker, name: string) => {
    const value = vars[name];
    if (value === undefined || value === null) {
      throw new Error(`Missing interpolation value: ${name}`);
    }
    return String(value);
  });
}

export function createTranslator(locale: Locale = DEFAULT_LOCALE) {
  return (key: TranslationKey, vars?: TranslationVars): string => {
    const template = catalogs[locale][key];
    if (template === undefined) {
      throw new Error(`Unknown translation key: ${String(key)}`);
    }
    return interpolate(template, vars);
  };
}

/** Translate with the current application locale, or an explicit locale for pure callers/tests. */
export function t(key: TranslationKey, vars?: TranslationVars, locale: Locale = DEFAULT_LOCALE): string {
  return createTranslator(locale)(key, vars);
}

export function formatCount(value: number, locale: Locale = DEFAULT_LOCALE): string {
  return new Intl.NumberFormat(locale).format(value);
}

export function formatDate(value: Date | string | number, locale: Locale = DEFAULT_LOCALE): string {
  const date = value instanceof Date ? value : new Date(value);
  if (Number.isNaN(date.getTime())) return createTranslator(locale)('common.unavailable');
  return new Intl.DateTimeFormat(locale, { dateStyle: 'medium' }).format(date);
}

export function formatRelativeTime(value: Date | string | number, locale: Locale = DEFAULT_LOCALE, now = Date.now()): string {
  const timestamp = value instanceof Date ? value.getTime() : new Date(value).getTime();
  if (!Number.isFinite(timestamp)) return createTranslator(locale)('common.unavailable');
  const seconds = Math.round((timestamp - now) / 1000);
  const abs = Math.abs(seconds);
  const unit: Intl.RelativeTimeFormatUnit = abs < 60 ? 'second' : abs < 3600 ? 'minute' : abs < 86400 ? 'hour' : 'day';
  const divisor = unit === 'second' ? 1 : unit === 'minute' ? 60 : unit === 'hour' ? 3600 : 86400;
  return new Intl.RelativeTimeFormat(locale, { numeric: 'auto' }).format(Math.round(seconds / divisor), unit);
}

export interface I18nContextValue {
  locale: Locale;
  settings: WorkspaceSettings;
  t: (key: TranslationKey, vars?: TranslationVars) => string;
  formatCount: (value: number) => string;
  formatDate: (value: Date | string | number) => string;
  formatRelativeTime: (value: Date | string | number, now?: number) => string;
  setLocale: (locale: Locale) => Promise<void>;
  updateSettings: (settings: WorkspaceSettings) => Promise<void>;
}

const I18nContext = createContext<I18nContextValue | null>(null);

const defaultSettings: WorkspaceSettings = {
  locale: DEFAULT_LOCALE,
  safetyMode: 'governed_developer',
  defaultRuntime: 'codex-cli',
};

export interface I18nProviderProps {
  bridge?: Pick<WorkspaceBridge, 'loadWorkspace' | 'updateSettings'>;
  initialLocale?: Locale;
}

function safeSettings(value: WorkspaceSettings | undefined, fallback: WorkspaceSettings): WorkspaceSettings {
  return {
    locale: isLocale(value?.locale) ? value.locale : fallback.locale,
    safetyMode: value?.safetyMode === 'governed_developer' ? value.safetyMode : fallback.safetyMode,
    defaultRuntime: value?.defaultRuntime === 'codex-cli'
      || value?.defaultRuntime === 'openai-compatible'
      || value?.defaultRuntime === 'hermes'
      ? value.defaultRuntime
      : fallback.defaultRuntime,
  };
}

/**
 * Provides locale-aware copy and persists locale changes through the typed bridge.
 * No browser storage is used, which keeps native and preview behavior consistent.
 */
export function I18nProvider({ children, bridge = defaultBridge, initialLocale = DEFAULT_LOCALE }: PropsWithChildren<I18nProviderProps>) {
  const initialSettings = { ...defaultSettings, locale: initialLocale };
  const [settings, setSettingsState] = useState<WorkspaceSettings>(initialSettings);
  const settingsRef = useRef<WorkspaceSettings>(initialSettings);
  const committedRef = useRef<WorkspaceSettings>(initialSettings);
  const generationRef = useRef(0);
  const hydrationEpochRef = useRef(0);
  const mountedRef = useRef(true);
  const hydrationRef = useRef<Promise<WorkspaceSettings>>(Promise.resolve(initialSettings));
  const writeTailRef = useRef<Promise<void>>(Promise.resolve());

  const showSettings = useCallback((next: WorkspaceSettings) => {
    settingsRef.current = next;
    if (mountedRef.current) setSettingsState(next);
  }, []);

  useEffect(() => {
    mountedRef.current = true;
    let mounted = true;
    const hydrationGeneration = ++generationRef.current;
    const hydrationEpoch = ++hydrationEpochRef.current;
    const hydration = bridge.loadWorkspace()
      .then((workspace): WorkspaceSettings => {
        if (!mounted || hydrationEpochRef.current !== hydrationEpoch) return committedRef.current;
        const hydrated = safeSettings(workspace.settings, initialSettings);
        committedRef.current = hydrated;
        if (generationRef.current === hydrationGeneration) showSettings(hydrated);
        return hydrated;
      })
      .catch(() => committedRef.current);
    hydrationRef.current = hydration;
    return () => {
      mounted = false;
      mountedRef.current = false;
    };
  }, [bridge, initialLocale, showSettings]);

  const persistPatch = useCallback((patch: Partial<WorkspaceSettings>): Promise<void> => {
    const generation = ++generationRef.current;
    showSettings(safeSettings({ ...settingsRef.current, ...patch }, settingsRef.current));

    const operation = writeTailRef.current.then(async () => {
      await hydrationRef.current;
      const candidate = safeSettings({ ...committedRef.current, ...patch }, committedRef.current);
      if (generation === generationRef.current) showSettings(candidate);
      try {
        const persisted = safeSettings(await bridge.updateSettings(candidate), candidate);
        committedRef.current = persisted;
        if (generation === generationRef.current) showSettings(persisted);
      } catch (error) {
        if (generation === generationRef.current) showSettings(committedRef.current);
        throw error;
      }
    });
    writeTailRef.current = operation.then(() => undefined, () => undefined);
    return operation;
  }, [bridge, showSettings]);

  const setLocale = useCallback(async (next: Locale) => {
    await persistPatch({ locale: next });
  }, [persistPatch]);

  const updateSettings = useCallback(async (next: WorkspaceSettings) => {
    await persistPatch(next);
  }, [persistPatch]);

  const locale = settings.locale;

  const value = useMemo<I18nContextValue>(() => ({
    locale,
    settings,
    t: (key, vars) => createTranslator(locale)(key, vars),
    formatCount: (count) => formatCount(count, locale),
    formatDate: (valueToFormat) => formatDate(valueToFormat, locale),
    formatRelativeTime: (valueToFormat, now) => formatRelativeTime(valueToFormat, locale, now),
    setLocale,
    updateSettings,
  }), [locale, setLocale, settings, updateSettings]);

  return createElement(I18nContext.Provider, { value }, children);
}

export function useI18n(): I18nContextValue {
  const value = useContext(I18nContext);
  if (!value) throw new Error('useI18n must be used inside I18nProvider');
  return value;
}

export function getCatalog(locale: Locale): TranslationCatalog {
  return catalogs[locale];
}
