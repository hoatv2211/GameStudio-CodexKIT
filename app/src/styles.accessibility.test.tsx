import { render, screen } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';

const stylesheet = document.createElement('style');
stylesheet.textContent = readFileSync(resolve(process.cwd(), 'src/styles.css'), 'utf8');
document.head.append(stylesheet);

function fontSize(testId: string): number {
  return Number.parseFloat(getComputedStyle(screen.getByTestId(testId)).fontSize);
}

describe('studio typography accessibility', () => {
  it('keeps operational captions at 11px or larger', () => {
    render(
      <>
        <div className="session-meta">
          <span className="fui-Badge" data-testid="session-status">running</span>
          <small data-testid="session-runtime">openai-compatible</small>
        </div>
        <div className="work-packet-meta" data-testid="packet-meta">revision 2</div>
        <div className="result-metadata" data-testid="result-meta">exit 0</div>
        <div className="statusbar-item"><strong data-testid="status-label">Runtime</strong></div>
        <div className="statusbar-item"><span data-testid="status-value">Codex CLI</span></div>
        <div className="session-detail"><small data-testid="session-detail">openai-compatible</small></div>
        <div className="message-item"><header data-testid="message-header">Assistant</header></div>
        <div className="file-preview"><pre data-testid="file-preview">reward.py</pre></div>
        <span className="work-packet-runtime" data-testid="packet-runtime">openai-compatible</span>
        <p className="result-evidence-note" data-testid="evidence-note">Observed by the broker.</p>
        <div className="work-packet-header"><span className="fui-Badge" data-testid="packet-badge">verified</span></div>
        <div className="work-packet-form"><span className="fui-Field__hint" data-testid="packet-hint">One path per line.</span></div>
        <div className="work-packet-check-row"><code data-testid="packet-check-code">python_unittest</code></div>
        <div className="project-selector-field"><label data-testid="project-label">Select project</label></div>
        <div className="file-preview-header"><strong data-testid="file-heading">reward.py</strong></div>
        <p className="bounded-notice" data-testid="bounded-notice">Preview truncated.</p>
        <div className="artifact-preview"><pre data-testid="artifact-preview">report output</pre></div>
        <div className="result-artifact"><button className="fui-Button" data-testid="artifact-action">Open report</button></div>
        <div className="change-paths"><strong data-testid="change-path">reward.py</strong><small data-testid="change-origin">Changed by session</small></div>
        <span className="statusbar-locale-label" data-testid="locale-label">Language</span>
        <span className="statusbar-locale"><select data-testid="locale-select"><option>English</option></select></span>
        <dl><div className="diagnostic-item"><dt data-testid="diagnostic-label">Storage</dt></div></dl>
        <div className="queue-breakdown"><dd data-testid="queue-value">0 running</dd></div>
        <p className="backend-security-note" data-testid="security-note">Credentials are not persisted.</p>
        <dl className="session-facts"><div><dt data-testid="session-fact">Runtime</dt></div></dl>
        <div className="tool-activity"><h2 data-testid="tool-heading">Tool activity</h2></div>
        <div className="tool-activity-card-copy"><strong data-testid="tool-name">write_project_file</strong><span data-testid="tool-status">waiting</span></div>
        <button className="tool-activity-toggle" data-testid="tool-toggle">Details</button>
        <div className="tool-activity-details"><h3 data-testid="tool-detail-heading">Request</h3><pre data-testid="tool-output">safe output</pre></div>
        <div className="tool-current"><strong data-testid="current-tool">python_unittest</strong><span data-testid="current-tool-status">running</span></div>
        <div className="approval-card-copy"><span className="approval-tool-name" data-testid="approval-tool">write_project_file</span></div>
        <div className="approval-preview"><h2 data-testid="approval-heading">Proposed change</h2></div>
        <div className="attachment-list"><code data-testid="attachment">reward.py</code></div>
        <div className="skill-picker-toolbar"><span data-testid="skill-count">2 selected</span></div>
        <div className="skill-picker-copy"><code data-testid="skill-id">qa-test-strategy</code></div>
      </>,
    );

    for (const testId of [
      'session-status', 'session-runtime', 'packet-meta', 'result-meta', 'status-label', 'status-value', 'session-detail',
      'message-header', 'file-preview', 'packet-runtime', 'evidence-note', 'packet-badge', 'packet-hint',
      'packet-check-code', 'project-label', 'file-heading', 'bounded-notice', 'artifact-preview',
      'artifact-action', 'change-path', 'change-origin', 'locale-label', 'locale-select', 'diagnostic-label',
      'queue-value', 'security-note', 'session-fact', 'tool-heading', 'tool-name', 'tool-status',
      'tool-toggle', 'tool-detail-heading', 'tool-output', 'current-tool', 'current-tool-status',
      'approval-tool', 'approval-heading', 'attachment', 'skill-count', 'skill-id',
    ]) {
      expect(fontSize(testId), testId).toBeGreaterThanOrEqual(11);
    }
  });

  it('keeps actionable state and evidence copy at 12px or larger', () => {
    render(
      <>
        <p className="work-packet-state" data-testid="packet-state">Check is stale.</p>
        <p className="result-summary" data-testid="result-summary">The check failed.</p>
        <div className="approval-card-copy"><p data-testid="approval-copy">Review the requested write.</p></div>
        <p className="composer-disabled-reason" data-testid="disabled-reason">Configure a provider first.</p>
        <div className="runtime-row-copy"><small data-testid="runtime-detail">Provider unavailable.</small></div>
        <p className="work-packet-intro" data-testid="packet-intro">Define the bounded goal.</p>
        <div className="work-packet-form"><label className="fui-Field__label" data-testid="packet-label">Allowed files</label></div>
        <div className="work-packet-check-row" data-testid="packet-check">Required check</div>
        <div className="brand-copy"><small data-testid="brand-copy">A focused workspace for game teams.</small></div>
        <div className="session-empty"><strong data-testid="session-empty-title">No sessions yet</strong><span data-testid="session-empty-copy">Create a session.</span></div>
        <div className="backend-observation"><span data-testid="backend-copy">Observed locally.</span></div>
        <div className="runtime-wait-card"><p data-testid="runtime-wait">Waiting for input.</p></div>
        <div className="ai-dock-header"><p data-testid="dock-subtitle">Arena project</p></div>
        <div className="runtime-selector"><label className="fui-Field__label" data-testid="runtime-label">Runtime</label></div>
        <div className="skill-picker-copy"><p data-testid="skill-copy">Choose skills for this task.</p></div>
      </>,
    );

    for (const testId of ['packet-state', 'result-summary', 'approval-copy', 'disabled-reason', 'runtime-detail', 'packet-intro', 'packet-label', 'packet-check', 'brand-copy', 'session-empty-title', 'session-empty-copy', 'backend-copy', 'runtime-wait', 'dock-subtitle', 'runtime-label', 'skill-copy']) {
      expect(fontSize(testId), testId).toBeGreaterThanOrEqual(12);
    }
  });
});
