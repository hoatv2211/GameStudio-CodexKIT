import type { StudioBridge } from '../../types';

/** Narrow packet contract used by the feature; the root bridge remains the sole IPC owner. */
export type WorkPacketBridge = Pick<
  StudioBridge,
  'createWorkPacket' | 'getWorkPacket' | 'listWorkPackets' | 'startWorkPacket' | 'retryWorkPacket' | 'readPacketArtifact'
>;
