import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { WorkPacketPanel } from './WorkPacketPanel';
import type { StudioBridge } from '../../types';

describe('WorkPacketPanel', () => {
  it('requires goal and allowed files before create', () => {
    const api = { createWorkPacket: vi.fn() } as unknown as StudioBridge;
    render(<WorkPacketPanel projectId="p1" runtime="codex-cli" locale="en-US" api={api} />);
    expect(screen.getByRole('button', { name: 'Create packet' })).toBeDisabled();
    expect(screen.getByText(/Completion is never self-reported/)).toBeInTheDocument();
  });

  it('hydrates an execution packet seed while keeping file scope explicit', () => {
    const api = { createWorkPacket: vi.fn() } as unknown as StudioBridge;
    render(<WorkPacketPanel projectId="p1" runtime="openai-compatible" locale="en-US" api={api} initialDraft={{ title: 'Fix reward', prompt: 'Run the regression check.' }} />);
    expect(screen.getByRole('textbox', { name: 'Title' })).toHaveValue('Fix reward');
    expect(screen.getByRole('textbox', { name: 'Title' })).toHaveFocus();
    expect(screen.getByRole('textbox', { name: 'Execution goal' })).toHaveValue('Run the regression check.');
    expect(screen.getByRole('textbox', { name: 'Allowed files' })).toHaveValue('');
  });

  it('creates a packet and exposes a runnable recovery action', async () => {
    const packet = {
      schemaVersion: 1, id: 'packet-1', projectId: 'p1', revision: 1, title: 'Fix reward', prompt: 'Fix reward(3)',
      allowedPaths: ['backend/tests/fixtures/practical_loop/reward.py'], checkIds: ['python_unittest'], runtime: 'openai-compatible',
      status: 'draft', reasonCode: 'packet_draft', attemptId: null, attempts: 0, lastSequence: 0, evidence: [],
    } as const;
    const api = { createWorkPacket: vi.fn().mockResolvedValue(packet), getWorkPacket: vi.fn() } as unknown as StudioBridge;
    const onStart = vi.fn().mockResolvedValue(undefined);
    render(<WorkPacketPanel projectId="p1" runtime="openai-compatible" locale="en-US" api={api} onStart={onStart} />);
    fireEvent.change(screen.getByRole('textbox', { name: 'Title' }), { target: { value: 'Fix reward' } });
    fireEvent.change(screen.getByRole('textbox', { name: 'Execution goal' }), { target: { value: 'Fix reward(3)' } });
    fireEvent.change(screen.getByRole('textbox', { name: 'Allowed files' }), { target: { value: 'backend/tests/fixtures/practical_loop/reward.py' } });
    fireEvent.click(screen.getByRole('button', { name: 'Create packet' }));
    await waitFor(() => expect(screen.getByRole('button', { name: 'Run packet' })).toBeEnabled());
    fireEvent.click(screen.getByRole('button', { name: 'Run packet' }));
    await waitFor(() => expect(onStart).toHaveBeenCalledWith(packet));
  });

  it('keeps start disabled while the active session is busy or bound to another runtime', async () => {
    const packet = {
      schemaVersion: 1, id: 'packet-2', projectId: 'p1', revision: 1, title: 'Fix reward', prompt: 'Fix reward(3)',
      allowedPaths: ['reward.py'], checkIds: ['python_unittest'], runtime: 'openai-compatible', status: 'draft', reasonCode: 'packet_draft', attemptId: null,
      attempts: 0, lastSequence: 0, evidence: [],
    } as never;
    const api = { createWorkPacket: vi.fn().mockResolvedValue(packet), getWorkPacket: vi.fn() } as unknown as StudioBridge;
    render(<WorkPacketPanel projectId="p1" runtime="openai-compatible" locale="en-US" api={api} session={{ id: 's1', projectId: 'p1', title: 'Busy', runtime: 'openai-compatible', locale: 'en-US', status: 'running', activeTaskId: 't1', createdAt: '', updatedAt: '', revision: 1, pinnedAt: null, unread: false, archivedAt: null, forkedFromSessionId: null, messages: [] }} taskBusy onStart={vi.fn()} />);
    fireEvent.change(screen.getByRole('textbox', { name: 'Title' }), { target: { value: 'Fix reward' } });
    fireEvent.change(screen.getByRole('textbox', { name: 'Execution goal' }), { target: { value: 'Fix reward(3)' } });
    fireEvent.change(screen.getByRole('textbox', { name: 'Allowed files' }), { target: { value: 'reward.py' } });
    fireEvent.click(screen.getByRole('button', { name: 'Create packet' }));
    await waitFor(() => expect(screen.getByRole('button', { name: 'Run packet' })).toBeDisabled());
  });

  it('blocks execution before start when no scoped provider is configured', async () => {
    const packet = {
      schemaVersion: 1, id: 'packet-provider', projectId: 'p1', revision: 1, title: 'Fix reward', prompt: 'Fix reward(3)',
      allowedPaths: ['reward.py'], checkIds: ['python_unittest'], runtime: 'openai-compatible', status: 'draft', reasonCode: 'packet_draft', attemptId: null,
      attempts: 0, lastSequence: 0, evidence: [],
    } as never;
    const api = { listWorkPackets: vi.fn().mockResolvedValue([packet]), createWorkPacket: vi.fn(), getWorkPacket: vi.fn() } as unknown as StudioBridge;
    const onConfigureRuntime = vi.fn();
    render(<WorkPacketPanel projectId="p1" runtime="openai-compatible" locale="en-US" api={api} runtimeReady={false} onStart={vi.fn()} onConfigureRuntime={onConfigureRuntime} />);

    expect(await screen.findByText(/No OpenAI-compatible provider is configured/)).toBeVisible();
    expect(screen.getByRole('button', { name: 'Run packet' })).toBeDisabled();
    fireEvent.click(screen.getByRole('button', { name: 'Configure provider' }));
    expect(onConfigureRuntime).toHaveBeenCalledOnce();
  });

  it('surfaces a failed attempt as a retry, never as verified', async () => {
    const draft = {
      schemaVersion: 1, id: 'packet-3', projectId: 'p1', revision: 1, title: 'Fix reward', prompt: 'Fix reward(3)',
      allowedPaths: ['reward.py'], checkIds: ['python_unittest'], runtime: 'openai-compatible', status: 'draft', reasonCode: 'packet_draft', attemptId: null,
      attempts: 0, lastSequence: 0, evidence: [],
    };
    const failed = { ...draft, status: 'failed' as const, attempts: 1, attemptId: 'attempt-1', evidence: [{ packetId: 'packet-3', attemptId: 'attempt-1', checkId: 'python_unittest', projectDigest: 'd', exitCode: 1, inputDigest: 'd' }] };
    const api = { createWorkPacket: vi.fn().mockResolvedValue(draft), getWorkPacket: vi.fn().mockResolvedValue(failed) } as unknown as StudioBridge;
    render(<WorkPacketPanel projectId="p1" runtime="openai-compatible" locale="en-US" api={api} onStart={vi.fn()} />);
    fireEvent.change(screen.getByRole('textbox', { name: 'Title' }), { target: { value: 'Fix reward' } });
    fireEvent.change(screen.getByRole('textbox', { name: 'Execution goal' }), { target: { value: 'Fix reward(3)' } });
    fireEvent.change(screen.getByRole('textbox', { name: 'Allowed files' }), { target: { value: 'reward.py' } });
    fireEvent.click(screen.getByRole('button', { name: 'Create packet' }));
    await waitFor(() => expect(screen.getByRole('button', { name: 'Refresh state' })).toBeEnabled());
    fireEvent.click(screen.getByRole('button', { name: 'Refresh state' }));
    await waitFor(() => expect(screen.getByRole('button', { name: 'Retry as new attempt' })).toBeEnabled());
    expect(screen.getByText(/The attempt failed/)).toBeInTheDocument();
  });

  it('reopens the latest persisted packet with its attempt and evidence counts', async () => {
    const persisted = {
      schemaVersion: 1, id: 'packet-persisted', projectId: 'p1', revision: 3, title: 'Persisted reward fix', prompt: 'Fix it',
      allowedPaths: ['reward.py'], checkIds: ['python_unittest'], runtime: 'openai-compatible' as const, status: 'interrupted' as const, reasonCode: 'runtime_interrupted',
      attemptId: 'attempt-2', attempts: 2, lastSequence: 5, evidence: [{ packetId: 'packet-persisted', attemptId: 'attempt-1', checkId: 'python_unittest', projectDigest: 'd', exitCode: 1, inputDigest: 'd' }],
    };
    const api = { listWorkPackets: vi.fn().mockResolvedValue([persisted]), getWorkPacket: vi.fn() } as unknown as StudioBridge;
    render(<WorkPacketPanel projectId="p1" runtime="openai-compatible" locale="en-US" api={api} onStart={vi.fn()} />);
    await waitFor(() => expect(screen.getByRole('button', { name: 'Retry as new attempt' })).toBeEnabled());
    expect(screen.getByText('rev 3')).toBeInTheDocument();
    expect(screen.getByText('2 attempts')).toBeInTheDocument();
    expect(screen.getByText('1 evidence')).toBeInTheDocument();
  });

  it('makes the execution stage and verification gate visible for a persisted packet', async () => {
    const persisted = {
      schemaVersion: 1, id: 'packet-stage', projectId: 'p1', revision: 4, title: 'Stage visibility', prompt: 'Run it',
      allowedPaths: ['reward.py'], checkIds: ['python_unittest'], runtime: 'openai-compatible' as const, status: 'completed' as const, reasonCode: 'checks_stale',
      attemptId: 'attempt-1', attempts: 1, lastSequence: 4, evidence: [],
    };
    const api = { listWorkPackets: vi.fn().mockResolvedValue([persisted]), getWorkPacket: vi.fn() } as unknown as StudioBridge;
    render(<WorkPacketPanel projectId="p1" runtime="openai-compatible" locale="en-US" api={api} onStart={vi.fn()} />);

    const rail = await screen.findByRole('list', { name: 'Work packet stages' });
    expect(rail).toBeVisible();
    expect(screen.getByRole('listitem', { name: 'Brief complete' })).toBeVisible();
    expect(screen.getByRole('listitem', { name: 'Checks active' })).toBeVisible();
    expect(screen.getByText('The task completed, but no fresh checks make it verified yet.')).toBeVisible();
  });

  it('starts a fresh draft without losing persisted packet history', async () => {
    const persisted = {
      schemaVersion: 1, id: 'packet-persisted', projectId: 'p1', revision: 1, title: 'Old packet', prompt: 'Old task',
      allowedPaths: ['reward.py'], checkIds: ['python_unittest'], runtime: 'openai-compatible' as const, status: 'verified' as const, reasonCode: 'checks_verified',
      attemptId: 'attempt-1', attempts: 1, lastSequence: 3, evidence: [],
    };
    const api = { listWorkPackets: vi.fn().mockResolvedValue([persisted]), createWorkPacket: vi.fn() } as unknown as StudioBridge;
    render(<WorkPacketPanel projectId="p1" runtime="openai-compatible" locale="en-US" api={api} />);
    await waitFor(() => expect(screen.getByRole('combobox', { name: 'Saved packet' })).toHaveValue('packet-persisted'));
    fireEvent.click(screen.getByRole('button', { name: 'New packet' }));
    expect(screen.getByRole('button', { name: 'Create packet' })).toBeDisabled();
    expect(screen.getByRole('combobox', { name: 'Saved packet' })).toBeInTheDocument();
  });

  it('runs a codex packet with an honest project-root sandbox warning', async () => {
    const persisted = {
      schemaVersion: 1, id: 'packet-codex', projectId: 'p1', revision: 1, title: 'Codex packet', prompt: 'Task',
      allowedPaths: ['reward.py'], checkIds: ['python_unittest'], runtime: 'codex-cli' as const, status: 'draft' as const, reasonCode: 'packet_draft',
      scopeEnforcement: 'projectRootSandbox' as const, scopeViolations: [], attemptId: null, attempts: 0, lastSequence: 0, evidence: [],
    };
    const onStart = vi.fn().mockResolvedValue(undefined);
    const api = { listWorkPackets: vi.fn().mockResolvedValue([persisted]) } as unknown as StudioBridge;
    render(<WorkPacketPanel projectId="p1" runtime="codex-cli" locale="en-US" api={api} onStart={onStart} />);
    await waitFor(() => expect(screen.getByText(/sandboxed to the project root/i)).toBeInTheDocument());
    expect(screen.getByRole('button', { name: 'Run packet' })).toBeEnabled();
  });

  it('defaults a new execution packet to the selected codex runtime', async () => {
    const api = { listWorkPackets: vi.fn().mockResolvedValue([]), createWorkPacket: vi.fn() } as unknown as StudioBridge;
    render(<WorkPacketPanel projectId="p1" runtime="codex-cli" locale="en-US" api={api} />);
    await waitFor(() => expect(screen.getByRole('combobox', { name: 'Execution runtime' })).toHaveValue('codex-cli'));
    expect(screen.getByRole('option', { name: 'Codex CLI' })).toBeEnabled();
  });

  it('never offers a cancelled packet as successful or runnable', async () => {
    const cancelled = {
      schemaVersion: 1, id: 'packet-cancelled', projectId: 'p1', revision: 1, title: 'Cancelled packet', prompt: 'Task',
      allowedPaths: ['reward.py'], checkIds: ['python_unittest'], runtime: 'openai-compatible' as const, status: 'cancelled' as const, reasonCode: 'cancelled',
      attemptId: 'attempt-1', attempts: 1, lastSequence: 2, evidence: [],
    };
    const api = { listWorkPackets: vi.fn().mockResolvedValue([cancelled]) } as unknown as StudioBridge;
    render(<WorkPacketPanel projectId="p1" runtime="openai-compatible" locale="en-US" api={api} onStart={vi.fn()} />);
    expect(await screen.findByText(/No completion or verification was recorded/)).toBeVisible();
    expect(screen.getByRole('button', { name: 'Run packet' })).toBeDisabled();
    expect(screen.queryByText(/Fresh checks satisfy/)).not.toBeInTheDocument();
  });

  it('offers a completed but unverified packet as a new attempt', async () => {
    const completed = {
      schemaVersion: 1, id: 'packet-completed', projectId: 'p1', revision: 1, title: 'Incomplete evidence', prompt: 'Task',
      allowedPaths: ['reward.py'], checkIds: ['python_unittest'], runtime: 'openai-compatible' as const, status: 'completed' as const, reasonCode: 'checks_stale',
      attemptId: 'attempt-1', attempts: 1, lastSequence: 3, evidence: [],
    };
    const api = { listWorkPackets: vi.fn().mockResolvedValue([completed]) } as unknown as StudioBridge;
    render(<WorkPacketPanel projectId="p1" runtime="openai-compatible" locale="en-US" api={api} onStart={vi.fn()} />);
    expect(await screen.findByRole('button', { name: 'Retry as new attempt' })).toBeEnabled();
    expect(screen.getByText('Not verified')).toBeVisible();
  });

  it('keeps the practical packet flow available in Vietnamese', async () => {
    const packet = {
      schemaVersion: 1, id: 'packet-vi', projectId: 'p1', revision: 1, title: 'Sửa thưởng', prompt: 'Sửa lỗi',
      allowedPaths: ['reward.py'], checkIds: ['python_unittest'], runtime: 'openai-compatible' as const, status: 'draft' as const, reasonCode: 'packet_draft',
      attemptId: null, attempts: 0, lastSequence: 0, evidence: [],
    };
    const api = { listWorkPackets: vi.fn().mockResolvedValue([packet]) } as unknown as StudioBridge;
    render(<WorkPacketPanel projectId="p1" runtime="openai-compatible" locale="vi-VN" api={api} runtimeReady={false} onStart={vi.fn()} onConfigureRuntime={vi.fn()} />);
    expect(await screen.findByText(/Chưa có provider OpenAI-compatible/)).toBeVisible();
    expect(screen.getByRole('button', { name: 'Cấu hình provider' })).toBeVisible();
    expect(screen.getByRole('button', { name: 'Chạy packet' })).toBeDisabled();
  });

  it('keeps implementation identifiers out of the default operational view', async () => {
    const packet = {
      schemaVersion: 1, id: 'packet-technical-id', projectId: 'p1', revision: 7, title: 'Fix reward', prompt: 'Fix the reward regression',
      allowedPaths: ['reward.py'], checkIds: ['python_unittest'], runtime: 'openai-compatible' as const, status: 'waitingApproval' as const, reasonCode: 'approval_required',
      attemptId: 'attempt-technical-id', attempts: 2, lastSequence: 4, evidence: [],
    };
    const api = { listWorkPackets: vi.fn().mockResolvedValue([packet]) } as unknown as StudioBridge;
    render(<WorkPacketPanel projectId="p1" runtime="openai-compatible" locale="en-US" api={api} onStart={vi.fn()} />);

    expect(await screen.findByRole('heading', { name: 'Execution packet' })).toBeVisible();
    expect(screen.getByText('Waiting for approval')).toBeVisible();
    expect(screen.getByText('Python unit tests')).toBeVisible();
    expect(screen.getByText('Compatible AI provider')).toBeVisible();
    const details = screen.getByText('Technical details').closest('details');
    expect(details).not.toBeNull();
    expect(details).not.toHaveAttribute('open');
    expect(screen.getByText('packet-technical-id')).not.toBeVisible();
    expect(screen.getByText('approval_required')).not.toBeVisible();
  });

  it('localizes packet state, check and runtime labels in Vietnamese', async () => {
    const packet = {
      schemaVersion: 1, id: 'packet-vi-technical', projectId: 'p1', revision: 2, title: 'Sửa thưởng', prompt: 'Sửa lỗi',
      allowedPaths: ['reward.py'], checkIds: ['cargo_test_workspace'], runtime: 'openai-compatible' as const, status: 'interrupted' as const, reasonCode: 'runtime_interrupted',
      attemptId: 'attempt-1', attempts: 1, lastSequence: 2, evidence: [],
    };
    const api = { listWorkPackets: vi.fn().mockResolvedValue([packet]) } as unknown as StudioBridge;
    render(<WorkPacketPanel projectId="p1" runtime="openai-compatible" locale="vi-VN" api={api} onStart={vi.fn()} />);

    expect(await screen.findByRole('heading', { name: 'Packet thực thi' })).toBeVisible();
    expect(screen.getByText('Bị gián đoạn')).toBeVisible();
    expect(screen.getByText('Kiểm thử toàn bộ Rust workspace')).toBeVisible();
    expect(screen.getByText('Nhà cung cấp AI tương thích')).toBeVisible();
    expect(screen.getByText('Chi tiết kỹ thuật')).toBeVisible();
  });
});
