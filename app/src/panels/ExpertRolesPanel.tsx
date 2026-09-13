import { useMemo, useState, type ReactNode } from 'react';
import {
  Badge,
  Button,
  Field,
  Input,
  MessageBar,
  MessageBarBody,
  Select,
} from '@fluentui/react-components';
import {
  ArrowRight20Regular,
  CheckmarkCircle20Regular,
  Code20Regular,
  DocumentText20Regular,
  PeopleTeam20Regular,
  PeopleTeam24Regular,
  Search20Regular,
  ShieldLock20Regular,
  Wrench20Regular,
} from '@fluentui/react-icons';
import type { Locale } from '../types';

export type ExpertRoleKind = 'core' | 'specialist';
export type ExpertRoleSandboxMode = 'read-only' | 'workspace-write';
export type ExpertRoleReasoningEffort = 'low' | 'medium' | 'high' | 'xhigh' | 'max' | 'ultra';
export type ExpertRolesStatus = 'loading' | 'ready' | 'error';
export type ExpertRoleAvailability =
  | { status: 'available' }
  | { status: 'unavailable'; reason?: string };

export const MAX_INDEXED_EXPERT_ROLES = 256;
export const MAX_RENDERED_EXPERT_ROLES = 48;
export const MAX_ROLE_METADATA_ITEMS = 24;
const MAX_ROLE_TEXT_LENGTH = 512;
const MAX_FILTER_OPTIONS = 64;

/**
 * A renderer-safe projection of one registry agent role.
 *
 * The panel intentionally accepts a projection instead of reading registry
 * files. This keeps the renderer independent from the backend and lets the
 * host decide which role metadata is safe to expose.
 */
export interface ExpertRoleLocaleText {
  name?: string;
  description?: string;
  discipline?: string;
  availabilityReason?: string;
}

export interface ExpertRole {
  id: string;
  name: string;
  description: string;
  kind?: ExpertRoleKind;
  sandboxMode?: ExpertRoleSandboxMode;
  reasoningEffort?: ExpertRoleReasoningEffort;
  discipline?: string;
  domainTags: string[];
  supportedEngines: string[];
  availability: ExpertRoleAvailability;
  requiredSkills?: string[];
  ownedScopePatterns?: string[];
  readScopePatterns?: string[];
  forbiddenActions?: string[];
  validationCommands?: string[];
  localeText?: Partial<Record<Locale, ExpertRoleLocaleText>>;
}

export interface ExpertRolesLabels {
  title: string;
  description: string;
  searchLabel: string;
  searchPlaceholder: string;
  domainFilterLabel: string;
  engineFilterLabel: string;
  allDomains: string;
  allEngines: string;
  resultSummary: (visibleCount: number, totalCount: number) => string;
  renderLimitSummary: (renderedCount: number, matchingCount: number) => string;
  catalogLimitSummary: (indexedCount: number, totalCount: number) => string;
  listLabel: string;
  loading: string;
  error: string;
  retry: string;
  emptyTitle: string;
  emptyDescription: string;
  noMatchTitle: string;
  noMatchDescription: string;
  clearFilters: string;
  detailEmptyTitle: string;
  detailEmptyDescription: string;
  compose: string;
  openDefinition: string;
  selectRole: (name: string) => string;
  composeRole: (name: string) => string;
  openRole: (name: string) => string;
  kind: string;
  sandboxMode: string;
  reasoningEffort: string;
  discipline: string;
  availability: string;
  available: string;
  unavailable: string;
  unavailableReason: string;
  domainTags: string;
  supportedEngines: string;
  requiredSkills: string;
  ownedScope: string;
  readScope: string;
  forbiddenActions: string;
  validationCommands: string;
  noDetails: string;
  readOnly: string;
  workspaceWrite: string;
  core: string;
  specialist: string;
  low: string;
  medium: string;
  high: string;
  xhigh: string;
  max: string;
  ultra: string;
}

