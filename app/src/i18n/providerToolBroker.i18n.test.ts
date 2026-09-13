import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { DEFAULT_LOCALE, catalogKeys, getCatalog, t } from './index';
import { enUS } from './en-US';
import { viVN } from './vi-VN';

const brokerKeys = [
  'approval.title',
  'approval.approveOnce',
  'approval.deny',
  'approval.summary',
  'approval.targets',
  'approval.expiresAt',
  'approval.diff',
  'approval.submitting',
  'approval.approved',
  'approval.denied',
  'approval.expired',
  'approval.stale',
  'approval.failed',
  'approval.cancelled',
  'approval.unavailable',
  'approval.previewUnavailable',
  'approval.tool.listProjectFiles',
  'approval.tool.readProjectText',
  'approval.tool.writeProjectText',
  'approval.tool.runProjectCheck',
  'approval.risk.readOnly',
  'approval.risk.projectRead',
  'approval.risk.projectWrite',
  'approval.risk.process',
  'tool.activity',
  'tool.arguments',
  'tool.result',
  'tool.diff',
  'tool.duration',
  'tool.truncated',
  'tool.showDetails',
  'tool.hideDetails',
  'tool.status.started',
  'tool.status.finished',
  'tool.status.failed',
  'tool.status.denied',
  'tool.status.cancelled',
  'tool.status.timedOut',
  'settings.providerToolDisclosureTitle',
  'settings.providerToolDisclosureDescription',
] as const;

function placeholders(value: string): string[] {
  return [...value.matchAll(/\{([a-zA-Z0-9_.-]+)\}/g)].map((match) => match[1]);
}

describe('Provider Tool Broker locale contract', () => {
  it('keeps English as the default authority and adds every broker key', () => {
    expect(DEFAULT_LOCALE).toBe('en-US');
    expect(getCatalog(DEFAULT_LOCALE)).toBe(enUS);
    expect(catalogKeys('en-US')).toEqual(catalogKeys('vi-VN'));
    for (const key of brokerKeys) {
      expect(enUS[key]).toEqual(expect.any(String));
      expect(viVN[key]).toEqual(expect.any(String));
    }
  });

  it('keeps Vietnamese broker keys and placeholders exactly in parity', () => {
    expect(new Set(Object.keys(viVN))).toEqual(new Set(Object.keys(enUS)));
    for (const key of brokerKeys) {
      expect(placeholders(viVN[key])).toEqual(placeholders(enUS[key]));
    }
  });

  it('keeps the truncation status parameter-free in both catalogs', () => {
    expect(placeholders(enUS['tool.truncated'])).toEqual([]);
    expect(placeholders(viVN['tool.truncated'])).toEqual([]);
    expect(t('tool.truncated', undefined, 'en-US')).toBe(enUS['tool.truncated']);
    expect(t('tool.truncated', undefined, 'vi-VN')).toBe(viVN['tool.truncated']);
  });

  it('discloses governed provider content transfer in both catalogs', () => {
    const english = t('settings.providerToolDisclosureDescription', undefined, 'en-US');
    const vietnamese = t('settings.providerToolDisclosureDescription', undefined, 'vi-VN');
    expect(english).toMatch(/approval/i);
    expect(english).toMatch(/approved project content/i);
    expect(english).toMatch(/configured provider/i);
    expect(vietnamese).toMatch(/phê duyệt/i);
    expect(vietnamese).toMatch(/nội dung dự án/i);
    expect(vietnamese).toMatch(/provider/i);
  });
});

describe('Provider Tool Broker provenance and distribution boundary', () => {
  it('records only the materially referenced pinned upstream implementation files', () => {
    const appRoot = resolve(process.cwd());
    const repositoryRoot = resolve(appRoot, '..');
    const provenance = JSON.parse(readFileSync(resolve(appRoot, 'UPSTREAM_PROVENANCE.json'), 'utf8')) as {
      upstream: { repository: string; commit: string; version: string; license: string };
      referenceBoundary: string;
      files: Array<{ upstreamPath: string; path: string; mode: string; note: string }>;
      copiedSource: boolean;
    };
    expect(provenance.upstream).toEqual({
      repository: 'https://github.com/wellingfeng/UltraGameStudio',
      commit: '6ec4cf7d3775ba4663534238e431296b37b6c446',
      version: '0.5.16',
      license: 'MIT',
    });
    expect(provenance.referenceBoundary).toBe('read-only');
    expect(provenance.copiedSource).toBe(false);
    expect(provenance.files.length).toBeGreaterThan(0);
    for (const entry of provenance.files) {
      expect(entry.path).toEqual(expect.any(String));
      expect(entry.upstreamPath).toEqual(expect.any(String));
      expect(entry.mode).toMatch(/^(?:reference|adapted|copied)$/);
      expect(entry.note.trim()).not.toBe('');
      expect(existsSync(resolve(repositoryRoot, entry.path))).toBe(true);
      expect(entry.mode).not.toBe('copied');
    }
    for (const upstreamPath of [
      'app/src/components/ai/ToolCard.tsx',
      'app/src/components/ai/lib/toolEvent.ts',
      'app/src/core/interaction.ts',
    ]) {
      const entry = provenance.files.find((candidate) => candidate.upstreamPath === upstreamPath);
      expect(entry).toEqual(expect.objectContaining({ upstreamPath }));
      expect(entry?.path).toMatch(/^app\/src\/panels\//);
      expect(entry?.note).toMatch(/reference|adapt/i);
    }

    const localeEntry = provenance.files.find((candidate) => candidate.path === 'app/src/i18n/');
    expect(localeEntry).toEqual(expect.objectContaining({
      path: 'app/src/i18n/',
      upstreamPath: 'app/src/lib/i18n.ts',
      mode: 'reference',
    }));
    expect(localeEntry?.note).toMatch(/locale|catalog|reference/i);
    expect(existsSync(resolve(appRoot, 'src/i18n'))).toBe(true);
  });
});
