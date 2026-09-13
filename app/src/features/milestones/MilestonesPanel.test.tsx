import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { MilestonesPanel } from './MilestonesPanel';
import type { MilestoneBridge, MilestonePlan } from './bridge';
import appSource from '../../App.tsx?raw';
const empty: MilestonePlan = { schemaVersion: 1, projectId: 'p', revision: 0, milestones: [] };
function api(): MilestoneBridge {
  return { load: vi.fn().mockResolvedValue(empty), save: vi.fn().mockImplementation(async r => ({ ...empty, milestones: r.milestones, revision: 1 })) };
}
describe('milestone planning surface', () => {
  it('is reachable in the actual app for the active project', () => {
    expect(appSource).toContain('<MilestonesPanel');
  });
  it('creates a packet and saves the typed project/revision contract', async () => {
    const backend = api(); render(<MilestonesPanel projectId="p" locale="en-US" api={backend} />);
    await screen.findByText('No milestones yet.');
    fireEvent.click(screen.getByText('Add milestone'));
    fireEvent.change(screen.getByLabelText('Milestone title'), { target: { value: 'Playable slice' } });
    fireEvent.click(screen.getByText('Add packet'));
    fireEvent.change(screen.getByLabelText('Packet title'), { target: { value: 'Movement' } });
    fireEvent.change(screen.getByLabelText('Acceptance criteria'), { target: { value: 'Movement test passes' } });
    fireEvent.change(screen.getByLabelText('Status'), { target: { value: 'blocked' } });
    fireEvent.click(screen.getByText('Save plan'));
    await screen.findByText('Saved locally.');
    expect(backend.save).toHaveBeenCalledWith({ projectId: 'p', expectedRevision: 0, milestones: [expect.objectContaining({ title: 'Playable slice', packets: [expect.objectContaining({ title: 'Movement', acceptance: 'Movement test passes', status: 'blocked' })] })] });
  });
  it('retains the draft on rejected save, without claiming success', async () => {
    const backend = api(); backend.save = vi.fn().mockRejectedValue({ code: 'milestone_conflict' });
    render(<MilestonesPanel projectId="p" locale="en-US" api={backend} />);
    await screen.findByText('No milestones yet.'); fireEvent.click(screen.getByText('Add milestone'));
    fireEvent.change(screen.getByLabelText('Milestone title'), { target: { value: 'Draft' } });
    fireEvent.click(screen.getByText('Save plan')); await screen.findByRole('alert');
    expect(screen.getByLabelText('Milestone title')).toHaveValue('Draft');
    expect(screen.queryByText('Saved locally.')).not.toBeInTheDocument();
  });
  it('ignores a stale load after switching project', async () => {
    let resolve!: (p: MilestonePlan) => void;
    const backend = api(); backend.load = vi.fn().mockImplementation(id => id === 'p' ? new Promise(r => { resolve = r; }) : Promise.resolve({ ...empty, projectId: id }));
    const view = render(<MilestonesPanel projectId="p" locale="vi-VN" api={backend} />);
    view.rerender(<MilestonesPanel projectId="q" locale="vi-VN" api={backend} />);
    await screen.findByText('Chưa có cột mốc.'); resolve({ ...empty, milestones: [{ id: 'old', title: 'Stale', packets: [] }] });
    await waitFor(() => expect(screen.queryByDisplayValue('Stale')).not.toBeInTheDocument());
  });
});