/** English defaults keep the panel usable before a host wires its locale catalog. */
export const DEFAULT_EXPERT_ROLES_LABELS: ExpertRolesLabels = {
  title: 'Expert Roles',
  description: 'Choose a bounded specialist for the next studio task.',
  searchLabel: 'Search expert roles',
  searchPlaceholder: 'Search by role, discipline or skill',
  domainFilterLabel: 'Filter by domain',
  engineFilterLabel: 'Filter by engine',
  allDomains: 'All domains',
  allEngines: 'All engines',
  resultSummary: (visibleCount, totalCount) => `${visibleCount} of ${totalCount} roles`,
  renderLimitSummary: (renderedCount, matchingCount) => `Showing first ${renderedCount} of ${matchingCount} matching roles.`,
  catalogLimitSummary: (indexedCount, totalCount) => `Searching first ${indexedCount} of ${totalCount} roles.`,
  listLabel: 'Expert role catalog',
  loading: 'Loading expert roles',
  error: 'The expert role catalog could not be loaded.',
  retry: 'Retry',
  emptyTitle: 'No expert roles available',
  emptyDescription: 'The role catalog is empty. Refresh when a catalog is available.',
  noMatchTitle: 'No roles match your filters',
  noMatchDescription: 'Try a different phrase or clear the filters.',
  clearFilters: 'Clear filters',
  detailEmptyTitle: 'Select an expert role',
  detailEmptyDescription: 'Choose a role to review its scope and safety boundaries.',
  compose: 'Use this role',
  openDefinition: 'Open definition',
  selectRole: (name) => `Select ${name}`,
  composeRole: (name) => `Use ${name}`,
  openRole: (name) => `Open ${name} definition`,
  kind: 'Type',
  sandboxMode: 'Sandbox mode',
  reasoningEffort: 'Reasoning effort',
  discipline: 'Discipline',
  availability: 'Availability',
  available: 'Available',
  unavailable: 'Unavailable',
  unavailableReason: 'Unavailable reason',
  domainTags: 'Domains',
  supportedEngines: 'Supported engines',
  requiredSkills: 'Required skills',
  ownedScope: 'Owned scope',
  readScope: 'Read scope',
  forbiddenActions: 'Forbidden actions',
  validationCommands: 'Validation commands',
  noDetails: 'Not specified',
  readOnly: 'Read-only',
  workspaceWrite: 'Workspace write',
  core: 'Core',
  specialist: 'Specialist',
  low: 'Low',
  medium: 'Medium',
  high: 'High',
  xhigh: 'Very high',
  max: 'Maximum',
  ultra: 'Ultra',
};

export const VI_EXPERT_ROLES_LABELS: ExpertRolesLabels = {
  title: 'Vai trò chuyên gia',
  description: 'Chọn chuyên gia có phạm vi rõ ràng cho tác vụ tiếp theo.',
  searchLabel: 'Tìm vai trò chuyên gia',
  searchPlaceholder: 'Tìm theo vai trò, lĩnh vực hoặc kỹ năng',
  domainFilterLabel: 'Lọc theo lĩnh vực',
  engineFilterLabel: 'Lọc theo engine',
  allDomains: 'Tất cả lĩnh vực',
  allEngines: 'Tất cả engine',
  resultSummary: (visibleCount, totalCount) => `${visibleCount}/${totalCount} vai trò`,
  renderLimitSummary: (renderedCount, matchingCount) => `Hiển thị ${renderedCount}/${matchingCount} vai trò phù hợp đầu tiên.`,
  catalogLimitSummary: (indexedCount, totalCount) => `Tìm trong ${indexedCount}/${totalCount} vai trò đầu tiên.`,
  listLabel: 'Danh mục vai trò chuyên gia',
  loading: 'Đang tải vai trò chuyên gia',
  error: 'Không thể tải danh mục vai trò chuyên gia.',
  retry: 'Thử lại',
  emptyTitle: 'Chưa có vai trò chuyên gia',
  emptyDescription: 'Danh mục đang trống. Hãy tải lại khi có dữ liệu.',
  noMatchTitle: 'Không có vai trò phù hợp',
  noMatchDescription: 'Thử từ khóa khác hoặc xóa bộ lọc.',
  clearFilters: 'Xóa bộ lọc',
  detailEmptyTitle: 'Chọn một vai trò chuyên gia',
  detailEmptyDescription: 'Chọn vai trò để xem phạm vi và giới hạn an toàn.',
  compose: 'Dùng vai trò này',
  openDefinition: 'Mở định nghĩa',
  selectRole: (name) => `Chọn ${name}`,
  composeRole: (name) => `Dùng ${name}`,
  openRole: (name) => `Mở định nghĩa ${name}`,
  kind: 'Loại',
  sandboxMode: 'Chế độ sandbox',
  reasoningEffort: 'Mức suy luận',
  discipline: 'Chuyên môn',
  availability: 'Khả dụng',
  available: 'Có thể dùng',
  unavailable: 'Không khả dụng',
  unavailableReason: 'Lý do không khả dụng',
  domainTags: 'Lĩnh vực',
  supportedEngines: 'Engine hỗ trợ',
  requiredSkills: 'Kỹ năng bắt buộc',
  ownedScope: 'Phạm vi sở hữu',
  readScope: 'Phạm vi đọc',
  forbiddenActions: 'Hành động bị cấm',
  validationCommands: 'Lệnh kiểm chứng',
  noDetails: 'Chưa chỉ định',
  readOnly: 'Chỉ đọc',
  workspaceWrite: 'Ghi workspace',
  core: 'Cốt lõi',
  specialist: 'Chuyên gia',
  low: 'Thấp',
  medium: 'Trung bình',
  high: 'Cao',
  xhigh: 'Rất cao',
  max: 'Tối đa',
  ultra: 'Ultra',
};

