import type { RuntimeId } from '../../types';

export type {
  CheckEvidence,
  CreateWorkPacketRequest,
  ReadPacketArtifactRequest,
  StartWorkPacketRequest,
  WorkPacket,
  WorkPacketStatus,
} from '../../types';

export interface WorkPacketDraftSeed {
  title?: string;
  prompt?: string;
  allowedPaths?: string[];
  checkIds?: string[];
  runtime?: RuntimeId;
}
