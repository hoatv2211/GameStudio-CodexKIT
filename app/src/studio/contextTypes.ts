export type AsyncState<T> =
  | { status: 'loading' }
  | { status: 'empty' }
  | { status: 'error'; error: string }
  | { status: 'ready'; data: T };

export interface FileEntry { path: string; size: number; directory: boolean; binary: boolean }
export interface BoundedPreview { text: string; binary: boolean; truncated: boolean }
export interface ChangeRecord {
  path: string;
  kind: 'preExisting' | 'addedBySession' | 'modifiedBySession' | 'deletedBySession' | 'unknown';
  previousPath?: string;
  diff?: BoundedPreview;
}
export interface ResultRecord { commandLabel: string; exitCode: number; durationMs: number; summary: string; artifactPath?: string; artifactSha256?: string }
export interface StudioContextState { files: AsyncState<FileEntry[]>; changes: AsyncState<ChangeRecord[]>; results: AsyncState<ResultRecord[]> }
