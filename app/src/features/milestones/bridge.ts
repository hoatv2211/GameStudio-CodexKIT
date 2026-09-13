import { invoke } from '@tauri-apps/api/core';

export type PacketStatus = 'planned' | 'inProgress' | 'blocked' | 'done';
export interface WorkPacket { id: string; title: string; acceptance: string; status: PacketStatus }
export interface Milestone { id: string; title: string; packets: WorkPacket[] }
export interface MilestonePlan { schemaVersion: 1; projectId: string; revision: number; milestones: Milestone[] }
export interface SavePlanRequest { projectId: string; expectedRevision: number; milestones: Milestone[] }
export interface MilestoneBridge {
  load(projectId: string): Promise<MilestonePlan>;
  save(request: SavePlanRequest): Promise<MilestonePlan>;
}

// No browser mock persistence: a preview must never claim a durable save.
function native<T>(command: string, request: unknown): Promise<T> {
  if (!('__TAURI_INTERNALS__' in window)) {
    return Promise.reject({ code: 'preview_unavailable' });
  }
  return invoke<T>(command, { request });
}
export const milestoneBridge: MilestoneBridge = {
  load: (projectId) => native('get_milestone_plan', { projectId }),
  save: (request) => native('save_milestone_plan', {
    projectId: request.projectId,
    expectedRevision: request.expectedRevision,
    milestones: request.milestones,
  }),
};