/*
 * The panel is intentionally self-contained. Keeping its small visual layer
 * here means the host can add it without modifying the shared stylesheet.
 * Every selector is prefixed so the embedded rules cannot leak into the shell.
 */
const expertRolesStyles = `
.workspace-surface.expert-roles-panel {
  width: min(1040px, calc(100% - 48px));
  padding-bottom: 48px;
}
.expert-roles-heading { grid-template-columns: 36px minmax(0, 1fr); }
.expert-roles-toolbar {
  display: grid;
  grid-template-columns: minmax(210px, 1.35fr) minmax(135px, .7fr) minmax(135px, .7fr) auto;
  align-items: end;
  gap: 12px;
  margin-bottom: 12px;
}
.expert-roles-toolbar .fui-Field__label { color: var(--studio-muted); font-size: 9px; }
.expert-roles-result-count { align-self: end; min-height: 32px; display: flex; align-items: center; color: var(--studio-muted); font: 10px/1.3 "Cascadia Code", Consolas, monospace; white-space: nowrap; }
.expert-roles-bound-notices { display: grid; gap: 3px; margin: -3px 0 10px; color: #d0b878; font: 9px/1.4 "Cascadia Code", Consolas, monospace; }
.expert-roles-layout {
  display: grid;
  grid-template-columns: minmax(245px, .82fr) minmax(340px, 1.18fr);
  gap: 14px;
  min-width: 0;
}
.expert-role-list {
  display: grid;
  align-content: start;
  gap: 6px;
  min-width: 0;
  max-height: min(620px, 66vh);
  overflow: auto;
  padding: 2px;
  scrollbar-width: thin;
}
.expert-role-card {
  min-width: 0;
  border: 1px solid var(--studio-border);
  border-radius: var(--studio-radius);
  background: var(--studio-surface);
  transition: border-color 120ms ease, background-color 120ms ease, transform 80ms ease;
}
.expert-role-card:hover { border-color: var(--studio-border-strong); background: var(--studio-surface-raised); }
.expert-role-card.is-selected { border-color: #3c6b63; background: var(--studio-surface-active); box-shadow: inset 2px 0 var(--studio-accent); }
.expert-role-card:active { transform: translateY(1px); }
.expert-role-card-button {
  display: grid;
  grid-template-columns: 29px minmax(0, 1fr) auto;
  align-items: center;
  gap: 9px;
  width: 100%;
  min-height: 66px;
  padding: 10px;
  border: 0;
  border-radius: inherit;
  color: inherit;
  text-align: left;
  background: transparent;
  cursor: pointer;
}
.expert-role-card-icon { display: grid; place-items: center; width: 29px; height: 29px; border: 1px solid #35504c; border-radius: var(--studio-radius); color: var(--studio-accent); background: #152321; }
.expert-role-card-copy { display: grid; gap: 3px; min-width: 0; }
.expert-role-card-copy strong { overflow: hidden; color: var(--studio-text); font-size: 12px; text-overflow: ellipsis; white-space: nowrap; }
.expert-role-card-copy small { overflow: hidden; color: var(--studio-muted); font-size: 10px; text-overflow: ellipsis; white-space: nowrap; }
.expert-role-card-meta { display: flex; flex-wrap: wrap; align-items: center; justify-content: flex-end; gap: 5px; color: var(--studio-faint); }
.expert-role-card-meta .fui-Badge { white-space: nowrap; }
.expert-role-card.is-unavailable { border-color: #4c4131; }
.expert-role-detail {
  display: grid;
  align-content: start;
  gap: 14px;
  min-width: 0;
  padding: 16px;
  border: 1px solid var(--studio-border);
  border-radius: var(--studio-radius);
  background: var(--studio-surface);
}
.expert-role-detail-header { display: grid; gap: 12px; min-width: 0; }
.expert-role-detail-title { display: flex; align-items: center; gap: 10px; min-width: 0; }
.expert-role-detail-icon { display: grid; flex: 0 0 auto; place-items: center; width: 36px; height: 36px; border: 1px solid #35504c; border-radius: var(--studio-radius); color: var(--studio-accent); background: #152321; }
.expert-role-id { overflow: hidden; color: var(--studio-faint); font: 9px/1.3 "Cascadia Code", Consolas, monospace; text-overflow: ellipsis; white-space: nowrap; }
.expert-role-detail h2 { overflow: hidden; color: var(--studio-text); font-size: 17px; line-height: 1.25; text-overflow: ellipsis; }
.expert-role-actions { display: flex; flex-wrap: wrap; gap: 6px; }
.expert-role-description { color: #c2cecc; font-size: 11px; line-height: 1.5; }
.expert-role-unavailable-note { display: flex; align-items: flex-start; gap: 7px; padding: 9px 10px; border: 1px solid #5a4e31; border-radius: var(--studio-radius); color: #e4d5ad; background: #211e15; font-size: 10px; line-height: 1.45; }
.expert-role-unavailable-note > svg { flex: 0 0 auto; }
.expert-role-facts { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 1px; overflow: hidden; border: 1px solid var(--studio-border); border-radius: var(--studio-radius); background: var(--studio-border); }
.expert-role-facts > div { display: grid; gap: 4px; min-width: 0; padding: 10px; background: var(--studio-surface-raised); }
.expert-role-facts dt { color: var(--studio-muted); font-size: 9px; text-transform: uppercase; letter-spacing: .04em; }
.expert-role-facts dd { display: flex; align-items: center; gap: 5px; min-width: 0; overflow: hidden; color: #dce4e3; font: 10px/1.3 "Cascadia Code", Consolas, monospace; text-overflow: ellipsis; white-space: nowrap; }
.expert-role-fact-icon { display: inline-flex; flex: 0 0 auto; color: var(--studio-accent); }
.expert-role-detail-groups { display: grid; gap: 12px; }
.expert-role-detail-section { min-width: 0; }
.expert-role-detail-section h3 { display: flex; align-items: center; gap: 6px; margin-bottom: 6px; color: var(--studio-muted); font-size: 10px; font-weight: 600; text-transform: uppercase; letter-spacing: .045em; }
.expert-role-detail-section h3 > span { display: inline-flex; color: #71938e; }
.expert-role-detail-section ul { display: flex; flex-wrap: wrap; gap: 5px; margin: 0; padding: 0; list-style: none; }
.expert-role-detail-section li { max-width: 100%; overflow: hidden; padding: 4px 7px; border: 1px solid #304541; border-radius: 4px; color: #bfd0cc; background: #14201f; font: 9px/1.3 "Cascadia Code", Consolas, monospace; text-overflow: ellipsis; white-space: nowrap; }
.expert-role-no-details { color: var(--studio-faint); font-size: 10px; }
.expert-roles-state { display: grid; align-content: center; justify-items: center; gap: 12px; min-height: 260px; color: var(--studio-muted); text-align: center; }
.expert-roles-state > p, .expert-roles-empty p { max-width: 390px; font-size: 11px; line-height: 1.5; }
.expert-roles-empty-icon { display: grid; place-items: center; width: 42px; height: 42px; border: 1px solid #35504c; border-radius: var(--studio-radius); color: #71938e; background: #152321; }
.expert-roles-empty h2 { color: var(--studio-text); font-size: 15px; }
.expert-roles-no-match { min-height: 230px; }
.expert-roles-no-match .expert-roles-state { min-height: auto; }
.expert-roles-error .fui-MessageBar { width: min(520px, 100%); text-align: left; }
.expert-roles-loading { align-content: start; justify-items: stretch; min-height: 420px; }
.expert-roles-skeleton { border-radius: var(--studio-radius); background: linear-gradient(90deg, #172020 25%, #22302f 50%, #172020 75%); background-size: 240% 100%; }
.expert-roles-skeleton-toolbar { width: min(560px, 100%); height: 32px; }
.expert-roles-skeleton-layout { display: grid; grid-template-columns: minmax(245px, .82fr) minmax(340px, 1.18fr); gap: 14px; min-height: 300px; }
.expert-roles-skeleton-list { display: grid; align-content: start; gap: 6px; }
.expert-roles-skeleton-card { height: 66px; }
.expert-roles-skeleton-detail { min-height: 330px; }
.expert-roles-sr-only { position: absolute; width: 1px; height: 1px; padding: 0; margin: -1px; overflow: hidden; clip: rect(0, 0, 0, 0); white-space: nowrap; border: 0; }
@media (max-width: 860px) {
  .workspace-surface.expert-roles-panel { width: calc(100% - 28px); }
  .expert-roles-toolbar { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .expert-roles-result-count { justify-self: start; }
  .expert-roles-layout, .expert-roles-skeleton-layout { grid-template-columns: 1fr; }
  .expert-role-list { max-height: 320px; }
  .expert-role-detail { min-height: 0; }
}
@media (max-width: 620px) {
  .expert-roles-toolbar { grid-template-columns: 1fr; }
  .expert-role-facts { grid-template-columns: 1fr; }
  .expert-role-actions { flex-direction: column; align-items: stretch; }
}
@media (prefers-reduced-motion: reduce) {
  .expert-role-card { transition: none; }
  .expert-roles-skeleton { animation: none; background: #1c2827; }
}
@media (prefers-reduced-motion: no-preference) {
  .expert-roles-skeleton { animation: expert-roles-shimmer 1.8s ease-in-out infinite; }
  @keyframes expert-roles-shimmer { 0% { background-position: 100% 0; } 100% { background-position: -100% 0; } }
}
`;

