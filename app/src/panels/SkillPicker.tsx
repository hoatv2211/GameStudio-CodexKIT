import { useEffect, useId, useMemo, useRef, useState } from 'react';
import {
  Badge,
  Button,
  Checkbox,
  Dialog,
  DialogActions,
  DialogBody,
  DialogContent,
  DialogSurface,
  DialogTitle,
  Input,
  MessageBar,
  MessageBarBody,
  Spinner,
} from '@fluentui/react-components';
import { Search20Regular } from '@fluentui/react-icons';
import { useI18n, type TranslationKey } from '../i18n';
import type { SkillCatalogEntry, SkillMaturity, SkillRisk } from '../types';

export const MAX_SELECTED_SKILLS = 8;

const riskLabels: Record<SkillRisk, TranslationKey> = {
  'read-only': 'skill.risk.readOnly',
  low: 'skill.risk.low',
  medium: 'skill.risk.medium',
  high: 'skill.risk.high',
};

const maturityLabels: Record<SkillMaturity, TranslationKey> = {
  draft: 'skill.maturity.draft',
  experimental: 'skill.maturity.experimental',
  beta: 'skill.maturity.beta',
  stable: 'skill.maturity.stable',
  release: 'skill.maturity.release',
};

export interface SkillPickerProps {
  open: boolean;
  selectedIds: string[];
  loadSkills: () => Promise<SkillCatalogEntry[]>;
  onOpenChange: (open: boolean) => void;
  onSelectedIdsChange: (ids: string[]) => void;
  onCatalogChange: (catalog: SkillCatalogEntry[]) => void;
}