export interface ExpertRolesPanelProps {
  roles: ExpertRole[];
  status?: ExpertRolesStatus;
  locale?: Locale;
  /** Supply a complete translated catalog to prevent mixed-language states. */
  labels?: ExpertRolesLabels;
  /** When supplied, selection is controlled by the host. */
  selectedRoleId?: string | null;
  initialSelectedRoleId?: string | null;
  onSelectRole?: (roleId: string) => void;
  /** Structured composer seam. Role content never crosses this boundary. */
  onComposeRole?: (roleId: string) => void;
  onOpenRole?: (roleId: string) => void;
  onRetry?: () => void;
  onQueryChange?: (query: string) => void;
}

interface LocalizedRole {
  name: string;
  description: string;
  discipline?: string;
  availabilityReason?: string;
}

function boundedText(value: unknown): string {
  return typeof value === 'string' ? value.trim().slice(0, MAX_ROLE_TEXT_LENGTH) : '';
}

function boundedUniqueValues(values: readonly unknown[] | undefined, limit = MAX_ROLE_METADATA_ITEMS): string[] {
  const unique = new Set<string>();
  for (const value of (values ?? []).slice(0, limit)) {
    const safeValue = boundedText(value);
    if (safeValue) unique.add(safeValue);
  }
  return [...unique];
}

function boundedCatalog(roles: ExpertRole[]): ExpertRole[] {
  const seenIds = new Set<string>();
  const catalog: ExpertRole[] = [];
  for (const role of roles.slice(0, MAX_INDEXED_EXPERT_ROLES)) {
    const id = typeof role?.id === 'string' ? role.id.trim() : '';
    if (!id || id.length > 128 || seenIds.has(id)) continue;
    seenIds.add(id);
    catalog.push(role);
  }
  return catalog;
}

function localizeRole(role: ExpertRole, locale: Locale): LocalizedRole {
  const localized = role.localeText?.[locale];
  return {
    name: boundedText(localized?.name) || boundedText(role.name) || boundedText(role.id),
    description: boundedText(localized?.description) || boundedText(role.description),
    discipline: boundedText(localized?.discipline) || boundedText(role.discipline) || undefined,
    availabilityReason: boundedText(localized?.availabilityReason)
      || (role.availability?.status === 'unavailable' ? boundedText(role.availability.reason) : '')
      || undefined,
  };
}

function roleSearchValues(role: ExpertRole, locale: Locale): string[] {
  const localized = localizeRole(role, locale);
  return boundedUniqueValues([
    role.id,
    role.name,
    role.description,
    role.discipline,
    localized.name,
    localized.description,
    localized.discipline,
    role.kind,
    role.sandboxMode,
    role.reasoningEffort,
    role.availability?.status,
    localized.availabilityReason,
    ...boundedUniqueValues(role.domainTags),
    ...boundedUniqueValues(role.supportedEngines),
    ...boundedUniqueValues(role.requiredSkills),
    ...boundedUniqueValues(role.ownedScopePatterns),
    ...boundedUniqueValues(role.readScopePatterns),
    ...boundedUniqueValues(role.forbiddenActions),
    ...boundedUniqueValues(role.validationCommands),
  ], MAX_ROLE_METADATA_ITEMS * 6);
}

function filterOptions(roles: ExpertRole[], field: 'domainTags' | 'supportedEngines', locale: Locale): string[] {
  const values = new Set<string>();
  for (const role of roles) {
    for (const value of boundedUniqueValues(role[field])) {
      values.add(value);
      if (values.size >= MAX_FILTER_OPTIONS) break;
    }
    if (values.size >= MAX_FILTER_OPTIONS) break;
  }
  return [...values].sort((left, right) => left.localeCompare(right, locale));
}

function roleIsAvailable(role: ExpertRole): boolean {
  return role.availability?.status === 'available';
}

function labelForKind(kind: ExpertRoleKind | undefined, labels: ExpertRolesLabels): string {
  if (kind === 'core') return labels.core;
  if (kind === 'specialist') return labels.specialist;
  return labels.noDetails;
}