export function SkillPicker({ open, selectedIds, loadSkills, onOpenChange, onSelectedIdsChange, onCatalogChange }: SkillPickerProps) {
  const { locale, t } = useI18n();
  const [catalog, setCatalog] = useState<SkillCatalogEntry[] | null>(null);
  const [status, setStatus] = useState<'idle' | 'loading' | 'ready' | 'error'>('idle');
  const [query, setQuery] = useState('');
  const [selectedOnly, setSelectedOnly] = useState(false);
  const searchId = useId();
  const countsId = useId();
  const searchRef = useRef<HTMLInputElement>(null);
  const requestGeneration = useRef(0);

  async function refresh() {
    const generation = ++requestGeneration.current;
    setStatus('loading');
    try {
      const next = await loadSkills();
      if (generation !== requestGeneration.current) return;
      setCatalog(next);
      onCatalogChange(next);
      setStatus('ready');
    } catch {
      if (generation !== requestGeneration.current) return;
      setCatalog(null);
      setStatus('error');
    }
  }

  useEffect(() => {
    if (open && status === 'idle') void refresh();
  }, [open, status]);

  const visibleSkills = useMemo(() => {
    const normalized = query.trim().toLocaleLowerCase(locale);
    return (catalog ?? []).filter((entry) => {
      if (selectedOnly && !selectedIds.includes(entry.id)) return false;
      if (!normalized) return true;
      const localized = entry.localeText[locale] ?? { name: entry.name, description: entry.description };
      return [entry.id, localized.name, localized.description, entry.risk, entry.maturity]
        .some((value) => value.toLocaleLowerCase(locale).includes(normalized));
    });
  }, [catalog, locale, query, selectedOnly, selectedIds]);

  // Picker-local bilingual copy keeps this bounded slice out of shared translations.
  const emptyCatalog = locale === 'vi-VN'
    ? 'Danh mục chưa có kỹ năng nào.' : 'No skills are available in the catalog.';
  const clearSearch = locale === 'vi-VN' ? 'Xóa tìm kiếm' : 'Clear search';
  const resultsCount = locale === 'vi-VN'
    ? `Hiển thị ${visibleSkills.length} / ${catalog?.length ?? 0} kỹ năng.`
    : `${visibleSkills.length} of ${catalog?.length ?? 0} skills shown.`;

  function resetSearch() {
    setQuery('');
    searchRef.current?.focus();
  }

  function toggle(id: string, checked: boolean) {
    if (!checked) {
      onSelectedIdsChange(selectedIds.filter((selectedId) => selectedId !== id));
      return;
    }
    if (selectedIds.includes(id) || selectedIds.length >= MAX_SELECTED_SKILLS) return;
    onSelectedIdsChange([...selectedIds, id]);
  }

  return (
    <Dialog open={open} onOpenChange={(_, data) => onOpenChange(data.open)}>
      <DialogSurface className="skill-picker-surface">
        <DialogBody>
          <DialogTitle>{t('skill.title')}</DialogTitle>
          <DialogContent className="skill-picker-content">
            <div className="skill-picker-toolbar">
              <label htmlFor={searchId}>{t('skill.search')}</label>
              <Input
                id={searchId}
                ref={searchRef}
                aria-describedby={countsId}
                type="search"
                contentBefore={<Search20Regular aria-hidden="true" />}
                aria-label={t('skill.search')}
                placeholder={t('skill.search')}
                value={query}
                onChange={(_, data) => setQuery(data.value)}
              />
              {query !== '' && <Button onClick={resetSearch}>{clearSearch}</Button>}
              <Checkbox
                label={t('skill.selected')}
                checked={selectedOnly}
                onChange={(_, data) => setSelectedOnly(data.checked === true)}
              />
              <span id={countsId} role="status" aria-live="polite" aria-atomic="true">
                {status === 'ready' && `${resultsCount} `}
                <span>{t('skill.selectedCount', { selected: selectedIds.length, maximum: MAX_SELECTED_SKILLS })}</span>
              </span>
            </div>
            {status === 'loading' && <div className="skill-picker-state"><Spinner label={t('skill.loading')} /></div>}
            {status === 'error' && (
              <div className="skill-picker-state">
                <MessageBar intent="error" role="alert"><MessageBarBody>{t('skill.loadError')}</MessageBarBody></MessageBar>
                <Button onClick={() => void refresh()}>{t('action.retry')}</Button>
              </div>
            )}
            {status === 'ready' && visibleSkills.length === 0 && (
              <div className="skill-picker-state">
                <p>{catalog?.length === 0 ? emptyCatalog : t('skill.empty')}</p>
                {catalog?.length === 0 ? (
                  <Button onClick={() => void refresh()}>{t('action.refresh')}</Button>
                ) : selectedOnly && (
                  <Button onClick={() => { setSelectedOnly(false); resetSearch(); }}>
                    {t('expertRoles.clearFilters')}
                  </Button>
                )}
              </div>
            )}
            {status === 'ready' && visibleSkills.length > 0 && (
              <div className="skill-picker-list">
                {visibleSkills.map((entry) => {
                  const localized = entry.localeText[locale] ?? { name: entry.name, description: entry.description };
                  const selected = selectedIds.includes(entry.id);
                  return (
                    <article className="skill-picker-item" key={entry.id}>
                      <Checkbox
                        checked={selected}
                        disabled={!selected && selectedIds.length >= MAX_SELECTED_SKILLS}
                        aria-label={localized.name}
                        onChange={(_, data) => toggle(entry.id, data.checked === true)}
                      />
                      <div className="skill-picker-copy">
                        <strong>{localized.name}</strong>
                        <p>{localized.description}</p>
                        <code>{entry.id}</code>
                      </div>
                      <div className="skill-picker-badges">
                        <Badge appearance="outline" color={entry.risk === 'high' ? 'danger' : 'informative'}>{t(riskLabels[entry.risk])}</Badge>
                        <Badge appearance="outline">{t(maturityLabels[entry.maturity])}</Badge>
                      </div>
                    </article>
                  );
                })}
              </div>
            )}
          </DialogContent>
          <DialogActions>
            <Button appearance="primary" onClick={() => onOpenChange(false)}>{t('action.close')}</Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}