function labelForSandbox(mode: ExpertRoleSandboxMode | undefined, labels: ExpertRolesLabels): string {
  if (mode === 'read-only') return labels.readOnly;
  if (mode === 'workspace-write') return labels.workspaceWrite;
  return labels.noDetails;
}

function labelForReasoning(effort: ExpertRoleReasoningEffort | undefined, labels: ExpertRolesLabels): string {
  if (!effort) return labels.noDetails;
  return labels[effort];
}

function DetailList({ label, values, icon, emptyLabel }: { label: string; values?: string[]; icon: ReactNode; emptyLabel: string }) {
  const safeValues = boundedUniqueValues(values);
  return (
    <section className="expert-role-detail-section" aria-label={label}>
      <h3><span aria-hidden="true">{icon}</span>{label}</h3>
      {safeValues.length > 0 ? (
        <ul>
          {safeValues.map((value) => <li key={value}>{value}</li>)}
        </ul>
      ) : (
        <p className="expert-role-no-details">{emptyLabel}</p>
      )}
    </section>
  );
}

function LoadingState({ label }: { label: string }) {
  return (
    <div className="expert-roles-state expert-roles-loading" role="status" aria-label={label}>
      <span className="expert-roles-sr-only">{label}</span>
      <div className="expert-roles-skeleton expert-roles-skeleton-toolbar" />
      <div className="expert-roles-skeleton-layout">
        <div className="expert-roles-skeleton-list">
          {[0, 1, 2, 3].map((item) => <div className="expert-roles-skeleton expert-roles-skeleton-card" key={item} />)}
        </div>
        <div className="expert-roles-skeleton expert-roles-skeleton-detail" />
      </div>
    </div>
  );
}

function EmptyState({ title, description, icon = <PeopleTeam24Regular aria-hidden="true" /> }: { title: string; description: string; icon?: ReactNode }) {
  return (
    <div className="expert-roles-state expert-roles-empty">
      <span className="expert-roles-empty-icon" aria-hidden="true">{icon}</span>
      <h2>{title}</h2>
      <p>{description}</p>
    </div>
  );
}

export function ExpertRolesPanel({
  roles,
  status = 'ready',
  locale = 'en-US',
  labels,
  selectedRoleId,
  initialSelectedRoleId,
  onSelectRole,
  onComposeRole,
  onOpenRole,
  onRetry,
  onQueryChange,
}: ExpertRolesPanelProps) {
  const copy = labels ?? (locale === 'vi-VN' ? VI_EXPERT_ROLES_LABELS : DEFAULT_EXPERT_ROLES_LABELS);
  const [query, setQuery] = useState('');
  const [domainFilter, setDomainFilter] = useState('');
  const [engineFilter, setEngineFilter] = useState('');
  const [internalSelectedRoleId, setInternalSelectedRoleId] = useState<string | null>(initialSelectedRoleId ?? null);

  const indexedRoles = useMemo(() => boundedCatalog(roles), [roles]);
  const domainOptions = useMemo(() => filterOptions(indexedRoles, 'domainTags', locale), [indexedRoles, locale]);
  const engineOptions = useMemo(() => filterOptions(indexedRoles, 'supportedEngines', locale), [indexedRoles, locale]);
  const activeDomainFilter = domainOptions.includes(domainFilter) ? domainFilter : '';
  const activeEngineFilter = engineOptions.includes(engineFilter) ? engineFilter : '';

  const matchingRoles = useMemo(() => {
    const normalized = query.trim().toLocaleLowerCase(locale);
    return indexedRoles.filter((role) => {
      const matchesQuery = !normalized || roleSearchValues(role, locale)
        .some((value) => value.toLocaleLowerCase(locale).includes(normalized));
      const matchesDomain = !activeDomainFilter || boundedUniqueValues(role.domainTags).includes(activeDomainFilter);
      const matchesEngine = !activeEngineFilter || boundedUniqueValues(role.supportedEngines).includes(activeEngineFilter);
      return matchesQuery && matchesDomain && matchesEngine;
    });
  }, [activeDomainFilter, activeEngineFilter, indexedRoles, locale, query]);

  const renderedRoles = matchingRoles.slice(0, MAX_RENDERED_EXPERT_ROLES);

  const requestedRoleId = selectedRoleId === undefined ? internalSelectedRoleId : selectedRoleId;
  const requestedVisibleRole = requestedRoleId
    ? renderedRoles.find((role) => role.id === requestedRoleId) ?? null
    : null;
  const selectedRole = selectedRoleId === null
    ? null
    : requestedVisibleRole
      ?? renderedRoles.find(roleIsAvailable)
      ?? renderedRoles[0]
      ?? null;
  const activeRoleId = selectedRole?.id ?? null;
  const selectedLocalized = selectedRole ? localizeRole(selectedRole, locale) : null;

  function updateQuery(nextQuery: string) {
    const boundedQuery = nextQuery.slice(0, MAX_ROLE_TEXT_LENGTH);
    setQuery(boundedQuery);
    onQueryChange?.(boundedQuery);
  }

  function selectRole(role: ExpertRole) {
    if (selectedRoleId === undefined) setInternalSelectedRoleId(role.id);
    onSelectRole?.(role.id);
  }

  function clearFilters() {
    setDomainFilter('');
    setEngineFilter('');
    updateQuery('');
  }

  return (
    <section className="workspace-surface expert-roles-panel" aria-labelledby="expert-roles-title">
      <style data-expert-roles-style>{expertRolesStyles}</style>
      <header className="surface-heading expert-roles-heading">
        <span className="surface-icon"><PeopleTeam24Regular aria-hidden="true" /></span>
        <div>
          <h1 id="expert-roles-title">{copy.title}</h1>
          <p>{copy.description}</p>
        </div>
      </header>

      {status === 'loading' && <LoadingState label={copy.loading} />}

      {status === 'error' && (
        <div className="expert-roles-state expert-roles-error">
          <MessageBar intent="error" role="alert"><MessageBarBody>{copy.error}</MessageBarBody></MessageBar>
          {onRetry && <Button appearance="primary" onClick={onRetry}>{copy.retry}</Button>}
        </div>
      )}

      {status === 'ready' && indexedRoles.length === 0 && (
        <EmptyState title={copy.emptyTitle} description={copy.emptyDescription} />
      )}

      {status === 'ready' && indexedRoles.length > 0 && (
        <>
          <div className="expert-roles-toolbar">
            <Field label={copy.searchLabel}>
              <Input
                type="search"
                value={query}
                aria-label={copy.searchLabel}
                placeholder={copy.searchPlaceholder}
                contentBefore={<Search20Regular aria-hidden="true" />}
                onChange={(_, data) => updateQuery(data.value)}
              />
            </Field>
            <Field label={copy.domainFilterLabel}>
              <Select
                value={activeDomainFilter}
                aria-label={copy.domainFilterLabel}
                onChange={(event) => setDomainFilter(event.currentTarget.value)}
              >
                <option value="">{copy.allDomains}</option>
                {domainOptions.map((domain) => <option key={domain} value={domain}>{domain}</option>)}
              </Select>
            </Field>
            <Field label={copy.engineFilterLabel}>
              <Select
                value={activeEngineFilter}
                aria-label={copy.engineFilterLabel}
                onChange={(event) => setEngineFilter(event.currentTarget.value)}
              >
                <option value="">{copy.allEngines}</option>
                {engineOptions.map((engine) => <option key={engine} value={engine}>{engine}</option>)}
              </Select>
            </Field>
            <span className="expert-roles-result-count" aria-live="polite">{copy.resultSummary(matchingRoles.length, roles.length)}</span>
          </div>

          {(matchingRoles.length > renderedRoles.length || roles.length > MAX_INDEXED_EXPERT_ROLES) && (
            <div className="expert-roles-bound-notices" role="status">
              {matchingRoles.length > renderedRoles.length && <span>{copy.renderLimitSummary(renderedRoles.length, matchingRoles.length)}</span>}
              {roles.length > MAX_INDEXED_EXPERT_ROLES && <span>{copy.catalogLimitSummary(MAX_INDEXED_EXPERT_ROLES, roles.length)}</span>}
            </div>
          )}

          {renderedRoles.length === 0 ? (
            <div className="expert-roles-state expert-roles-no-match">
              <EmptyState title={copy.noMatchTitle} description={copy.noMatchDescription} icon={<Search20Regular aria-hidden="true" />} />
              <Button appearance="subtle" onClick={clearFilters}>{copy.clearFilters}</Button>
            </div>
          ) : (
            <div className="expert-roles-layout">
              <div className="expert-role-list" role="list" aria-label={copy.listLabel}>
                {renderedRoles.map((role) => {
                  const localized = localizeRole(role, locale);
                  const selected = role.id === activeRoleId;
                  const available = roleIsAvailable(role);
                  return (
                    <article className={`expert-role-card${selected ? ' is-selected' : ''}${available ? '' : ' is-unavailable'}`} role="listitem" key={role.id}>
                      <button
                        type="button"
                        className="expert-role-card-button"
                        aria-label={copy.selectRole(localized.name)}
                        aria-pressed={selected}
                        data-role-id={role.id}
                        onClick={() => selectRole(role)}
                      >
                        <span className="expert-role-card-icon" aria-hidden="true"><PeopleTeam20Regular /></span>
                        <span className="expert-role-card-copy">
                          <strong>{localized.name}</strong>
                          <small>{localized.discipline || copy.noDetails}</small>
                        </span>
                        <span className="expert-role-card-meta">
                          <Badge appearance="outline">{labelForKind(role.kind, copy)}</Badge>
                          <Badge appearance="outline" color={available ? 'success' : 'danger'}>{available ? copy.available : copy.unavailable}</Badge>
                          <ArrowRight20Regular aria-hidden="true" />
                        </span>
                      </button>
                    </article>
                  );
                })}
              </div>

              {selectedRole && selectedLocalized ? (
                <aside className="expert-role-detail" role="region" aria-labelledby="expert-role-detail-title">
                  <header className="expert-role-detail-header">
                    <div className="expert-role-detail-title">
                      <span className="expert-role-detail-icon" aria-hidden="true"><PeopleTeam24Regular /></span>
                      <div>
                        <p className="expert-role-id">{selectedRole.id}</p>
                        <h2 id="expert-role-detail-title">{selectedLocalized.name}</h2>
                      </div>
                    </div>
                    <div className="expert-role-actions">
                      {onComposeRole && (
                        <Button
                          appearance="primary"
                          icon={<CheckmarkCircle20Regular />}
                          aria-label={copy.composeRole(selectedLocalized.name)}
                          disabled={!roleIsAvailable(selectedRole)}
                          onClick={() => { if (roleIsAvailable(selectedRole)) onComposeRole(selectedRole.id); }}
                        >
                          {copy.compose}
                        </Button>
                      )}
                      {onOpenRole && (
                        <Button appearance="subtle" icon={<DocumentText20Regular />} aria-label={copy.openRole(selectedLocalized.name)} onClick={() => onOpenRole(selectedRole.id)}>
                          {copy.openDefinition}
                        </Button>
                      )}
                    </div>
                  </header>

                  <p className="expert-role-description">{selectedLocalized.description || copy.noDetails}</p>

                  {!roleIsAvailable(selectedRole) && (
                    <p className="expert-role-unavailable-note">
                      <ShieldLock20Regular aria-hidden="true" />
                      <span><strong>{copy.unavailableReason}:</strong> {selectedLocalized.availabilityReason || copy.unavailable}</span>
                    </p>
                  )}

                  <dl className="expert-role-facts">
                    <div><dt>{copy.kind}</dt><dd>{labelForKind(selectedRole.kind, copy)}</dd></div>
                    <div><dt>{copy.sandboxMode}</dt><dd><span className="expert-role-fact-icon" aria-hidden="true"><ShieldLock20Regular /></span>{labelForSandbox(selectedRole.sandboxMode, copy)}</dd></div>
                    <div><dt>{copy.reasoningEffort}</dt><dd>{labelForReasoning(selectedRole.reasoningEffort, copy)}</dd></div>
                    <div><dt>{copy.discipline}</dt><dd>{selectedLocalized.discipline || copy.noDetails}</dd></div>
                    <div><dt>{copy.availability}</dt><dd>{roleIsAvailable(selectedRole) ? copy.available : copy.unavailable}</dd></div>
                  </dl>

                  <div className="expert-role-detail-groups">
                    <DetailList label={copy.domainTags} values={selectedRole.domainTags} icon={<PeopleTeam20Regular />} emptyLabel={copy.noDetails} />
                    <DetailList label={copy.supportedEngines} values={selectedRole.supportedEngines} icon={<Code20Regular />} emptyLabel={copy.noDetails} />
                    <DetailList label={copy.requiredSkills} values={selectedRole.requiredSkills} icon={<Wrench20Regular />} emptyLabel={copy.noDetails} />
                    <DetailList label={copy.ownedScope} values={selectedRole.ownedScopePatterns} icon={<Code20Regular />} emptyLabel={copy.noDetails} />
                    <DetailList label={copy.readScope} values={selectedRole.readScopePatterns} icon={<Code20Regular />} emptyLabel={copy.noDetails} />
                    <DetailList label={copy.forbiddenActions} values={selectedRole.forbiddenActions} icon={<ShieldLock20Regular />} emptyLabel={copy.noDetails} />
                    <DetailList label={copy.validationCommands} values={selectedRole.validationCommands} icon={<CheckmarkCircle20Regular />} emptyLabel={copy.noDetails} />
                  </div>
                </aside>
              ) : (
                <EmptyState title={copy.detailEmptyTitle} description={copy.detailEmptyDescription} />
              )}
            </div>
          )}
        </>
      )}
    </section>
  );
}
